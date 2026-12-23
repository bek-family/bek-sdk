//! How the person's phone looks, for its apps: small pictures of the lock
//! screen and the home screen as they are now, which Settings shows; and a
//! picture of the shared files a gallery offers for the wallpaper, which the
//! embedder shows in an editor of its own after the app's update.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use render::Bitmap;

use crate::bindings::bek::phone::wallpaper as wit;
use crate::state::AppState;
use crate::system::PhoneLook;

/// A small picture of a screen, the same one while the screen looks so.
#[derive(Clone)]
pub struct LookPicture(Arc<Bitmap>);

impl LookPicture {
    #[must_use]
    pub fn new(picture: Bitmap) -> Self {
        Self(Arc::new(picture))
    }
}

impl PartialEq for LookPicture {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for LookPicture {}

impl fmt::Debug for LookPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LookPicture({}x{})", self.0.width(), self.0.height())
    }
}

/// The lock screen and the home screen as they look now, once the phone has
/// drawn them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    pub lock: Option<LookPicture>,
    pub home: Option<LookPicture>,
}

/// An app's side of it: whether the device has a wallpaper to offer a
/// picture for, the picture offered, and what each of the app's pictures of
/// a look shows.
#[derive(Debug, Default)]
pub struct Offers {
    pub offered: bool,
    pub asked: Option<PathBuf>,
    shown: HashMap<u32, LookPicture>,
}

impl wit::Host for AppState {
    fn offered(&mut self) -> wasmtime::Result<bool> {
        Ok(self.wallpaper.offered)
    }

    fn offer(&mut self, path: String) -> wasmtime::Result<bool> {
        let may = self.wallpaper.offered && self.answering;
        let file = self.shared_at(&path).filter(|file| may && file.is_file());
        let there = file.is_some();
        self.wallpaper.asked = file.or(self.wallpaper.asked.take());
        Ok(there)
    }
}

impl AppState {
    /// `look` as it is now in the app's picture `into`, or in a new one: its
    /// number. One that shows it already is left as it is.
    pub(crate) fn show_look(&mut self, look: PhoneLook, into: u32) -> Option<u32> {
        let looks = &self.context.system.looks;
        let picture = match look {
            PhoneLook::Lock => looks.lock.clone(),
            PhoneLook::Home => looks.home.clone(),
        }?;
        let there = self.images.get(into).is_some();
        if there && self.wallpaper.shown.get(&into) == Some(&picture) {
            return Some(into);
        }
        let bitmap = Bitmap::clone(&picture.0);
        let number = if self.images.replace(into, bitmap.clone()) {
            into
        } else {
            self.images.insert(bitmap)
        };
        self.wallpaper.shown.insert(number, picture);
        Some(number)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::bindings::bek::phone::system;
    use crate::calls::tests::state;
    use crate::files::Shared;
    use crate::system::SystemAsk;

    fn picture(side: u32) -> LookPicture {
        let pixels = vec![255; (side * side * 4) as usize];
        LookPicture::new(Bitmap::from_rgba(side, side, pixels).expect("a picture"))
    }

    #[test]
    fn a_picture_is_offered_only_as_the_person_taps_and_only_a_shared_file() {
        let folder = std::env::temp_dir().join(format!("bek-wallpaper-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("hills.jpg"), b"a picture").unwrap();
        let offer = |app: &mut AppState, path: &str| {
            wit::Host::offer(app, path.to_owned()).unwrap().then(|| app.wallpaper.asked.take())
        };
        let mut app = state(&["files"]);
        app.shared = Shared::new(Some(folder.clone()));
        app.answering = true;
        assert_eq!(offer(&mut app, "hills.jpg"), None, "a device with no wallpaper");
        app.wallpaper.offered = true;
        assert!(wit::Host::offered(&mut app).unwrap());
        assert_eq!(offer(&mut app, "hills.jpg"), Some(Some(folder.join("hills.jpg"))));
        assert_eq!(offer(&mut app, "sea.jpg"), None, "none there");
        assert_eq!(offer(&mut app, "../hills.jpg"), None, "no shared file");
        app.answering = false;
        assert_eq!(offer(&mut app, "hills.jpg"), None, "from behind");
        let mut other = state(&[]);
        other.shared = Shared::new(Some(folder.clone()));
        (other.wallpaper.offered, other.answering) = (true, true);
        assert_eq!(offer(&mut other, "hills.jpg"), None, "its manifest needs no files");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_look_is_shown_in_one_picture_that_changes_only_with_it() {
        let mut app = state(&["system"]);
        let looks = [PhoneLook::Lock, PhoneLook::Home];
        assert!(
            looks.map(|look| system::Host::look_picture(&mut app, look, 0).unwrap()) == [None; 2]
        );
        assert_eq!(app.requests.system, [SystemAsk::DrawLooks], "asked for, once");
        app.context.system.looks.lock = Some(picture(2));
        let number = app.show_look(PhoneLook::Lock, 0).expect("a picture");
        let replaced = app.images.replaced();
        assert_eq!(app.show_look(PhoneLook::Lock, number), Some(number));
        assert_eq!(app.images.replaced(), replaced, "the same look: left as it is");
        app.context.system.looks.lock = Some(picture(3));
        assert_eq!(app.show_look(PhoneLook::Lock, number), Some(number));
        assert_eq!(app.images.size(number), Some((3.0, 3.0)));
        assert_eq!(app.show_look(PhoneLook::Home, 0), None);
    }
}
