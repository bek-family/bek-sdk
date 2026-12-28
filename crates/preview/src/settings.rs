//! What the preview shows an app as: the page's size, the theme, the
//! language, the text's size, and whether time stands still.

use apphost::{Context, System};
use page::Viewport;
use render::Rect;
use serde::Serialize;

/// A phone's page: 402 pixels across, as bekOS's design is, on every phone, however many its screen
/// has, and as high as on a 20:9 one without the status bar and the
/// navigation bar.
pub const PHONE_PAGE: (u32, u32) = (402, 800);
/// The moment time stands still at, as on the phone in a test: 2026-11-10
/// 12:00 in Tashkent.
pub(crate) const FIXED_MILLIS: i64 = 1_794_294_000_000;
/// The phone's time zone until its Settings can change it, and its offset
/// in minutes east of UTC.
const TIME_ZONE: &str = "Asia/Tashkent";
pub(crate) const UTC_OFFSET: i32 = 5 * 60;
/// The longest side a page may have: a phone's screen is far smaller.
const MAX_SIDE: u32 = 4096;
/// The longest a language tag may be (BCP 47's longest practical ones).
const MAX_LOCALE: usize = 35;

/// How the app is shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub dark: bool,
    /// The phone's language and region, BCP 47: `uz-UZ`.
    pub locale: String,
    /// Time stands still at the phone's test moment, for screens that are
    /// the same each time.
    pub fixed_time: bool,
    /// The text's size, in percent of what the page's CSS says, as a
    /// phone's font size setting makes it: 100.
    pub text_size: u16,
    /// How many of the screen's pixels a pixel of the page is, in percent:
    /// 100; 300 on a phone's screen of 1080.
    pub density: u16,
}

impl Default for Settings {
    fn default() -> Self {
        let (width, height) = PHONE_PAGE;
        let locale = "en-US".to_owned();
        Self { width, height, dark: false, locale, fixed_time: false, text_size: 100, density: 100 }
    }
}

impl Settings {
    /// What the system tells the app.
    #[must_use]
    pub fn context(&self) -> Context {
        Context {
            locale: self.locale.clone(),
            time_zone: TIME_ZONE.to_owned(),
            utc_offset: UTC_OFFSET,
            fixed_millis: self.fixed_time.then_some(FIXED_MILLIS),
            catalog: Vec::new(),
            system: self.system(),
        }
    }

    /// The phone's settings as a Settings app previewed reads them: the
    /// preview's theme and language, the rest the phone's defaults.
    #[must_use]
    pub fn system(&self) -> System {
        let language = self.locale.split('-').next().unwrap_or("en").to_owned();
        let about = vec![("Model".to_owned(), "bek-preview".to_owned())];
        System { dark: self.dark, language, about, ..System::default() }
    }

    /// The picture's size: the page's, in the screen's pixels.
    #[must_use]
    pub fn screen(&self) -> (u32, u32) {
        let dense = |side: u32| (side * u32::from(self.density) / 100).max(1);
        (dense(self.width), dense(self.height))
    }

    /// Where the page is drawn: the whole picture the preview shows.
    #[must_use]
    pub fn viewport(&self) -> Viewport {
        let (width, height) = self.screen();
        let rect = Rect::new(0.0, 0.0, width as f32, height as f32);
        Viewport { scale: f32::from(self.density) / 100.0, ..Viewport::new(rect, self.dark) }
    }

    /// How much larger the page's text is drawn than its CSS says.
    #[must_use]
    pub fn text_scale(&self) -> f32 {
        f32::from(self.text_size) / 100.0
    }

    /// Whether the app must start again to see `next`: it is told its
    /// language and its clock as it starts, and its page is laid out anew
    /// for another size of text.
    #[must_use]
    pub fn restarts_for(&self, next: &Settings) -> bool {
        self.locale != next.locale
            || self.fixed_time != next.fixed_time
            || self.text_size != next.text_size
    }
}

/// A text size in percent, `115`: none for one out of 50 to 300.
#[must_use]
pub fn text_size(text: &str) -> Option<u16> {
    text.trim().trim_end_matches('%').parse().ok().filter(|size| (50..=300).contains(size))
}

/// A page's size, `402x800`: none for one that is not, or is too large.
#[must_use]
pub fn size(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.split_once(['x', '×'])?;
    let side = |text: &str| text.trim().parse().ok().filter(|side| (1..=MAX_SIDE).contains(side));
    Some((side(width)?, side(height)?))
}

/// Whether `text` can be a language tag: letters and digits in parts
/// joined by `-`.
#[must_use]
pub fn is_locale(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_LOCALE
        && text
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_a_width_by_a_height() {
        assert_eq!(size("360x716"), Some((360, 716)));
        assert_eq!(size("360×740"), Some((360, 740)));
        assert_eq!(size("0x10"), None);
        assert_eq!(size("100000x10"), None);
        assert_eq!(size("360"), None);
    }

    #[test]
    fn a_language_tag_is_letters_and_digits_joined_by_dashes() {
        assert!(is_locale("uz-UZ"));
        assert!(is_locale("en"));
        assert!(!is_locale("uz--UZ"));
        assert!(!is_locale("en US"));
        assert!(!is_locale(""));
    }

    #[test]
    fn the_language_and_the_clock_need_a_restart_and_the_theme_does_not() {
        let settings = Settings::default();
        let dark = Settings { dark: true, ..Settings::default() };
        let uzbek = Settings { locale: "uz-UZ".to_owned(), ..Settings::default() };
        assert!(!settings.restarts_for(&dark));
        assert!(settings.restarts_for(&uzbek));
    }

    #[test]
    fn fixed_time_is_the_phones_test_moment() {
        let settings = Settings { fixed_time: true, ..Settings::default() };
        assert_eq!(settings.context().fixed_millis, Some(FIXED_MILLIS));
        assert_eq!(Settings::default().context().fixed_millis, None);
    }
}
