//! Connections to upstream servers.

use std::io;
use std::time::Duration;

use mitmora_model::{Request, ServerConn};
use mitmora_proto::http1::{BodySize, encode_request_head, expected_body_size};
use tokio::net::TcpStream;

use super::wire::{Conn, write_body};
use crate::clock::now;

/// How long establishing a TCP connection to the upstream server may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// An open connection to an upstream server.
#[derive(Debug)]
pub(crate) struct Upstream {
    pub(crate) conn: Conn<TcpStream>,
    pub(crate) info: ServerConn,
}

impl Upstream {
    /// Opens a TCP connection to `address`; the error is a user-facing message.
    pub(crate) async fn connect(address: &(String, u16)) -> Result<Self, String> {
        let (host, port) = address;
        let mut info = ServerConn::new(Some(address.clone()));
        info.timestamp_start = Some(now());
        let target = display_address(host, *port);
        let stream =
            match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((host.as_str(), *port)))
                .await
            {
                Ok(Ok(stream)) => stream,
                Ok(Err(error)) => {
                    return Err(format!("Server connection to {target} failed: {error}"));
                }
                Err(_) => return Err(format!("Server connection to {target} timed out")),
            };
        if let Err(error) = stream.set_nodelay(true) {
            tracing::debug!(%error, "cannot disable Nagle's algorithm");
        }
        info.peername = stream.peer_addr().ok();
        info.sockname = stream.local_addr().ok();
        info.timestamp_tcp_setup = Some(now());
        Ok(Self {
            conn: Conn::new(stream),
            info,
        })
    }

    /// Sends the request head and body.
    pub(crate) async fn send_request(&mut self, request: &Request) -> io::Result<()> {
        let mut head = Vec::new();
        encode_request_head(request, &mut head);
        self.conn.write(&head).await?;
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
