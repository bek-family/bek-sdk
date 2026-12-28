//! The network, for apps: `fetch` and `fetch-poll`, as bek-host has them
//! (its ADR-3). A request goes only over TLS, only to an origin its app's
//! manifest lists under `network` (which the person allowed by installing
//! the app), and never to this machine or its local network unless the
//! embedder allows that, for a test. It runs on a thread of its own, so
//! that a slow server never holds a frame; the embedder is told when an
//! answer comes, to run the app, which takes it with `fetch-poll`. The
//! bytes each app's requests carry are counted, and the embedder's own.

mod carrying;
mod pieces;

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rustls::{ClientConfig, RootCertStore};
use ureq::Agent;
use ureq::http;
use ureq::tls::{Certificate, RootCerts, TlsConfig};
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{
    Buffers, ConnectProxyConnector, ConnectionDetails, Connector, NextTimeout, RustlsConnector,
    TcpConnector, Transport,
};

pub use carrying::{Cargo, Transfers};

/// Requests one app may have under way at once.
pub const MAX_IN_FLIGHT: usize = 8;
/// The largest body, sent or received: 8 MiB.
pub const MAX_BODY: usize = 8 << 20;
/// How long a connection may take, and a whole request.
const CONNECT: Duration = Duration::from_secs(10);
const WHOLE: Duration = Duration::from_secs(30);

pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A request's answer: the response, whatever its status, or why there is
/// none.
pub type Answer = Result<Response, String>;

/// What a test's network answers: each the beginning of the addresses it
/// is for, and the body given for them.
pub type Canned = Vec<(String, Vec<u8>)>;

/// What a phone reaches the network with: the roots its TLS trusts, whether
/// apps may reach its local network, and what to call when an answer comes.
#[derive(Clone)]
pub struct Network {
    /// What its requests and its clones' go by, another once what they
    /// trust changes (`trust`).
    agent: Arc<Mutex<Option<Agent>>>,
    /// The roots `trust` gave beside Mozilla's, for connections kept open.
    trusted: Arc<Mutex<Vec<Vec<u8>>>>,
    /// A test's answers, given in the network's place.
    canned: Option<Arc<Canned>>,
    allow_local: bool,
    answered: Arc<dyn Fn() + Send + Sync>,
    /// The bytes the embedder's own requests (`get`) carried, not yet
    /// taken; its clones count here too.
    carried: Arc<AtomicU64>,
}

impl Network {
    /// No network: every request is refused.
    #[must_use]
    pub fn none() -> Self {
        Self {
            agent: Arc::default(),
            trusted: Arc::default(),
            canned: None,
            allow_local: false,
            answered: Arc::new(|| {}),
            carried: Arc::default(),
        }
    }

    /// A test's network: a request whose address begins as one of `answers`
    /// says is given its body at once, with status 200, the first that does;
    /// any other finds no server. Nothing leaves this machine.
    #[must_use]
    pub fn canned(answers: Canned) -> Self {
        Self { canned: Some(Arc::new(answers)), ..Self::none() }
    }

    /// The network, its TLS trusting Mozilla's roots and `trusted` (DER
    /// certificates); `answered` is called on a request's thread as its
    /// answer comes. No redirect is followed: it would take a request to an
    /// origin nobody checked, so a 3xx comes back to the app.
    #[must_use]
    pub fn new(
        trusted: &[Vec<u8>],
        allow_local: bool,
        answered: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let agent = Arc::new(Mutex::new(Some(agent(trusted))));
        let trusted = Arc::new(Mutex::new(trusted.to_vec()));
        Self { agent, trusted, allow_local, answered, ..Self::none() }
    }

    /// `trusted` (DER certificates) trusted beside Mozilla's roots from now
    /// on, in the place of those before, by this and its clones; a request
    /// under way ends as it began, and no connection made before is used
    /// again. No network stays none.
    pub fn trust(&self, trusted: &[Vec<u8>]) {
        let mut kept = self.agent.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.is_some() {
            *kept = Some(agent(trusted));
            *self.trusted.lock().unwrap_or_else(PoisonError::into_inner) = trusted.to_vec();
        }
    }

    /// What a request goes by now.
    fn agent(&self) -> Result<Agent, String> {
        let kept = self.agent.lock().unwrap_or_else(PoisonError::into_inner);
        kept.clone().ok_or_else(|| "this phone has no network".to_owned())
    }
}

impl Network {
    /// What `url` serves, for the embedder's own use (a repository it
    /// trusts), not an app's: no origin is checked, the local network is
    /// as `new` allowed it, and a body past `limit` bytes is refused. It
    /// blocks: call it off the frames' thread.
    ///
    /// # Errors
    ///
    /// When there is no network, the server cannot be reached, it answers
    /// other than 200, or the body is too large.
    pub fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        let (body, bytes) = counted(|| self.fetched(url, limit));
        self.carried.fetch_add(bytes, Ordering::AcqRel);
        body
    }

    /// The bytes the embedder's own requests carried since this was last
    /// asked, as `counted` counts them.
    #[must_use]
    pub fn take_carried(&self) -> u64 {
        self.carried.swap(0, Ordering::AcqRel)
    }

    /// What `url` serves, as `get` has it.
    fn fetched(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        let agent = self.agent()?;
        let origin = origin_of(url)?;
        if is_local(&origin) && !self.allow_local {
            return Err(format!("{origin} is this phone or its local network"));
        }
        let mut response = agent.get(url).call().map_err(|error| error.to_string())?;
        if response.status() != 200 {
            return Err(format!("{url} answered {}", response.status()));
        }
        let body = response.body_mut().with_config().limit(limit).read_to_vec();
        body.map_err(|error| format!("reading {url}: {error}"))
    }
}

/// The TLS of a connection kept open, trusting Mozilla's roots and
/// `trusted`; one of those that is no certificate is passed over.
fn tls(trusted: &[Vec<u8>]) -> Result<ClientConfig, String> {
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().cloned());
    roots.add_parsable_certificates(trusted.iter().map(|der| der.clone().into()));
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?;
    Ok(config.with_root_certificates(roots).with_no_client_auth())
}

/// What a connection kept open goes by, and tells of itself by, as an
/// app's requests do.
pub struct Way {
    pub tls: Arc<ClientConfig>,
    pub carried: Arc<AtomicU64>,
    pub arrived: Arc<AtomicBool>,
    pub answered: Arc<dyn Fn() + Send + Sync>,
}

/// What says that something the phone makes for an app on another thread is
/// made: the app is run for it, off the screen too if it runs there.
#[derive(Clone)]
pub struct Bell {
    arrived: Arc<AtomicBool>,
    making: Arc<AtomicUsize>,
    answered: Arc<dyn Fn() + Send + Sync>,
}

impl Bell {
    /// Something more is being made: once it is, `ring`.
    pub fn begin(&self) {
        self.making.fetch_add(1, Ordering::AcqRel);
    }

    /// One of what was begun is made.
    pub fn ring(&self) {
        self.arrived.store(true, Ordering::Release);
        self.making.fetch_sub(1, Ordering::AcqRel);
        (self.answered)();
    }

    /// One nobody hears.
    #[cfg(test)]
    pub fn silent() -> Self {
        Self { arrived: Arc::default(), making: Arc::default(), answered: Arc::new(|| {}) }
    }

    /// Whether it was rung.
    #[cfg(test)]
    pub fn rang(&self) -> bool {
        self.arrived.load(Ordering::Acquire)
    }
}

/// What requests go by: its TLS trusting Mozilla's roots and `trusted`.
fn agent(trusted: &[Vec<u8>]) -> Agent {
    let mozilla = webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter();
    let mut roots: Vec<Certificate<'static>> =
        mozilla.map(|der| Certificate::from_der(der).to_owned()).collect();
    roots.extend(trusted.iter().map(|der| Certificate::from_der(der).to_owned()));
    let tls = TlsConfig::builder().root_certs(RootCerts::Specific(Arc::new(roots))).build();
    let config = Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(CONNECT))
        .timeout_global(Some(WHOLE))
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    // As ureq's own connections, each counted under its TLS.
    let connections = ().chain(ConnectProxyConnector::default());
    let connections = connections.chain(TcpConnector::default()).chain(Counting);
    let connections = connections.chain(RustlsConnector::default());
    Agent::with_parts(config, connections, DefaultResolver::default())
}

/// One app's requests: the origins its manifest lists, those under way,
/// the answers come that it has not taken, and the bytes they carried
/// that the embedder has not.
pub struct Fetches {
    network: Network,
    declared: Vec<String>,
    next: u32,
    flying: HashSet<u32>,
    answers: Arc<Mutex<HashMap<u32, Answer>>>,
    arrived: Arc<AtomicBool>,
    making: Arc<AtomicUsize>,
    carried: Arc<AtomicU64>,
}

impl Fetches {
    /// `declared` is what the app's manifest lists under `network`.
    #[must_use]
    pub fn new(network: Network, declared: &[String]) -> Self {
        Self {
            network,
            declared: declared.iter().filter_map(|origin| origin_of(origin).ok()).collect(),
            next: 0,
            flying: HashSet::new(),
            answers: Arc::default(),
            arrived: Arc::default(),
            making: Arc::default(),
            carried: Arc::default(),
        }
    }

    /// `request` started on a thread of its own; its number.
    ///
    /// # Errors
    ///
    /// When it may not go, saying why.
    pub fn fetch(&mut self, request: Request) -> Result<u32, String> {
        if let Some(canned) = self.network.canned.clone() {
            self.check(&request)?;
            return Ok(self.answer_canned(&canned, &request.url));
        }
        let agent = self.network.agent()?;
        self.check(&request)?;
        let id = self.number();
        let (answers, arrived) = (Arc::clone(&self.answers), Arc::clone(&self.arrived));
        let answered = Arc::clone(&self.network.answered);
        let carried = Arc::clone(&self.carried);
        std::thread::Builder::new()
            .name("fetch".to_owned())
            .spawn(move || {
                let (answer, bytes) = counted(|| perform(&agent, request));
                carried.fetch_add(bytes, Ordering::AcqRel);
                answers.lock().unwrap_or_else(PoisonError::into_inner).insert(id, answer);
                arrived.store(true, Ordering::Release);
                answered();
            })
            .map_err(|error| format!("the request cannot start: {error}"))?;
        self.flying.insert(id);
        Ok(id)
    }

    /// The next request's number.
    fn number(&mut self) -> u32 {
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        id
    }

    /// A request for `url` answered from a test's answers, at once; its
    /// number.
    fn answer_canned(&mut self, canned: &Canned, url: &str) -> u32 {
        let id = self.number();
        let found = canned.iter().find(|(begins, _)| url.starts_with(begins.as_str()));
        let answer = found
            .map(|(_, body)| Response { status: 200, headers: Vec::new(), body: body.clone() })
            .ok_or_else(|| format!("the test has no answer for {url}"));
        self.answers.lock().unwrap_or_else(PoisonError::into_inner).insert(id, answer);
        self.flying.insert(id);
        self.arrived.store(true, Ordering::Release);
        id
    }

    /// `None` while request `id` is under way; its answer once, after
    /// which its number is forgotten.
    pub fn poll(&mut self, id: u32) -> Option<Answer> {
        let answer = self.answers.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
        match answer {
            Some(answer) => {
                self.flying.remove(&id);
                Some(answer)
            }
            None if self.flying.contains(&id) => None,
            None => Some(Err(format!("no request numbered {id}"))),
        }
    }

    /// Whether a request is under way, or its answer not taken yet.
    #[must_use]
    pub fn any(&self) -> bool {
        !self.flying.is_empty()
    }

    /// What says that something else the app waits for is made.
    pub fn bell(&self) -> Bell {
        let answered = Arc::clone(&self.network.answered);
        Bell { arrived: Arc::clone(&self.arrived), making: Arc::clone(&self.making), answered }
    }

    /// Whether something else is being made for it.
    pub fn is_making(&self) -> bool {
        self.making.load(Ordering::Acquire) > 0
    }

    /// Whether an answer came since this was last taken.
    #[must_use]
    pub fn arrived(&self) -> bool {
        self.arrived.load(Ordering::Acquire)
    }

    /// Whether an answer came, taken: the app is about to run.
    pub fn take_arrived(&self) -> bool {
        self.arrived.swap(false, Ordering::AcqRel)
    }

    /// The bytes its requests carried since this was last asked, as
    /// `counted` counts them: a request's once it is answered.
    pub fn take_carried(&self) -> u64 {
        self.carried.swap(0, Ordering::AcqRel)
    }

    /// What a connection kept open goes by.
    ///
    /// # Errors
    ///
    /// When there is no network: a test's canned answers open none.
    pub fn way(&self) -> Result<Way, String> {
        self.network.agent()?;
        let trusted = self.network.trusted.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(Way {
            tls: Arc::new(tls(&trusted)?),
            carried: Arc::clone(&self.carried),
            arrived: Arc::clone(&self.arrived),
            answered: Arc::clone(&self.network.answered),
        })
    }

    /// Why nothing of the app's may go to `url`, if it may not.
    ///
    /// # Errors
    ///
    /// When it is no address, not under TLS, of the local network, or of an
    /// origin the manifest does not list.
    pub fn check_origin(&self, url: &str) -> Result<(), String> {
        let origin = origin_of(url)?;
        let local = is_local(&origin);
        if local && !self.network.allow_local {
            return Err(format!("{origin} is this phone or its local network"));
        }
        // Plain http only to the local network, when that is allowed.
        let secure = origin.starts_with("https://") || (local && self.network.allow_local);
        if !secure {
            return Err(format!("{url} is not https"));
        }
        if !self.declared.contains(&origin) {
            return Err(format!("{origin} is not among the origins the app's manifest lists"));
        }
        Ok(())
    }

    /// Why `request` may not go, if it may not, whatever else is under way.
    fn check_request(&self, request: &Request) -> Result<(), String> {
        self.check_origin(&request.url)?;
        if request.body.len() > MAX_BODY {
            return Err(format!("a request's body is at most {} MiB", MAX_BODY >> 20));
        }
        Ok(())
    }

    /// Why `request` may not go now, if it may not.
    fn check(&self, request: &Request) -> Result<(), String> {
        self.check_request(request)?;
        if self.flying.len() >= MAX_IN_FLIGHT {
            return Err(format!("{MAX_IN_FLIGHT} requests are under way already"));
        }
        Ok(())
    }
}

thread_local! {
    /// The bytes this thread's connections sent and received since it
    /// last began to count them.
    static CARRIED: Cell<u64> = const { Cell::new(0) };
}

/// What `run` gives, and the bytes the connections it used sent and
/// received meanwhile, on this thread: TLS's own with them, not TCP's and
/// IP's headers. A connection kept for another request counts to that one,
/// on its own thread.
fn counted<T>(run: impl FnOnce() -> T) -> (T, u64) {
    CARRIED.set(0);
    let done = run();
    (done, CARRIED.take())
}

/// Each connection counted, as it is made, under its TLS.
#[derive(Debug)]
struct Counting;

impl<In: Transport> Connector<In> for Counting {
    type Out = Counted<In>;

    fn connect(
        &self,
        _: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        Ok(chained.map(Counted))
    }
}

/// A connection whose bytes are counted to the thread that sends or
/// receives them.
#[derive(Debug)]
struct Counted<T>(T);

impl<T: Transport> Transport for Counted<T> {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.0.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.0.transmit_output(amount, timeout)?;
        CARRIED.set(CARRIED.get() + amount as u64);
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        let before = self.0.buffers().input().len();
        let progress = self.0.await_input(timeout)?;
        let came = self.0.buffers().input().len().saturating_sub(before);
        CARRIED.set(CARRIED.get() + came as u64);
        Ok(progress)
    }

    fn is_open(&mut self) -> bool {
        self.0.is_open()
    }

    fn is_tls(&self) -> bool {
        self.0.is_tls()
    }
}

/// `request` sent and its answer read, its body at most `MAX_BODY`.
fn perform(agent: &Agent, request: Request) -> Answer {
    let mut builder = http::Request::builder().method(request.method.as_str()).uri(&request.url);
    for (name, value) in &request.headers {
        builder = builder.header(name, value);
    }
    let request = builder.body(request.body).map_err(|error| error.to_string())?;
    let mut response = agent.run(request).map_err(|error| error.to_string())?;
    let headers = carrying::headers_of(response.headers());
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_BODY as u64)
        .read_to_vec()
        .map_err(|error| format!("reading the response: {error}"))?;
    Ok(Response { status: response.status().as_u16(), headers, body })
}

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
fn is_local(origin: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn get(url: &str) -> Request {
        Request { method: "GET".into(), url: url.into(), headers: Vec::new(), body: Vec::new() }
    }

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
    fn only_https_to_a_declared_origin_goes() {
        let network = Network::new(&[], false, Arc::new(|| {}));
        let fetches = Fetches::new(network, &["https://api.example.com/".to_owned()]);
        assert!(fetches.check(&get("https://api.example.com/v1")).is_ok());
        assert!(fetches.check(&get("https://other.example.com/")).is_err());
        assert!(fetches.check(&get("http://api.example.com/")).is_err());
    }

    #[test]
    fn the_local_network_only_when_allowed() {
        let declared = ["https://10.0.2.2:8443".to_owned(), "https://localhost".to_owned()];
        let closed = Fetches::new(Network::new(&[], false, Arc::new(|| {})), &declared);
        assert!(closed.check(&get("https://10.0.2.2:8443/index")).is_err());
        assert!(closed.check(&get("https://localhost/")).is_err());
        let open = Fetches::new(Network::new(&[], true, Arc::new(|| {})), &declared);
        assert!(open.check(&get("https://10.0.2.2:8443/index")).is_ok());
    }

    #[test]
    fn no_network_refuses_and_an_unknown_number_is_said() {
        let mut fetches = Fetches::new(Network::none(), &["https://example.com".to_owned()]);
        assert!(fetches.fetch(get("https://example.com/")).is_err());
        assert!(matches!(fetches.poll(7), Some(Err(_))));
        assert!(!fetches.arrived());
    }

    /// A server on this machine that answers one request: its origin,
    /// and the bytes it read and wrote, once it did.
    fn serve_once() -> (String, std::thread::JoinHandle<u64>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (mut asked, mut buffer) = (Vec::new(), [0; 1024]);
            while !asked.ends_with(b"\r\n\r\n") {
                let read = stream.read(&mut buffer).unwrap();
                asked.extend_from_slice(&buffer[..read]);
            }
            let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nhello";
            stream.write_all(answer).unwrap();
            (asked.len() + answer.len()) as u64
        });
        (origin, server)
    }

    #[test]
    fn the_bytes_an_apps_request_carries_are_counted_once_it_is_answered() {
        let (origin, server) = serve_once();
        let network = Network::new(&[], true, Arc::new(|| {}));
        let mut fetches = Fetches::new(network.clone(), std::slice::from_ref(&origin));
        let id = fetches.fetch(get(&format!("{origin}/a"))).unwrap();
        let answer = loop {
            if let Some(answer) = fetches.poll(id) {
                break answer;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(answer.unwrap().body, b"hello");
        assert_eq!(
            fetches.take_carried(),
            server.join().unwrap(),
            "what the server read and wrote"
        );
        assert_eq!(fetches.take_carried(), 0, "taken");
        assert_eq!(network.take_carried(), 0, "not the embedder's");
    }

    #[test]
    fn the_bytes_the_embedders_own_request_carries_are_counted() {
        let (origin, server) = serve_once();
        let network = Network::new(&[], true, Arc::new(|| {}));
        assert_eq!(network.clone().get(&format!("{origin}/index"), 64).unwrap(), b"hello");
        assert_eq!(network.take_carried(), server.join().unwrap(), "by any of its clones");
        assert_eq!(network.take_carried(), 0, "taken");
    }

    #[test]
    fn a_tests_network_answers_by_how_an_address_begins() {
        let canned = vec![("https://example.com/a?".to_owned(), b"one".to_vec())];
        let mut fetches =
            Fetches::new(Network::canned(canned), &["https://example.com".to_owned()]);
        let known = fetches.fetch(get("https://example.com/a?x=1")).unwrap();
        assert!(fetches.take_arrived());
        assert_eq!(fetches.poll(known).unwrap().unwrap().body, b"one");
        let unknown = fetches.fetch(get("https://example.com/b")).unwrap();
        assert!(fetches.poll(unknown).unwrap().is_err());
        assert!(fetches.fetch(get("https://other.example.com/a?")).is_err());
    }
}
