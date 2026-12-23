//! The phone's services the preview stands in for: its calls, messages and
//! contacts, read from a JSON file (`--phone`), and its place, given by
//! hand (`--place`). What an app asks of them happens in the preview's own
//! copy, and is logged: a dial says the number, a message sent is added to
//! the messages, a contact saved or removed is so.
//!
//! ```json
//! {
//!   "contacts": [{ "name": "Aziza", "number": "+998901234567" }],
//!   "calls": [{ "number": "+998901234567", "incoming": true, "answered": false,
//!               "at_millis": 1794294000000, "seconds": 0 }],
//!   "messages": [{ "number": "+998901234567", "text": "Salom", "incoming": true,
//!                  "at_millis": 1794294000000 }]
//! }
//! ```

use std::fs;
use std::path::Path;

use apphost::{CallRecord, ContactRecord, MessageRecord, PhoneAsk, PhoneView};
use serde::Deserialize;

/// The file `--phone` names, as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    #[serde(default)]
    contacts: Vec<Contact>,
    #[serde(default)]
    calls: Vec<Call>,
    #[serde(default)]
    messages: Vec<Message>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contact {
    name: String,
    number: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    number: String,
    #[serde(default)]
    incoming: bool,
    #[serde(default)]
    answered: bool,
    #[serde(default)]
    at_millis: i64,
    #[serde(default)]
    seconds: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    number: String,
    text: String,
    #[serde(default)]
    incoming: bool,
    #[serde(default)]
    at_millis: i64,
}

/// The phone as the file at `path` has it (none when no file is named),
/// at `place`.
///
/// # Errors
///
/// When the file cannot be read, or is not what the module's documentation
/// shows.
pub fn read(path: Option<&Path>, place: Option<(f64, f64)>) -> Result<PhoneView, String> {
    let Some(path) = path else {
        return Ok(PhoneView { place, ..PhoneView::default() });
    };
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let written: Written =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    let contacts = written.contacts.into_iter();
    let calls = written.calls.into_iter();
    let messages = written.messages.into_iter();
    Ok(PhoneView {
        contacts: contacts.map(|Contact { name, number }| ContactRecord { name, number }).collect(),
        calls: calls
            .map(|Call { number, incoming, answered, at_millis, seconds }| CallRecord {
                number,
                incoming,
                answered,
                at_millis,
                seconds,
            })
            .collect(),
        messages: messages
            .map(|Message { number, text, incoming, at_millis }| MessageRecord {
                number,
                text,
                incoming,
                at_millis,
            })
            .collect(),
        place,
    })
}

/// A place, `41.31,69.28`: degrees north and east.
#[must_use]
pub fn place(text: &str) -> Option<(f64, f64)> {
    let (north, east) = text.split_once(',')?;
    let north: f64 = north.trim().parse().ok().filter(|north: &f64| north.abs() <= 90.0)?;
    let east: f64 = east.trim().parse().ok().filter(|east: &f64| east.abs() <= 180.0)?;
    Some((north, east))
}

/// What the app asked done to `phone`, `now` (as now-millis counts); what
/// to log of it.
pub fn answer(phone: &mut PhoneView, ask: PhoneAsk, now: i64) -> String {
    match ask {
        PhoneAsk::Dial(number) => format!("telephony: dial {number} (the preview calls no one)"),
        PhoneAsk::Send { number, text } => {
            let said = format!("messaging: sent {number}: {text}");
            phone.messages.push(MessageRecord { number, text, incoming: false, at_millis: now });
            said
        }
        PhoneAsk::SaveContact(contact) => {
            let said = format!("contacts: saved {} {}", contact.name, contact.number);
            match phone.contacts.iter_mut().find(|kept| kept.number == contact.number) {
                Some(kept) => kept.name = contact.name,
                None => phone.contacts.push(contact),
            }
            said
        }
        PhoneAsk::Reading(number) => format!("messaging: reading {number:?}"),
        PhoneAsk::RemoveContact(number) => {
            phone.contacts.retain(|kept| kept.number != number);
            format!("contacts: removed {number}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_is_read_and_answers_what_an_app_asks() {
        let path = std::env::temp_dir().join(format!("bek-preview-phone-{}", std::process::id()));
        let written = r#"{"contacts": [{"name": "Aziza", "number": "+998901234567"}],
            "messages": [{"number": "+998901234567", "text": "Salom", "incoming": true}]}"#;
        fs::write(&path, written).unwrap();
        let mut phone = read(Some(&path), place("41.31, 69.28")).unwrap();
        assert_eq!(phone.contacts.len(), 1);
        assert_eq!(phone.place, Some((41.31, 69.28)));
        let hi = PhoneAsk::Send { number: "+1".to_owned(), text: "Hi".to_owned() };
        answer(&mut phone, hi, 5);
        assert_eq!(phone.messages.last().map(|message| message.at_millis), Some(5));
        assert_eq!(phone.messages.len(), 2);
        answer(&mut phone, PhoneAsk::RemoveContact("+998901234567".to_owned()), 5);
        assert_eq!(phone.contacts, []);
        assert!(place("91,0").is_none() && place("x").is_none());
        fs::write(&path, r#"{"friends": []}"#).unwrap();
        assert!(read(Some(&path), None).is_err());
    }
}
