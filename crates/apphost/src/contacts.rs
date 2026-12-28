//! The phone's contacts, as an app whose manifest needs `contacts` sees
//! them: a name for a number, and all else the phone keeps of a person,
//! their picture too; the numbers the person blocked; and their parents,
//! as Settings has them. What an app saves is so in its own view at once,
//! and the phone's to keep after the app's update.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use image::codecs::jpeg::JpegEncoder;
use render::Bitmap;

use crate::bindings::bek::phone::contacts as wit;
use crate::calls::{PhoneAsk, is_number};
use crate::files::{decoded, read_whole};
use crate::phone::cut;
use crate::state::AppState;
use crate::system::{ToneKind, tones};

/// The longest name (another's is not taken; a whole one, and an address,
/// are cut), the longest tone's name, and the most contacts.
const MAX_NAME: usize = 100;
const MAX_WORDS: usize = 254;
const MAX_TONE: usize = 32;
const MAX_CONTACTS: usize = 10_000;
/// The largest picture taken, how many pixels a side one is kept at, and
/// how good.
const MAX_PICTURE: usize = 1 << 20;
const PICTURE_SIDE: u32 = 512;
const PICTURE_QUALITY: u8 = 85;
/// The most pixels the pictures of people may hold in one app.
const MAX_PIXELS: u64 = 24 << 20;

/// Who a contact is to the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kin {
    #[default]
    None,
    Family,
    Friend,
    Classmate,
    Teacher,
}

/// A contact's picture as the phone keeps it: a JPEG, at most 512 pixels a
/// side.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    data: Arc<[u8]>,
    number: u32,
}

impl Picture {
    /// The picture kept as `data`.
    #[must_use]
    pub fn new(data: impl Into<Arc<[u8]>>) -> Self {
        let data = data.into();
        // FNV: another picture has another number; 0 is none's.
        let sum = |sum: u32, byte: &u8| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193);
        let number = data.iter().fold(0x811c_9dc5, sum).max(1);
        Self { data, number }
    }

    /// What the phone keeps of it.
    #[must_use]
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The picture, fitted within `max` pixels a side.
    #[must_use]
    pub fn bitmap(&self, max: u32) -> Option<Bitmap> {
        let rgba = decoded(self.data.to_vec(), max)?.into_rgba8();
        let (width, height) = rgba.dimensions();
        Bitmap::from_rgba(width, height, rgba.into_raw())
    }

    /// `data`, a PNG or a JPEG, as the phone keeps one; none when it is
    /// neither, or too large.
    #[must_use]
    pub fn of(data: Vec<u8>) -> Option<Self> {
        if data.len() > MAX_PICTURE {
            return None;
        }
        Self::fitted(data)
    }

    /// `data`, however large, as the phone keeps a picture.
    fn fitted(data: Vec<u8>) -> Option<Self> {
        let picture = decoded(data, PICTURE_SIDE)?.into_rgb8();
        let mut kept = Cursor::new(Vec::new());
        let encoder = JpegEncoder::new_with_quality(&mut kept, PICTURE_QUALITY);
        picture.write_with_encoder(encoder).ok()?;
        Some(Self::new(kept.into_inner()))
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(to, "Picture({} bytes)", self.data.len())
    }
}

/// A contact: a name for a number, and what else the phone keeps of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContactRecord {
    pub name: String,
    pub number: String,
    /// Their whole name, when `name` is what the person calls them.
    pub full_name: String,
    pub email: String,
    pub kin: Kin,
    pub favourite: bool,
    /// Whether they are one of the emergency contacts.
    pub emergency: bool,
    /// The tone their call rings with; empty for the phone's.
    pub ringtone: String,
    pub picture: Option<Picture>,
}

/// One of the person's parents, as Settings has them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParentRecord {
    pub name: String,
    pub number: String,
}

/// The pictures of people an app was given: by the number and the size
/// asked, which picture it is, and its handle.
#[derive(Default)]
pub struct Faces {
    given: HashMap<(String, u32), (u32, u32)>,
}

impl From<wit::Kin> for Kin {
    fn from(kin: wit::Kin) -> Self {
        match kin {
            wit::Kin::None => Kin::None,
            wit::Kin::Family => Kin::Family,
            wit::Kin::Friend => Kin::Friend,
            wit::Kin::Classmate => Kin::Classmate,
            wit::Kin::Teacher => Kin::Teacher,
        }
    }
}

impl From<Kin> for wit::Kin {
    fn from(kin: Kin) -> Self {
        match kin {
            Kin::None => wit::Kin::None,
            Kin::Family => wit::Kin::Family,
            Kin::Friend => wit::Kin::Friend,
            Kin::Classmate => wit::Kin::Classmate,
            Kin::Teacher => wit::Kin::Teacher,
        }
    }
}

impl From<ContactRecord> for wit::Card {
    fn from(contact: ContactRecord) -> Self {
        wit::Card {
            name: contact.name,
            number: contact.number,
            full_name: contact.full_name,
            email: contact.email,
            kin: contact.kin.into(),
            favourite: contact.favourite,
            emergency: contact.emergency,
            ringtone: contact.ringtone,
            picture: contact.picture.map_or(0, |picture| picture.number),
        }
    }
}

impl AppState {
    /// The phone's contacts in order of their names; none for an app that
    /// may not see them.
    fn in_order(&self) -> Vec<ContactRecord> {
        if !self.may("contacts") {
            return Vec::new();
        }
        let mut listed = self.phone.contacts.clone();
        listed.sort_by_key(|contact| contact.name.to_lowercase());
        listed
    }

    /// The contact of `number`, for an app that may see it.
    fn contact(&mut self, number: &str) -> Option<&mut ContactRecord> {
        if !self.may("contacts") {
            return None;
        }
        self.phone.contacts.iter_mut().find(|kept| kept.number == number)
    }

    /// `contact` kept, in the place of its number's: in the app's view, and
    /// asked of the phone.
    fn keep_contact(&mut self, contact: ContactRecord) {
        let said = !contact.name.is_empty() && contact.name.len() <= MAX_NAME;
        if !self.may("contacts") || !is_number(&contact.number) || !said {
            return;
        }
        let room = self.phone.contacts.len() < MAX_CONTACTS;
        match self.phone.contacts.iter_mut().find(|kept| kept.number == contact.number) {
            Some(kept) => kept.clone_from(&contact),
            None if room => self.phone.contacts.push(contact.clone()),
            None => return,
        }
        self.ask_phone(PhoneAsk::SaveContact(contact));
    }

    /// The picture `card` is saved with: its contact's; or, of a new
    /// number's, that of the contact it was.
    fn picture_of(&mut self, card: &wit::Card) -> Option<Picture> {
        if let Some(kept) = self.contact(&card.number) {
            return kept.picture.clone();
        }
        let mut pictures = self.phone.contacts.iter().filter_map(|kept| kept.picture.as_ref());
        pictures.find(|picture| picture.number == card.picture).cloned()
    }

    /// `picture` kept as `number`'s contact's, or none; whether there is
    /// one.
    fn keep_picture(&mut self, number: String, picture: Option<Picture>) -> bool {
        let Some(contact) = self.contact(&number) else {
            return false;
        };
        contact.picture.clone_from(&picture);
        self.ask_phone(PhoneAsk::SetPicture { number, picture });
        true
    }

    /// The handle of `number`'s picture fitted within `max` pixels a side:
    /// the one it was given before, with another picture under it if theirs
    /// is another now.
    fn face(&mut self, number: &str, max: u32) -> Option<u32> {
        let picture = self.contact(number)?.picture.clone()?;
        let key = (number.to_owned(), max.clamp(1, PICTURE_SIDE));
        let given = self.faces.given.get(&key).copied();
        let shown = |handle| self.images.get(handle).is_some();
        let same = given.filter(|(which, handle)| *which == picture.number && shown(*handle));
        if let Some((_, handle)) = same {
            return Some(handle);
        }
        let bitmap = picture.bitmap(key.1)?;
        let handle = match given {
            Some((_, handle)) if self.images.replace(handle, bitmap.clone()) => handle,
            _ if self.images.pixels() > MAX_PIXELS => return None,
            _ => self.images.insert(bitmap),
        };
        self.faces.given.insert(key, (picture.number, handle));
        Some(handle)
    }
}

impl wit::Host for AppState {
    fn list(&mut self) -> wasmtime::Result<Vec<wit::Contact>> {
        let listed = self.in_order().into_iter();
        Ok(listed.map(|kept| wit::Contact { name: kept.name, number: kept.number }).collect())
    }

    fn save(&mut self, name: String, number: String) -> wasmtime::Result<()> {
        let name = name.trim().to_owned();
        let kept = self.contact(&number).cloned();
        self.keep_contact(ContactRecord { name, number, ..kept.unwrap_or_default() });
        Ok(())
    }

    fn remove(&mut self, number: String) -> wasmtime::Result<()> {
        if self.contact(&number).is_some() {
            self.phone.contacts.retain(|kept| kept.number != number);
            self.ask_phone(PhoneAsk::RemoveContact(number));
        }
        Ok(())
    }

    fn cards(&mut self) -> wasmtime::Result<Vec<wit::Card>> {
        Ok(self.in_order().into_iter().map(wit::Card::from).collect())
    }

    fn save_card(&mut self, card: wit::Card) -> wasmtime::Result<()> {
        let trimmed = |text: String, max| cut(text.trim().to_owned(), max);
        let picture = self.picture_of(&card);
        self.keep_contact(ContactRecord {
            name: trimmed(card.name, MAX_NAME),
            number: card.number,
            full_name: trimmed(card.full_name, MAX_NAME),
            email: trimmed(card.email, MAX_WORDS),
            kin: card.kin.into(),
            favourite: card.favourite,
            emergency: card.emergency,
            ringtone: trimmed(card.ringtone, MAX_TONE),
            picture,
        });
        Ok(())
    }

    fn picture(&mut self, number: String, max: u32) -> wasmtime::Result<Option<u32>> {
        Ok(self.face(&number, max))
    }

    fn set_picture(&mut self, number: String, data: Option<Vec<u8>>) -> wasmtime::Result<bool> {
        let picture = match data.map(Picture::of) {
            Some(None) => return Ok(false),
            Some(picture) => picture,
            None => None,
        };
        Ok(self.keep_picture(number, picture))
    }

    fn set_picture_from(&mut self, number: String, path: String) -> wasmtime::Result<bool> {
        let file = self.shared_at(&path).filter(|_| self.may("contacts"));
        let picture = file.and_then(|file| read_whole(&file)).and_then(Picture::fitted);
        Ok(picture.is_some() && self.keep_picture(number, picture))
    }

    fn try_ringtone(&mut self, name: String) -> wasmtime::Result<()> {
        if self.may("contacts") && tones(ToneKind::Ringtone).contains(&name.as_str()) {
            self.ask_phone(PhoneAsk::TryRingtone(name));
        }
        Ok(())
    }

    fn blocked(&mut self) -> wasmtime::Result<Vec<String>> {
        Ok(if self.may("contacts") { self.phone.blocked.clone() } else { Vec::new() })
    }

    fn block(&mut self, number: String, on: bool) -> wasmtime::Result<()> {
        if self.may("contacts") && is_number(&number) {
            self.phone.blocked.retain(|kept| *kept != number);
            if on {
                self.phone.blocked.push(number.clone());
            }
            self.ask_phone(PhoneAsk::Block { number, on });
        }
        Ok(())
    }

    fn parents(&mut self) -> wasmtime::Result<Vec<wit::Parent>> {
        if !self.may("contacts") {
            return Ok(Vec::new());
        }
        let parents = self.phone.parents.iter().cloned();
        Ok(parents.map(|ParentRecord { name, number }| wit::Parent { name, number }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::tests::state;

    fn names(state: &mut AppState) -> Vec<String> {
        let listed = wit::Host::list(state).unwrap();
        listed.into_iter().map(|contact| format!("{} {}", contact.name, contact.number)).collect()
    }

    fn save(app: &mut AppState, name: &str, number: &str) {
        wit::Host::save(app, name.to_owned(), number.to_owned()).unwrap();
    }

    fn mother() -> wit::Card {
        wit::Card {
            name: " Onam ".to_owned(),
            number: "+998901111111".to_owned(),
            full_name: "Dilnoza Karimova".to_owned(),
            email: "dilnoza@example.com".to_owned(),
            kin: wit::Kin::Family,
            favourite: true,
            emergency: true,
            ringtone: "dawn".to_owned(),
            picture: 9,
        }
    }

    /// A picture of one colour, as a camera would give it: a PNG.
    fn png(width: u32, height: u32, shade: u8) -> Vec<u8> {
        let mut data = Cursor::new(Vec::new());
        let pixels = image::RgbaImage::from_pixel(width, height, image::Rgba([shade; 4]));
        pixels.write_to(&mut data, image::ImageFormat::Png).unwrap();
        data.into_inner()
    }

    #[test]
    fn contacts_are_saved_renamed_and_removed_and_asked_of_the_phone() {
        let mut app = state(&["contacts"]);
        save(&mut app, "Zarina", "+998901111111");
        save(&mut app, "aziz", "+998902222222");
        save(&mut app, "Nobody", "not a number");
        assert_eq!(names(&mut app), ["aziz +998902222222", "Zarina +998901111111"]);
        save(&mut app, " Aziz ", "+998902222222");
        wit::Host::remove(&mut app, "+998901111111".to_owned()).unwrap();
        assert_eq!(names(&mut app), ["Aziz +998902222222"]);
        let asked = std::mem::take(&mut app.requests.phone);
        assert_eq!(asked.len(), 4, "{asked:?}");
        assert_eq!(asked[3], PhoneAsk::RemoveContact("+998901111111".to_owned()));
        let mut stranger = state(&[]);
        save(&mut stranger, "Zarina", "+998901111111");
        assert!(names(&mut stranger).is_empty() && stranger.requests.phone.is_empty());
    }

    #[test]
    fn a_card_keeps_all_that_is_said_and_a_new_name_only_the_name() {
        let mut app = state(&["contacts"]);
        let long = wit::Card { full_name: "a".repeat(300), ..mother() };
        wit::Host::save_card(&mut app, long).unwrap();
        save(&mut app, "Mum", "+998901111111");
        let card = &wit::Host::cards(&mut app).unwrap()[0];
        assert_eq!((card.name.as_str(), card.full_name.len()), ("Mum", MAX_NAME));
        assert_eq!((card.kin, card.favourite, card.emergency), (wit::Kin::Family, true, true));
        assert_eq!(
            (card.ringtone.as_str(), card.picture),
            ("dawn", 0),
            "a picture is not saved so"
        );
        let PhoneAsk::SaveContact(asked) = &app.requests.phone[1] else {
            panic!("the phone is asked: {:?}", app.requests.phone);
        };
        assert_eq!((asked.name.as_str(), asked.kin), ("Mum", Kin::Family), "all of them");
    }

    #[test]
    fn a_picture_is_kept_small_and_shown_by_one_handle_whatever_it_is() {
        let mut app = state(&["contacts"]);
        let number = "+998901111111".to_owned();
        assert!(!wit::Host::set_picture(&mut app, number.clone(), Some(png(4, 4, 9))).unwrap());
        wit::Host::save_card(&mut app, mother()).unwrap();
        let none = wit::Host::set_picture(&mut app, number.clone(), Some(vec![1, 2, 3]));
        assert!(!none.unwrap(), "no picture is one");
        let set = wit::Host::set_picture(&mut app, number.clone(), Some(png(1024, 512, 200)));
        assert!(set.unwrap());
        let shown = wit::Host::picture(&mut app, number.clone(), 4096).unwrap().unwrap();
        assert_eq!(app.images.size(shown), Some((512.0, 256.0)));
        let small = wit::Host::picture(&mut app, number.clone(), 64).unwrap().unwrap();
        assert_eq!(app.images.size(small), Some((64.0, 32.0)));
        let first = wit::Host::cards(&mut app).unwrap()[0].picture;
        wit::Host::set_picture(&mut app, number.clone(), Some(png(100, 100, 20))).unwrap();
        assert_ne!(wit::Host::cards(&mut app).unwrap()[0].picture, first);
        assert_eq!(wit::Host::picture(&mut app, number.clone(), 4096).unwrap(), Some(shown));
        assert_eq!(app.images.size(shown), Some((100.0, 100.0)));
        assert!(wit::Host::set_picture(&mut app, number.clone(), None).unwrap());
        assert_eq!(wit::Host::picture(&mut app, number, 64).unwrap(), None);
    }

    #[test]
    fn a_picture_of_the_shared_files_is_taken_however_large_by_an_app_that_may() {
        let folder = std::env::temp_dir().join(format!("bek-people-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("Pictures")).unwrap();
        std::fs::write(folder.join("Pictures/a.png"), png(1600, 1200, 7)).unwrap();
        let from = |needs: &[&str], path: &str| {
            let mut app = state(needs);
            app.shared = crate::files::Shared::new(Some(folder.clone()));
            wit::Host::save_card(&mut app, mother()).unwrap();
            let number = "+998901111111".to_owned();
            wit::Host::set_picture_from(&mut app, number, path.to_owned()).unwrap()
        };
        assert!(from(&["contacts", "files"], "Pictures/a.png"));
        assert!(!from(&["contacts", "files"], "Pictures/none.png"));
        assert!(!from(&["contacts"], "Pictures/a.png"));
    }

    #[test]
    fn a_contact_whose_number_changes_keeps_the_picture() {
        let mut app = state(&["contacts"]);
        wit::Host::save_card(&mut app, mother()).unwrap();
        let old = mother().number;
        assert!(wit::Host::set_picture(&mut app, old.clone(), Some(png(9, 9, 3))).unwrap());
        let mut card = wit::Host::cards(&mut app).unwrap().remove(0);
        let picture = card.picture;
        "+998902222222".clone_into(&mut card.number);
        wit::Host::save_card(&mut app, card).unwrap();
        wit::Host::remove(&mut app, old).unwrap();
        let cards = wit::Host::cards(&mut app).unwrap();
        assert_eq!((cards.len(), cards[0].picture), (1, picture));
        assert_ne!(picture, 0);
    }

    #[test]
    fn a_ringtone_the_phone_has_is_heard_by_an_app_that_may() {
        let heard = |needs: &[&str], name: &str| {
            let mut app = state(needs);
            wit::Host::try_ringtone(&mut app, name.to_owned()).unwrap();
            app.requests.phone.len()
        };
        assert_eq!(heard(&["contacts"], "caravan") + heard(&["contacts"], "none"), 2);
        assert_eq!(heard(&["contacts"], "no such") + heard(&[], "caravan"), 0);
    }

    #[test]
    fn numbers_are_blocked_once_and_let_through_again() {
        let mut app = state(&["contacts"]);
        let mut block = |number: &str, on| {
            wit::Host::block(&mut app, number.to_owned(), on).unwrap();
            wit::Host::blocked(&mut app).unwrap()
        };
        assert_eq!(block("+998935551234", true), ["+998935551234"]);
        assert_eq!(block("+998935551234", true), ["+998935551234"]);
        assert_eq!(block("nobody", true), ["+998935551234"]);
        assert_eq!(block("+998935551234", false), Vec::<String>::new());
        assert_eq!(app.requests.phone.len(), 3);
        let mut stranger = state(&["telephony"]);
        stranger.phone.parents = vec![ParentRecord::default()];
        wit::Host::block(&mut stranger, "103".to_owned(), true).unwrap();
        assert_eq!(stranger.requests.phone, []);
        assert_eq!(wit::Host::parents(&mut stranger).unwrap().len(), 0);
    }
}
