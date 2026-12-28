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
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let at = socket.local_addr().unwrap();
        run(Door::Datagrams(socket), at);
        Self { port: at.port(), certificate: None }
    }

    pub fn over_streams(secure: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let at = listener.local_addr().unwrap();
        let (config, certificate) = secure.then(certified).unzip();
        run(Door::Streams(listener, config, HashMap::new()), at);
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

fn run(mut door: Door, at: SocketAddr) {
    let transport = match door {
        Door::Datagrams(_) => TransportType::Udp,
        Door::Streams(..) => TransportType::Tcp,
    };
    let mut server = TurnServer::new(transport, at, "test".to_owned());
    server.add_user("ali".to_owned(), "sir".to_owned());
    let began = std::time::Instant::now();
    spawn(move || {
        let mut given: Vec<UdpSocket> = Vec::new();
        loop {
            let now = Instant::from_std(began);
            for (from, data) in door.came() {
                let it = Transmit::new(data, transport, from, at);
                if let Some(answer) = server.recv(it, now) {
                    let answer = answer.build();
                    send(&mut door, &given, at, (answer.from, answer.to), &answer.data);
                }
            }
            for socket in &given {
                let (to, mut buffer) = (socket.local_addr().unwrap(), [0; 4096]);
                while let Ok((length, from)) = socket.recv_from(&mut buffer) {
                    let it = Transmit::new(buffer[..length].to_vec(), TransportType::Udp, from, to);
                    if let Some(answer) = server.recv(it, now) {
                        let answer = answer.build();
                        send(&mut door, &given, at, (answer.from, answer.to), &answer.data);
                    }
                }
            }
            if let TurnServerPollRet::AllocateSocket {
                transport,
                listen_addr,
                client_addr,
                allocation_transport,
                family,
            } = server.poll(now)
            {
                let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
                socket.set_nonblocking(true).unwrap();
                let there = Ok(socket.local_addr().unwrap());
                given.push(socket);
                let (client, kind) = (client_addr, allocation_transport);
                server.allocated_socket(transport, listen_addr, client, kind, family, there, now);
            }
            while let Some(it) = server.poll_transmit(now) {
                send(&mut door, &given, at, (it.from, it.to), &it.data);
            }
            sleep(Duration::from_millis(1));
        }
    });
}

fn send(
    door: &mut Door,
    given: &[UdpSocket],
    at: SocketAddr,
    (from, to): (SocketAddr, SocketAddr),
    data: &[u8],
) {
    if from != at {
        let socket = given.iter().find(|socket| socket.local_addr().unwrap() == from).unwrap();
        _ = socket.send_to(data, to);
        return;
    }
    match door {
        Door::Datagrams(socket) => drop(socket.send_to(data, to)),
        Door::Streams(_, _, streams) => {
            if let Some(stream) = streams.get_mut(&to) {
                _ = stream.write_all(data);
                _ = stream.flush();
            }
        }
    }
}

impl Door {
    fn came(&mut self) -> Vec<(SocketAddr, Vec<u8>)> {
        let (mut all, mut buffer) = (Vec::new(), [0; 4096]);
        match self {
            Self::Datagrams(socket) => {
                while let Ok((length, from)) = socket.recv_from(&mut buffer) {
                    all.push((from, buffer[..length].to_vec()));
                }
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
