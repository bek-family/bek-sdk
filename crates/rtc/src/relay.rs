//! A relay (TURN, RFC 8656): an address of its own that a server gives a
//! line, where the other's packets come to it and its own go from, when
//! there is no nearer way between the two. What it carries it cannot read.

use std::collections::HashSet;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use mio::{Registry, Token};
use rustls::ClientConfig;
use turn_client_proto::api::{
    SendError, Transmit, TurnConfig, TurnEvent, TurnPeerData, TurnPollRet, TurnRecvRet,
};
use turn_client_proto::prelude::*;
use turn_client_proto::tcp::TurnClientTcp;
use turn_client_proto::types::{Instant as Moment, TransportType, TurnCredentials};
use turn_client_proto::udp::TurnClientUdp;

use crate::pipe::Pipe;
use crate::servers::{Carrier, Server};

turn_client_proto::impl_client!(Client, (Udp, TurnClientUdp), (Tcp, TurnClientTcp));

/// The packets that wait for the server to let them through to someone.
const MOST_WAITING: usize = 16;

/// A packet, and who it is from or for.
type Packet = (SocketAddr, Vec<u8>);

pub struct Relay {
    pub token: Token,
    client: Client,
    pipe: Pipe,
    /// Where it is on this device, and where at the server, once it has it.
    pub local: SocketAddr,
    pub address: Option<SocketAddr>,
    began: Instant,
    waiting: Vec<Packet>,
    /// Those with a short name between the server and this device.
    named: HashSet<SocketAddr>,
}

impl Relay {
    /// One asked of `server`, at `to`, by who may.
    pub fn ask(
        server: &Server,
        to: SocketAddr,
        credentials: &TurnCredentials,
        tls: &Arc<ClientConfig>,
        (registry, token): (&Registry, Token),
    ) -> io::Result<Self> {
        let mut pipe = Pipe::open(server, to, tls)?;
        pipe.register(registry, token)?;
        let (local, config) = (pipe.local()?, TurnConfig::new(credentials.clone()));
        let client = if server.carrier == Carrier::Udp {
            Client::Udp(TurnClientUdp::allocate(local, to, config))
        } else {
            Client::Tcp(TurnClientTcp::allocate(local, to, config))
        };
        let (began, waiting, named) = (Instant::now(), Vec::new(), HashSet::new());
        Ok(Self { token, client, pipe, local, address: None, began, waiting, named })
    }

    fn moment(&self, now: Instant) -> Moment {
        let since = now.saturating_duration_since(self.began).as_nanos();
        Moment::from_nanos(i64::try_from(since).unwrap_or(i64::MAX))
    }

    /// `data` sent to `to` through it.
    pub fn send(&mut self, to: SocketAddr, data: &[u8], now: Instant) -> io::Result<()> {
        let moment = self.moment(now);
        match self.client.send_to(TransportType::Udp, to, data, moment) {
            Ok(Some(message)) => self.pipe.send(&message.build().data)?,
            Err(SendError::NoPermission) => {
                // Asked for already, it is refused.
                _ = self.client.create_permission(TransportType::Udp, to.ip(), moment);
                if self.waiting.len() < MOST_WAITING {
                    self.waiting.push((to, data.to_vec()));
                }
                return self.tell(now);
            }
            _ => return Ok(()),
        }
        // What is not a question of the way itself is the call: it goes on.
        if data.first().is_some_and(|byte| *byte > 3) && self.named.insert(to) {
            _ = self.client.bind_channel(TransportType::Udp, to, moment);
            self.tell(now)?;
        }
        Ok(())
    }

    /// What came of it into `came`.
    pub fn receive(&mut self, now: Instant, came: &mut Vec<Packet>) -> io::Result<()> {
        self.pipe.flush()?;
        let (transport, server) = (self.client.transport(), self.client.remote_addr());
        let mut buffer = [0; 4096];
        while let Some(length) = self.pipe.receive(&mut buffer)? {
            let moment = self.moment(now);
            let it = Transmit::new(&buffer[..length], transport, server, self.local);
            if let TurnRecvRet::PeerData(data) = self.client.recv(it, moment) {
                came.push(packet(&data));
            }
            while let Some(data) = self.client.poll_recv(moment) {
                came.push(packet(&data));
            }
        }
        // What came may have something to be said to it by itself (TLS).
        self.pipe.flush()?;
        self.tell(now)
    }

    /// What is to be told to the server by `now` told; when there is more.
    ///
    /// # Errors
    ///
    /// When it is over: refused, or gone.
    pub fn go_on(&mut self, now: Instant) -> io::Result<Instant> {
        let moment = self.moment(now);
        let next = match self.client.poll(moment) {
            TurnPollRet::WaitUntil(at) => at.saturating_duration_since(moment),
            TurnPollRet::Closed => return Err(io::Error::other("the relay is over")),
            _ => return Ok(now),
        };
        self.tell(now)?;
        while let Some(event) = self.client.poll_event() {
            match event {
                TurnEvent::AllocationCreated(_, address) => self.address = Some(address),
                TurnEvent::AllocationCreateFailed(_) => {
                    return Err(io::Error::other("the relay was refused"));
                }
                TurnEvent::PermissionCreated(_, let_in) => {
                    let waiting = std::mem::take(&mut self.waiting);
                    let (go, wait) = waiting.into_iter().partition(|(to, _)| to.ip() == let_in);
                    self.waiting = wait;
                    let go: Vec<Packet> = go;
                    go.iter().try_for_each(|(to, data)| self.send(*to, data, now))?;
                }
                _ => {}
            }
        }
        Ok(now + next)
    }

    fn tell(&mut self, now: Instant) -> io::Result<()> {
        let moment = self.moment(now);
        while let Some(message) = self.client.poll_transmit(moment) {
            self.pipe.send(&message.data)?;
        }
        Ok(())
    }

    /// It is given back to the server.
    pub fn end(&mut self) {
        let now = Instant::now();
        _ = self.client.delete(self.moment(now));
        _ = self.tell(now);
    }
}

fn packet<T: AsRef<[u8]> + std::fmt::Debug>(data: &TurnPeerData<T>) -> Packet {
    (data.peer, data.data().to_vec())
}
