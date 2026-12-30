//! Calls and the phone's place, as an app sees them: what the phone gave
//! it of its calls and where it is, each only for an app whose manifest
//! needs it (telephony, location); and what the app asked of the phone's
//! calls, messages and contacts, for the phone to take after the app's
//! update. What it took away is so in its own view at once. Messages are
//! `messages`', contacts `contacts`'.

use crate::bindings::bek::phone::{location, telephony};
use crate::contacts::{ContactRecord, ParentRecord, Picture};
use crate::messages::MessageRecord;
use crate::state::AppState;

/// The longest number dialed or written to.
const MAX_NUMBER: usize = 32;
/// The most asks an app may leave untaken.
const MAX_ASKS: usize = 16;

/// A call the phone had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallRecord {
    pub number: String,
    pub incoming: bool,
    pub answered: bool,
    /// When it began, as now-millis counts, and how long it went on.
    pub at_millis: i64,
    pub seconds: u32,
}

/// What the phone gives the apps of its calls, its messages, its contacts
/// and its place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhoneView {
    pub calls: Vec<CallRecord>,
    pub messages: Vec<MessageRecord>,
    pub contacts: Vec<ContactRecord>,
    /// The numbers the person blocked, and those whose messages come
    /// without a word.
    pub blocked: Vec<String>,
    pub muted: Vec<String>,
    /// The numbers of the messages not read yet, each once for each.
    pub unread: Vec<String>,
    /// The person's parents, as Settings has them, and whether a link from
    /// a stranger stays shut.
    pub parents: Vec<ParentRecord>,
    pub guarded: bool,
    /// Degrees north and east, when the phone knows.
    pub place: Option<(f64, f64)>,
}

/// What an app asked of the phone's calls, messages and contacts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhoneAsk {
    Dial(String),
    Send {
        number: String,
        text: String,
    },
    /// A message that did not go, sent again.
    SendAgain(MessageRecord),
    /// The calls with a number out of the history; and the person reminded
    /// to call one back.
    ForgetCalls(String),
    Remind(String),
    /// A contact kept: a new one, or that number's as it is now, but for
    /// their picture, which is set by itself.
    SaveContact(ContactRecord),
    RemoveContact(String),
    SetPicture {
        number: String,
        picture: Option<Picture>,
    },
    /// A number blocked, or no more.
    Block {
        number: String,
        on: bool,
    },
    /// The conversation with a number on its page; empty, none.
    Reading(String),
    /// The messages with a number taken for read.
    Seen(String),
    /// A message taken away, and all of those with a number.
    RemoveMessage(MessageRecord),
    ForgetMessages(String),
    /// The ringtone of this name heard once, or none any more (`none`).
    TryRingtone(String),
    /// A number whose messages come without a word, or no more.
    Mute {
        number: String,
        on: bool,
    },
}

impl AppState {
    pub(crate) fn ask_phone(&mut self, ask: PhoneAsk) {
        if self.requests.phone.len() < MAX_ASKS {
            self.requests.phone.push(ask);
        }
    }
}

/// Whether `number` reads as a phone number: digits, a leading `+`, and
/// `*` and `#`.
pub(crate) fn is_number(number: &str) -> bool {
    let digits = number.strip_prefix('+').unwrap_or(number);
    !digits.is_empty()
        && number.len() <= MAX_NUMBER
        && digits.bytes().all(|byte| byte.is_ascii_digit() || byte == b'*' || byte == b'#')
}

impl telephony::Host for AppState {
    fn dial(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("telephony") && is_number(&number) {
            self.ask_phone(PhoneAsk::Dial(number));
        }
        Ok(())
    }

    fn history(&mut self) -> wasmtime::Result<Vec<telephony::Call>> {
        if !self.may("telephony") {
            return Ok(Vec::new());
        }
        let calls = self.phone.calls.iter().cloned();
        Ok(calls
            .map(|CallRecord { number, incoming, answered, at_millis, seconds }| telephony::Call {
                number,
                incoming,
                answered,
                at_millis,
                seconds,
            })
            .collect())
    }

    fn forget(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("telephony") {
            self.phone.calls.retain(|call| call.number != number);
            self.ask_phone(PhoneAsk::ForgetCalls(number));
        }
        Ok(())
    }

    fn remind(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("telephony") && is_number(&number) {
            self.ask_phone(PhoneAsk::Remind(number));
        }
        Ok(())
    }
}

impl location::Host for AppState {
    fn position(&mut self) -> wasmtime::Result<Option<location::Place>> {
        if !self.may("location") {
            return Ok(None);
        }
        self.requests.place = true;
        Ok(self.phone.place.map(|(latitude, longitude)| location::Place { latitude, longitude }))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An app's state, which may do what `needs` say.
    pub(crate) fn state(needs: &[&str]) -> AppState {
        let storage = crate::storage::Storage::new(std::env::temp_dir(), false);
        let network = crate::net::Network::new(&[], false, std::sync::Arc::new(|| {}));
        let fetches = crate::net::Fetches::new(network, &[]);
        let context = crate::state::Context {
            locale: "en-US".to_owned(),
            time_zone: "Asia/Tashkent".to_owned(),
            utc_offset: 300,
            fixed_millis: None,
            catalog: Vec::new(),
            system: crate::system::System::default(),
        };
        let needs = needs.iter().map(|need| (*need).to_owned()).collect();
        AppState::new(storage, fetches, context, needs, wasmtime::StoreLimits::default())
    }

    #[test]
    fn the_calls_with_a_number_are_taken_away() {
        let mut app = state(&["telephony"]);
        let (one, two) = ("+998901111111", "+998902222222");
        let call = CallRecord {
            number: one.to_owned(),
            incoming: true,
            answered: false,
            at_millis: 1,
            seconds: 0,
        };
        app.phone.calls = vec![call.clone(), CallRecord { number: two.to_owned(), ..call }];
        telephony::Host::forget(&mut app, one.to_owned()).unwrap();
        assert_eq!((app.phone.calls.len(), app.requests.phone.len()), (1, 1));
        let mut stranger = state(&["contacts"]);
        telephony::Host::remind(&mut stranger, one.to_owned()).unwrap();
        assert_eq!(stranger.requests.phone.len(), 0);
    }

    #[test]
    fn numbers_are_digits_with_a_plus_star_and_hash() {
        assert!(is_number("+998901234567"));
        assert!(is_number("*100#"));
        assert!(!is_number("+"));
        assert!(!is_number("90 123"));
        assert!(!is_number(&"1".repeat(MAX_NUMBER + 1)));
    }
}
