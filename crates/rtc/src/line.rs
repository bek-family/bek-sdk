//! A line, as whoever holds it has it: what it says and is told, all of it
//! at once, as the line itself is on a thread of its own.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use str0m::change::{SdpAnswer, SdpOffer};
use str0m::media::{Direction, MediaKind, Mid};
use str0m::{Candidate, Rtc};

use crate::sdp::{FIRST, renamed};
use crate::servers::Server;
use crate::talk::{self, Ask, Asks, Terms};
use crate::voice::lock;
use crate::{Event, Net, Quality, Servers, State, Voice};

/// The most servers a line is helped by.
const MOST_SERVERS: usize = 8;

/// A line to another device. Let go of, it is over: the other is told so.
pub struct Line {
    said: Arc<Said>,
    voice: Voice,
    asks: Asks,
    /// What it calls its media line itself, when it was the one to offer it.
    mid: Option<Mid>,
}

/// What a line has said, and how it is.
pub struct Said {
    events: Mutex<VecDeque<Event>>,
    state: Mutex<State>,
    quality: Mutex<Option<Quality>>,
    net: Net,
}

impl Said {
    pub fn say(&self, event: Event) {
        if let Event::State(state) = event {
            *lock(&self.state) = state;
        }
        lock(&self.events).push_back(event);
        (self.net.told)();
    }

    pub fn measure(&self, quality: Quality) {
        *lock(&self.quality) = Some(quality);
    }

    pub fn state(&self) -> State {
        *lock(&self.state)
    }
}

impl Line {
    /// A line offered to another: its description comes as an event.
    ///
    /// # Errors
    ///
    /// When the system gives it no thread or nothing to wait on.
    pub fn offer(servers: &Servers, net: Net) -> Result<Self, String> {
        let mut rtc = talk::rtc();
        let mut change = rtc.sdp_api();
        let mid = change.add_media(MediaKind::Audio, Direction::SendRecv, None, None, None);
        let (offer, pending) = change.apply().ok_or("there is nothing to offer")?;
        let terms = Terms { mid: Some(mid), pending: Some(pending) };
        let described = renamed(&offer.to_sdp_string(), &mid, FIRST);
        Self::begin(rtc, terms, described, servers, net)
    }

    /// The line another offered, taken: its description comes as an event.
    ///
    /// # Errors
    ///
    /// When `offer` is not one that can be answered.
    pub fn answer(offer: &str, servers: &Servers, net: Net) -> Result<Self, String> {
        let offer = SdpOffer::from_sdp_string(offer).map_err(|error| error.to_string())?;
        let mut rtc = talk::rtc();
        let answer = rtc.sdp_api().accept_offer(offer).map_err(|error| error.to_string())?;
        let terms = Terms { mid: None, pending: None };
        Self::begin(rtc, terms, answer.to_sdp_string(), servers, net)
    }

    fn begin(
        rtc: Rtc,
        terms: Terms,
        described: String,
        servers: &Servers,
        net: Net,
    ) -> Result<Self, String> {
        let (poll, asks, asked) = Asks::new().map_err(|error| error.to_string())?;
        let voice = Voice::new(asks.clone()).map_err(|error| error.to_string())?;
        let said = Arc::new(Said {
            events: Mutex::default(),
            state: Mutex::default(),
            quality: Mutex::default(),
            net,
        });
        said.say(Event::Described(described));
        let (mid, net) = (terms.mid, said.net.clone());
        let line = Self { said: Arc::clone(&said), voice: voice.clone(), asks: asks.clone(), mid };
        let credentials = (servers.username.clone(), servers.credential.clone());
        let talk = talk::Talk::new(rtc, terms, (poll, asked), (said, voice), (net, credentials))
            .map_err(|error| error.to_string())?;
        spawn("line", move || talk.run())?;
        find(servers, asks)?;
        Ok(line)
    }

    /// The other's description, for a line that was offered.
    ///
    /// # Errors
    ///
    /// When `sdp` is not one.
    pub fn answered(&self, sdp: &str) -> Result<(), String> {
        let own = self.mid.ok_or("this line was not offered")?;
        let sdp = renamed(sdp, FIRST, &own);
        let answer = SdpAnswer::from_sdp_string(&sdp).map_err(|error| error.to_string())?;
        self.asks.tell(Ask::Answered(Box::new(answer)));
        Ok(())
    }

    /// A way to the other, as they told it: `candidate:…`. One that is of
    /// no use here (a stream's, a name's) is passed over.
    pub fn candidate(&self, candidate: &str) {
        if let Ok(candidate) = Candidate::from_sdp_string(candidate.trim()) {
            self.asks.tell(Ask::Candidate(candidate));
        }
    }

    /// The next of what it has to say; none when it has said all.
    #[must_use]
    pub fn heard(&self) -> Option<Event> {
        lock(&self.said.events).pop_front()
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.said.state()
    }

    /// How good it is; none until it was measured.
    #[must_use]
    pub fn quality(&self) -> Option<Quality> {
        *lock(&self.said.quality)
    }

    /// Over, as if let go of, but still held: it says that it is closed.
    pub fn hang_up(&self) {
        self.voice.connect(false);
        self.asks.tell(Ask::End);
    }

    /// Its sound.
    #[must_use]
    pub fn voice(&self) -> Voice {
        self.voice.clone()
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.hang_up();
    }
}

/// Where the servers are looked for, on a thread of its own: it may take
/// long.
fn find(servers: &Servers, asks: Asks) -> Result<(), String> {
    let mut known: Vec<Server> = Vec::new();
    for server in servers.urls.iter().filter_map(|url| Server::parse(url)) {
        if known.len() < MOST_SERVERS && !known.contains(&server) {
            known.push(server);
        }
    }
    if known.is_empty() {
        return Ok(());
    }
    spawn("line-servers", move || {
        for server in known {
            let addresses = server.addresses();
            asks.tell(Ask::Server(server, addresses));
        }
    })
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) -> Result<(), String> {
    let thread = std::thread::Builder::new().name(name.to_owned());
    thread.spawn(run).map(drop).map_err(|error| error.to_string())
}
