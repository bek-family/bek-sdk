//! A file carried to a server or from it, however large it is: read as it is
//! sent and written as it comes, on a thread of its own, for as long as it
//! goes on. What comes is written beside its place first, and put there once
//! it is whole. How much went is said as it goes, and the embedder told some
//! times a second, to run the app.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ureq::http::header::CONTENT_LENGTH;
use ureq::http::{self, HeaderMap};
use ureq::{Agent, AsSendBody, Body, SendBody};

use super::{Answer, Canned, Fetches, MAX_BODY, Request, Response, counted};

/// The most one app may have under way at once.
const MOST: usize = 4;
/// How long one may stand still, nothing of it going or coming.
const STILL: Duration = Duration::from_secs(30);
/// How often it is said how much went.
const SAID_EVERY: Duration = Duration::from_millis(250);
/// How much is read and written at a time.
const PIECE: usize = 64 << 10;

/// The files of a transfer: the one that goes, and the one that comes and
/// the most bytes there is room for in it.
pub struct Cargo {
    pub from: Option<File>,
    pub into: Option<(PathBuf, u64)>,
}

/// How a transfer goes on.
#[derive(Default)]
struct Going {
    done: AtomicU64,
    all: AtomicU64,
    stopped: AtomicBool,
    answer: Mutex<Option<Answer>>,
}

/// One app's transfers.
#[derive(Default)]
pub struct Transfers {
    last: u32,
    going: Vec<(u32, Arc<Going>)>,
    /// Whether some of one went or came that the app has not seen.
    moved: Arc<AtomicBool>,
}

impl Drop for Transfers {
    /// An app that is over waits for nothing.
    fn drop(&mut self) {
        for (_, going) in &self.going {
            going.stopped.store(true, Ordering::Release);
        }
    }
}

impl Transfers {
    /// `request` begun, with `cargo`, where `fetches` lets the app reach: its
    /// number.
    ///
    /// # Errors
    ///
    /// When it may not go, saying why.
    pub fn start(
        &mut self,
        fetches: &Fetches,
        request: Request,
        cargo: Cargo,
    ) -> Result<u32, String> {
        fetches.check_request(&request)?;
        if self.going.len() >= MOST {
            return Err(format!("{MOST} transfers are under way already"));
        }
        let going = Arc::<Going>::default();
        if let Some(canned) = &fetches.network.canned {
            going.end(canned_answer(canned, &request.url, cargo, &going));
            fetches.arrived.store(true, Ordering::Release);
        } else {
            self.spawn(fetches, &going, (request, cargo))?;
        }
        self.last = self.last.wrapping_add(1).max(1);
        self.going.push((self.last, going));
        Ok(self.last)
    }

    fn spawn(
        &self,
        fetches: &Fetches,
        going: &Arc<Going>,
        (request, cargo): (Request, Cargo),
    ) -> Result<(), String> {
        let agent = fetches.network.agent()?;
        let (going, moved) = (Arc::clone(going), Arc::clone(&self.moved));
        let (arrived, carried) = (Arc::clone(&fetches.arrived), Arc::clone(&fetches.carried));
        let answered = Arc::clone(&fetches.network.answered);
        let carry = move || {
            let said = || {
                moved.store(true, Ordering::Release);
                answered();
            };
            let mut line = Line { going: &going, say: &said, said: Instant::now() };
            let (answer, bytes) = counted(|| line.carry(&agent, &request, cargo));
            carried.fetch_add(bytes, Ordering::AcqRel);
            if !going.stopped.load(Ordering::Acquire) {
                going.end(answer);
                arrived.store(true, Ordering::Release);
                answered();
            }
        };
        let thread = std::thread::Builder::new().name("transfer".to_owned()).spawn(carry);
        thread.map(drop).map_err(|error| format!("the transfer cannot start: {error}"))
    }

    fn find(&self, id: u32) -> Option<&Arc<Going>> {
        self.going.iter().find(|(its, _)| *its == id).map(|(_, going)| going)
    }

    /// How many bytes of transfer `id` went or came, and of how many, 0 when
    /// that is not known; none for no transfer's number.
    #[must_use]
    pub fn progress(&self, id: u32) -> Option<(u64, u64)> {
        let going = self.find(id)?;
        Some((going.done.load(Ordering::Acquire), going.all.load(Ordering::Acquire)))
    }

    /// `None` while transfer `id` is under way; its answer once, after which
    /// its number is forgotten.
    pub fn answer(&mut self, id: u32) -> Option<Answer> {
        let Some(going) = self.find(id) else {
            return Some(Err(format!("no transfer numbered {id}")));
        };
        let answer = going.answer.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        self.going.retain(|(its, _)| *its != id);
        Some(answer)
    }

    /// Transfer `id` stopped: it has no answer, and leaves no file.
    pub fn stop(&mut self, id: u32) {
        if let Some(going) = self.find(id) {
            going.stopped.store(true, Ordering::Release);
        }
        self.going.retain(|(its, _)| *its != id);
    }

    /// Whether one is under way, or its answer not taken yet.
    #[must_use]
    pub fn any(&self) -> bool {
        !self.going.is_empty()
    }

    /// Whether some of one went or came since this was last taken.
    #[must_use]
    pub fn moved(&self) -> bool {
        self.moved.load(Ordering::Acquire)
    }

    /// The same, taken: the app is about to run.
    pub fn take_moved(&self) {
        self.moved.store(false, Ordering::Release);
    }
}

impl Going {
    fn end(&self, answer: Answer) {
        *self.answer.lock().unwrap_or_else(PoisonError::into_inner) = Some(answer);
    }
}

/// A test's answer for `url`, its body in its file, if it has one.
fn canned_answer(canned: &Canned, url: &str, cargo: Cargo, going: &Going) -> Answer {
    let found = canned.iter().find(|(begins, _)| url.starts_with(begins.as_str()));
    let (_, body) = found.ok_or_else(|| format!("the test has no answer for {url}"))?;
    let sent = cargo.from.and_then(|file| file.metadata().ok()).map_or(0, |file| file.len());
    let mut response = Response { status: 200, headers: Vec::new(), body: body.clone() };
    let mut done = sent;
    if let Some((into, _)) = cargo.into {
        fs::write(into, std::mem::take(&mut response.body)).map_err(|error| error.to_string())?;
        done = body.len() as u64;
    }
    going.done.store(done, Ordering::Release);
    going.all.store(done, Ordering::Release);
    Ok(response)
}

/// A transfer on its thread.
struct Line<'a> {
    going: &'a Arc<Going>,
    say: &'a dyn Fn(),
    said: Instant,
}

impl Line<'_> {
    /// `request` sent, with the file that goes for its body, and its answer
    /// read, its body in the file that comes when it was done as asked.
    fn carry(&mut self, agent: &Agent, request: &Request, cargo: Cargo) -> Answer {
        let mut response = match cargo.from {
            Some(file) => {
                let length = file.metadata().map_err(|error| error.to_string())?.len();
                self.begin(length);
                let read = Reading { going: Arc::clone(self.going), file: file.take(length) };
                ask(agent, request, Some(length), SendBody::from_owned_reader(read))?
            }
            None => ask(agent, request, None, &request.body[..])?,
        };
        let (status, headers) = (response.status(), headers_of(response.headers()));
        let body = if let Some(into) = cargo.into.filter(|_| status.is_success()) {
            self.keep(response.into_body(), into)?;
            Vec::new()
        } else {
            let read = response.body_mut().with_config().limit(MAX_BODY as u64).read_to_vec();
            read.map_err(|error| format!("reading the response: {error}"))?
        };
        Ok(Response { status: status.as_u16(), headers, body })
    }

    /// `all` bytes about to go, or come, none of them yet.
    fn begin(&self, all: u64) {
        self.going.done.store(0, Ordering::Release);
        self.going.all.store(all, Ordering::Release);
    }

    /// `body` written into the file at `into`, of at most so many bytes: the
    /// one there before stays until it is whole.
    fn keep(&mut self, body: Body, (into, most): (PathBuf, u64)) -> Result<(), String> {
        let all = body.content_length().unwrap_or(0);
        if all > most {
            return Err("there is no room for the file".to_owned());
        }
        self.begin(all);
        let mut name = into.file_name().unwrap_or_default().to_owned();
        name.push(format!(".{:p}.part", Arc::as_ptr(self.going)));
        let part = into.with_file_name(name);
        let written = self.write(body, &part, most).and_then(|()| fs::rename(&part, &into));
        written.map_err(|error| {
            _ = fs::remove_file(&part);
            format!("keeping the file: {error}")
        })
    }

    fn write(&mut self, body: Body, part: &Path, most: u64) -> io::Result<()> {
        let mut read = body.into_with_config().limit(u64::MAX).reader();
        let (mut out, mut piece) = (File::create(part)?, vec![0; PIECE]);
        loop {
            let came = match read.read(&mut piece) {
                Ok(0) => return out.sync_all(),
                Ok(came) => came,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if self.going.went(came)? > most {
                return Err(io::Error::other("there is no room for the file"));
            }
            out.write_all(&piece[..came])?;
            self.say_so();
        }
    }

    /// Said how much went, when it was not a moment ago.
    fn say_so(&mut self) {
        if self.said.elapsed() >= SAID_EVERY {
            self.said = Instant::now();
            (self.say)();
        }
    }
}

impl Going {
    /// `bytes` more went, or came: how many did, unless it was stopped.
    fn went(&self, bytes: usize) -> io::Result<u64> {
        if self.stopped.load(Ordering::Acquire) {
            return Err(io::Error::other("it was stopped"));
        }
        let bytes = bytes as u64;
        Ok(self.done.fetch_add(bytes, Ordering::AcqRel) + bytes)
    }
}

/// The file that goes, read as it is sent.
struct Reading {
    going: Arc<Going>,
    file: io::Take<File>,
}

impl Read for Reading {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let read = self.file.read(into)?;
        self.going.went(read)?;
        Ok(read)
    }
}

/// `request` sent with `body`, `length` bytes long when that is not the
/// body's own to say, for as long as it goes on.
fn ask(
    agent: &Agent,
    request: &Request,
    length: Option<u64>,
    body: impl AsSendBody,
) -> Result<http::Response<Body>, String> {
    let mut builder = http::Request::builder().method(request.method.as_str()).uri(&request.url);
    let own = |name: &str| length.is_none() || !name.eq_ignore_ascii_case("content-length");
    for (name, value) in request.headers.iter().filter(|(name, _)| own(name)) {
        builder = builder.header(name, value);
    }
    if let Some(length) = length {
        builder = builder.header(CONTENT_LENGTH, length);
    }
    let request = builder.body(body).map_err(|error| error.to_string())?;
    let still = Some(STILL);
    let request = agent.configure_request(request).timeout_global(None);
    let request = request.timeout_per_read(still).timeout_per_write(still).build();
    agent.run(request).map_err(|error| error.to_string())
}

pub(super) fn headers_of(headers: &HeaderMap) -> Vec<(String, String)> {
    let text = |value: &http::HeaderValue| String::from_utf8_lossy(value.as_bytes()).into_owned();
    headers.iter().map(|(name, value)| (name.to_string(), text(value))).collect()
}
