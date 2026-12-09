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
//! The protocol inside intercepted TLS is chosen with ALPN as mitmproxy's
//! `alpn_select_callback` does: the server's choice when the server connection is already up,
//! otherwise the client's preferred protocol among `h2` (unless the `http2` option is off) and
//! `http/1.1`. HTTP/2 connections are served by [`crate::http2`].

use std::sync::Arc;

use bytes::Bytes;
use mitmora_model::{Body, Headers, HttpFlow, Request, Response, ServerConn};
use mitmora_proto::http2::ALPN_H2;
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
use crate::http2;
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
        // Without `upstream_cert`, TLS with the server starts with the first request.
        let upstream = if self.context.options.upstream_cert {
            // Like mitmproxy, mirror the client: offer the server HTTP/2 only if the client
            // offered it, so both sides end up with the same protocol.
            let offers_h2 = self.context.options.http2 && offers(&data.client_hello, ALPN_H2);
            let config = self.context.upstream_tls.offering(offers_h2);
            match upstream.start_tls(config, server_name.clone()).await {
                Ok(upstream) => Some(upstream),
                Err(message) => {
                    // Requests reconnect and report the error to the client.
                    tracing::debug!(%message, "server TLS failed before the client handshake");
                    None
                }
            }
        } else {
            Some(upstream)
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
        let destination = Destination {
            address,
            server_name: Some(server_name),
        };
        let negotiated = self
            .client_info
            .tls
            .as_ref()
            .and_then(|tls| tls.alpn.as_deref());
        if negotiated == Some(ALPN_H2) {
            let stream = Box::new(self.client.take());
            let context = Arc::clone(&self.context);
            http2::serve(
                context,
                stream,
                self.client_info.clone(),
                destination,
                upstream,
            )
            .await;
            return Next::Close;
        }
        self.tunnel = Some(destination);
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
        let server_tls = server.and_then(|server| server.tls.as_ref());
        let upstream_certificate = server_tls
            .and_then(|tls| tls.certificate_list.first())
            .map(|der| CertificateDer::from(der.as_ref()));
        let spec = LeafSpec::for_connection(&ConnectionNames {
            upstream_certificate: upstream_certificate.as_ref(),
            sni: hello.server_name.as_deref(),
            local_ip: self.client_info.sockname.ip(),
            server_host: Some(server_host),
        });
        let server_alpn = server_tls.map(|tls| tls.alpn.as_deref());
        let alpn = select_alpn(hello, server_alpn, self.context.options.http2);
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

fn offers(hello: &ClientHello, protocol: &[u8]) -> bool {
    hello.alpn_protocols.iter().any(|offer| offer == protocol)
}

/// The protocol to select in the client handshake (mitmproxy `alpn_select_callback`).
/// `server_alpn` is what the server connection negotiated, if it is already up.
fn select_alpn(
    hello: &ClientHello,
    server_alpn: Option<Option<&[u8]>>,
    http2: bool,
) -> Option<Vec<u8>> {
    match server_alpn {
        // The server was only offered protocols the client offered too.
        Some(Some(protocol)) => offers(hello, protocol).then(|| protocol.to_vec()),
        // Mirror a server that negotiated nothing.
        Some(None) => None,
        None => hello
            .alpn_protocols
            .iter()
            .find(|offer| offer[..] == *HTTP_1_1 || (http2 && offer[..] == *ALPN_H2))
            .cloned(),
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

    fn hello(offers: &[&[u8]]) -> ClientHello {
        ClientHello {
            legacy_version: 0x0303,
            cipher_suites: Vec::new(),
            server_name: None,
            alpn_protocols: offers.iter().map(|offer| offer.to_vec()).collect(),
            supported_versions: Vec::new(),
        }
    }

    #[test]
    fn the_client_gets_its_preferred_protocol_or_the_servers() {
        let browser = hello(&[b"h2", b"http/1.1"]);
        assert_eq!(
            select_alpn(&browser, None, true).as_deref(),
            Some(&b"h2"[..])
        );
        assert_eq!(
            select_alpn(&browser, None, false).as_deref(),
            Some(HTTP_1_1)
        );
        let server_http1 = Some(Some(HTTP_1_1));
        assert_eq!(
            select_alpn(&browser, server_http1, true).as_deref(),
            Some(HTTP_1_1)
        );
        assert_eq!(select_alpn(&browser, Some(None), true), None);
        assert_eq!(select_alpn(&hello(&[b"spdy/3"]), None, true), None);
    }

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
