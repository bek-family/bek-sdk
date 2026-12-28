//! The ways a line may be reached by, found and kept: the device's own
//! addresses, each a socket; what they are seen as from outside (STUN); and
//! relays, over datagrams first, and over a stream where a network lets
//! none through. As the device goes from one network to another, those of
//! the one are lost and those of the other found.

use std::collections::VecDeque;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use mio::net::UdpSocket;
use mio::{Interest, Registry, Token};
use str0m::Candidate;
use turn_client_proto::types::TurnCredentials;
use turn_client_proto::types::stun::attribute::XorMappedAddress;
use turn_client_proto::types::stun::message::{BINDING, Message, MessageWriteVec, TransactionId};
use turn_client_proto::types::stun::prelude::*;

use crate::Net;
use crate::relay::Relay;
use crate::servers::{Carrier, Server};

/// The most addresses of the device's a line is on, and relays it asks for.
const MOST_HOMES: usize = 8;
const MOST_RELAYS: usize = 4;
/// How often it looks whether the device's addresses are others.
const LOOKS: Duration = Duration::from_secs(3);
/// How long relays over datagrams have before those over a stream are asked
/// for too.
const PATIENCE: Duration = Duration::from_millis(1500);
/// How long the first question of what an address is seen as waits for its
/// answer, each one after it twice as long, and how many there are.
const ANSWER: Duration = Duration::from_millis(250);
const QUESTIONS: u32 = 6;

/// What came of the ways.
pub enum Found {
    /// One more, to be told to the other.
    Way(Candidate),
    /// One that is no more.
    Lost(Candidate),
    /// A packet the other sent, to an address of the line's.
    Packet { from: SocketAddr, to: SocketAddr, data: Vec<u8> },
}

/// An address of the device's own.
struct Home {
    token: Token,
    socket: UdpSocket,
    at: SocketAddr,
    /// What it was said to be, its own first.
    known: Vec<Candidate>,
    questions: Vec<Question>,
}

/// A server asked what an address of the device's is seen as from there.
struct Question {
    server: SocketAddr,
    transaction: TransactionId,
    message: Vec<u8>,
    asked: u32,
    next: Instant,
}

pub struct Ways {
    registry: Registry,
    net: Net,
    homes: Vec<Home>,
    relays: Vec<Relay>,
    /// The relays told of, by the addresses they gave.
    told: Vec<(Token, Candidate)>,
    servers: Vec<(Server, Vec<SocketAddr>)>,
    credentials: TurnCredentials,
    tokens: usize,
    looks: Instant,
    /// When relays over a stream are asked for.
    streams: Option<Instant>,
    found: VecDeque<Found>,
}

impl Ways {
    /// Tokens from `first` on are its own.
    pub fn new(registry: Registry, net: Net, credentials: TurnCredentials, first: usize) -> Self {
        Self {
            registry,
            net,
            homes: Vec::new(),
            relays: Vec::new(),
            told: Vec::new(),
            servers: Vec::new(),
            credentials,
            tokens: first,
            looks: Instant::now(),
            streams: None,
            found: VecDeque::new(),
        }
    }

    /// The next of what came of them.
    pub fn next(&mut self) -> Option<Found> {
        self.found.pop_front()
    }

    fn token(&mut self) -> Token {
        self.tokens += 1;
        Token(self.tokens)
    }

    /// `server` is at `addresses`: asked what the device is seen as, and for
    /// a relay.
    pub fn learn(&mut self, server: Server, addresses: Vec<SocketAddr>, now: Instant) {
        self.servers.push((server, addresses));
        let known = self.servers.len() - 1..self.servers.len();
        for home in &mut self.homes {
            home.ask(&self.servers[known.clone()], now);
        }
        self.ask_relays(known, |carrier| carrier == Carrier::Udp);
        self.streams.get_or_insert(now + PATIENCE);
    }

    /// A relay asked of each of `servers` reached by a carrier that is
    /// `wanted`.
    fn ask_relays(&mut self, servers: std::ops::Range<usize>, wanted: impl Fn(Carrier) -> bool) {
        for nth in servers {
            let (server, addresses) = self.servers[nth].clone();
            if !server.relays || !wanted(server.carrier) || self.relays.len() >= MOST_RELAYS {
                continue;
            }
            let token = self.token();
            let ask = |to: &SocketAddr| {
                let place = (&self.registry, token);
                Relay::ask(&server, *to, &self.credentials, &self.net.tls, place).ok()
            };
            self.relays.extend(addresses.iter().find_map(ask));
        }
    }

    /// `data` sent from an address of the line's to another.
    pub fn send(&mut self, from: SocketAddr, to: SocketAddr, data: &[u8], now: Instant) {
        self.net.carried.fetch_add(data.len() as u64, Ordering::Relaxed);
        if let Some(home) = self.homes.iter().find(|home| home.at == from) {
            _ = home.socket.send_to(data, to);
        } else if let Some(nth) = self.relays.iter().position(|it| it.address == Some(from))
            && self.relays[nth].send(to, data, now).is_err()
        {
            self.lose_relay(nth);
        }
    }

    /// What came to the socket of `token` taken.
    pub fn receive(&mut self, token: Token, now: Instant) {
        if let Some(home) = self.homes.iter_mut().find(|home| home.token == token) {
            home.receive(&mut self.found);
        } else if let Some(nth) = self.relays.iter().position(|relay| relay.token == token) {
            let mut came = Vec::new();
            let over = self.relays[nth].receive(now, &mut came).is_err();
            if let Some(to) = self.relays[nth].address {
                let packets = came.into_iter().map(|(from, data)| Found::Packet { from, to, data });
                self.found.extend(packets);
            }
            if over {
                self.lose_relay(nth);
            }
        }
        for found in &self.found {
            if let Found::Packet { data, .. } = found {
                self.net.carried.fetch_add(data.len() as u64, Ordering::Relaxed);
            }
        }
    }

    /// All that is due by `now` done; when there is more to do.
    pub fn go_on(&mut self, now: Instant) -> Instant {
        if self.looks <= now {
            self.looks = now + LOOKS;
            self.look(now);
        }
        let mut next = self.looks;
        for home in &mut self.homes {
            next = home.ask_again(now).map_or(next, |at| next.min(at));
        }
        for nth in (0..self.relays.len()).rev() {
            match self.relays[nth].go_on(now) {
                Ok(at) => next = next.min(at),
                Err(_) => self.lose_relay(nth),
            }
        }
        self.tell_relays();
        if self.streams.is_some_and(|at| at <= now) {
            self.streams = None;
            if self.told.is_empty() {
                self.ask_relays(0..self.servers.len(), |carrier| carrier != Carrier::Udp);
                return now;
            }
        }
        self.streams.map_or(next, |at| next.min(at))
    }

    /// The relays the servers gave told of.
    fn tell_relays(&mut self) {
        for relay in &self.relays {
            if self.told.iter().any(|(token, _)| *token == relay.token) {
                continue;
            }
            let way = relay.address.map(|at| Candidate::relayed(at, relay.local, "udp"));
            if let Some(Ok(way)) = way {
                self.told.push((relay.token, way.clone()));
                self.found.push_back(Found::Way(way));
            }
        }
    }

    fn lose_relay(&mut self, nth: usize) {
        let token = self.relays.remove(nth).token;
        if let Some(nth) = self.told.iter().position(|(told, _)| *told == token) {
            self.found.push_back(Found::Lost(self.told.remove(nth).1));
        }
    }

    /// The device's addresses looked at: a way for each new one, and those
    /// of one that is gone lost.
    fn look(&mut self, now: Instant) {
        let there = own_addresses();
        let (kept, gone): (Vec<Home>, Vec<Home>) =
            std::mem::take(&mut self.homes).into_iter().partition(|it| there.contains(&it.at.ip()));
        self.homes = kept;
        self.found.extend(gone.into_iter().flat_map(|home| home.known).map(Found::Lost));
        let mut moved = false;
        for ip in there {
            if self.homes.len() < MOST_HOMES && !self.homes.iter().any(|home| home.at.ip() == ip) {
                moved |= self.settle(ip, now).is_ok();
            }
        }
        // A relay is reached from an address of the device's own.
        for nth in (0..self.relays.len()).rev() {
            let from = self.relays[nth].local.ip();
            if !self.homes.iter().any(|home| home.at.ip() == from) && !from.is_loopback() {
                self.lose_relay(nth);
            }
        }
        if moved && self.relays.is_empty() && !self.servers.is_empty() {
            self.ask_relays(0..self.servers.len(), |carrier| carrier == Carrier::Udp);
            self.streams = Some(now + PATIENCE);
        }
    }

    /// A socket at `ip`, told of, and asked about.
    fn settle(&mut self, ip: IpAddr, now: Instant) -> io::Result<()> {
        let mut socket = UdpSocket::bind(SocketAddr::new(ip, 0))?;
        let (token, at) = (self.token(), socket.local_addr()?);
        let own = Candidate::host(at, "udp").map_err(io::Error::other)?;
        self.registry.register(&mut socket, token, Interest::READABLE)?;
        self.found.push_back(Found::Way(own.clone()));
        let mut home = Home { token, socket, at, known: vec![own], questions: Vec::new() };
        home.ask(&self.servers, now);
        self.homes.push(home);
        Ok(())
    }

    /// Whether `address` of the line's is a relay's.
    pub fn is_relay(&self, address: SocketAddr) -> bool {
        self.relays.iter().any(|relay| relay.address == Some(address))
    }

    /// The relays given back.
    pub fn end(&mut self) {
        self.relays.iter_mut().for_each(Relay::end);
    }
}

impl Home {
    /// `servers` reached by datagrams to be asked what it is seen as.
    fn ask(&mut self, servers: &[(Server, Vec<SocketAddr>)], now: Instant) {
        for (server, addresses) in servers {
            let same = |to: &&SocketAddr| to.is_ipv4() == self.at.is_ipv4();
            let Some(to) = addresses.iter().find(same) else {
                continue;
            };
            let asked = self.questions.iter().any(|question| question.server == *to);
            if server.carrier == Carrier::Udp && !asked {
                let message = Message::builder_request(BINDING, MessageWriteVec::new());
                self.questions.push(Question {
                    server: *to,
                    transaction: message.transaction_id(),
                    message: message.finish(),
                    asked: 0,
                    next: now,
                });
            }
        }
    }

    /// The questions due asked, again; when the next is.
    fn ask_again(&mut self, now: Instant) -> Option<Instant> {
        self.questions.retain(|question| question.next > now || question.asked < QUESTIONS);
        for question in self.questions.iter_mut().filter(|question| question.next <= now) {
            _ = self.socket.send_to(&question.message, question.server);
            question.next = now + ANSWER * 2_u32.pow(question.asked);
            question.asked += 1;
        }
        self.questions.iter().map(|question| question.next).min()
    }

    /// What came to it: answers to its questions, and the other's packets.
    fn receive(&mut self, found: &mut VecDeque<Found>) {
        let mut buffer = [0; 2048];
        loop {
            let (length, from) = match self.socket.recv_from(&mut buffer) {
                Ok(came) => came,
                // One of those sent was refused: the rest still come.
                Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => continue,
                Err(_) => return,
            };
            let data = &buffer[..length];
            if !self.answered(from, data, found) {
                found.push_back(Found::Packet { from, to: self.at, data: data.to_vec() });
            }
        }
    }

    /// Whether `data` is the answer to a question of its: what it is seen
    /// as is then told of, when that is not what it is.
    fn answered(&mut self, from: SocketAddr, data: &[u8], found: &mut VecDeque<Found>) -> bool {
        let asked = |it: &Question, id: TransactionId| it.server == from && it.transaction == id;
        let Ok(message) = Message::from_bytes(data) else {
            return false;
        };
        let id = message.transaction_id();
        let Some(nth) = self.questions.iter().position(|it| asked(it, id)) else {
            return false;
        };
        self.questions.remove(nth);
        let seen = message.attribute::<XorMappedAddress>().map(|seen| seen.addr(id));
        let Some(seen) = seen.ok().filter(|seen| self.known.iter().all(|it| it.addr() != *seen))
        else {
            return true;
        };
        if let Ok(way) = Candidate::server_reflexive(seen, self.at, "udp") {
            self.known.push(way.clone());
            found.push_back(Found::Way(way));
        }
        true
    }
}

/// The device's addresses others may reach it at; its own to itself alone
/// when it has no other.
fn own_addresses() -> Vec<IpAddr> {
    let all = if_addrs::get_if_addrs().unwrap_or_default();
    let all = all.into_iter().map(|interface| interface.ip());
    let (own, others): (Vec<IpAddr>, Vec<IpAddr>) =
        all.filter(|ip| !is_link_local(*ip)).partition(IpAddr::is_loopback);
    if others.is_empty() { own } else { others }
}

fn is_link_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unicast_link_local(),
    }
}
