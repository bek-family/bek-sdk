//! The phone's services the preview stands in for: its calls, messages and
//! contacts, read from a JSON file (`--phone`), and its place, given by
//! hand (`--place`). What an app asks of them happens in the preview's own
//! copy, and is logged: a dial says the number, a message sent is added to
//! the messages, a contact saved or removed is so. Of a contact all but the
//! name and the number may be left out, as may any of the lists; a picture
//! is the path of a file from the JSON's folder. How far a message sent is
//! (`progress`): `going`, `gone` (as it is when nothing is said),
//! `delivered`, or why it did not go: `airplane`, `no-network`, `refused`,
//! `unsure`, `undelivered`. Whether the phone calls with pictures (`video`):
//! `none` (as it is when nothing is said), `off`, `waiting`, `not-offered`,
//! `ready`.
//!
//! ```json
//! {
//!   "contacts": [{ "name": "Aziza", "number": "+998901234567",
//!                  "full_name": "Aziza Karimova", "email": "aziza@example.com",
//!                  "kin": "family", "favourite": true, "emergency": true,
//!                  "ringtone": "dawn", "picture": "aziza.jpg" }],
//!   "calls": [{ "number": "+998901234567", "incoming": true, "answered": false,
//!               "at_millis": 1794294000000, "seconds": 0, "pictured": true }],
//!   "messages": [{ "number": "+998901234567", "text": "Salom", "incoming": true,
//!                  "at_millis": 1794294000000 },
//!                { "number": "+998901234567", "text": "Kelaman", "progress": "delivered" }],
//!   "blocked": ["+998935551234"], "muted": ["+998935551122"],
//!   "unread": ["+998901234567"],
//!   "parents": [{ "name": "Onam", "number": "+998901111111" }],
//!   "guarded": true, "video": "ready"
//! }
//! ```

use std::fs;
use std::path::Path;

use apphost::{
    CallRecord, ContactRecord, Kin, MessageProgress, MessageRecord, ParentRecord, PhoneAsk,
    PhoneView, Picture, VideoStanding,
};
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
    #[serde(default)]
    blocked: Vec<String>,
    #[serde(default)]
    muted: Vec<String>,
    #[serde(default)]
    unread: Vec<String>,
    #[serde(default)]
    parents: Vec<Parent>,
    #[serde(default = "guarded")]
    guarded: bool,
    #[serde(default)]
    video: Video,
}

/// Whether the phone calls with pictures, as the file says it.
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Video {
    #[default]
    None,
    Off,
    Waiting,
    NotOffered,
    Ready,
}

impl From<Video> for VideoStanding {
    fn from(video: Video) -> Self {
        match video {
            Video::None => VideoStanding::None,
            Video::Off => VideoStanding::Off,
            Video::Waiting => VideoStanding::Waiting,
            Video::NotOffered => VideoStanding::NotOffered,
            Video::Ready => VideoStanding::Ready,
        }
    }
}

/// A stranger's links stay shut, as on a new phone.
const fn guarded() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contact {
    name: String,
    number: String,
    #[serde(default)]
    full_name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    kin: Relation,
    #[serde(default)]
    favourite: bool,
    #[serde(default)]
    emergency: bool,
    #[serde(default)]
    ringtone: String,
    picture: Option<String>,
}

impl Contact {
    /// The contact as the phone has it, its picture a file of `folder`.
    fn kept(self, folder: &Path) -> Result<ContactRecord, String> {
        Ok(ContactRecord {
            picture: self.picture.map(|name| picture(&folder.join(name))).transpose()?,
            name: self.name,
            number: self.number,
            full_name: self.full_name,
            email: self.email,
            kin: self.kin.into(),
            favourite: self.favourite,
            emergency: self.emergency,
            ringtone: self.ringtone,
        })
    }
}

/// Who a contact is, as the file says it.
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Relation {
    #[default]
    None,
    Family,
    Friend,
    Classmate,
    Teacher,
}

impl From<Relation> for Kin {
    fn from(relation: Relation) -> Self {
        match relation {
            Relation::None => Kin::None,
            Relation::Family => Kin::Family,
            Relation::Friend => Kin::Friend,
            Relation::Classmate => Kin::Classmate,
            Relation::Teacher => Kin::Teacher,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Parent {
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
    #[serde(default)]
    pictured: bool,
}

impl From<Call> for CallRecord {
    fn from(call: Call) -> Self {
        let Call { number, incoming, answered, at_millis, seconds, pictured } = call;
        Self { number, incoming, answered, at_millis, seconds, pictured }
    }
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
    progress: Option<String>,
}

impl Message {
    /// The message as the phone has it.
    fn kept(self) -> Result<MessageRecord, String> {
        let progress = match self.progress.as_deref() {
            None if self.incoming => MessageProgress::Came,
            None => MessageProgress::Gone,
            Some(word) => MessageProgress::of(word)
                .filter(|progress| (*progress == MessageProgress::Came) == self.incoming)
                .ok_or_else(|| format!("{word}: not how far such a message is"))?,
        };
        let Self { number, text, at_millis, .. } = self;
        Ok(MessageRecord { number, text, at_millis, progress })
    }
}

/// The picture in the file at `path`, as the phone keeps a contact's.
fn picture(path: &Path) -> Result<Picture, String> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Picture::of(bytes).ok_or_else(|| format!("{}: not a contact's picture", path.display()))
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
        return Ok(PhoneView { place, guarded: guarded(), ..PhoneView::default() });
    };
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let written: Written =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    let folder = path.parent().unwrap_or(Path::new(""));
    let contacts = written.contacts.into_iter().map(|contact| contact.kept(folder));
    let calls = written.calls.into_iter();
    let messages = written.messages.into_iter();
    let parents = written.parents.into_iter();
    Ok(PhoneView {
        contacts: contacts.collect::<Result<_, _>>()?,
        blocked: written.blocked,
        muted: written.muted,
        unread: written.unread,
        parents: parents.map(|Parent { name, number }| ParentRecord { name, number }).collect(),
        guarded: written.guarded,
        video: written.video.into(),
        calls: calls.map(Into::into).collect(),
        messages: messages.map(Message::kept).collect::<Result<_, _>>()?,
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
        PhoneAsk::DialWithPictures(number) => {
            format!("telephony: dial {number} with pictures (the preview calls no one)")
        }
        PhoneAsk::Remind(number) => format!("telephony: reminds of {number}"),
        PhoneAsk::ForgetCalls(number) => {
            phone.calls.retain(|call| call.number != number);
            format!("telephony: forgot the calls with {number}")
        }
        ask => answer_of_messages(phone, ask, now),
    }
}

/// The same, asked of the messages.
fn answer_of_messages(phone: &mut PhoneView, ask: PhoneAsk, now: i64) -> String {
    match ask {
        PhoneAsk::Send { number, text } => {
            let said = format!("messaging: sent {number}: {text}");
            let progress = MessageProgress::Gone;
            phone.messages.push(MessageRecord { number, text, at_millis: now, progress });
            said
        }
        PhoneAsk::SendAgain(message) => {
            if phone.send_again(&message, now)
                && let Some(sent) = phone.messages.last_mut()
            {
                sent.progress = MessageProgress::Gone;
            }
            format!("messaging: sent again {}: {}", message.number, message.text)
        }
        PhoneAsk::Reading(number) => {
            phone.unread.retain(|unread| *unread != number);
            format!("messaging: reading {number:?}")
        }
        PhoneAsk::Seen(number) => {
            phone.unread.retain(|unread| *unread != number);
            format!("messaging: seen {number}")
        }
        PhoneAsk::RemoveMessage(message) => {
            phone.forget_message(&message);
            format!("messaging: removed a message with {}", message.number)
        }
        PhoneAsk::ForgetMessages(number) => {
            phone.messages.retain(|message| message.number != number);
            phone.unread.retain(|unread| *unread != number);
            format!("messaging: forgot the messages with {number}")
        }
        PhoneAsk::Mute { number, on } => {
            turn(&mut phone.muted, &number, on);
            format!("messaging: muted {number}: {on}")
        }
        ask => answer_of_people(phone, ask),
    }
}

/// The same, asked of the contacts.
fn answer_of_people(phone: &mut PhoneView, ask: PhoneAsk) -> String {
    match ask {
        PhoneAsk::TryRingtone(name) => format!("contacts: the ringtone {name} heard"),
        PhoneAsk::SaveContact(contact) => save(phone, contact),
        PhoneAsk::RemoveContact(number) => {
            phone.contacts.retain(|kept| kept.number != number);
            format!("contacts: removed {number}")
        }
        PhoneAsk::SetPicture { number, picture } => set_picture(phone, &number, picture),
        PhoneAsk::Block { number, on } => {
            turn(&mut phone.blocked, &number, on);
            format!("contacts: blocked {number}: {on}")
        }
        _ => String::new(),
    }
}

/// `contact` kept: a new one, or its number's as it is now.
fn save(phone: &mut PhoneView, contact: ContactRecord) -> String {
    let said = format!("contacts: saved {} {}", contact.name, contact.number);
    match phone.contacts.iter_mut().find(|kept| kept.number == contact.number) {
        Some(kept) => *kept = contact,
        None => phone.contacts.push(contact),
    }
    said
}

/// `picture` kept as that of the contact of `number`.
fn set_picture(phone: &mut PhoneView, number: &str, picture: Option<Picture>) -> String {
    let said = format!("contacts: picture of {number}: {picture:?}");
    if let Some(kept) = phone.contacts.iter_mut().find(|kept| kept.number == number) {
        kept.picture = picture;
    }
    said
}

/// `number` among `numbers`, once, or not.
fn turn(numbers: &mut Vec<String>, number: &str, on: bool) {
    numbers.retain(|kept| kept != number);
    if on {
        numbers.push(number.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contact_is_read_with_all_the_file_says_of_them() {
        let folder = std::env::temp_dir().join(format!("bek-preview-cards-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("phone.json");
        let written = r#"{"contacts": [{"name": "Onam", "number": "+998901111111",
            "full_name": "Dilnoza Karimova", "kin": "family", "favourite": true}],
            "parents": [{"name": "Onam", "number": "+998901111111"}], "guarded": false}"#;
        fs::write(&path, written).unwrap();
        let phone = read(Some(&path), None).unwrap();
        let mother = &phone.contacts[0];
        assert_eq!((mother.kin, mother.favourite, mother.emergency), (Kin::Family, true, false));
        assert_eq!((phone.parents.len(), phone.guarded), (1, false));
        let without = r#"{"contacts": [{"name": "A", "number": "1", "picture": "none.jpg"}]}"#;
        fs::write(&path, without).unwrap();
        assert!(read(Some(&path), None).unwrap_err().contains("none.jpg"));
    }

    #[test]
    fn a_message_that_did_not_go_is_read_and_sent_again() {
        let path = std::env::temp_dir().join(format!("bek-preview-sent-{}", std::process::id()));
        let message = |progress| {
            format!(
                r#"{{"messages": [{{"number": "+1", "text": "Hi", "progress": "{progress}"}}]}}"#
            )
        };
        fs::write(&path, message("no-network")).unwrap();
        let mut phone = read(Some(&path), None).unwrap();
        let failed = phone.messages[0].clone();
        assert_eq!(failed.progress.word(), "no-network");
        answer(&mut phone, PhoneAsk::SendAgain(failed), 5);
        let sent = &phone.messages[0];
        assert_eq!((sent.progress, sent.at_millis), (MessageProgress::Gone, 5));
        for not_so in ["lost", "came"] {
            fs::write(&path, message(not_so)).unwrap();
            assert!(read(Some(&path), None).is_err(), "{not_so}");
        }
    }

    #[test]
    fn a_phone_calls_with_pictures_only_where_the_file_says_so() {
        let path = std::env::temp_dir().join(format!("bek-preview-video-{}", std::process::id()));
        fs::write(&path, r#"{"calls": [{"number": "+1", "pictured": true}, {"number": "+2"}]}"#)
            .unwrap();
        let phone = read(Some(&path), None).unwrap();
        assert_eq!(phone.video, VideoStanding::None);
        assert_eq!(phone.calls.iter().map(|call| call.pictured).collect::<Vec<_>>(), [true, false]);
        fs::write(&path, r#"{"video": "not-offered"}"#).unwrap();
        assert_eq!(read(Some(&path), None).unwrap().video, VideoStanding::NotOffered);
    }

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
        answer(&mut phone, PhoneAsk::ForgetMessages("+1".to_owned()), 5);
        assert_eq!(phone.messages.len(), 1);
        let block = |on| PhoneAsk::Block { number: "+1".to_owned(), on };
        answer(&mut phone, block(true), 5);
        answer(&mut phone, block(true), 5);
        assert_eq!(phone.blocked, ["+1"]);
        answer(&mut phone, block(false), 5);
        assert!(phone.blocked.is_empty() && phone.guarded);
        fs::write(&path, r#"{"friends": []}"#).unwrap();
        assert!(read(Some(&path), None).is_err());
    }
}
