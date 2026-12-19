//! Destination policy: which URLs and IP addresses the fetcher may reach.
//!
//! Everything that is not globally reachable according to the IANA
//! Special-Purpose Address Registries is refused, plus a few well-known
//! cloud metadata endpoints. Addresses that embed an IPv4 address
//! (IPv4-mapped, NAT64, 6to4) are judged by the embedded address.
//! `FETCH_ALLOW_CIDRS` can explicitly re-open ranges (e.g. a LAN feed).

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::str::FromStr;
use url::Host;
use url::Url;

pub const MAX_URL_LEN: usize = 8 * 1024;
pub const DEFAULT_PORTS: &[u16] = &[80, 443];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cidr {
    addr: IpAddr,
    prefix: u8,
}

impl Cidr {
    const fn v4(a: u8, b: u8, c: u8, d: u8, prefix: u8) -> Self {
        Self { addr: IpAddr::V4(Ipv4Addr::new(a, b, c, d)), prefix }
    }

    const fn v6(s: [u16; 8], prefix: u8) -> Self {
        Self { addr: IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7])), prefix }
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, ip.to_canonical()) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                prefix_eq(u32::from(net).into(), u32::from(ip).into(), 32, self.prefix)
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => prefix_eq(u128::from(net), u128::from(ip), 128, self.prefix),
            _ => false,
        }
    }
}

fn prefix_eq(a: u128, b: u128, bits: u8, prefix: u8) -> bool {
    prefix == 0 || (a ^ b) >> (bits - prefix) == 0
}

impl FromStr for Cidr {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        let (ip, prefix) = match s.split_once('/') {
            Some((ip, p)) => (ip, Some(p)),
            None => (s, None),
        };
        let addr: IpAddr = ip.parse().map_err(|_| format!("invalid CIDR `{s}`"))?;
        let max = if addr.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix {
            Some(p) => p.parse::<u8>().ok().filter(|p| *p <= max).ok_or_else(|| format!("invalid prefix in `{s}`"))?,
            None => max,
        };
        if let IpAddr::V6(ip) = addr
            && prefix >= 96
            && let Some(v4) = ip.to_ipv4_mapped()
        {
            return Ok(Self { addr: IpAddr::V4(v4), prefix: prefix - 96 });
        }
        Ok(Self { addr, prefix })
    }
}

impl fmt::Display for Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}

/// IPv4 ranges that are not globally reachable (IANA registry, 2024+) or are
/// otherwise dangerous to fetch from.
const BLOCKED_V4: &[(Cidr, &str)] = &[
    (Cidr::v4(0, 0, 0, 0, 8), "\"this network\""),
    (Cidr::v4(10, 0, 0, 0, 8), "private"),
    (Cidr::v4(100, 64, 0, 0, 10), "shared address space"),
    (Cidr::v4(127, 0, 0, 0, 8), "loopback"),
    (Cidr::v4(169, 254, 0, 0, 16), "link-local"),
    (Cidr::v4(172, 16, 0, 0, 12), "private"),
    (Cidr::v4(192, 0, 0, 0, 24), "IETF protocol assignments"),
    (Cidr::v4(192, 0, 2, 0, 24), "documentation"),
    (Cidr::v4(192, 88, 99, 0, 24), "6to4 relay anycast"),
    (Cidr::v4(192, 168, 0, 0, 16), "private"),
    (Cidr::v4(198, 18, 0, 0, 15), "benchmarking"),
    (Cidr::v4(198, 51, 100, 0, 24), "documentation"),
    (Cidr::v4(203, 0, 113, 0, 24), "documentation"),
    (Cidr::v4(224, 0, 0, 0, 4), "multicast"),
    (Cidr::v4(240, 0, 0, 0, 4), "reserved"),
    // Publicly routed but host-local metadata services.
    (Cidr::v4(168, 63, 129, 16, 32), "cloud metadata"),
];

/// IPv6 ranges inside global unicast (2000::/3) that are not globally
/// reachable. Everything outside 2000::/3 is refused wholesale.
const BLOCKED_V6: &[(Cidr, &str)] = &[
    (Cidr::v6([0x2001, 0, 0, 0, 0, 0, 0, 0], 23), "IETF protocol assignments"),
    (Cidr::v6([0x2001, 0xdb8, 0, 0, 0, 0, 0, 0], 32), "documentation"),
    (Cidr::v6([0x3fff, 0, 0, 0, 0, 0, 0, 0], 20), "documentation"),
];

const GLOBAL_UNICAST_V6: Cidr = Cidr::v6([0x2000, 0, 0, 0, 0, 0, 0, 0], 3);
const NAT64_V6: Cidr = Cidr::v6([0x64, 0xff9b, 0, 0, 0, 0, 0, 0], 96);
const SIX_TO_FOUR_V6: Cidr = Cidr::v6([0x2002, 0, 0, 0, 0, 0, 0, 0], 16);

/// IPv4 address carried inside an IPv6 address, if any.
fn embedded_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return Some(v4);
    }
    let v6 = IpAddr::V6(ip);
    let o = ip.octets();
    if NAT64_V6.contains(v6) {
        return Some(Ipv4Addr::new(o[12], o[13], o[14], o[15]));
    }
    if SIX_TO_FOUR_V6.contains(v6) {
        return Some(Ipv4Addr::new(o[2], o[3], o[4], o[5]));
    }
    None
}

/// Why a destination was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Denied {
    Scheme,
    UrlTooLong,
    Userinfo,
    NoHost,
    Port(u16),
    LocalName,
    Address { ip: IpAddr, reason: &'static str },
    NoAddress,
    ProxyHost,
}

impl fmt::Display for Denied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scheme => f.write_str("only http and https URLs are allowed"),
            Self::UrlTooLong => write!(f, "URL longer than {MAX_URL_LEN} bytes"),
            Self::Userinfo => f.write_str("credentials in URLs are not allowed"),
            Self::NoHost => f.write_str("URL has no host"),
            Self::Port(p) => write!(f, "port {p} is not allowed (see NANORSS_FETCH_ALLOW_PORTS)"),
            Self::LocalName => f.write_str("local host names are not allowed"),
            Self::Address { ip, reason } => {
                write!(f, "address {ip} is not allowed ({reason}; see NANORSS_FETCH_ALLOW_CIDRS)")
            }
            Self::NoAddress => f.write_str("host name resolved to no addresses"),
            Self::ProxyHost => f.write_str("the proxy's own host cannot be fetched through it"),
        }
    }
}

impl std::error::Error for Denied {}

#[derive(Debug, Clone)]
pub struct Policy {
    pub allow_cidrs: Vec<Cidr>,
    pub allow_ports: Vec<u16>,
}

impl Default for Policy {
    fn default() -> Self {
        Self { allow_cidrs: Vec::new(), allow_ports: DEFAULT_PORTS.to_vec() }
    }
}

impl Policy {
    fn allows_loopback(&self) -> bool {
        self.allowed(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST))
            || self.allowed(IpAddr::V6(std::net::Ipv6Addr::LOCALHOST))
    }

    fn allowed(&self, ip: IpAddr) -> bool {
        self.allow_cidrs.iter().any(|c| c.contains(ip))
    }

    pub fn check_ip(&self, ip: IpAddr) -> Result<(), Denied> {
        if self.allowed(ip) {
            return Ok(());
        }
        let deny = |reason| Err(Denied::Address { ip, reason });
        let v4 = match ip {
            IpAddr::V4(v4) => v4,
            IpAddr::V6(v6) => match embedded_v4(v6) {
                Some(v4) if self.allowed(v4.into()) => return Ok(()),
                Some(v4) => v4,
                None => {
                    if !GLOBAL_UNICAST_V6.contains(ip) {
                        return deny("not IPv6 global unicast");
                    }
                    if let Some((_, reason)) = BLOCKED_V6.iter().find(|(c, _)| c.contains(ip)) {
                        return deny(reason);
                    }
                    return Ok(());
                }
            },
        };
        match BLOCKED_V4.iter().find(|(c, _)| c.contains(v4.into())) {
            Some((_, reason)) => deny(reason),
            None => Ok(()),
        }
    }

    /// Static URL checks. Host names are additionally resolved and checked
    /// address-by-address in [`super::resolver::GuardedResolver`] when the
    /// application does the DNS lookup (direct and `socks5` routes).
    pub fn check_url(&self, url: &Url) -> Result<(), Denied> {
        if !matches!(url.scheme(), "http" | "https") {
            return Err(Denied::Scheme);
        }
        if url.as_str().len() > MAX_URL_LEN {
            return Err(Denied::UrlTooLong);
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Denied::Userinfo);
        }
        let port = url.port_or_known_default().ok_or(Denied::NoHost)?;
        if !self.allow_ports.contains(&port) {
            return Err(Denied::Port(port));
        }
        match url.host() {
            Some(Host::Ipv4(ip)) => self.check_ip(ip.into()),
            Some(Host::Ipv6(ip)) => self.check_ip(ip.into()),
            // `localhost` names resolve to loopback only: refused unless loopback was opened on purpose (the
            // resolver still checks every address they resolve to).
            Some(Host::Domain(d)) if is_local_name(d) && !self.allows_loopback() => Err(Denied::LocalName),
            Some(Host::Domain(_)) => Ok(()),
            None => Err(Denied::NoHost),
        }
    }
}

fn is_local_name(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    h == "localhost" || h.ends_with(".localhost") || h == "localhost.localdomain"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn address_matrix() {
        let p = Policy::default();
        let blocked = [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "100.64.0.1",
            "100.100.100.200",
            "127.0.0.1",
            "127.255.255.254",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.192",
            "192.0.2.1",
            "192.88.99.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.19.255.255",
            "198.51.100.7",
            "203.0.113.9",
            "224.0.0.1",
            "239.255.255.250",
            "240.0.0.1",
            "255.255.255.255",
            "168.63.129.16",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "::ffff:10.1.2.3",
            "::127.0.0.1",
            "64:ff9b::a9fe:a9fe",
            "64:ff9b:1::1",
            "100::1",
            "2001::1",
            "2001:2::1",
            "2001:db8::1",
            "2002:7f00:1::1",
            "2002:c0a8:101::1",
            "3fff::1",
            "fc00::1",
            "fd00:ec2::254",
            "fe80::1",
            "fec0::1",
            "ff02::1",
        ];
        for s in blocked {
            assert!(p.check_ip(ip(s)).is_err(), "{s} should be blocked");
        }
        let allowed = [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.215.14",
            "100.63.255.255",
            "100.128.0.0",
            "172.15.255.255",
            "172.32.0.0",
            "192.0.1.1",
            "198.17.255.255",
            "198.20.0.0",
            "223.255.255.255",
            "::ffff:1.1.1.1",
            "64:ff9b::101:101",
            "2002:101:101::1",
            "2001:4860:4860::8888",
            "2606:4700:4700::1111",
            "2a00:1450::1",
        ];
        for s in allowed {
            assert!(p.check_ip(ip(s)).is_ok(), "{s} should be allowed");
        }
    }

    #[test]
    fn allow_cidrs_reopen_ranges() {
        let p = Policy {
            allow_cidrs: vec!["192.168.1.0/24".parse().unwrap(), "fd00::/8".parse().unwrap()],
            ..Default::default()
        };
        assert!(p.check_ip(ip("192.168.1.20")).is_ok());
        assert!(p.check_ip(ip("::ffff:192.168.1.20")).is_ok());
        assert!(p.check_ip(ip("fd12::1")).is_ok());
        assert!(p.check_ip(ip("192.168.2.20")).is_err());
        assert!(p.check_ip(ip("127.0.0.1")).is_err());
    }

    #[test]
    fn cidr_parsing() {
        assert_eq!("10.0.0.0/8".parse::<Cidr>().unwrap().to_string(), "10.0.0.0/8");
        assert_eq!("::1".parse::<Cidr>().unwrap().to_string(), "::1/128");
        assert!("10.0.0.0/33".parse::<Cidr>().is_err());
        assert!("nope/8".parse::<Cidr>().is_err());
        assert!("0.0.0.0/0".parse::<Cidr>().unwrap().contains(ip("8.8.8.8")));
    }

    #[test]
    fn url_checks() {
        let p = Policy::default();
        let check = |s: &str| p.check_url(&Url::parse(s).unwrap());
        assert!(check("https://example.com/feed.xml").is_ok());
        assert!(check("http://example.com:80/").is_ok());
        assert_eq!(check("ftp://example.com/"), Err(Denied::Scheme));
        assert_eq!(check("file:///etc/passwd"), Err(Denied::Scheme));
        assert_eq!(check("https://u:p@example.com/"), Err(Denied::Userinfo));
        assert_eq!(check("https://example.com:8443/"), Err(Denied::Port(8443)));
        assert_eq!(check("http://localhost/"), Err(Denied::LocalName));
        assert_eq!(check("http://a.b.localhost./"), Err(Denied::LocalName));
        // WHATWG URL parsing normalises odd IPv4 spellings before we see them.
        for s in ["http://127.1/", "http://0x7f.0.0.1/", "http://2130706433/", "http://[::ffff:7f00:1]/"] {
            assert!(matches!(check(s), Err(Denied::Address { .. })), "{s}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_LEN));
        assert_eq!(check(&long), Err(Denied::UrlTooLong));
    }

    proptest::proptest! {
        /// Every address std classifies as non-public is refused, and an
        /// IPv4 address and its IPv4-mapped IPv6 form get the same verdict.
        #[test]
        fn special_ipv4_is_refused(bits: u32) {
            let v4 = std::net::Ipv4Addr::from(bits);
            let p = Policy::default();
            let special = v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || v4.octets()[0] == 0
                || (v4.octets()[0] == 100 && v4.octets()[1] & 0xc0 == 64); // 100.64/10 shared
            if special {
                proptest::prop_assert!(p.check_ip(v4.into()).is_err(), "{}", v4);
            }
            proptest::prop_assert_eq!(p.check_ip(v4.into()).is_ok(), p.check_ip(v4.to_ipv6_mapped().into()).is_ok());
        }

        #[test]
        fn special_ipv6_is_refused(bits: u128) {
            let v6 = std::net::Ipv6Addr::from(bits);
            let s0 = v6.segments()[0];
            let special = v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || s0 & 0xfe00 == 0xfc00 // unique local
                || s0 & 0xffc0 == 0xfe80 // link local
                || (s0 == 0x2001 && v6.segments()[1] == 0x0db8); // documentation
            if special {
                proptest::prop_assert!(Policy::default().check_ip(v6.into()).is_err(), "{}", v6);
            }
        }
    }
}
