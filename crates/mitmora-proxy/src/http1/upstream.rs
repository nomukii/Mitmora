//! Connections to upstream servers.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use mitmora_model::{Request, ServerConn, TlsInfo};
use mitmora_proto::http1::{BodySize, encode_request_head, expected_body_size};
use rustls::ClientConfig;
use rustls_pki_types::ServerName;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use super::transfer::write_body;
use super::wire::Conn;
use crate::clock::now;
use crate::route::UpstreamProxy;
use crate::stream::BoxStream;
use crate::tls::record_handshake;

/// How long establishing a TCP connection to the upstream server may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// An open connection to an upstream server.
pub(crate) struct Upstream {
    pub(crate) conn: Conn<BoxStream>,
    pub(crate) info: ServerConn,
    /// Set on a connection to an upstream proxy that plain HTTP requests are forwarded to.
    pub(crate) forwarding: Option<Arc<UpstreamProxy>>,
}

impl Upstream {
    /// Opens a TCP connection to `address`; the error is a user-facing message.
    pub(crate) async fn connect(address: &(String, u16)) -> Result<Self, String> {
        let (host, port) = address;
        let mut info = ServerConn::new(Some(address.clone()));
        info.timestamp_start = Some(now());
        let target = display_address(host, *port);
        let connecting = TcpStream::connect((host.as_str(), *port));
        let stream = match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
            Ok(Ok(stream)) => stream,
            Ok(Err(error)) => return Err(format!("Server connection to {target} failed: {error}")),
            Err(_) => return Err(format!("Server connection to {target} timed out")),
        };
        if let Err(error) = stream.set_nodelay(true) {
            tracing::debug!(%error, "cannot disable Nagle's algorithm");
        }
        info.peername = stream.peer_addr().ok();
        info.sockname = stream.local_addr().ok();
        info.timestamp_tcp_setup = Some(now());
        Ok(Self {
            conn: Conn::new(Box::new(stream)),
            info,
            forwarding: None,
        })
    }

    /// Performs the TLS handshake on this connection; the error is a user-facing message.
    pub(crate) async fn start_tls(
        self,
        config: Arc<ClientConfig>,
        server_name: ServerName<'static>,
    ) -> Result<Self, String> {
        let Self {
            conn,
            mut info,
            forwarding,
        } = self;
        let (stream, pending) = conn.into_parts();
        if !pending.is_empty() {
            return Err("Server sent data before the TLS handshake.".to_owned());
        }
        let mut tls = TlsInfo {
            sni: match &server_name {
                ServerName::DnsName(name) => Some(name.as_ref().to_owned()),
                _ => None,
            },
            alpn_offers: config
                .alpn_protocols
                .iter()
                .cloned()
                .map(Bytes::from)
                .collect(),
            ..TlsInfo::default()
        };
        let stream = TlsConnector::from(config)
            .connect(server_name, stream)
            .await
            .map_err(|error| format!("TLS handshake with the server failed: {error}"))?;
        record_handshake(&mut tls, stream.get_ref().1);
        info.tls = Some(tls);
        Ok(Self {
            conn: Conn::new(Box::new(stream)),
            info,
            forwarding,
        })
    }

    /// Sends the request head (not flushed); the body follows separately.
    pub(crate) async fn send_head(&mut self, request: &Request) -> io::Result<()> {
        let mut head = Vec::new();
        match &self.forwarding {
            Some(proxy) => encode_request_head(&proxy.forwarded(request), &mut head),
            None => encode_request_head(request, &mut head),
        }
        self.conn.write(&head).await
    }

    /// Sends the request head and body.
    pub(crate) async fn send_request(&mut self, request: &Request) -> io::Result<()> {
        self.send_head(request).await?;
        let size =
            expected_body_size(request, None).unwrap_or(BodySize::Known(request.body.len() as u64));
        write_body(
            &mut self.conn,
            size,
            request.body.as_bytes(),
            request.trailers.as_ref(),
        )
        .await?;
        self.conn.flush().await
    }
}

fn display_address(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}
