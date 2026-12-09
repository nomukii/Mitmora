//! `CONNECT` tunnels and what runs inside them.
//!
//! Behaviour ported from mitmproxy `proxy/layers/http/__init__.py` (`handle_connect`),
//! `addons/next_layer.py` and `addons/tlsconfig.py` (v12.2.3, MIT).
//!
//! After `CONNECT host:port` the proxy connects to the server (mitmproxy's default
//! `connection_strategy=eager`), answers `200 Connection established` and decides from the
//! first bytes what runs inside the tunnel:
//!
//! - a TLS ClientHello is intercepted unless `ignore_hosts`/`allow_hosts` or the
//!   `tls_clienthello` hook say otherwise. With `upstream_cert` the proxy completes TLS with
//!   the server first, so the certificate shown to the client can carry the server's names;
//! - plain HTTP continues as requests on the same connection;
//! - anything else (or a server that speaks first) is passed through unchanged.
//!
//! Inside intercepted TLS the proxy only speaks HTTP/1.1 for now.

use std::sync::Arc;

use bytes::Bytes;
use mitmora_model::{Body, Headers, HttpFlow, Request, Response, ServerConn};
use mitmora_tls::{
    ClientHello, ConnectionNames, LeafSpec, parse_client_hello, server_config,
    starts_like_tls_record,
};
use rustls_pki_types::{CertificateDer, ServerName};
use tokio_rustls::TlsAcceptor;

use super::upstream::Upstream;
use super::{Destination, HTTP_1_1, Next, Session};
use crate::clock::now;
use crate::hooks::ClientHelloData;
use crate::tls::{offered, record_handshake};

/// What runs inside a tunnel (mitmproxy `NextLayer`).
enum Layer {
    Tls(ClientHello),
    Http,
    Passthrough,
    Closed,
}

impl Session {
    /// Answers a `CONNECT` request and serves the tunnel.
    pub(super) async fn handle_connect(&mut self, mut flow: HttpFlow) -> Next {
        self.context.addons.http_connect(&mut flow).await;
        let address = (flow.request.host.clone(), flow.request.port);
        if flow.response.is_none() {
            match Upstream::connect(&address).await {
                Ok(upstream) => {
                    flow.server_conn = upstream.info.clone();
                    self.upstream = Some(upstream);
                }
                Err(message) => {
                    tracing::debug!(%message, "cannot open tunnel");
                    flow.response = Some(Response::new(502, Headers::new(), message.into_bytes()));
                }
            }
        }
        let response = flow
            .response
            .get_or_insert_with(|| connection_established(&flow.request));
        let established = (200..300).contains(&response.status_code);
        if let Err(error) = self.send_response(&flow.request, response).await {
            tracing::debug!(%error, "cannot answer CONNECT");
            return Next::Close;
        }
        if !established {
            return Next::Close;
        }
        let upstream = match self.upstream.take() {
            Some(upstream) => upstream,
            // An addon accepted the tunnel itself.
            None => match Upstream::connect(&address).await {
                Ok(upstream) => upstream,
                Err(message) => {
                    tracing::debug!(%message, "cannot open tunnel");
                    return Next::Close;
                }
            },
        };
        self.serve_tunnel(address, upstream).await
    }

    async fn serve_tunnel(&mut self, address: (String, u16), mut upstream: Upstream) -> Next {
        match self.next_layer(&mut upstream).await {
            Layer::Closed => Next::Close,
            Layer::Tls(hello) => self.intercept_tls(address, upstream, hello).await,
            Layer::Http if !self.ignores(&upstream.info, None) => {
                self.tunnel = Some(Destination {
                    address,
                    server_name: None,
                });
                self.upstream = Some(upstream);
                Next::KeepAlive
            }
            Layer::Http | Layer::Passthrough => {
                self.pipe(upstream).await;
                Next::Close
            }
        }
    }

    /// Waits for the first bytes from either side and tells what they are.
    async fn next_layer(&mut self, upstream: &mut Upstream) -> Layer {
        loop {
            if !upstream.conn.buf.is_empty() {
                // A server greeting: not HTTP, not TLS from the client.
                return Layer::Passthrough;
            }
            let data = &self.client.buf[..];
            if starts_like_tls_record(data) {
                return self.read_client_hello().await;
            }
            if data.len() >= 3 {
                return if probably_http(data) {
                    Layer::Http
                } else {
                    Layer::Passthrough
                };
            }
            let more = tokio::select! {
                read = self.client.fill() => read,
                read = upstream.conn.fill() => read,
            };
            if !matches!(more, Ok(true)) {
                return Layer::Closed;
            }
        }
    }

    async fn read_client_hello(&mut self) -> Layer {
        loop {
            match parse_client_hello(&self.client.buf) {
                Ok(Some(hello)) => return Layer::Tls(hello),
                Ok(None) => {}
                Err(error) => {
                    tracing::debug!(%error, "passing through unparsable TLS");
                    return Layer::Passthrough;
                }
            }
            if !matches!(self.client.fill().await, Ok(true)) {
                return Layer::Closed;
            }
        }
    }

    async fn intercept_tls(
        &mut self,
        address: (String, u16),
        upstream: Upstream,
        hello: ClientHello,
    ) -> Next {
        self.client_info.tls = Some(offered(&hello));
        let sni = hello.server_name.clone();
        let mut data = ClientHelloData {
            client: self.client_info.clone(),
            server: upstream.info.clone(),
            ignore_connection: self.ignores(&upstream.info, sni.as_deref()),
            client_hello: hello,
        };
        self.context.addons.tls_clienthello(&mut data).await;
        if data.ignore_connection {
            self.pipe(upstream).await;
            return Next::Close;
        }
        let Ok(server_name) = ServerName::try_from(sni.unwrap_or_else(|| address.0.clone())) else {
            tracing::debug!(host = %address.0, "no valid server name for TLS");
            return Next::Close;
        };
        // Without `upstream_cert`, the server connection is opened with the first request.
        let upstream = if self.context.options.upstream_cert {
            let config = Arc::clone(&self.context.upstream_tls);
            match upstream.start_tls(config, server_name.clone()).await {
                Ok(upstream) => Some(upstream),
                Err(message) => {
                    // Requests reconnect and report the error to the client.
                    tracing::debug!(%message, "server TLS failed before the client handshake");
                    None
                }
            }
        } else {
            None
        };
        if !self
            .accept_client_tls(
                &address.0,
                upstream.as_ref().map(|upstream| &upstream.info),
                &data.client_hello,
            )
            .await
        {
            return Next::Close;
        }
        self.tunnel = Some(Destination {
            address,
            server_name: Some(server_name),
        });
        self.upstream = upstream;
        Next::KeepAlive
    }

    /// Completes the client's handshake with a certificate for the server's names.
    async fn accept_client_tls(
        &mut self,
        server_host: &str,
        server: Option<&ServerConn>,
        hello: &ClientHello,
    ) -> bool {
        let upstream_certificate = server
            .and_then(|server| server.tls.as_ref())
            .and_then(|tls| tls.certificate_list.first())
            .map(|der| CertificateDer::from(der.as_ref()));
        let spec = LeafSpec::for_connection(&ConnectionNames {
            upstream_certificate: upstream_certificate.as_ref(),
            sni: hello.server_name.as_deref(),
            local_ip: self.client_info.sockname.ip(),
            server_host: Some(server_host),
        });
        let alpn = hello
            .alpn_protocols
            .iter()
            .any(|protocol| protocol == HTTP_1_1)
            .then(|| HTTP_1_1.to_vec());
        let config = self
            .context
            .certificates
            .certificate(&spec)
            .and_then(|certificate| server_config(certificate, alpn));
        let config = match config {
            Ok(config) => config,
            Err(error) => {
                tracing::warn!(%error, "cannot create a certificate for {server_host}");
                return false;
            }
        };
        match TlsAcceptor::from(config).accept(self.client.take()).await {
            Ok(stream) => {
                if let Some(tls) = &mut self.client_info.tls {
                    record_handshake(tls, stream.get_ref().1);
                }
                self.client.stream = Box::new(stream);
                true
            }
            Err(error) => {
                // Usually certificate pinning or a client that does not trust the CA.
                tracing::info!(
                    client = %self.client_info.peername,
                    sni = hello.server_name.as_deref().unwrap_or_default(),
                    %error,
                    "client TLS handshake failed"
                );
                false
            }
        }
    }

    /// Whether `ignore_hosts`/`allow_hosts` exclude the connection from interception.
    fn ignores(&self, server: &ServerConn, sni: Option<&str>) -> bool {
        let Some((host, port)) = &server.address else {
            return false;
        };
        let peer = server
            .peername
            .map(|peer| format!("{}:{}", peer.ip(), peer.port()));
        let destinations = [
            peer,
            Some(format!("{host}:{port}")),
            sni.map(|sni| format!("{sni}:{port}")),
        ];
        self.context
            .hosts
            .ignores(destinations.iter().flatten().map(String::as_str))
    }
}

/// The response to an accepted `CONNECT`. No headers, as some clients (Android emulators with
/// `-http-proxy`) cannot handle them.
fn connection_established(request: &Request) -> Response {
    let now = now();
    Response {
        http_version: request.http_version.clone(),
        status_code: 200,
        reason: Bytes::from_static(b"Connection established"),
        headers: Headers::new(),
        body: Body::Empty,
        trailers: None,
        stream: false,
        timestamp_start: Some(now),
        timestamp_end: Some(now),
    }
}

/// Whether the first bytes look like an HTTP request line (mitmproxy's `probably_no_http`,
/// negated): starts with three letters and has a space before the first line break.
fn probably_http(data: &[u8]) -> bool {
    let position = |byte| data.iter().position(|&b| b == byte);
    let space_on_first_line = matches!(
        (position(b' '), position(b'\n')),
        (Some(space), Some(newline)) if space < newline
    );
    data.len() >= 3
        && data[..3].iter().all(u8::is_ascii_alphabetic)
        && space_on_first_line
        && !data.starts_with(b"SSH")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_lines_are_recognised_as_http() {
        assert!(probably_http(b"GET / HTTP/1.1\r\n"));
        assert!(
            !probably_http(b"OPTIONS * HTTP/1.1"),
            "needs a complete first line"
        );
        assert!(!probably_http(b"SSH-2.0-OpenSSH\r\n"));
        assert!(!probably_http(b"\x00\x01\x02 abc"));
        assert!(!probably_http(b"GET\r\n/ x"));
    }
}
