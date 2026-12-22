//! Where to listen and whom to answer: the local network only.
use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// Whether an address belongs to this computer or a local network (private, link-local or
/// loopback). Anything that could be on the internet is not.
pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_local(IpAddr::V4(v4)),
            None => {
                let first = v6.segments()[0];
                v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
            }
        },
    }
}

/// This computer's IPv4 address on its local network, if it has a private one. Asking the
/// system which address it would use sends nothing.
pub fn lan_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(10, 255, 255, 254), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if (ip.is_private() || ip.is_link_local()) && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_of_a_local_network_are_answered() {
        for local in [
            "127.0.0.1",
            "10.0.0.7",
            "172.16.4.2",
            "192.168.1.30",
            "169.254.9.9",
            "::1",
            "fd00::4",
            "fe80::1",
            "::ffff:192.168.0.2",
        ] {
            assert!(is_local(local.parse().unwrap()), "{local}");
        }
        for far in [
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "2001:db8::1",
            "::ffff:1.1.1.1",
            "0.0.0.0",
        ] {
            assert!(!is_local(far.parse().unwrap()), "{far}");
        }
        assert!(lan_address().is_none_or(|ip| is_local(ip.into())));
    }
}
