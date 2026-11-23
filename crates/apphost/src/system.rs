//! The phone's own settings as its Settings app sees them (`system`): read
//! from what the phone gave the app, checked and changed there when the
//! app sets one, for the phone to take after the app's update.

use crate::bindings::bek::phone::system::{self, Host, Setting};

/// How fast the phone's animations run (Settings, Animation speed).
pub use crate::bindings::bek::phone::system::AnimationSpeed;
use crate::state::AppState;

/// The languages the phone speaks.
const LANGUAGES: [&str; 3] = ["en", "uz", "ru"];
/// The longest a time zone's name may be (IANA's longest are about 30).
const MAX_ZONE: usize = 64;

/// The phone's settings, as the phone gives them to an app and takes them
/// back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct System {
    pub dark: bool,
    /// In percent, 10 to 100.
    pub brightness: u8,
    /// In percent, 0 to 100.
    pub volume: u8,
    pub animation_speed: AnimationSpeed,
    /// Do Not Disturb.
    pub quiet: bool,
    /// `en`, `uz` or `ru`.
    pub language: String,
    /// As IANA names it: `Asia/Tashkent`.
    pub time_zone: String,
    pub has_pin: bool,
    /// What the phone is, a line each: a name and a value.
    pub about: Vec<(String, String)>,
    /// The Wi-Fi networks heard, the strongest first, and what the Wi-Fi
    /// is doing, in words.
    pub wifi_networks: Vec<WifiNetwork>,
    pub wifi_status: String,
    /// The newer system's version the repository has, if it has one, and
    /// what its update is doing, in words.
    pub system_update: Option<String>,
    pub system_update_status: String,
}

/// A Wi-Fi network the phone's radio hears.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiNetwork {
    pub name: String,
    pub secured: bool,
    /// 0 to 4 bars.
    pub strength: u8,
    pub connected: bool,
}

/// What Settings asked of the phone: of its Wi-Fi, of its system's
/// updates, and a factory reset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemAsk {
    WifiScan,
    /// The network named joined with its passphrase, empty for an open one.
    WifiJoin {
        name: String,
        passphrase: String,
    },
    /// The network named forgotten.
    WifiForget(String),
    CheckUpdate,
    InstallUpdate,
    FactoryReset,
}

/// The most asks an app may leave untaken, and the longest name and
/// passphrase in one (Wi-Fi's own bounds: 32 and 63 bytes).
const MAX_ASKS: usize = 8;
const MAX_NAME: usize = 32;
const MAX_PASSPHRASE: usize = 63;

impl Default for System {
    fn default() -> Self {
        Self {
            dark: false,
            brightness: 100,
            volume: 60,
            animation_speed: AnimationSpeed::Normal,
            quiet: false,
            language: "en".to_owned(),
            time_zone: "Asia/Tashkent".to_owned(),
            has_pin: false,
            about: Vec::new(),
            wifi_networks: Vec::new(),
            wifi_status: String::new(),
            system_update: None,
            system_update_status: String::new(),
        }
    }
}

impl System {
    /// A setting as text.
    #[must_use]
    pub fn get(&self, which: Setting) -> String {
        match which {
            Setting::Dark => self.dark.to_string(),
            Setting::Brightness => self.brightness.to_string(),
            Setting::Volume => self.volume.to_string(),
            Setting::Quiet => self.quiet.to_string(),
            Setting::Language => self.language.clone(),
            Setting::TimeZone => self.time_zone.clone(),
        }
    }

    /// A setting changed to `value`; why not, in words, when it is not one
    /// the setting takes.
    ///
    /// # Errors
    ///
    /// When `value` is not one the setting takes.
    pub fn set(&mut self, which: Setting, value: &str) -> Result<(), String> {
        match which {
            Setting::Dark => self.dark = flag(value)?,
            Setting::Quiet => self.quiet = flag(value)?,
            Setting::Brightness => self.brightness = percent(value, 10)?,
            Setting::Volume => self.volume = percent(value, 0)?,
            Setting::Language if LANGUAGES.contains(&value) => value.clone_into(&mut self.language),
            Setting::Language => return Err(format!("{value:?} is not one of {LANGUAGES:?}")),
            Setting::TimeZone if is_zone(value) => value.clone_into(&mut self.time_zone),
            Setting::TimeZone => return Err(format!("{value:?} is not a time zone's name")),
        }
        Ok(())
    }
}

fn flag(value: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("{value:?} is not true or false")),
    }
}

fn percent(value: &str, least: u8) -> Result<u8, String> {
    value
        .parse::<u8>()
        .ok()
        .filter(|percent| (least..=100).contains(percent))
        .ok_or_else(|| format!("{value:?} is not a percent from {least} to 100"))
}

/// Whether `value` reads as an IANA zone's name: `Area/Place`, letters,
/// digits and `_+-`. The phone checks it is one when it takes it.
fn is_zone(value: &str) -> bool {
    value.len() <= MAX_ZONE
        && !value.is_empty()
        && value.split('/').all(|part| {
            !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b))
        })
}

impl Host for AppState {
    fn get(&mut self, which: Setting) -> wasmtime::Result<String> {
        Ok(self.context.system.get(which))
    }

    fn set(&mut self, which: Setting, value: String) -> wasmtime::Result<Result<(), String>> {
        if !self.may("system") {
            return Ok(Err(NOT_SYSTEM.to_owned()));
        }
        let set = self.context.system.set(which, &value);
        self.requests.system_changed |= set.is_ok();
        Ok(set)
    }

    fn get_animation_speed(&mut self) -> wasmtime::Result<AnimationSpeed> {
        Ok(self.context.system.animation_speed)
    }

    fn set_animation_speed(&mut self, speed: AnimationSpeed) -> wasmtime::Result<()> {
        if self.may("system") {
            self.context.system.animation_speed = speed;
            self.requests.system_changed = true;
        }
        Ok(())
    }

    fn has_pin(&mut self) -> wasmtime::Result<bool> {
        Ok(self.context.system.has_pin)
    }

    fn change_pin(&mut self) -> wasmtime::Result<()> {
        if self.may("system") {
            self.requests.change_pin = true;
        }
        Ok(())
    }

    fn about(&mut self) -> wasmtime::Result<Vec<(String, String)>> {
        Ok(self.context.system.about.clone())
    }

    fn wifi_networks(&mut self) -> wasmtime::Result<Vec<system::WifiNetwork>> {
        let networks = self.context.system.wifi_networks.iter().cloned();
        Ok(networks
            .map(|WifiNetwork { name, secured, strength, connected }| system::WifiNetwork {
                name,
                secured,
                strength,
                connected,
            })
            .collect())
    }

    fn wifi_status(&mut self) -> wasmtime::Result<String> {
        Ok(self.context.system.wifi_status.clone())
    }

    fn wifi_scan(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::WifiScan);
        Ok(())
    }

    fn system_update(&mut self) -> wasmtime::Result<Option<String>> {
        Ok(self.context.system.system_update.clone())
    }

    fn system_update_status(&mut self) -> wasmtime::Result<String> {
        Ok(self.context.system.system_update_status.clone())
    }

    fn check_system_update(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::CheckUpdate);
        Ok(())
    }

    fn install_system_update(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::InstallUpdate);
        Ok(())
    }

    fn factory_reset(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::FactoryReset);
        Ok(())
    }

    fn wifi_forget(&mut self, name: String) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME {
            self.ask_system(SystemAsk::WifiForget(name));
        }
        Ok(())
    }

    fn wifi_join(&mut self, name: String, passphrase: String) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME && passphrase.len() <= MAX_PASSPHRASE {
            self.ask_system(SystemAsk::WifiJoin { name, passphrase });
        }
        Ok(())
    }
}

impl AppState {
    fn ask_system(&mut self, ask: SystemAsk) {
        if self.may("system") && self.requests.system.len() < MAX_ASKS {
            self.requests.system.push(ask);
        }
    }
}

/// What an app that may not change the phone's settings is told.
const NOT_SYSTEM: &str = "the app's manifest does not need system";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_takes_only_its_values() {
        let mut system = System::default();
        assert!(system.set(Setting::Dark, "true").is_ok());
        assert_eq!(system.get(Setting::Dark), "true");
        assert!(system.set(Setting::Dark, "yes").is_err());
        assert!(system.set(Setting::Brightness, "5").is_err());
        assert!(system.set(Setting::Volume, "0").is_ok());
        assert!(system.set(Setting::Volume, "101").is_err());
        assert!(system.set(Setting::Language, "uz").is_ok());
        assert!(system.set(Setting::Language, "de").is_err());
    }

    #[test]
    fn a_time_zone_reads_as_iana_names_one() {
        let mut system = System::default();
        assert!(system.set(Setting::TimeZone, "Europe/Moscow").is_ok());
        assert!(system.set(Setting::TimeZone, "America/Argentina/Buenos_Aires").is_ok());
        assert!(system.set(Setting::TimeZone, "Etc/GMT+5").is_ok());
        assert!(system.set(Setting::TimeZone, "../../etc").is_err());
        assert!(system.set(Setting::TimeZone, "").is_err());
        assert_eq!(system.get(Setting::TimeZone), "Etc/GMT+5");
    }
}
