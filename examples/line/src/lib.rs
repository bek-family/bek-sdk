//! An example app: a voice call (`rtc`) with both its ends here. One is
//! offered and the other takes it, and what the two tell each other goes
//! straight across, where an app would send it by its server to another
//! phone.

use bek_sdk::i18n::{t, t_with};
use bek_sdk::rtc::{self, Event, Quality, Servers, State};
use bek_sdk::ui::{App, ListTile, Node, Weight, button, caption, page, section, switch, title};

/// The two ends: who called, and who took the call once its offer came.
#[derive(Clone, Copy, Default)]
struct Ends {
    caller: u32,
    taker: Option<u32>,
}

#[derive(Default)]
struct Call {
    ends: Option<Ends>,
    state: Option<State>,
    /// How many ways to the caller were told of.
    ways: u32,
    quality: Option<Quality>,
    muted: bool,
    aloud: bool,
    /// What there is to say besides: why there is no call, or what the
    /// person chose as it rang.
    said: Option<String>,
}

#[derive(Clone)]
enum Msg {
    Call,
    HangUp,
    Ring,
    Mute(bool),
    Speaker(bool),
}

impl App for Call {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let act = match self.ends {
            Some(_) => button(t("line-hang-up"), Weight::Outlined, Msg::HangUp),
            None => button(t("line-call"), Weight::Filled, Msg::Call),
        };
        page([title(t("line-title")), caption(t("line-about")), caption(self.now())])
            .child_if(
                (self.ways > 0)
                    .then(|| caption(t_with("line-ways", &[("count", self.ways.into())]))),
            )
            .child_if(self.quality.as_ref().map(measured))
            .child_if(self.said.clone().map(caption))
            .child(act)
            .child(section([
                ListTile::new(t("line-mute")).trailing(switch(self.muted, Msg::Mute)).into(),
                ListTile::new(t("line-speaker")).trailing(switch(self.aloud, Msg::Speaker)).into(),
            ]))
            .child(button(t("line-ring"), Weight::Tonal, Msg::Ring))
    }

    fn update(&mut self, message: Msg) {
        self.said = None;
        match message {
            Msg::Call => match rtc::offer(&servers()) {
                Ok(caller) => {
                    *self = Self { ends: Some(Ends { caller, taker: None }), ..Self::default() };
                }
                Err(why) => self.refused(why),
            },
            Msg::HangUp => self.hang_up(),
            Msg::Ring => rtc::ring(&t("line-caller"), None),
            Msg::Mute(on) => self.muted = on,
            Msg::Speaker(on) => self.aloud = on,
        }
        for line in self.lines() {
            rtc::mute(line, self.muted);
            rtc::speaker(line, self.aloud);
        }
    }

    /// What the two ends have to say heard, and told to the other.
    fn refresh(&mut self) -> bool {
        let mut changed = false;
        if let Some(answered) = rtc::choice() {
            if answered {
                self.update(Msg::Call);
            }
            self.said = Some(t(if answered { "line-answered" } else { "line-declined" }));
            changed = true;
        }
        for line in self.lines() {
            while let Some(event) = rtc::heard(line) {
                self.hear(line, event);
                changed = true;
            }
        }
        if let Some(Ends { caller, .. }) = self.ends {
            // The person may have turned them over the phone's lock.
            let now = (rtc::muted(caller), rtc::aloud(caller), rtc::quality(caller));
            changed |= now != (self.muted, self.aloud, self.quality);
            (self.muted, self.aloud, self.quality) = now;
        }
        changed
    }
}

impl Call {
    fn lines(&self) -> impl Iterator<Item = u32> + use<> {
        self.ends.into_iter().flat_map(|ends| [Some(ends.caller), ends.taker]).flatten()
    }

    fn hear(&mut self, line: u32, event: Event) {
        let Some(ends) = &mut self.ends else {
            return;
        };
        let own = line == ends.caller;
        match event {
            Event::Described(offer) if own => match rtc::answer(&offer, &servers()) {
                Ok(taker) => ends.taker = Some(taker),
                Err(why) => self.refused(why),
            },
            Event::Described(answer) => {
                if let Err(why) = rtc::answered(ends.caller, &answer) {
                    self.refused(why);
                }
            }
            Event::Candidate(way) if own => {
                self.ways += 1;
                if let Some(taker) = ends.taker {
                    rtc::candidate(taker, &way);
                }
            }
            Event::Candidate(way) => rtc::candidate(ends.caller, &way),
            Event::State(over @ (State::Closed | State::Failed)) => {
                self.hang_up();
                self.state = (over == State::Failed).then_some(over);
            }
            Event::State(state) if own => self.state = Some(state),
            Event::State(_) => {}
        }
    }

    fn hang_up(&mut self) {
        self.lines().for_each(rtc::close);
        *self = Self::default();
    }

    fn refused(&mut self, why: String) {
        self.hang_up();
        self.said = Some(t_with("line-refused", &[("why", why.into())]));
    }

    /// How far the call is.
    fn now(&self) -> String {
        t(match self.state {
            None if self.ends.is_none() => "line-none",
            None | Some(State::New | State::Connecting) => "line-connecting",
            Some(State::Connected) => "line-connected",
            Some(State::Disconnected) => "line-lost",
            Some(State::Failed | State::Closed) => "line-failed",
        })
    }
}

fn measured(quality: &Quality) -> Node<Msg> {
    let numbers = [("trip", quality.round_trip.into()), ("lost", quality.lost.into())];
    caption(t_with("line-quality", &numbers))
}

/// A server of the app's would say which help it find its ways: this call
/// goes no further than the phone.
fn servers() -> Servers {
    Servers { urls: Vec::new(), username: String::new(), credential: String::new() }
}

bek_sdk::run!(Call);
