//! Calls, text messages, contacts and the phone's place, as an app sees
//! them: what the phone gave it of its calls, its messages, its contacts
//! and where it is, each only for an app whose manifest needs it
//! (telephony, messaging, contacts, location); and the app's dial, send,
//! and contacts saved and removed, for the phone to take after the app's
//! update. A contact saved or removed is so in the app's own view at once.

use crate::bindings::bek::phone::{contacts, location, messaging, telephony};
use crate::state::AppState;

/// The longest number dialed or written to, and the longest message: ten
/// texts' worth; the longest contact's name, and the most contacts.
const MAX_NUMBER: usize = 32;
const MAX_TEXT: usize = 1600;
const MAX_NAME: usize = 100;
const MAX_CONTACTS: usize = 10_000;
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

/// A contact: a name for a number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactRecord {
    pub name: String,
    pub number: String,
}

/// What the phone gives the apps of its calls, its messages, its contacts
/// and its place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhoneView {
    pub calls: Vec<CallRecord>,
    pub messages: Vec<MessageRecord>,
    pub contacts: Vec<ContactRecord>,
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
    /// A name kept for a number: a new contact, or that number's renamed.
    SaveContact(ContactRecord),
    RemoveContact(String),
    /// The conversation with a number on its page; empty, none.
    Reading(String),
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
            self.ask_phone(PhoneAsk::Reading(number));
        }
        Ok(())
    }
}

impl contacts::Host for AppState {
    fn list(&mut self) -> wasmtime::Result<Vec<contacts::Contact>> {
        if !self.may("contacts") {
            return Ok(Vec::new());
        }
        let mut listed: Vec<contacts::Contact> = self
            .phone
            .contacts
            .iter()
            .map(|ContactRecord { name, number }| contacts::Contact {
                name: name.clone(),
                number: number.clone(),
            })
            .collect();
        listed.sort_by_key(|contact| contact.name.to_lowercase());
        Ok(listed)
    }

    fn save(&mut self, name: String, number: String) -> wasmtime::Result<()> {
        let name = name.trim().to_owned();
        let room = self.phone.contacts.len() < MAX_CONTACTS;
        if !self.may("contacts") || !is_number(&number) || name.is_empty() || name.len() > MAX_NAME
        {
            return Ok(());
        }
        let contact = ContactRecord { name, number };
        match self.phone.contacts.iter_mut().find(|kept| kept.number == contact.number) {
            Some(kept) => kept.name.clone_from(&contact.name),
            None if room => self.phone.contacts.push(contact.clone()),
            None => return Ok(()),
        }
        self.ask_phone(PhoneAsk::SaveContact(contact));
        Ok(())
    }

    fn remove(&mut self, number: String) -> wasmtime::Result<()> {
        if self.may("contacts") && self.phone.contacts.iter().any(|kept| kept.number == number) {
            self.phone.contacts.retain(|kept| kept.number != number);
            self.ask_phone(PhoneAsk::RemoveContact(number));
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

    fn names(state: &mut AppState) -> Vec<String> {
        let listed = contacts::Host::list(state).unwrap();
        listed.into_iter().map(|contact| format!("{} {}", contact.name, contact.number)).collect()
    }

    #[test]
    fn contacts_are_saved_renamed_and_removed_and_asked_of_the_phone() {
        let mut app = state(&["contacts"]);
        let save = |app: &mut AppState, name: &str, number: &str| {
            contacts::Host::save(app, name.to_owned(), number.to_owned()).unwrap();
        };
        save(&mut app, "Zarina", "+998901111111");
        save(&mut app, "aziz", "+998902222222");
        save(&mut app, "Nobody", "not a number");
        assert_eq!(names(&mut app), ["aziz +998902222222", "Zarina +998901111111"]);
        save(&mut app, " Aziz ", "+998902222222");
        contacts::Host::remove(&mut app, "+998901111111".to_owned()).unwrap();
        assert_eq!(names(&mut app), ["Aziz +998902222222"]);
        let asked = std::mem::take(&mut app.requests.phone);
        assert_eq!(asked.len(), 4, "{asked:?}");
        assert_eq!(asked[3], PhoneAsk::RemoveContact("+998901111111".to_owned()));
        let mut stranger = state(&[]);
        save(&mut stranger, "Zarina", "+998901111111");
        assert!(names(&mut stranger).is_empty() && stranger.requests.phone.is_empty());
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
