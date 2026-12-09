//! Client and server connection metadata.
//!
//! Behaviour ported from mitmproxy `connection.py` (v12.2.3, MIT). TLS details and process
//! information are added with HTTPS interception (M2) and local capture (M8).

use std::fmt;
use std::net::SocketAddr;

use uuid::Uuid;

/// Unique identifier of a client or server connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConnectionId(Uuid);

impl ConnectionId {
    /// Creates a new random identifier.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for ConnectionId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for ConnectionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The connection between a client and the proxy.
#[derive(Clone, Debug, PartialEq)]
pub struct ClientConn {
    /// Identifier.
    pub id: ConnectionId,
    /// The client's address.
    pub peername: SocketAddr,
    /// The proxy's local address the client connected to.
    pub sockname: SocketAddr,
    /// When the connection was accepted (seconds since the Unix epoch).
    pub timestamp_start: f64,
    /// When the connection was closed.
    pub timestamp_end: Option<f64>,
}

impl ClientConn {
    /// Creates metadata for a freshly accepted connection.
    pub fn new(peername: SocketAddr, sockname: SocketAddr, timestamp_start: f64) -> Self {
        Self {
            id: ConnectionId::new(),
            peername,
            sockname,
            timestamp_start,
            timestamp_end: None,
        }
    }
}

/// The connection between the proxy and an upstream server.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerConn {
    /// Identifier.
    pub id: ConnectionId,
    /// The `(host, port)` the proxy connects (or connected) to.
    pub address: Option<(String, u16)>,
    /// The resolved remote address once connected.
    pub peername: Option<SocketAddr>,
    /// The proxy's local address of the connection.
    pub sockname: Option<SocketAddr>,
    /// When connecting started (seconds since the Unix epoch).
    pub timestamp_start: Option<f64>,
    /// When the TCP handshake completed.
    pub timestamp_tcp_setup: Option<f64>,
    /// When the connection was closed.
    pub timestamp_end: Option<f64>,
}

impl ServerConn {
    /// Creates metadata for a connection that is not established yet.
    pub fn new(address: Option<(String, u16)>) -> Self {
        Self {
            id: ConnectionId::new(),
            address,
            peername: None,
            sockname: None,
            timestamp_start: None,
            timestamp_tcp_setup: None,
            timestamp_end: None,
        }
    }
}

/// Formats a socket address the way mitmproxy's `human.format_address` does: IPv4-mapped IPv6
/// addresses are shown as IPv4, other IPv6 addresses in brackets, unspecified hosts as `*`.
pub fn format_address(address: &SocketAddr) -> String {
    let ip = address.ip().to_canonical();
    if ip.is_unspecified() {
        return format!("*:{}", address.port());
    }
    match ip {
        std::net::IpAddr::V4(v4) => format!("{v4}:{}", address.port()),
        std::net::IpAddr::V6(v6) => format!("[{v6}]:{}", address.port()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_address_matches_mitmproxy() {
        let parse = |s: &str| s.parse::<SocketAddr>().unwrap();
        assert_eq!(format_address(&parse("127.0.0.1:8080")), "127.0.0.1:8080");
        assert_eq!(format_address(&parse("[::ffff:10.0.0.1]:1")), "10.0.0.1:1");
        assert_eq!(format_address(&parse("[::1]:2")), "[::1]:2");
        assert_eq!(format_address(&parse("0.0.0.0:3")), "*:3");
    }
}
