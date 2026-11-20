//! Calls, text messages and the phone's place, as an app sees them: what
//! the phone gave it of its calls, its messages and where it is, each only
//! for an app whose manifest needs it (telephony, messaging, location);
//! and the app's dial and send, for the phone to take after the app's
//! update.

use crate::bindings::bek::phone::{location, messaging, telephony};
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
}

/// What the phone gives the apps of its calls, its messages and its place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhoneView {
    pub calls: Vec<CallRecord>,
    pub messages: Vec<MessageRecord>,
    /// Degrees north and east, when the phone knows.
    pub place: Option<(f64, f64)>,
}

/// What an app asked of the phone's calls and messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhoneAsk {
    Dial(String),
    Send { number: String, text: String },
}

impl AppState {
    fn ask_phone(&mut self, ask: PhoneAsk) {
        if self.requests.phone.len() < MAX_ASKS {
            self.requests.phone.push(ask);
        }
    }
}

/// Whether `number` reads as a phone number: digits, a leading `+`, and
/// `*` and `#`.
fn is_number(number: &str) -> bool {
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
}

impl messaging::Host for AppState {
    fn list(&mut self) -> wasmtime::Result<Vec<messaging::Message>> {
        if !self.may("messaging") {
            return Ok(Vec::new());
        }
        let messages = self.phone.messages.iter().cloned();
        Ok(messages
            .map(|MessageRecord { number, text, incoming }| messaging::Message {
                number,
                text,
                incoming,
            })
            .collect())
    }

    fn send(&mut self, number: String, text: String) -> wasmtime::Result<()> {
        if self.may("messaging") && is_number(&number) && text.len() <= MAX_TEXT {
            self.ask_phone(PhoneAsk::Send { number, text });
        }
        Ok(())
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
mod tests {
    use super::*;

    #[test]
    fn numbers_are_digits_with_a_plus_star_and_hash() {
        assert!(is_number("+998901234567"));
        assert!(is_number("*100#"));
        assert!(!is_number("+"));
        assert!(!is_number("90 123"));
        assert!(!is_number(&"1".repeat(MAX_NUMBER + 1)));
    }
}
