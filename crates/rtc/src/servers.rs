//! The addresses of the servers a line is helped by: `turn:host:3478`,
//! `turns:host?transport=tcp`, `stun:host` (RFC 7064, RFC 7065).

use std::net::{SocketAddr, ToSocketAddrs};

const PORT: u16 = 3478;
const PORT_TLS: u16 = 5349;

/// What a server is reached by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carrier {
    Udp,
    Tcp,
    Tls,
}

/// A server, as its address names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub carrier: Carrier,
    /// Whether it carries what is sent, and not only says where from it is.
    pub relays: bool,
}

impl Server {
    /// The one at `url`; none for what is not such an address.
    pub fn parse(url: &str) -> Option<Self> {
        let (scheme, rest) = url.trim().split_once(':')?;
        let (place, asked) = rest.split_once('?').unwrap_or((rest, ""));
        let over_tcp = asked.eq_ignore_ascii_case("transport=tcp");
        let (relays, carrier) = match scheme.to_ascii_lowercase().as_str() {
            "stun" => (false, Carrier::Udp),
            "turn" if over_tcp => (true, Carrier::Tcp),
            "turn" => (true, Carrier::Udp),
            "turns" => (true, Carrier::Tls),
            _ => return None,
        };
        let usual = if carrier == Carrier::Tls { PORT_TLS } else { PORT };
        let (host, port) = match place.rsplit_once(':') {
            Some((host, port)) if !port.ends_with(']') => (host, port.parse().ok()?),
            _ => (place, usual),
        };
        let host = host.trim_start_matches('[').trim_end_matches(']').to_owned();
        (!host.is_empty()).then_some(Self { host, port, carrier, relays })
    }

    /// Where it is on the network; it may take a while to be found.
    pub fn addresses(&self) -> Vec<SocketAddr> {
        let found = (self.host.as_str(), self.port).to_socket_addrs();
        found.map(Iterator::collect).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_servers_address_is_read_as_browsers_do() {
        let read =
            |url: &str| Server::parse(url).map(|it| (it.host, it.port, it.carrier, it.relays));
        let of = |host: &str, port, carrier, relays| Some((host.to_owned(), port, carrier, relays));
        assert_eq!(read("turn:a.uz:3479?transport=udp"), of("a.uz", 3479, Carrier::Udp, true));
        assert_eq!(read("turn:a.uz?transport=tcp"), of("a.uz", 3478, Carrier::Tcp, true));
        assert_eq!(read("turns:a.uz?transport=tcp"), of("a.uz", 5349, Carrier::Tls, true));
        assert_eq!(read("turns:a.uz:443"), of("a.uz", 443, Carrier::Tls, true));
        assert_eq!(read("stun:[::1]:3478"), of("::1", 3478, Carrier::Udp, false));
        assert_eq!(read("stun:[::1]"), of("::1", 3478, Carrier::Udp, false));
        for none in ["https://a.uz", "turn:", "a.uz", "turn:a.uz:port"] {
            assert_eq!(read(none), None, "{none}");
        }
    }
}
