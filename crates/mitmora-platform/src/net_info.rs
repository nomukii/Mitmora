//! Local network interface discovery (LAN IPv4 address for mobile/device proxy onboarding,
//! FR-SYS-005).

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// Discovers local LAN IP addresses reachable by other devices on the same network.
pub trait NetInfo: Send + Sync {
    /// Returns non-loopback local IPv4 addresses (primary route first).
    fn lan_ipv4_addresses(&self) -> Vec<Ipv4Addr>;
}

/// Cross-platform [`NetInfo`] using OS routing table lookup via an unconnected UDP socket
/// (sends zero packets and needs no unsafe code).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemNetInfo;

impl NetInfo for SystemNetInfo {
    fn lan_ipv4_addresses(&self) -> Vec<Ipv4Addr> {
        let mut out = Vec::new();
        for probe in ["192.0.2.1:80", "10.255.255.1:80", "172.16.0.1:80"] {
            if let Ok(sock) = UdpSocket::bind("0.0.0.0:0")
                && sock.connect(probe).is_ok()
                && let Ok(local) = sock.local_addr()
                && let IpAddr::V4(ip) = local.ip()
                && !ip.is_loopback()
                && !ip.is_unspecified()
                && !out.contains(&ip)
            {
                out.push(ip);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_ipv4_never_returns_loopback_or_unspecified() {
        for ip in SystemNetInfo.lan_ipv4_addresses() {
            assert!(!ip.is_loopback());
            assert!(!ip.is_unspecified());
        }
    }
}
