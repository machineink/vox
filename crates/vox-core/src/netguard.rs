//! Which network addresses a server must never fetch from on a stranger's say-so (SSRF guards).
//!
//! Shared by everything that fetches an address it was handed: the world server's signed packs,
//! the client's pack fetching, and the directory's Client ID Metadata Documents. The check is on
//! the *resolved* address, so a name that points inward is refused as well as a literal.

use std::net::{IpAddr, Ipv4Addr};

/// Whether `ip` is a loopback address, including the IPv4-mapped form (`::ffff:127.0.0.1`).
pub fn is_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|m| m.is_loopback()),
    }
}

/// Whether nothing may be fetched from `ip` (signed-packs.md section 10): loopback, private,
/// link-local, unique-local, carrier-grade NAT (100.64.0.0/10), unspecified, multicast and
/// broadcast. Also refused: their IPv4 forms written as IPv6 (`::ffff:a.b.c.d`, the old compatible
/// `::a.b.c.d`, and NAT64's `64:ff9b::/96`), the local-use NAT64 prefix `64:ff9b:1::/48`, and the
/// 6to4 (`2002::/16`) and Teredo (`2001::/32`) prefixes, which carry an IPv4 address in a public
/// prefix. And `0.0.0.0/8` and the reserved `240.0.0.0/4` (which holds the broadcast address),
/// which no route reaches.
pub fn forbidden(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => forbidden_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return forbidden_v4(v4);
            }
            let s = v6.segments();
            // the IPv4 address is in the last 32 bits of both forms
            let embedded =
                Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8);
            if s[..6] == [0u16; 6] || s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                return forbidden_v4(embedded);
            }
            // 6to4 and Teredo are transition methods being retired, and their embedded IPv4
            // address is obfuscated or hidden in a public prefix, so they are refused whole.
            // NAT64's local-use prefix (RFC 8215) is not routed.
            if s[0] == 0x2002 || (s[0] == 0x2001 && s[1] == 0) || s[..3] == [0x64, 0xff9b, 0x1] {
                return true;
            }
            // multicast ff00::/8, unique-local fc00::/7, link-local fe80::/10
            v6.is_multicast() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80
        }
    }
}

fn forbidden_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 0 // 0.0.0.0/8: unspecified, and "this network"
        || ip.is_loopback() // 127.0.0.0/8
        || ip.is_private() // 10/8, 172.16/12, 192.168/16
        || ip.is_link_local() // 169.254.0.0/16
        || (a == 100 && (b & 0xc0) == 64) // 100.64.0.0/10, carrier-grade NAT
        || ip.is_multicast() // 224.0.0.0/4
        || a >= 240 // 240.0.0.0/4, reserved, and the broadcast address
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inward_addresses_are_forbidden() {
        for ip in [
            "127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "224.0.0.1",
            "255.255.255.255", "240.0.0.1", "::1", "::", "fe80::1", "fc00::1", "fd12::1", "ff02::1", "::ffff:127.0.0.1",
            "::ffff:10.0.0.1", "::10.0.0.1", "64:ff9b::7f00:1", "64:ff9b:1::1", "2002:7f00:1::", "2001:0:4136:e378:8000:63bf:3fff:fdd2",
        ] {
            assert!(forbidden(ip.parse().unwrap()), "{ip} should be refused");
        }
    }

    #[test]
    fn public_addresses_pass() {
        for ip in ["8.8.8.8", "1.1.1.1", "93.184.216.34", "2606:4700:4700::1111", "::ffff:8.8.8.8", "100.128.0.1"] {
            assert!(!forbidden(ip.parse().unwrap()), "{ip} should be allowed");
        }
    }

    #[test]
    fn loopback_includes_the_mapped_form() {
        assert!(is_loopback("127.0.0.1".parse().unwrap()));
        assert!(is_loopback("::1".parse().unwrap()));
        assert!(is_loopback("::ffff:127.0.0.1".parse().unwrap()));
        assert!(!is_loopback("10.0.0.1".parse().unwrap()));
    }
}
