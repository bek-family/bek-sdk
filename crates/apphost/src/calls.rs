//! Calls, text messages and the phone's place, as an app sees them: what
//! the phone gave it of its calls, its messages and where it is, each only
//! for an app whose manifest needs it (telephony, messaging, location);
//! and the app's dial and send, and what it took away, for the phone to
//! take after the app's update. What it took away is so in its own view at
//! once. Contacts are `contacts`'.

use crate::bindings::bek::phone::{location, messaging, telephony};
use crate::contacts::{ContactRecord, ParentRecord, Picture};
use crate::state::AppState;

/// The longest number dialed or written to, and the longest message: ten
/// texts' worth.
const MAX_NUMBER: usize = 32;
const MAX_TEXT: usize = 1600;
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

/// A text message the phone has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageRecord {
    pub number: String,
    pub text: String,
    pub incoming: bool,
    /// When it came or went, as now-millis counts; 0 when not known.
    pub at_millis: i64,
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

impl PhoneView {
    /// The first message just like `message` taken away; whether there was
    /// one.
    pub fn forget_message(&mut self, message: &MessageRecord) -> bool {
        let at = self.messages.iter().position(|kept| kept == message);
        at.map(|at| self.messages.remove(at)).is_some()
    }
}

/// What an app asked of the phone's calls, messages and contacts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhoneAsk {
    Dial(String),
    Send {
        number: String,
        text: String,
    },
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

impl messaging::Host for AppState {
    fn list(&mut self) -> wasmtime::Result<Vec<messaging::Message>> {
        if !self.may("messaging") {
            return Ok(Vec::new());
        }
        let messages = self.phone.messages.iter().cloned();
        Ok(messages
            .map(|MessageRecord { number, text, incoming, .. }| messaging::Message {
                number,
                text,
                incoming,
            })
            .collect())
    }

    fn dated(&mut self) -> wasmtime::Result<Vec<messaging::DatedMessage>> {
        if !self.may("messaging") {
            return Ok(Vec::new());
        }
        let messages = self.phone.messages.iter().cloned();
        Ok(messages
            .map(|MessageRecord { number, text, incoming, at_millis }| messaging::DatedMessage {
                number,
                text,
                incoming,
                at_millis,
            })
            .collect())
    }

    fn send(&mut self, number: String, text: String) -> wasmtime::Result<()> {
        if self.may("messaging") && is_number(&number) && text.len() <= MAX_TEXT {
            self.ask_phone(PhoneAsk::Send { number, text });
        }
        Ok(())
    }

    fn reading(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("messaging") {
            self.phone.unread.retain(|unread| *unread != number);
            self.ask_phone(PhoneAsk::Reading(number));
        }
        Ok(())
    }

    fn unread(&mut self) -> wasmtime::Result<Vec<String>> {
        Ok(if self.may("messaging") { self.phone.unread.clone() } else { Vec::new() })
    }

    fn seen(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("messaging") {
            self.phone.unread.retain(|unread| *unread != number);
            self.ask_phone(PhoneAsk::Seen(number));
        }
        Ok(())
    }

    fn remove(&mut self, message: messaging::DatedMessage) -> wasmtime::Result<()> {
        let messaging::DatedMessage { number, text, incoming, at_millis } = message;
        let message = MessageRecord { number, text, incoming, at_millis };
        if self.may("messaging") && self.phone.forget_message(&message) {
            self.ask_phone(PhoneAsk::RemoveMessage(message));
        }
        Ok(())
    }

    fn forget(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("messaging") {
            self.phone.messages.retain(|message| message.number != number);
            self.phone.unread.retain(|unread| *unread != number);
            self.ask_phone(PhoneAsk::ForgetMessages(number));
        }
        Ok(())
    }

    fn muted(&mut self) -> wasmtime::Result<Vec<String>> {
        Ok(if self.may("messaging") { self.phone.muted.clone() } else { Vec::new() })
    }

    fn mute(&mut self, number: String, on: bool) -> wasmtime::Result<()> {
        if self.may("messaging") && is_number(&number) {
            self.phone.muted.retain(|kept| *kept != number);
            if on {
                self.phone.muted.push(number.clone());
            }
            self.ask_phone(PhoneAsk::Mute { number, on });
        }
        Ok(())
    }

    fn guarded(&mut self) -> wasmtime::Result<bool> {
        Ok(self.phone.guarded)
    }
}

impl location::Host for AppState {
    fn position(&mut self) -> wasmtime::Result<Option<location::Place>> {
        if !self.may("location") {
            return Ok(None);
        }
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

    fn message(number: &str, at_millis: i64) -> MessageRecord {
        let (number, text) = (number.to_owned(), "Salom".to_owned());
        MessageRecord { number, text, incoming: true, at_millis }
    }

    #[test]
    fn a_message_a_conversation_and_calls_are_taken_away() {
        let mut app = state(&["messaging", "telephony"]);
        let (one, two) = ("+998901111111", "+998902222222");
        app.phone.messages = vec![message(one, 0), message(one, 0), message(two, 5)];
        let call = CallRecord {
            number: one.to_owned(),
            incoming: true,
            answered: false,
            at_millis: 1,
            seconds: 0,
        };
        app.phone.calls = vec![call.clone(), CallRecord { number: two.to_owned(), ..call }];
        let dated = messaging::DatedMessage {
            number: one.to_owned(),
            text: "Salom".to_owned(),
            incoming: true,
            at_millis: 0,
        };
        messaging::Host::remove(&mut app, dated).unwrap();
        assert_eq!(app.phone.messages.len(), 2, "one of two alike");
        messaging::Host::forget(&mut app, one.to_owned()).unwrap();
        assert_eq!(app.phone.messages, [message(two, 5)]);
        telephony::Host::forget(&mut app, one.to_owned()).unwrap();
        assert_eq!(app.phone.calls.len(), 1);
        assert_eq!(app.requests.phone.len(), 3);
        let mut stranger = state(&["contacts"]);
        stranger.phone.messages = vec![message(one, 0)];
        messaging::Host::forget(&mut stranger, one.to_owned()).unwrap();
        telephony::Host::remind(&mut stranger, one.to_owned()).unwrap();
        assert!(stranger.phone.messages.len() == 1 && stranger.requests.phone.is_empty());
    }

    #[test]
    fn a_conversation_read_is_unread_no_more() {
        let mut app = state(&["messaging"]);
        let numbers = ["+998901111111", "+998902222222", "+998901111111", "+998903333333"];
        app.phone.unread = numbers.map(str::to_owned).to_vec();
        messaging::Host::reading(&mut app, numbers[0].to_owned()).unwrap();
        assert_eq!(messaging::Host::unread(&mut app).unwrap(), [numbers[1], numbers[3]]);
        messaging::Host::seen(&mut app, numbers[1].to_owned()).unwrap();
        assert_eq!(messaging::Host::unread(&mut app).unwrap(), [numbers[3]]);
        assert_eq!(app.requests.phone[1], PhoneAsk::Seen(numbers[1].to_owned()));
        let mut stranger = state(&["contacts"]);
        stranger.phone.unread = vec![numbers[0].to_owned()];
        assert_eq!(messaging::Host::unread(&mut stranger).unwrap().len(), 0);
    }

    #[test]
    fn a_conversation_is_muted_and_heard_again() {
        let mut app = state(&["messaging"]);
        let number = "+998901111111".to_owned();
        messaging::Host::mute(&mut app, number.clone(), true).unwrap();
        assert_eq!(messaging::Host::muted(&mut app).unwrap(), ["+998901111111"]);
        messaging::Host::mute(&mut app, number.clone(), false).unwrap();
        assert_eq!(messaging::Host::muted(&mut app).unwrap(), Vec::<String>::new());
        assert_eq!(app.requests.phone[1], PhoneAsk::Mute { number, on: false });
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
