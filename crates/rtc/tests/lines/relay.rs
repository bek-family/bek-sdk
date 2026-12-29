//! A relay on this computer for the tests: `turn:` over datagrams and over a
//! stream, and `turns:`. It ends with the test.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::Arc;
use std::thread::{sleep, spawn};
use std::time::Duration;

use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use turn_client_proto::api::Transmit;
use turn_client_proto::types::{Instant, TransportType};
use turn_server_proto::api::{TurnServerApi, TurnServerPollRet};
use turn_server_proto::server::TurnServer;

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

/// Where those who ask come.
enum Door {
    Datagrams(UdpSocket),
    Streams(TcpListener, Option<Arc<ServerConfig>>, HashMap<SocketAddr, Box<dyn Stream>>),
}

pub struct Relay {
    pub port: u16,
    /// What one under TLS is trusted by.
    pub certificate: Option<CertificateDer<'static>>,
}

impl Relay {
    pub fn over_datagrams() -> Self {
        Self::that_loses(None)
    }

    /// One over datagrams that lets go every so many of the large ones, as a
    /// poor network does.
    pub fn that_loses(every: Option<u32>) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let at = socket.local_addr().unwrap();
        run(Door::Datagrams(socket), at, every);
        Self { port: at.port(), certificate: None }
    }

    pub fn over_streams(secure: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let at = listener.local_addr().unwrap();
        let (config, certificate) = secure.then(certified).unzip();
        run(Door::Streams(listener, config, HashMap::new()), at, None);
        Self { port: at.port(), certificate }
    }
}

fn certified() -> (Arc<ServerConfig>, CertificateDer<'static>) {
    let own = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
    let key = PrivatePkcs8KeyDer::from(own.signing_key.serialize_der());
    let certificate = own.cert.der().clone();
    let config = ServerConfig::builder().with_no_client_auth();
    let config = config.with_single_cert(vec![certificate.clone()], key.into()).unwrap();
    (Arc::new(config), certificate)
}

/// The server at work: who comes to it, and the sockets it gave them.
struct Work {
    server: TurnServer,
    door: Door,
    at: SocketAddr,
    given: Vec<UdpSocket>,
    /// Of how many large datagrams one is let go, and how many came.
    loses: Option<u32>,
    came: u32,
}

/// How large a datagram has to be to be let go: a picture's.
const LARGE: usize = 600;

fn run(door: Door, at: SocketAddr, loses: Option<u32>) {
    let transport = match door {
        Door::Datagrams(_) => TransportType::Udp,
        Door::Streams(..) => TransportType::Tcp,
    };
    let mut server = TurnServer::new(transport, at, "test".to_owned());
    server.add_user("ali".to_owned(), "sir".to_owned());
    let mut work = Work { server, door, at, given: Vec::new(), loses, came: 0 };
    let began = std::time::Instant::now();
    spawn(move || {
        loop {
            work.go_on(Instant::from_std(began));
            sleep(Duration::from_millis(1));
        }
    });
}

impl Work {
    fn go_on(&mut self, now: Instant) {
        let transport = self.server.transport();
        for (from, data) in self.door.came() {
            self.came += u32::from(data.len() > LARGE);
            let lost = self.loses.is_some_and(|every| self.came.is_multiple_of(every));
            if lost && data.len() > LARGE {
                continue;
            }
            self.take(Transmit::new(data, transport, from, self.at), now);
        }
        for (from, to, data) in self.given.iter().flat_map(arrived).collect::<Vec<_>>() {
            self.take(Transmit::new(data, TransportType::Udp, from, to), now);
        }
        if let TurnServerPollRet::AllocateSocket {
            transport,
            listen_addr,
            client_addr,
            allocation_transport,
            family,
        } = self.server.poll(now)
        {
            let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
            socket.set_nonblocking(true).unwrap();
            let there = Ok(socket.local_addr().unwrap());
            self.given.push(socket);
            let (from, kind) = (client_addr, allocation_transport);
            self.server.allocated_socket(transport, listen_addr, from, kind, family, there, now);
        }
        while let Some(it) = self.server.poll_transmit(now) {
            self.send(it.from, it.to, &it.data);
        }
    }

    fn take(&mut self, it: Transmit<Vec<u8>>, now: Instant) {
        if let Some(answer) = self.server.recv(it, now) {
            let answer = answer.build();
            self.send(answer.from, answer.to, &answer.data);
        }
    }

    fn send(&mut self, from: SocketAddr, to: SocketAddr, data: &[u8]) {
        if from != self.at {
            let own = |socket: &&UdpSocket| socket.local_addr().unwrap() == from;
            _ = self.given.iter().find(own).unwrap().send_to(data, to);
            return;
        }
        match &mut self.door {
            Door::Datagrams(socket) => drop(socket.send_to(data, to)),
            Door::Streams(_, _, streams) => {
                if let Some(stream) = streams.get_mut(&to) {
                    _ = stream.write_all(data);
                    _ = stream.flush();
                }
            }
        }
    }
}

/// The datagrams that came to `socket`: from whom, and where to.
fn arrived(socket: &UdpSocket) -> Vec<(SocketAddr, SocketAddr, Vec<u8>)> {
    let (to, mut buffer, mut all) = (socket.local_addr().unwrap(), [0; 4096], Vec::new());
    while let Ok((length, from)) = socket.recv_from(&mut buffer) {
        all.push((from, to, buffer[..length].to_vec()));
    }
    all
}

impl Door {
    fn came(&mut self) -> Vec<(SocketAddr, Vec<u8>)> {
        let (mut all, mut buffer) = (Vec::new(), [0; 4096]);
        match self {
            Self::Datagrams(socket) => {
                all.extend(arrived(socket).into_iter().map(|(from, _, data)| (from, data)));
            }
            Self::Streams(listener, config, streams) => {
                while let Ok((stream, from)) = listener.accept() {
                    streams.insert(from, opened(stream, config.as_ref()));
                }
                streams.retain(|from, stream| {
                    loop {
                        match stream.read(&mut buffer) {
                            Ok(0) => return false,
                            Ok(length) => all.push((*from, buffer[..length].to_vec())),
                            Err(error) => return error.kind() == ErrorKind::WouldBlock,
                        }
                    }
                });
            }
        }
        all
    }
}

fn opened(stream: TcpStream, config: Option<&Arc<ServerConfig>>) -> Box<dyn Stream> {
    stream.set_nonblocking(true).unwrap();
    match config {
        Some(config) => {
            let tls = ServerConnection::new(Arc::clone(config)).unwrap();
            Box::new(StreamOwned::new(tls, stream))
        }
        None => Box::new(stream),
    }
}
