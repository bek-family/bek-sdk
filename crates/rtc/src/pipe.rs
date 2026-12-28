//! The way to a relay: datagrams, a stream, or a stream under TLS, none of
//! them ever waited for.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use mio::net::{TcpStream, UdpSocket};
use mio::{Interest, Registry, Token};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection};

use crate::servers::{Carrier, Server};

/// The most bytes that wait to be sent on a stream that does not take them:
/// a second of voice and more. Past them what is to go is let go, as a
/// datagram would be.
const MOST: usize = 64 << 10;

pub enum Pipe {
    Datagrams(UdpSocket),
    Stream(Box<Stream>),
}

pub struct Stream {
    tcp: TcpStream,
    tls: Option<ClientConnection>,
    unsent: Vec<u8>,
}

impl Pipe {
    /// One to `server`, at `to`, begun.
    pub fn open(server: &Server, to: SocketAddr, tls: &Arc<ClientConfig>) -> io::Result<Self> {
        if server.carrier == Carrier::Udp {
            let any = if to.is_ipv4() {
                SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))
            } else {
                SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0))
            };
            let socket = UdpSocket::bind(any)?;
            socket.connect(to)?;
            return Ok(Self::Datagrams(socket));
        }
        let secure = server.carrier == Carrier::Tls;
        let under = secure.then(|| {
            let name = ServerName::try_from(server.host.clone()).map_err(io::Error::other)?;
            ClientConnection::new(Arc::clone(tls), name).map_err(io::Error::other)
        });
        let tcp = TcpStream::connect(to)?;
        // A voice is not kept until there is more of it.
        tcp.set_nodelay(true)?;
        Ok(Self::Stream(Box::new(Stream { tcp, tls: under.transpose()?, unsent: Vec::new() })))
    }

    /// Where it is on this device.
    pub fn local(&self) -> io::Result<SocketAddr> {
        match self {
            Self::Datagrams(socket) => socket.local_addr(),
            Self::Stream(stream) => stream.tcp.local_addr(),
        }
    }

    pub fn register(&mut self, registry: &Registry, token: Token) -> io::Result<()> {
        let both = Interest::READABLE | Interest::WRITABLE;
        match self {
            Self::Datagrams(socket) => registry.register(socket, token, Interest::READABLE),
            Self::Stream(stream) => registry.register(&mut stream.tcp, token, both),
        }
    }

    /// `bytes` on their way, or let go of where there is no room for them.
    pub fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        match self {
            Self::Datagrams(socket) => socket.send(bytes).map(drop).or_else(passed),
            Self::Stream(stream) => {
                if stream.unsent.len() < MOST {
                    stream.put(bytes)?;
                }
                stream.flush()
            }
        }
    }

    /// What waited to be sent goes on.
    pub fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Datagrams(_) => Ok(()),
            Self::Stream(stream) => stream.flush(),
        }
    }

    /// How much came into `buffer`; none when nothing more did.
    pub fn receive(&mut self, buffer: &mut [u8]) -> io::Result<Option<usize>> {
        let read = match self {
            Self::Datagrams(socket) => socket.recv(buffer),
            Self::Stream(stream) => stream.read(buffer),
        };
        match read {
            Ok(0) if matches!(self, Self::Stream(_)) => Err(ErrorKind::UnexpectedEof.into()),
            Ok(length) => Ok(Some(length)),
            Err(error) => passed(error).map(|()| None),
        }
    }
}

/// Nothing, for an error that is only that it cannot be done now: a
/// datagram refused is lost as another would be.
pub fn passed(error: io::Error) -> io::Result<()> {
    use ErrorKind::{ConnectionRefused, Interrupted, NotConnected, WouldBlock};
    let kinds = [WouldBlock, Interrupted, NotConnected, ConnectionRefused];
    if kinds.contains(&error.kind()) { Ok(()) } else { Err(error) }
}

impl Stream {
    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        let Some(tls) = &mut self.tls else {
            self.unsent.extend_from_slice(bytes);
            return Ok(());
        };
        tls.writer().write_all(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        while let Some(tls) = self.tls.as_mut().filter(|tls| tls.wants_write()) {
            tls.write_tls(&mut self.unsent)?;
        }
        while !self.unsent.is_empty() {
            match self.tcp.write(&self.unsent) {
                Ok(written) => drop(self.unsent.drain(..written)),
                Err(error) if error.kind() == ErrorKind::ConnectionRefused => return Err(error),
                Err(error) => return passed(error),
            }
        }
        Ok(())
    }

    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(tls) = &mut self.tls else {
            return self.tcp.read(buffer);
        };
        loop {
            match tls.reader().read(buffer) {
                Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                read => return read,
            }
            if tls.read_tls(&mut self.tcp)? == 0 {
                return Ok(0);
            }
            tls.process_new_packets().map_err(io::Error::other)?;
            if tls.wants_write() {
                tls.write_tls(&mut self.unsent)?;
            }
        }
    }
}
