//! The network, for apps: `fetch` and `fetch-poll`, as bek-host has them
//! (its ADR-3). A request goes only over TLS, only to an origin its app's
//! manifest lists under `network` (which the person allowed by installing
//! the app), and never to this machine or its local network unless the
//! embedder allows that, for a test. It runs on a thread of its own, so
//! that a slow server never holds a frame; the embedder is told when an
//! answer comes, to run the app, which takes it with `fetch-poll`.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ureq::Agent;
use ureq::http;
use ureq::tls::{Certificate, RootCerts, TlsConfig};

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
    agent: Option<Agent>,
    /// A test's answers, given in the network's place.
    canned: Option<Arc<Canned>>,
    allow_local: bool,
    answered: Arc<dyn Fn() + Send + Sync>,
}

impl Network {
    /// No network: every request is refused.
    #[must_use]
    pub fn none() -> Self {
        Self { agent: None, canned: None, allow_local: false, answered: Arc::new(|| {}) }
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
        Self { agent: Some(config.into()), canned: None, allow_local, answered }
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
        let agent = self.agent.as_ref().ok_or("this phone has no network")?;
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

/// One app's requests: the origins its manifest lists, those under way,
/// and the answers come that it has not taken.
pub struct Fetches {
    network: Network,
    declared: Vec<String>,
    next: u32,
    flying: HashSet<u32>,
    answers: Arc<Mutex<HashMap<u32, Answer>>>,
    arrived: Arc<AtomicBool>,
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
        let agent = self.network.agent.clone().ok_or("this phone has no network")?;
        self.check(&request)?;
        let id = self.number();
        let (answers, arrived) = (Arc::clone(&self.answers), Arc::clone(&self.arrived));
        let answered = Arc::clone(&self.network.answered);
        std::thread::Builder::new()
            .name("fetch".to_owned())
            .spawn(move || {
                let answer = perform(&agent, request);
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

    /// Whether an answer came since this was last taken.
    #[must_use]
    pub fn arrived(&self) -> bool {
        self.arrived.load(Ordering::Acquire)
    }

    /// Whether an answer came, taken: the app is about to run.
    pub fn take_arrived(&self) -> bool {
        self.arrived.swap(false, Ordering::AcqRel)
    }

    /// Why `request` may not go, if it may not.
    fn check(&self, request: &Request) -> Result<(), String> {
        let origin = origin_of(&request.url)?;
        let local = is_local(&origin);
        if local && !self.network.allow_local {
            return Err(format!("{origin} is this phone or its local network"));
        }
        // Plain http only to the local network, when that is allowed.
        let secure = origin.starts_with("https://") || (local && self.network.allow_local);
        if !secure {
            return Err(format!("{} is not https", request.url));
        }
        if !self.declared.contains(&origin) {
            return Err(format!("{origin} is not among the origins the app's manifest lists"));
        }
        if request.body.len() > MAX_BODY {
            return Err(format!("a request's body is at most {} MiB", MAX_BODY >> 20));
        }
        if self.flying.len() >= MAX_IN_FLIGHT {
            return Err(format!("{MAX_IN_FLIGHT} requests are under way already"));
        }
        Ok(())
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
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| (name.to_string(), String::from_utf8_lossy(value.as_bytes()).into()))
        .collect();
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
