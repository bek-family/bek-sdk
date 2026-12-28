//! Connections kept open, for apps (`socket`): `WebSockets`, over TLS and
//! only to the origins the app's manifest lists, as `fetch` goes. Each has
//! a thread of its own, which sleeps until the server or the app says
//! something; what comes waits for the app to take it, and the embedder is
//! told, as of a `fetch`'s answer. An app slow to take what came slows the
//! server down, never fills the phone's memory.

use std::collections::{HashMap, VecDeque};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use mio::{Events, Interest, Poll, Token, Waker};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use tungstenite::client::ClientRequestBuilder;
use tungstenite::http::Uri;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, HandshakeError, Message, WebSocket};

use crate::bindings::bek::phone::socket as wit;
use crate::net::{Fetches, MAX_BODY};
use crate::state::AppState;

/// Connections one app may have open at once.
pub const MAX_SOCKETS: usize = 4;
/// The bytes come that may wait for the app; past them no more is read
/// until it takes some.
const MAX_WAITING: usize = MAX_BODY;
/// The messages of the app's that may wait to be sent.
const MAX_UNSENT: usize = 256;
/// How long a connection may take to one of the server's addresses, and
/// each answer of the server's until it is open.
const CONNECT: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_secs(20);

const FROM_SERVER: Token = Token(0);
const FROM_APP: Token = Token(1);

/// What came of a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketEvent {
    Opened,
    Text(String),
    Binary(Vec<u8>),
    /// It is over, and why.
    Closed(String),
}

impl SocketEvent {
    /// The memory it holds, as it waits.
    fn bytes(&self) -> usize {
        match self {
            Self::Opened => 0,
            Self::Text(text) | Self::Closed(text) => text.len(),
            Self::Binary(bytes) => bytes.len(),
        }
    }
}

/// What came and the app has not taken, and whether anything has come yet:
/// that it is open, or why it is not.
#[derive(Default)]
struct Waiting {
    events: VecDeque<SocketEvent>,
    bytes: usize,
    answered: bool,
}

/// What a connection's thread tells the app by.
#[derive(Clone)]
struct Teller {
    waiting: Arc<Mutex<Waiting>>,
    arrived: Arc<AtomicBool>,
    answered: Arc<dyn Fn() + Send + Sync>,
}

impl Teller {
    fn tell(&self, event: SocketEvent) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.bytes += event.bytes();
        waiting.events.push_back(event);
        waiting.answered = true;
        drop(waiting);
        self.arrived.store(true, Ordering::Release);
        (self.answered)();
    }

    /// Whether as much waits for the app as may.
    fn is_full(&self) -> bool {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).bytes >= MAX_WAITING
    }
}

/// A connection, as the app has it: let go, its thread ends it.
struct Socket {
    waiting: Arc<Mutex<Waiting>>,
    messages: Option<SyncSender<Message>>,
    waker: Arc<Waker>,
}

impl Drop for Socket {
    fn drop(&mut self) {
        // The thread finds the app's end gone once it is woken.
        self.messages = None;
        _ = self.waker.wake();
    }
}

/// One app's connections, by their numbers.
#[derive(Default)]
pub struct Sockets {
    next: u32,
    open: HashMap<u32, Socket>,
}

impl Sockets {
    /// Whether the app has a connection open, or opening.
    #[must_use]
    pub fn any(&self) -> bool {
        !self.open.is_empty()
    }

    /// Whether a connection of the app's is being opened: its server has not
    /// answered yet.
    #[must_use]
    pub fn opening(&self) -> bool {
        self.open
            .values()
            .any(|socket| !socket.waiting.lock().unwrap_or_else(PoisonError::into_inner).answered)
    }

    /// A connection to `url` begun on a thread of its own, let through by
    /// `fetches`, whose network it goes by; its number.
    ///
    /// # Errors
    ///
    /// When it may not be opened, saying why.
    pub fn open(
        &mut self,
        fetches: &Fetches,
        url: &str,
        headers: Vec<(String, String)>,
    ) -> Result<u32, String> {
        fetches.check_origin(&as_http(url)?)?;
        if self.open.len() >= MAX_SOCKETS {
            return Err(format!("{MAX_SOCKETS} connections are open already"));
        }
        let way = fetches.way()?;
        let server = Server { url: url.to_owned(), headers, tls: way.tls, carried: way.carried };
        let waiting = Arc::<Mutex<Waiting>>::default();
        let (arrived, answered) = (way.arrived, way.answered);
        let teller = Teller { waiting: Arc::clone(&waiting), arrived, answered };
        let cannot = |error: io::Error| format!("the connection cannot start: {error}");
        let poll = Poll::new().map_err(cannot)?;
        let waker = Arc::new(Waker::new(poll.registry(), FROM_APP).map_err(cannot)?);
        let (messages, unsent) = sync_channel(MAX_UNSENT);
        // A waker let go takes its last wake with it: the thread keeps one
        // too, to hear that the app let the connection go.
        let kept = Arc::clone(&waker);
        std::thread::Builder::new()
            .name("socket".to_owned())
            .spawn(move || {
                let why = live(&server, poll, &unsent, &teller).err();
                drop(kept);
                teller.tell(SocketEvent::Closed(why.unwrap_or_default()));
            })
            .map_err(cannot)?;
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.open.insert(id, Socket { waiting, messages: Some(messages), waker });
        Ok(id)
    }

    /// `message` to be sent on connection `id`, after those before it.
    ///
    /// # Errors
    ///
    /// When there is no such connection, the message is too large, or too
    /// many wait already.
    pub fn send(&mut self, id: u32, message: Message) -> Result<(), String> {
        if message.len() > MAX_BODY {
            return Err(format!("a message is at most {} MiB", MAX_BODY >> 20));
        }
        let none = || format!("no connection numbered {id}");
        let socket = self.open.get(&id).ok_or_else(none)?;
        let messages = socket.messages.as_ref().ok_or_else(none)?;
        let sent = messages.try_send(message);
        sent.map_err(|_| "it is closed, or too many messages wait".to_owned())?;
        socket.waker.wake().map_err(|error| error.to_string())
    }

    /// The next thing that came of connection `id`, once; after its end the
    /// number is forgotten.
    pub fn next(&mut self, id: u32) -> Option<SocketEvent> {
        let Some(socket) = self.open.get(&id) else {
            return Some(SocketEvent::Closed(format!("no connection numbered {id}")));
        };
        let mut waiting = socket.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let was_full = waiting.bytes >= MAX_WAITING;
        let event = waiting.events.pop_front()?;
        waiting.bytes -= event.bytes();
        let reads_on = was_full && waiting.bytes < MAX_WAITING;
        drop(waiting);
        if reads_on {
            _ = socket.waker.wake();
        }
        if matches!(event, SocketEvent::Closed(_)) {
            self.open.remove(&id);
        }
        Some(event)
    }

    /// Connection `id` ended, and what of it was not taken dropped.
    pub fn close(&mut self, id: u32) {
        self.open.remove(&id);
    }
}

/// A `wss` or `ws` address as the `https` or `http` one of its origin.
fn as_http(url: &str) -> Result<String, String> {
    let (scheme, rest) = url.split_once("://").unwrap_or_default();
    match scheme.to_ascii_lowercase().as_str() {
        "wss" => Ok(format!("https://{rest}")),
        "ws" => Ok(format!("http://{rest}")),
        _ => Err(format!("{url} is not a wss address")),
    }
}

/// Where a connection goes, and how.
struct Server {
    url: String,
    headers: Vec<(String, String)>,
    tls: Arc<ClientConfig>,
    carried: Arc<AtomicU64>,
}

/// The bytes under a connection, counted as they go.
struct Counted {
    tcp: TcpStream,
    carried: Arc<AtomicU64>,
}

impl Read for Counted {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.tcp.read(buffer)?;
        self.carried.fetch_add(read as u64, Ordering::AcqRel);
        Ok(read)
    }
}

impl Write for Counted {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.tcp.write(bytes)?;
        self.carried.fetch_add(written as u64, Ordering::AcqRel);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

/// The bytes of a connection: under TLS, or plain to the local network.
enum Stream {
    Tls(Box<StreamOwned<ClientConnection, Counted>>),
    Plain(Counted),
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Tls(stream) => stream.read(buffer),
            Self::Plain(stream) => stream.read(buffer),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Self::Tls(stream) => stream.write(bytes),
            Self::Plain(stream) => stream.write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Tls(stream) => stream.flush(),
            Self::Plain(stream) => stream.flush(),
        }
    }
}

impl Server {
    /// The connection open, and its socket to be waited on.
    fn connect(&self) -> Result<(WebSocket<Stream>, TcpStream), String> {
        let uri: Uri = self.url.parse().map_err(|_| format!("{} is no address", self.url))?;
        let host = uri.host().ok_or_else(|| format!("{} has no host", self.url))?;
        let host = host.trim_start_matches('[').trim_end_matches(']').to_owned();
        let secure = uri.scheme_str().is_some_and(|scheme| scheme.eq_ignore_ascii_case("wss"));
        let tcp = reach(&host, uri.port_u16().unwrap_or(if secure { 443 } else { 80 }))?;
        let waited = tcp.try_clone().map_err(|error| error.to_string())?;
        let counted = Counted { tcp, carried: Arc::clone(&self.carried) };
        let stream = if secure { self.under_tls(host, counted)? } else { Stream::Plain(counted) };
        let mut request = ClientRequestBuilder::new(uri);
        for (name, value) in &self.headers {
            request = request.with_header(name, value);
        }
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_BODY))
            .max_frame_size(Some(MAX_BODY))
            .max_write_buffer_size(2 * MAX_BODY);
        let opened = tungstenite::client::client_with_config(request, stream, Some(config));
        let (socket, _) = opened.map_err(|error| refusal(&error))?;
        Ok((socket, waited))
    }

    fn under_tls(&self, host: String, counted: Counted) -> Result<Stream, String> {
        let name = ServerName::try_from(host).map_err(|error| error.to_string())?;
        let tls = ClientConnection::new(Arc::clone(&self.tls), name);
        let tls = tls.map_err(|error| error.to_string())?;
        Ok(Stream::Tls(Box::new(StreamOwned::new(tls, counted))))
    }
}

/// Why a server did not open a connection.
fn refusal<R: tungstenite::handshake::HandshakeRole>(error: &HandshakeError<R>) -> String {
    match error {
        HandshakeError::Failure(Error::Http(answer)) => {
            format!("the server answered {}", answer.status().as_u16())
        }
        HandshakeError::Failure(error) => error.to_string(),
        HandshakeError::Interrupted(_) => "the server did not answer in time".to_owned(),
    }
}

/// The first of `host`'s addresses that answers.
fn reach(host: &str, port: u16) -> Result<TcpStream, String> {
    let addresses = (host, port).to_socket_addrs().map_err(|error| format!("{host}: {error}"))?;
    let mut why = format!("{host} has no address");
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT) {
            Ok(tcp) => {
                let set = tcp
                    .set_nodelay(true)
                    .and_then(|()| tcp.set_read_timeout(Some(ANSWER)))
                    .and_then(|()| tcp.set_write_timeout(Some(ANSWER)));
                return set.map(|()| tcp).map_err(|error| error.to_string());
            }
            Err(error) => why = format!("{host}: {error}"),
        }
    }
    Err(why)
}

/// A connection's life: opened, then each side's messages carried to the
/// other as they come, the thread asleep between them, until either ends
/// it. Why it ended, when it was not the app or the server that did.
fn live(
    server: &Server,
    mut poll: Poll,
    unsent: &Receiver<Message>,
    teller: &Teller,
) -> Result<(), String> {
    let said = |error: io::Error| error.to_string();
    let (mut socket, waited) = server.connect()?;
    waited.set_nonblocking(true).map_err(said)?;
    let mut waited = mio::net::TcpStream::from_std(waited);
    let both = Interest::READABLE | Interest::WRITABLE;
    poll.registry().register(&mut waited, FROM_SERVER, both).map_err(said)?;
    teller.tell(SocketEvent::Opened);
    let mut events = Events::with_capacity(8);
    loop {
        if !send_all(&mut socket, unsent)? {
            _ = socket.close(None);
            _ = socket.flush();
            return Ok(());
        }
        if !read_all(&mut socket, teller)? {
            return Ok(());
        }
        match poll.poll(&mut events, None) {
            Err(error) if error.kind() != ErrorKind::Interrupted => return Err(said(error)),
            _ => {}
        }
    }
}

/// What the app wants sent, sent as far as the network takes it now; false
/// once the app let the connection go.
fn send_all(socket: &mut WebSocket<Stream>, unsent: &Receiver<Message>) -> Result<bool, String> {
    let stays = loop {
        match unsent.try_recv() {
            Ok(message) => later(socket.write(message))?,
            Err(TryRecvError::Empty) => break true,
            Err(TryRecvError::Disconnected) => break false,
        };
    };
    later(socket.flush())?;
    Ok(stays)
}

/// What the server sent, told to the app until nothing more is there now or
/// enough waits for it; false once the server closed the connection.
fn read_all(socket: &mut WebSocket<Stream>, teller: &Teller) -> Result<bool, String> {
    while !teller.is_full() {
        let message = match later(socket.read()) {
            Ok(Some(message)) => message,
            Ok(None) => return Ok(true),
            Err(why) => return Err(why),
        };
        match message {
            Message::Text(text) => teller.tell(SocketEvent::Text(text.as_str().to_owned())),
            Message::Binary(bytes) => teller.tell(SocketEvent::Binary(bytes.to_vec())),
            Message::Close(_) => {
                // The answer to it, which `read` prepared.
                _ = socket.flush();
                return Ok(false);
            }
            // A ping's answer goes with the next flush.
            Message::Ping(_) => later(socket.flush()).map(|_| ())?,
            Message::Pong(_) | Message::Frame(_) => {}
        }
    }
    Ok(true)
}

/// What was done, or none when the network would have to be waited for: it
/// is gone on with when that is ready.
fn later<T>(done: Result<T, Error>) -> Result<Option<T>, String> {
    match done {
        Ok(done) => Ok(Some(done)),
        Err(Error::Io(error)) if error.kind() == ErrorKind::WouldBlock => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

impl From<SocketEvent> for wit::Event {
    fn from(event: SocketEvent) -> Self {
        match event {
            SocketEvent::Opened => Self::Opened,
            SocketEvent::Text(text) => Self::Text(text),
            SocketEvent::Binary(bytes) => Self::Binary(bytes),
            SocketEvent::Closed(why) => Self::Closed(why),
        }
    }
}

impl wit::Host for AppState {
    fn open(
        &mut self,
        url: String,
        headers: Vec<(String, String)>,
    ) -> wasmtime::Result<Result<u32, String>> {
        Ok(self.sockets.open(&self.fetches, &url, headers))
    }

    fn send(&mut self, socket: u32, message: Vec<u8>) -> wasmtime::Result<Result<(), String>> {
        Ok(self.sockets.send(socket, Message::binary(message)))
    }

    fn send_text(&mut self, socket: u32, message: String) -> wasmtime::Result<Result<(), String>> {
        Ok(self.sockets.send(socket, Message::text(message)))
    }

    fn next(&mut self, socket: u32) -> wasmtime::Result<Option<wit::Event>> {
        Ok(self.sockets.next(socket).map(Into::into))
    }

    fn close(&mut self, socket: u32) -> wasmtime::Result<()> {
        self.sockets.close(socket);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
