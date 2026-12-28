//! Where on the network an app may go: an address's origin, whether that is
//! this phone's own network, and servers found by their names, of the
//! public internet only for a link, which anyone may have written.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use ureq::Error;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

/// `scheme://host[:port]`, lower-case, the default port left off: a
/// manifest's `https://API.example.com:443/` and a request to
/// `https://api.example.com/v1` are the same origin.
///
/// # Errors
///
/// When `url` is not an http or https address with a host.
pub fn origin_of(url: &str) -> Result<String, String> {
    let not_http = || format!("{url} is not an http or https address");
    let (scheme, rest) = url.split_once("://").ok_or_else(not_http)?;
    let scheme = scheme.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "https" => ":443",
        "http" => ":80",
        _ => return Err(not_http()),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host).to_ascii_lowercase();
    let host = host.strip_suffix(default_port).unwrap_or(&host);
    if host.is_empty() {
        return Err(format!("{url} has no host"));
    }
    Ok(format!("{scheme}://{host}"))
}

/// Whether an origin names this machine or a private network by address:
/// `localhost`, loopback, RFC 1918, link-local, unique-local. By name only,
/// as bek-host has it: a public name that resolves to a private address is
/// not caught here.
pub(super) fn is_local(origin: &str) -> bool {
    let host = origin.split_once("://").map_or(origin, |(_, host)| host);
    let host = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.rsplit_once(':').map_or(host, |(host, _)| host),
    };
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified()
        }
        Ok(IpAddr::V6(ip)) => {
            let first = ip.segments()[0];
            ip.is_loopback()
                || ip.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
        Err(_) => false,
    }
}

/// How servers are found by their names: as the phone finds them, those of
/// the local network left out when only the public ones are to be reached.
#[derive(Debug)]
pub(super) struct Names {
    pub public_only: bool,
}

impl Resolver for Names {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let found = DefaultResolver::default().resolve(uri, config, timeout)?;
        if !self.public_only {
            return Ok(found);
        }
        let mut public = self.empty();
        for address in found.iter().filter(|address| is_public(address.ip())) {
            public.push(*address);
        }
        if public.is_empty() {
            let host = uri.host().unwrap_or_default();
            return Err(Error::Other(format!("{host} is on this phone's local network").into()));
        }
        Ok(public)
    }
}

/// Whether `ip` is an address of the public internet: neither this
/// machine's, nor of a local network or its provider's, nor one kept for
/// something else.
fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [first, second, third, _] = ip.octets();
    let kept = match first {
        0 | 240..=255 => true,
        // A provider's own, behind which many share an address.
        100 => second & 0xc0 == 64,
        192 => second == 0 && third == 0,
        198 => second & 0xfe == 18,
        _ => false,
    };
    !(kept
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_documentation())
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let parts = ip.segments();
    let last = || {
        let [.., high, low] = parts;
        Ipv4Addr::from(u32::from(high) << 16 | u32::from(low))
    };
    match parts {
        // An older address written as a new one, and one reached from a
        // network of new ones alone.
        [0, 0, 0, 0, 0, 0xffff, _, _] | [0x64, 0xff9b, 0, 0, 0, 0, _, _] => is_public_v4(last()),
        [0x2001, 0xdb8, ..] => false,
        // All that is given out for the public internet.
        [first, ..] => first & 0xe000 == 0x2000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_are_normalised() {
        assert_eq!(
            origin_of("https://API.example.com:443/v1?x").unwrap(),
            "https://api.example.com"
        );
        assert_eq!(origin_of("http://10.0.2.2:8443/").unwrap(), "http://10.0.2.2:8443");
        assert!(origin_of("ftp://example.com").is_err());
        assert!(origin_of("https:///path").is_err());
    }

    #[test]
    fn an_address_of_the_public_internet_is_told_from_the_others() {
        let is_public = |ip: &str| is_public(ip.parse().unwrap());
        for ip in
            ["1.1.1.1", "100.128.0.1", "2606:4700::1111", "::ffff:1.1.1.1", "64:ff9b::101:101"]
        {
            assert!(is_public(ip), "{ip}");
        }
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "198.18.0.1",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "ff02::1",
            "::ffff:192.168.1.1",
            "64:ff9b::c0a8:101",
        ] {
            assert!(!is_public(ip), "{ip}");
        }
    }

    #[test]
    fn a_name_of_the_local_network_is_not_found_for_a_link() {
        let agent = |public_only| {
            let config = Config::builder().build();
            let connections = ureq::unversioned::transport::TcpConnector::default();
            ureq::Agent::with_parts(config, connections, Names { public_only })
        };
        // A port nobody listens to: found, it is not reached.
        let url = "http://localhost:9/";
        let why = |public_only| agent(public_only).get(url).call().unwrap_err().to_string();
        assert!(why(true).contains("local network"), "{}", why(true));
        assert!(!why(false).contains("local network"), "{}", why(false));
    }
}
