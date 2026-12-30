//! The phone a Settings app previewed is on (`--system`): an invented one,
//! with its networks, its apps and its family, so that a page with
//! something on it can be looked at. `phone` is that phone; each other
//! word tells what is up with it: a wrong password, an update coming, a
//! parent here. What the app sets stays with the app, as on the phone;
//! what it asks for is only logged.

mod family;
mod things;

use apphost::{
    LookPicture, NewerSystem, System, UpdateNews, UpdateStage, VolteStanding, WifiDoing,
    WifiTrouble, WishAnswer,
};
use render::Bitmap;

use crate::store::Store;

/// The words `--system` takes, `phone` first: each may follow another.
pub const WORDS: [&str; 26] = [
    "phone",
    "wifi-off",
    "wifi-wrong",
    "wifi-open",
    "wifi-code",
    "update",
    "update-fetching",
    "update-paused",
    "update-ready",
    "update-failed",
    "own",
    "pin",
    "here",
    "waiting",
    "spent",
    "focused",
    "asleep",
    "app-asked",
    "app-allowed",
    "app-refused",
    "volte-registering",
    "volte-waiting",
    "volte-not-offered",
    "video",
    "video-registering",
    "video-not-offered",
];

/// The phone of which `words` are true, else as `system`, its apps' icons
/// those of `store`; none when it was not asked for.
///
/// # Errors
///
/// When a word is none of `WORDS`.
pub fn phone(
    system: System,
    words: &[String],
    store: Option<&Store>,
) -> Result<Option<System>, String> {
    if words.is_empty() {
        return Ok(None);
    }
    let mut phone = with(system, words)?;
    for app in &mut phone.apps {
        app.icon = store.and_then(|store| store.icon(&app.name)).map(Into::into);
    }
    grounds(&mut phone);
    Ok(Some(phone))
}

/// `system` as a phone of which `words` are true.
///
/// # Errors
///
/// When a word is none of `WORDS`.
pub fn with(mut system: System, words: &[String]) -> Result<System, String> {
    things::fill(&mut system);
    family::fill(&mut system.family);
    for word in words {
        be(&mut system, word)?;
    }
    Ok(system)
}

fn be(system: &mut System, word: &str) -> Result<(), String> {
    let family = &mut system.family;
    match word {
        "phone" => {}
        "wifi-off" => {
            system.switches.wifi = Some(false);
            system.wifi_doing = WifiDoing::Off;
            system.wifi_networks.clear();
            system.wifi_details = None;
        }
        "wifi-wrong" => {
            let neighbour = "Qoʻshni_24".to_owned();
            system.wifi_doing = WifiDoing::Failed(neighbour, WifiTrouble::WrongPassphrase);
            system.wifi_networks.iter_mut().for_each(|network| network.connected = false);
        }
        "wifi-open" => system.options.ask_open_wifi = true,
        "wifi-code" => system.wifi_code = Some("WIFI:T:WPA;S:Karvon_5G;P:misol-parol;;".to_owned()),
        "update" => system.newer_system = Some(newer(UpdateStage::Offered, 0)),
        "update-fetching" => system.newer_system = Some(newer(UpdateStage::Fetching, 65)),
        "update-paused" => system.newer_system = Some(newer(UpdateStage::Paused, 65)),
        "update-ready" => system.newer_system = Some(newer(UpdateStage::Ready, 100)),
        "update-failed" => system.newer_system = Some(newer(UpdateStage::Failed, 40)),
        "own" => *family = apphost::Family::default(),
        "pin" => family::set_pin(&mut family.household),
        "here" => {
            family::set_pin(&mut family.household);
            family.household.here = true;
        }
        "waiting" => family.wishes.retain(|wish| wish.answer == WishAnswer::Waiting),
        "spent" => family::spend(family, &mut system.wellbeing),
        "focused" => (family.focus.on, family.focus.left) = (true, 25),
        "asleep" => family.sleep.now = true,
        "app-asked" => family::wish_for_app(family, WishAnswer::Waiting),
        "app-allowed" => family::wish_for_app(family, WishAnswer::Allowed),
        "app-refused" => family::wish_for_app(family, WishAnswer::Refused),
        other => return call_so(system, other),
    }
    Ok(())
}

/// The same of a word on calls over 4G.
fn call_so(system: &mut System, word: &str) -> Result<(), String> {
    match word {
        "volte-registering" => call_over_4g(system, VolteStanding::Registering),
        "volte-waiting" => call_over_4g(system, VolteStanding::Waiting),
        "volte-not-offered" => call_over_4g(system, VolteStanding::NotOffered),
        "video" => call_with_pictures(system, VolteStanding::On),
        "video-registering" => call_with_pictures(system, VolteStanding::Registering),
        "video-not-offered" => call_with_pictures(system, VolteStanding::NotOffered),
        other => return Err(format!("no {other}: --system takes {}", WORDS.join(", "))),
    }
    Ok(())
}

/// Calls over 4G turned on, and how they stand.
fn call_over_4g(system: &mut System, standing: VolteStanding) {
    (system.switches.volte, system.volte) = (Some(true), standing);
}

/// Those with pictures turned on too, and how they stand.
fn call_with_pictures(system: &mut System, standing: VolteStanding) {
    call_over_4g(system, VolteStanding::On);
    (system.switches.video_calls, system.video_calls) = (Some(true), standing);
}

/// Wallpapers, each a colour going into another, and a look of both
/// screens.
fn grounds(system: &mut System) {
    let made = |(name, from, to): (&str, [u8; 3], [u8; 3])| {
        (name.to_owned(), shaded(from, to).map(LookPicture::new))
    };
    let looks = &mut system.looks;
    looks.grounds = [
        ("ribbons", [0x9E, 0xE9, 0xDB], [0x34, 0x5B, 0x9F]),
        ("dawn", [0xFF, 0xD0, 0xB0], [0xB0, 0x70, 0xA0]),
        ("lake", [0x70, 0xB0, 0xE0], [0x10, 0x50, 0x70]),
        ("forest", [0x90, 0xC0, 0x80], [0x20, 0x50, 0x40]),
        ("sand", [0xF0, 0xE0, 0xC0], [0xC0, 0xA0, 0x70]),
        ("night", [0x30, 0x30, 0x60], [0x08, 0x10, 0x20]),
    ]
    .map(made)
    .to_vec();
    (looks.lock_ground, looks.home_ground) = ("ribbons".to_owned(), "ribbons".to_owned());
    looks.lock = looks.grounds.first().and_then(|(_, picture)| picture.clone());
    looks.home.clone_from(&looks.lock);
}

/// A picture as high as a phone's screen, `from` at its top and `to` at its
/// foot.
fn shaded(from: [u8; 3], to: [u8; 3]) -> Option<Bitmap> {
    const SIZE: (u32, u32) = (135, 293);
    let mix = |down: u32, at: usize| {
        let (from, to) = (u32::from(from[at]), u32::from(to[at]));
        u8::try_from((from * (SIZE.1 - down) + to * down) / SIZE.1).unwrap_or(u8::MAX)
    };
    let row = |down| [mix(down, 0), mix(down, 1), mix(down, 2), u8::MAX].repeat(SIZE.0 as usize);
    Bitmap::from_rgba(SIZE.0, SIZE.1, (0..SIZE.1).flat_map(row).collect())
}

/// A newer system, `percent` of it here.
fn newer(stage: UpdateStage, percent: u64) -> NewerSystem {
    const SIZE: u64 = 37 << 20;
    let news = |icon: &str, title: &str, text: &str| UpdateNews {
        icon: icon.to_owned(),
        title: title.to_owned(),
        text: text.to_owned(),
    };
    NewerSystem {
        version: "1.2.0".to_owned(),
        size: SIZE,
        got: SIZE * percent / 100,
        stage,
        released: "2026-11-08".to_owned(),
        news: vec![
            news("battery_full", "Batareya uzoqroq yetadi", "Uyqudagi sarf kamaytirildi"),
            news("security", "Xavfsizlik tuzatishlari", "Wi-Fi va brauzer himoyasi yangilandi"),
            news("photo_camera", "Kamera tezroq ochiladi", "Qulf ekranidan bir soniyada"),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_is_taken_and_no_other() {
        for word in WORDS {
            assert!(with(System::default(), &[word.to_owned()]).is_ok(), "{word}");
        }
        assert!(with(System::default(), &["moon".to_owned()]).is_err());
    }

    #[test]
    fn a_phone_is_there_only_when_asked_for() {
        assert_eq!(phone(System::default(), &[], None), Ok(None));
        let asked = phone(System::default(), &["phone".to_owned()], None);
        assert!(asked.is_ok_and(|phone| phone.is_some_and(|phone| !phone.apps.is_empty())));
    }
}
