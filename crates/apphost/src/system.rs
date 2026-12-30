//! The phone's own settings as its Settings app sees them (`system`): read
//! from what the phone gave the app, checked and changed there when the
//! app sets one, for the phone to take after the app's update.

use std::sync::Arc;

use crate::bindings::bek::phone::system::{self, Host, Setting};

/// How fast the phone's animations run (Settings, Animation speed).
pub use crate::bindings::bek::phone::system::AnimationSpeed;
/// How the screen is locked (Settings, Screen lock).
pub use crate::bindings::bek::phone::system::LockKind;
/// What of the phone the person may make look their own way.
pub use crate::bindings::bek::phone::system::Look as PhoneLook;
/// A switch of the phone's (Settings, the control center).
pub use crate::bindings::bek::phone::system::Switch;
pub use crate::bindings::bek::phone::system::VolteStanding;
/// How the phone asks for names (Private DNS), and how that goes.
pub use crate::bindings::bek::phone::system::{DnsMode, DnsStanding};
use crate::bluetooth::{BluetoothAsk, Devices};
use crate::emergency::{self, EmergencyContact, Medical};
use crate::family::{Family, FamilyAsk};
use crate::newer::NewerSystem;
use crate::radio::WifiDoing;
use crate::state::AppState;
use crate::vpn::{VpnAsk, Vpns};
use crate::wallpaper::Looks;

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
    pub screen_lock: LockKind,
    /// What the phone is, a line each: a name and a value.
    pub about: Vec<(String, String)>,
    /// The Wi-Fi networks heard, the strongest first, and what the Wi-Fi
    /// is doing, in words.
    pub wifi_networks: Vec<WifiNetwork>,
    pub wifi_status: String,
    /// The same for an app to say in its own words; whether the internet
    /// answers through it, none until it is known; and the code another
    /// phone joins the same network by, once the lock was given for it.
    pub wifi_doing: WifiDoing,
    pub wifi_online: Option<bool>,
    pub wifi_code: Option<String>,
    /// The newer system's version the repository has, if it has one, and
    /// what its update is doing, in words.
    pub system_update: Option<String>,
    pub system_update_status: String,
    pub newer_system: Option<NewerSystem>,
    /// The switches, each none on a phone without what it turns on.
    pub switches: Switches,
    /// The mobile network the phone is on, and its battery.
    pub mobile_network: Option<MobileNetwork>,
    /// How calls over 4G stand, while their switch is on.
    pub volte: VolteStanding,
    /// The same of those with pictures, once calls over 4G are there.
    pub video_calls: VolteStanding,
    /// The networks about, scanned for, and the one chosen by hand.
    pub network_choice: NetworkChoice,
    /// The phone's hotspot; none without Wi-Fi.
    pub hotspot: Option<Hotspot>,
    /// Its internet shared with the computer on its cable; none on a phone
    /// whose cable is a charger's only.
    pub tethering: Option<Tethering>,
    pub battery: Option<Battery>,
    /// How long the screen stays lit untouched, in seconds; 0 for ever.
    pub screen_timeout: u32,
    /// The rates the screen can show at, in hertz, the fastest first, and
    /// the one it shows at.
    pub refresh_rates: Vec<u32>,
    pub refresh_rate: u32,
    /// What wakes it beside its keys.
    pub wakers: Wakers,
    /// Battery saver, and the battery as it charges.
    pub power: Power,
    /// Sound & vibration's, the status bar's, the navigation's, the
    /// touch's, the keyboard's and the clock's settings.
    pub options: Options,
    /// The battery's health; none without a battery's gauge.
    pub battery_health: Option<BatteryHealth>,
    /// The phone's time, in its time zone, as the shell last told it.
    pub local_time: LocalTime,
    /// How the phone was used, for Digital Wellbeing.
    pub wellbeing: Wellbeing,
    /// The storage as it was measured last; none until it was.
    pub storage: Option<StorageUse>,
    /// The memory extension as it is used now; none while there is none.
    pub memory_use: Option<MemoryUse>,
    /// The apps on the phone, for Settings' Apps.
    pub apps: Vec<AppInfo>,
    /// The kinds they open for each other, and the one that opens each.
    pub default_apps: Vec<DefaultApp>,
    /// What is kept for an emergency.
    pub medical: Medical,
    pub emergency_contacts: Vec<EmergencyContact>,
    /// The Wi-Fi networks the phone keeps, and the one it is joined to, as
    /// it was looked at last.
    pub wifi_saved: Vec<WifiSaved>,
    pub wifi_details: Option<WifiDetails>,
    /// The headphones and speakers paired, and those heard.
    pub bluetooth: Devices,
    /// What went over mobile data and Wi-Fi, today and this month.
    pub data_usage: DataUsage,
    /// What each app sent and received this month, and each app's share of
    /// the battery since it was last full, the most first.
    pub app_data_usage: Vec<AppDataUsage>,
    pub app_battery_usage: Vec<AppBatteryUsage>,
    /// The access point set; none for the SIM's own.
    pub access_point: Option<AccessPoint>,
    /// How the phone asks for names.
    pub private_dns: PrivateDns,
    /// The person's own certificates.
    pub certificates: Certificates,
    /// The person's VPNs.
    pub vpns: Vpns,
    /// How the lock screen and the home screen look now.
    pub looks: Looks,
    /// How long each tone there is lasts, in milliseconds, by its kind and
    /// its name; and the one heard to be chosen, and how much of it was, in
    /// percent.
    pub tone_lengths: Arc<Vec<(ToneKind, String, u32)>>,
    pub tone_heard: Option<(String, u8)>,
    /// Screen time, sleep, focus, and the family.
    pub family: Family,
}

/// A Wi-Fi network the phone keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiSaved {
    pub name: String,
    pub secured: bool,
    pub auto_connect: bool,
    pub hidden: bool,
}

/// The Wi-Fi network the phone is joined to, as its radio has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiDetails {
    pub name: String,
    pub technology: String,
    pub frequency_mhz: u32,
    pub security: String,
    pub signal_dbm: i16,
    pub link_mbps: u32,
    pub address: String,
    pub hardware_address: String,
}

/// What went over mobile data and Wi-Fi, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DataUsage {
    pub mobile_today: u64,
    pub wifi_today: u64,
    pub mobile_month: u64,
    pub wifi_month: u64,
}

/// What an app sent and received this month, in bytes, over mobile data
/// and over Wi-Fi; the phone's own under an empty name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppDataUsage {
    pub name: String,
    pub mobile: u64,
    pub wifi: u64,
}

/// An app's share of what the battery gave since it was last full, in
/// hundredths of a percent; the phone's own under an empty name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppBatteryUsage {
    pub name: String,
    pub share: u16,
}

/// The status bar's battery (Notifications & status bar, Battery
/// indicator): no number, its percent in the icon, or after it.
pub const BATTERY_STYLES: [&str; 3] = ["graphical", "inside", "beside"];
/// How long a finger is held for a press and hold (Accessibility, Touch &
/// hold delay).
pub const HOLD_DELAYS: [&str; 3] = ["short", "medium", "long"];
/// The on-screen keyboard's layouts: Uzbek in Latin, in the new Latin
/// alphabet (ö, ğ, ş, ç) and in Cyrillic, Russian and English.
pub const KEYBOARDS: [&str; 5] = ["uz", "uz-new", "uz-cyrl", "ru", "en"];
/// The kinds of mobile network the modem may use: 4G and those before it,
/// 3G and 2G, or 2G only.
pub const NETWORK_MODES: [&str; 3] = ["4g", "3g", "2g"];
/// What the lock screen shows of notifications.
pub const LOCK_NOTIFICATIONS: [&str; 3] = ["all", "hidden", "none"];
/// How large apps' pages are drawn (Display, Display size).
pub const DISPLAY_SIZES: [&str; 4] = ["small", "default", "large", "largest"];
/// How large the memory extension may be, in gigabytes; 0 for none.
pub const MEMORY_EXTENSIONS: [u8; 4] = [0, 2, 3, 4];
/// How large apps' text may be drawn, in percent (Display, Text size).
pub const TEXT_SIZES: (u8, u8) = (80, 150);
/// How rich the screen's colours are (Display, Colour scheme).
pub const COLOUR_SCHEMES: [&str; 3] = ["original", "vivid", "saturated"];
/// The screen's white (Display, Colour scheme).
pub const COLOUR_TEMPERATURES: [&str; 3] = ["default", "warm", "cool"];
/// The tones a call, a notification and an alarm may come with, the
/// phone's own first; the last, no sound.
pub const RINGTONES: [&str; 8] =
    ["rise", "caravan", "brook", "lantern", "swing", "orchard", "starlight", "none"];
pub const NOTIFICATION_TONES: [&str; 8] =
    ["chime", "drop", "glass", "knock", "sparrow", "ripple", "echo", "none"];
pub const ALARM_TONES: [&str; 7] = ["beeps", "dawn", "bells", "pulse", "lark", "march", "none"];
/// What the power key pressed twice does.
pub const POWER_TWICE: [&str; 3] = ["none", "camera", "torch"];
/// Of which cards read the phone says that it read them: all, or those with
/// something on them for it.
pub const NFC_REMINDERS: [&str; 2] = ["all", "readable"];
/// How the person goes about the phone: by the buttons at the screen's foot,
/// or by swipes from its edges.
pub const NAVIGATIONS: [&str; 2] = ["buttons", "gestures"];
/// What a button at the screen's foot does when it is held.
pub const BUTTON_HOLDS: [&str; 7] =
    ["none", "last-app", "screenshot", "torch", "open-apps", "close-app", "screen-off"];
/// What a swipe up over the home screen opens, and what one down does.
pub const HOME_SWIPES_UP: [&str; 2] = ["none", "app-finder"];
pub const HOME_SWIPES_DOWN: [&str; 4] = ["none", "app-finder", "notifications", "control-centre"];
/// How many apps are across and down the home screen.
pub const HOME_LAYOUTS: [&str; 3] = ["4x5", "4x6", "5x6"];
/// How the open apps lie in Recents: in a row, or two beside each other and
/// the rest under them.
pub const RECENTS_LAYOUTS: [&str; 2] = ["horizontal", "vertical"];
/// What a shortcut of the lock screen's does: nothing, the torch turned,
/// or an app opened.
pub const LOCK_SHORTCUTS: [&str; 6] = ["none", "torch", "camera", "calculator", "clock", "notes"];
/// The hotspot's bands, in GHz; and what it does once it has spent what it
/// may: turned off, or the person told.
pub const HOTSPOT_BANDS: [&str; 2] = ["2.4", "5"];
pub const HOTSPOT_LIMIT_DOES: [&str; 2] = ["off", "tell"];
/// The most the hotspot may be let spend, in megabytes; and the most it may
/// be let take, 0 for any.
const HOTSPOT_LIMIT: u32 = 1_000_000;
const HOTSPOT_MOST: u8 = 6;
/// Whose calls ring in Do Not Disturb.
pub const QUIET_CALLS: [&str; 3] = ["none", "contacts", "everyone"];
/// What colour correction makes of the screen's colours (Accessibility).
pub const CORRECTION_MODES: [&str; 4] =
    ["deuteranomaly", "protanomaly", "tritanomaly", "grayscale"];
/// How long what goes by itself stays at the least (Accessibility, Time to
/// take action): as long as each does, or so many seconds.
pub const ACTION_TIMES: [&str; 5] = ["default", "10", "30", "60", "120"];
/// What colour the screen lights in as a notification comes (Accessibility,
/// Flash for notifications).
pub const FLASH_COLOURS: [&str; 6] = ["yellow", "orange", "red", "pink", "blue", "green"];
/// What both volume keys held turn on or off (Accessibility, Volume keys
/// shortcut).
pub const VOLUME_SHORTCUTS: [&str; 7] = [
    "none",
    "magnification",
    "colour-inversion",
    "colour-correction",
    "high-contrast-text",
    "one-handed",
    "screen-reader",
];
/// Whose calls come through.
pub const CALL_FILTERS: [&str; 2] = ["everyone", "contacts"];
/// What a tone of the person's own begins with: a song of the shared files,
/// `song:Music/morning.mp3`; and the longest its name may be.
const SONG: &str = "song:";
const MAX_SONG: usize = 300;
/// The slowest and the fastest the phone's voice speaks, in percent of its
/// own pace.
const SPEECH_RATES: (u8, u8) = (50, 250);
/// The most letters an app may have said at once.
const MOST_SAID: usize = 1000;
/// How an access point's name and password are given.
pub const AUTHS: [&str; 4] = ["none", "pap", "chap", "pap-chap"];
/// The longest an access point's fields may be.
const MAX_POINT: usize = 100;

/// The settings of Sound & vibration, of the status bar, of the
/// navigation bar and the home screen, of the touch, of the keyboard and of
/// the clock.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each is a switch of Settings'")]
pub struct Options {
    /// In percent, each.
    pub ring_volume: u8,
    pub notification_volume: u8,
    pub alarm_volume: u8,
    /// What the phone buzzes for, whether it does so muted too, and how
    /// strongly, in percent.
    pub vibrate_calls: bool,
    pub vibrate_notifications: bool,
    pub vibrate_alarms: bool,
    pub vibrate_silent: bool,
    pub vibration_strength: u8,
    /// What is felt under a finger, on the screen and on the keyboard, and
    /// how strongly, in percent.
    pub haptics: bool,
    pub keyboard_haptics: bool,
    pub touch_strength: u8,
    /// One of `RINGTONES`, of `NOTIFICATION_TONES` and of `ALARM_TONES`.
    pub ringtone: String,
    pub notification_tone: String,
    pub alarm_tone: String,
    /// The phone's own sounds: of the dial pad's keys, of the keyboard's, of
    /// taps, of its lock, of screenshots and of a charger plugged in.
    pub dial_tones: bool,
    pub keyboard_sound: bool,
    pub tap_sounds: bool,
    pub lock_sound: bool,
    pub screenshot_sound: bool,
    pub charger_sound: bool,
    /// Left and right combined; and how loud each is against the other,
    /// from the left alone, 0, to the right alone, 100.
    pub mono_audio: bool,
    pub audio_balance: u8,
    /// One of `BATTERY_STYLES`.
    pub battery_style: String,
    pub connection_speed: bool,
    pub clock_24: bool,
    pub mirror_buttons: bool,
    pub double_tap_sleep: bool,
    pub double_tap_wake: bool,
    pub raise_to_wake: bool,
    pub volume_camera: bool,
    pub awake_charging: bool,
    /// One of `HOLD_DELAYS`.
    pub hold_delay: String,
    pub power_ends_call: bool,
    /// The date and time set by the network and the internet.
    pub auto_time: bool,
    /// What the phone is called; empty for its model's name.
    pub device_name: String,
    /// One of `MEMORY_EXTENSIONS`.
    pub memory_extension: u8,
    /// Of `KEYBOARDS`, one at least, each once.
    pub keyboards: Vec<String>,
    /// One of `NETWORK_MODES`.
    pub network_mode: String,
    pub data_roaming: bool,
    pub reading_mode: bool,
    /// In percent, 10 to 100.
    pub reading_warmth: u8,
    /// One of `LOCK_NOTIFICATIONS`.
    pub lock_notifications: String,
    /// The lock screen's shortcuts, left and right, each one of
    /// `LOCK_SHORTCUTS`.
    pub lock_left: String,
    pub lock_right: String,
    /// The dark theme by the hours, from one until the other, 0 to 23.
    pub dark_schedule: bool,
    pub dark_from: u8,
    pub dark_until: u8,
    /// One of `DISPLAY_SIZES`.
    pub display_size: String,
    /// In percent, `TEXT_SIZES`' first to its last.
    pub text_size: u8,
    /// One of `COLOUR_SCHEMES`, and of `COLOUR_TEMPERATURES`.
    pub colour_scheme: String,
    pub colour_temperature: String,
    /// Colour correction on, and as one of `CORRECTION_MODES`.
    pub colour_correction: bool,
    pub correction_mode: String,
    pub colour_inversion: bool,
    /// Three quick taps make the screen larger; its text in black and white
    /// with an outline; and nothing on it moves by itself.
    pub magnification: bool,
    pub high_contrast_text: bool,
    pub remove_animations: bool,
    /// How long what goes by itself stays, one of `ACTION_TIMES`.
    pub action_time: String,
    /// As a notification comes, the camera's light flashes, and the screen
    /// lights in one of `FLASH_COLOURS`.
    pub flash_camera: bool,
    pub flash_screen: bool,
    pub flash_colour: String,
    /// What both volume keys held turn on or off, one of
    /// `VOLUME_SHORTCUTS`; and whether they do on the lock screen too.
    pub volume_shortcut: String,
    pub volume_shortcut_locked: bool,
    /// The buttons that lie over everything.
    pub accessibility_menu: bool,
    pub quick_ball: bool,
    /// How the phone's voice speaks: its rate, in percent of its own; its
    /// pitch, 50 its own; and its volume.
    pub speech_rate: u8,
    pub speech_pitch: u8,
    pub speech_volume: u8,
    /// What is on the screen said, and found by a finger; and a password's
    /// keys said by their names.
    pub screen_reader: bool,
    pub screen_reader_secrets: bool,
    /// Do Not Disturb only while locked; whose calls ring in it, one of
    /// `QUIET_CALLS`; whether a call again within 15 minutes rings; and on
    /// and off by the hours, from one until the other, 0 to 23.
    pub quiet_locked: bool,
    pub quiet_calls: String,
    pub quiet_repeated: bool,
    pub quiet_schedule: bool,
    pub quiet_from: u8,
    pub quiet_until: u8,
    /// The hotspot turned off once nothing has been on it for a while; what
    /// it may spend each time it is on, in megabytes, and what it does then,
    /// one of `HOTSPOT_LIMIT_DOES`; and how many it takes, 0 for any.
    pub hotspot_idle_off: bool,
    pub hotspot_limit: bool,
    pub hotspot_limit_size: u32,
    pub hotspot_limit_does: String,
    pub hotspot_most: u8,
    /// The power key pressed five times calls `sos_number`, and tells the
    /// emergency contacts; and whether what is medical shows on the locked
    /// phone.
    pub sos: bool,
    pub sos_number: String,
    pub sos_message: bool,
    pub medical_shown: bool,
    /// One of `NFC_REMINDERS`.
    pub nfc_reminders: String,
    /// One of `POWER_TWICE`.
    pub power_twice: String,
    /// One of `NAVIGATIONS`; with gestures, no line at the screen's foot.
    pub navigation: String,
    pub hide_indicator: bool,
    /// The buttons at rest while the status bar is hidden; and what each does
    /// when it is held, one of `BUTTON_HOLDS`.
    pub rest_buttons: bool,
    pub hold_recents: String,
    pub hold_home: String,
    pub hold_back: String,
    pub one_handed: bool,
    /// The lock screen held by a finger is edited.
    pub hold_to_edit: bool,
    /// The home screen's search pill; and what a swipe over it opens, up one
    /// of `HOME_SWIPES_UP`, down one of `HOME_SWIPES_DOWN`.
    pub home_search: bool,
    pub home_swipe_up: String,
    pub home_swipe_down: String,
    /// Its apps come into the cell of one uninstalled, cannot be moved, have
    /// no names, and are as one of `HOME_LAYOUTS`.
    pub fill_home_cells: bool,
    pub lock_home_layout: bool,
    pub hide_app_names: bool,
    pub home_layout: String,
    /// One of `RECENTS_LAYOUTS`.
    pub recents_layout: String,
    /// An app may be in a window over another; and a notification pulled
    /// down opens its app in one.
    pub floating_windows: bool,
    pub pull_notifications: bool,
    /// Asked before a network without a passphrase is joined.
    pub ask_open_wifi: bool,
    /// A newer system fetched is started at night; and the apps from the
    /// store updated by themselves.
    pub update_at_night: bool,
    pub update_apps: bool,
    /// One of `CALL_FILTERS`; and the links of who is no contact not opened.
    pub call_filter: String,
    pub message_guard: bool,
}

impl Default for Options {
    #[allow(clippy::too_many_lines, reason = "a line for each option")]
    fn default() -> Self {
        Self {
            ring_volume: 80,
            notification_volume: 60,
            alarm_volume: 100,
            vibrate_calls: true,
            vibrate_notifications: true,
            vibrate_alarms: true,
            vibrate_silent: false,
            vibration_strength: 100,
            haptics: true,
            keyboard_haptics: true,
            touch_strength: 70,
            ringtone: RINGTONES[0].to_owned(),
            notification_tone: NOTIFICATION_TONES[0].to_owned(),
            alarm_tone: ALARM_TONES[0].to_owned(),
            dial_tones: true,
            keyboard_sound: false,
            tap_sounds: false,
            lock_sound: false,
            screenshot_sound: false,
            charger_sound: true,
            mono_audio: false,
            audio_balance: 50,
            battery_style: "inside".to_owned(),
            connection_speed: true,
            clock_24: true,
            mirror_buttons: false,
            double_tap_sleep: false,
            double_tap_wake: false,
            raise_to_wake: false,
            volume_camera: false,
            awake_charging: false,
            hold_delay: "short".to_owned(),
            power_ends_call: false,
            auto_time: true,
            device_name: String::new(),
            memory_extension: 0,
            keyboards: KEYBOARDS.iter().map(|each| (*each).to_owned()).collect(),
            network_mode: NETWORK_MODES[0].to_owned(),
            data_roaming: false,
            reading_mode: false,
            reading_warmth: 50,
            lock_notifications: LOCK_NOTIFICATIONS[0].to_owned(),
            lock_left: LOCK_SHORTCUTS[0].to_owned(),
            lock_right: LOCK_SHORTCUTS[0].to_owned(),
            dark_schedule: false,
            dark_from: 21,
            dark_until: 7,
            display_size: DISPLAY_SIZES[1].to_owned(),
            text_size: 100,
            colour_scheme: COLOUR_SCHEMES[0].to_owned(),
            colour_temperature: COLOUR_TEMPERATURES[0].to_owned(),
            colour_correction: false,
            correction_mode: CORRECTION_MODES[0].to_owned(),
            colour_inversion: false,
            magnification: false,
            high_contrast_text: false,
            remove_animations: false,
            action_time: ACTION_TIMES[0].to_owned(),
            flash_camera: false,
            flash_screen: false,
            flash_colour: FLASH_COLOURS[0].to_owned(),
            volume_shortcut: VOLUME_SHORTCUTS[0].to_owned(),
            volume_shortcut_locked: false,
            accessibility_menu: false,
            quick_ball: false,
            speech_rate: 100,
            speech_pitch: 50,
            speech_volume: 80,
            screen_reader: false,
            screen_reader_secrets: false,
            quiet_locked: false,
            quiet_calls: QUIET_CALLS[0].to_owned(),
            quiet_repeated: false,
            quiet_schedule: false,
            quiet_from: 23,
            quiet_until: 7,
            hotspot_idle_off: false,
            hotspot_limit: false,
            hotspot_limit_size: 50,
            hotspot_limit_does: HOTSPOT_LIMIT_DOES[0].to_owned(),
            hotspot_most: 0,
            sos: false,
            sos_number: "112".to_owned(),
            sos_message: true,
            medical_shown: true,
            power_twice: POWER_TWICE[0].to_owned(),
            nfc_reminders: NFC_REMINDERS[0].to_owned(),
            navigation: NAVIGATIONS[0].to_owned(),
            hide_indicator: false,
            rest_buttons: false,
            hold_recents: BUTTON_HOLDS[0].to_owned(),
            hold_home: BUTTON_HOLDS[0].to_owned(),
            hold_back: BUTTON_HOLDS[0].to_owned(),
            one_handed: false,
            hold_to_edit: true,
            home_search: true,
            home_swipe_up: HOME_SWIPES_UP[0].to_owned(),
            home_swipe_down: HOME_SWIPES_DOWN[1].to_owned(),
            fill_home_cells: true,
            lock_home_layout: false,
            hide_app_names: false,
            home_layout: HOME_LAYOUTS[0].to_owned(),
            recents_layout: RECENTS_LAYOUTS[0].to_owned(),
            floating_windows: true,
            pull_notifications: true,
            ask_open_wifi: true,
            update_at_night: false,
            update_apps: true,
            call_filter: CALL_FILTERS[0].to_owned(),
            message_guard: false,
        }
    }
}

/// A moment as the phone's clock says it, in its time zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    /// 1 to 12, and 1 to 31.
    pub month: u8,
    pub day: u8,
    /// 0 to 23, and 0 to 59.
    pub hour: u8,
    pub minute: u8,
}

impl LocalTime {
    /// Whether each part is within its bounds, in this century: the day
    /// may still be past its month's end, which the shell's calendar
    /// tells.
    #[must_use]
    pub fn fits(self) -> bool {
        (2000..2100).contains(&self.year)
            && (1..=12).contains(&self.month)
            && (1..=31).contains(&self.day)
            && self.hour < 24
            && self.minute < 60
    }
}

/// The memory extension as it is used: in bytes, how much it may hold, what
/// it holds, and the memory that takes, compressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryUse {
    pub size: u64,
    pub stored: u64,
    pub compressed: u64,
}

/// How the phone was used, as the shell measured it, each day by its
/// time zone's date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wellbeing {
    /// The whole minutes an app was in front while the screen was on and
    /// unlocked, on each of the last seven days: the oldest first, today's
    /// last.
    pub days: Vec<u32>,
    /// How many times the phone was unlocked today, and how many
    /// notifications its apps posted.
    pub unlocks: u32,
    pub notifications: u32,
    /// Each app in front today, by its name, and its whole minutes there,
    /// the longest first.
    pub apps: Vec<(String, u32)>,
}

/// The battery's health, as its fuel gauge tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatteryHealth {
    pub design_mah: u32,
    pub full_mah: u32,
    pub technology: String,
    pub millivolts: u32,
    /// In tenths of a degree Celsius.
    pub temperature: Option<i16>,
}

/// What of the storage a kind takes (Settings, About phone, Storage).
pub use crate::bindings::bek::phone::system::Stored;

/// The phone's storage: all of it, what is free, and what each kind takes,
/// in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageUse {
    pub total: u64,
    pub free: u64,
    pub parts: Vec<(Stored, u64)>,
}

/// An app on the phone, as Settings' Apps shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each is a switch of the app's page")]
pub struct AppInfo {
    pub name: String,
    pub title: String,
    pub version: String,
    pub from_store: bool,
    /// In bytes: its program, and what it keeps.
    pub size: u64,
    pub data: u64,
    pub needs: Vec<String>,
    /// Of `needs`, those the person took away.
    pub denied: Vec<String>,
    pub notifications: bool,
    pub floating: bool,
    pub badges: bool,
    pub running: bool,
    /// Its icon, a small PNG, shared rather than copied.
    pub icon: Option<Arc<[u8]>>,
}

/// What is handed over to another app: its kind, of `Manifest::KINDS`; and
/// the app it opens in, of those on the phone that can, by their names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultApp {
    pub kind: String,
    pub app: String,
    pub able: Vec<String>,
}

/// The phone's switches, each none on a phone without what it turns on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub wifi: Option<bool>,
    pub mobile_data: Option<bool>,
    pub bluetooth: Option<bool>,
    pub airplane: Option<bool>,
    pub silent: Option<bool>,
    pub rotate: Option<bool>,
    pub nfc: Option<bool>,
    pub volte: Option<bool>,
    pub video_calls: Option<bool>,
}

impl Switches {
    /// The one `which` names.
    fn of(&mut self, which: Switch) -> &mut Option<bool> {
        match which {
            Switch::Wifi => &mut self.wifi,
            Switch::MobileData => &mut self.mobile_data,
            Switch::Bluetooth => &mut self.bluetooth,
            Switch::Airplane => &mut self.airplane,
            Switch::Silent => &mut self.silent,
            Switch::Rotate => &mut self.rotate,
            Switch::Nfc => &mut self.nfc,
            Switch::Volte => &mut self.volte,
            Switch::VideoCalls => &mut self.video_calls,
        }
    }
}

/// The phone's hotspot as the person set it up.
#[derive(Clone, PartialEq, Eq)]
pub struct HotspotSetup {
    pub name: String,
    pub password: String,
    /// One of `HOTSPOT_BANDS`.
    pub band: String,
    /// Whether what joins it is told its internet is a phone's.
    pub metered: bool,
}

/// What joined the hotspot, or is kept off it: its radio's address, and
/// what it calls itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JoinedDevice {
    pub address: String,
    pub name: String,
}

/// The phone's hotspot: whether it is on, or changing; as it is set up; what
/// joined it, and is kept off it; and why it could not be turned on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hotspot {
    pub on: bool,
    pub changing: bool,
    pub setup: HotspotSetup,
    pub joined: Vec<JoinedDevice>,
    pub blocked: Vec<JoinedDevice>,
    pub failed: String,
}

/// Its password not said.
impl std::fmt::Debug for HotspotSetup {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { name, band, metered, .. } = self;
        write!(to, "HotspotSetup {{ {name:?}, {band} GHz, metered {metered} }}")
    }
}

impl Default for HotspotSetup {
    fn default() -> Self {
        let band = HOTSPOT_BANDS[0].to_owned();
        Self { name: String::new(), password: String::new(), band, metered: true }
    }
}

impl HotspotSetup {
    /// Whether a hotspot may be set up so; why not, when it may not.
    ///
    /// # Errors
    ///
    /// When its name, its password or its band does not fit.
    pub fn fits(&self) -> Result<(), String> {
        let Self { name, password, band, .. } = self;
        one_of(band, &HOTSPOT_BANDS)?;
        if name.is_empty()
            || name.len() > 32
            || name.contains('/')
            || name.chars().any(char::is_control)
        {
            return Err("a hotspot's name is of 1 to 32 bytes, without /".to_owned());
        }
        let plain = password.bytes().all(|byte| (b' '..=b'~').contains(&byte));
        if !(8..=63).contains(&password.len()) || !plain {
            return Err("a hotspot's password is of 8 to 63 ASCII characters".to_owned());
        }
        Ok(())
    }
}

/// The phone's internet shared with the computer on its cable: whether it
/// is, or that is changing; whether there is a computer; and why it could
/// not be turned on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tethering {
    pub on: bool,
    pub changing: bool,
    pub computer: bool,
    pub failed: String,
}

/// How the phone asks for names (Private DNS): the provider's host name, as
/// it was last given, and how it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivateDns {
    pub mode: DnsMode,
    pub provider: String,
    pub standing: DnsStanding,
}

impl Default for PrivateDns {
    fn default() -> Self {
        Self { mode: DnsMode::Off, provider: String::new(), standing: DnsStanding::Idle }
    }
}

impl PrivateDns {
    /// The provider's name as it is kept, of what a person typed for `mode`:
    /// no spaces around it, in small letters. Only the provider's mode needs
    /// one.
    ///
    /// # Errors
    ///
    /// When it is no host's name: letters, digits and hyphens, in two parts
    /// or more, by dots. An address is none.
    pub fn provider_of(mode: DnsMode, typed: &str) -> Result<String, String> {
        let name = typed.trim().trim_end_matches('.').to_ascii_lowercase();
        let good = |part: &str| {
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        };
        let last = name.rsplit('.').next().unwrap_or_default();
        let is_host = name.len() <= 253
            && name.contains('.')
            && name.split('.').all(good)
            && !last.bytes().all(|byte| byte.is_ascii_digit());
        if is_host || (name.is_empty() && mode != DnsMode::Provider) {
            return Ok(name);
        }
        Err(format!("{typed:?} is not a host's name"))
    }
}

/// A certificate authority the person had the phone trust: its SHA-256 in
/// hexadecimal, whose it is and who issued it, and its first and last days
/// (`2026-12-23`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Certificate {
    pub sha256: String,
    pub name: String,
    pub issuer: String,
    pub since: String,
    pub until: String,
}

/// The certificate authorities the person had the phone trust, and the
/// shared files that may be another's, as they were last looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Certificates {
    pub installed: Vec<Certificate>,
    pub files: Vec<String>,
}

/// A network the modem heard as it scanned: its code, its name, its best
/// kind ("4G"), and whether the phone is on it ("current"), may use it
/// ("available"), may not ("forbidden"), or the modem does not say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundNetwork {
    pub code: String,
    pub name: String,
    pub kind: String,
    pub status: String,
}

/// The networks about, as Choose network shows them: whether a scan is
/// under way, what the last found, and the one chosen by hand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkChoice {
    pub scanning: bool,
    pub found: Option<Vec<FoundNetwork>>,
    pub chosen: Option<String>,
}

/// The mobile network the phone is on: its operator, its bars and its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MobileNetwork {
    pub operator: String,
    pub strength: u8,
    pub kind: String,
    pub roaming: bool,
}

/// The access point mobile data goes to, as the person set it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessPoint {
    pub name: String,
    pub apn: String,
    pub username: String,
    pub password: String,
    /// One of `AUTHS`.
    pub auth: String,
}

/// The phone's battery: how full, and whether it is on a charger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// What a charging phone is on (Settings, Battery).
pub use crate::bindings::bek::phone::system::Charger;

/// The battery as it charges: on what, the power going in, how long until
/// it is full and how warm it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Charging {
    pub charger: Charger,
    /// In milliwatts; 0 when the charger does not say.
    pub milliwatts: u32,
    pub minutes_to_full: Option<u32>,
    /// In tenths of a degree Celsius.
    pub temperature: Option<i16>,
    /// The battery empties all the same: the phone uses more than the
    /// charger gives.
    pub empties: bool,
}

/// Battery saver, and the battery as it charges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    pub saver: bool,
    /// None off a charger.
    pub charging: Option<Charging>,
}

/// The screen's timeouts Settings offers, in seconds; 0 for ever.
pub const SCREEN_TIMEOUTS: [u32; 7] = [15, 30, 60, 120, 300, 600, 0];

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
    /// The storage and the apps measured again.
    Measure,
    /// The app named closed.
    StopApp(String),
    /// What the app named keeps erased, once the person says yes.
    ClearAppData(String),
    /// The app named uninstalled, once the person says yes.
    UninstallApp(String),
    /// A network that does not say its name joined by it.
    WifiJoinHidden {
        name: String,
        passphrase: String,
    },
    /// A kept network joined of itself when heard, or not.
    WifiAutoConnect {
        name: String,
        on: bool,
    },
    /// Of the headphones and speakers about.
    Bluetooth(BluetoothAsk),
    /// The networks' settings as they were new, once the person says yes.
    ResetNetworks,
    /// The phone's clock set, in its time zone.
    SetTime(LocalTime),
    /// The hotspot set up so; it turned on, or off; and what has an address
    /// kept off it, or let on it again.
    SetHotspot(HotspotSetup),
    TurnHotspot(bool),
    KeepOffHotspot {
        address: String,
        off: bool,
    },
    /// The internet shared with the computer on the cable, or no more.
    TurnTethering(bool),
    /// What is of the kind opened in the app named from now on.
    SetDefaultApp {
        kind: String,
        app: String,
    },
    /// What those who help the person are to know, and whom to call and
    /// tell, kept so.
    SetMedical(Medical),
    SetEmergencyContacts(Vec<EmergencyContact>),
    /// The networks about scanned for.
    ScanNetworks,
    /// The network of a code chosen; empty, any the modem finds.
    ChooseNetwork(String),
    /// The tone of a kind called so heard once; and the one heard so ended.
    PreviewTone {
        kind: ToneKind,
        name: String,
    },
    StopPreview,
    /// A text said aloud; and what is being said ended.
    Speak(String),
    StopSpeaking,
    /// How names are asked for set, and the provider's host name.
    SetPrivateDns {
        mode: DnsMode,
        provider: String,
    },
    /// The shared files that may be a certificate's looked for again; the
    /// one in a file of them installed, once the person says yes; and the
    /// one of a SHA-256 trusted no more.
    FindCertificateFiles,
    InstallCertificate(String),
    DeleteCertificate(String),
    /// What is asked of the VPNs.
    Vpn(VpnAsk),
    /// The phone's editor of how the lock screen, or the home screen, looks
    /// brought up.
    EditLook(PhoneLook),
    /// The small pictures of both drawn, for its next update to show.
    DrawLooks,
    /// The wallpaper of the lock screen, or of the home screen, another
    /// from now on; and the small pictures of the wallpapers drawn.
    SetWallpaper {
        look: PhoneLook,
        name: String,
    },
    DrawWallpapers,
    /// The network joined left, and still kept; and its code asked for,
    /// once the lock is given.
    WifiLeave,
    ShareWifi,
    /// The newer system fetched, or gone on with; its fetching held, or
    /// not; and the phone started again into it.
    FetchUpdate,
    PauseUpdate(bool),
    RestartIntoUpdate,
    /// What is asked of screen time and the family.
    Family(FamilyAsk),
}

/// What a tone to choose is for.
pub use crate::bindings::bek::phone::system::ToneKind;

/// The names the tones of `kind` have.
pub(crate) fn tones(kind: ToneKind) -> &'static [&'static str] {
    match kind {
        ToneKind::Ringtone => &RINGTONES,
        ToneKind::Notification => &NOTIFICATION_TONES,
        ToneKind::Alarm => &ALARM_TONES,
    }
}

/// The most asks an app may leave untaken, and the longest name and
/// passphrase in one (Wi-Fi's own bounds: 32 and 63 bytes).
const MAX_ASKS: usize = 8;
const MAX_NAME: usize = 32;
const MAX_PASSPHRASE: usize = 63;

/// What wakes the phone beside its keys: a double tap on its dark screen,
/// and being picked up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wakers {
    pub double_tap: bool,
    pub raised: bool,
}

impl Default for System {
    #[allow(clippy::too_many_lines, reason = "a line for each of its fields")]
    fn default() -> Self {
        Self {
            dark: false,
            brightness: 100,
            volume: 60,
            animation_speed: AnimationSpeed::Normal,
            quiet: false,
            language: "en".to_owned(),
            time_zone: "Asia/Tashkent".to_owned(),
            screen_lock: LockKind::None,
            about: Vec::new(),
            wifi_networks: Vec::new(),
            wifi_status: String::new(),
            wifi_doing: WifiDoing::default(),
            wifi_online: None,
            wifi_code: None,
            system_update: None,
            system_update_status: String::new(),
            newer_system: None,
            switches: Switches::default(),
            mobile_network: None,
            volte: VolteStanding::Registering,
            video_calls: VolteStanding::Registering,
            network_choice: NetworkChoice::default(),
            hotspot: None,
            tethering: None,
            battery: None,
            screen_timeout: 60,
            refresh_rates: Vec::new(),
            refresh_rate: 60,
            wakers: Wakers::default(),
            power: Power::default(),
            options: Options::default(),
            battery_health: None,
            local_time: LocalTime::default(),
            wellbeing: Wellbeing::default(),
            storage: None,
            memory_use: None,
            apps: Vec::new(),
            default_apps: Vec::new(),
            medical: Medical::default(),
            emergency_contacts: Vec::new(),
            wifi_saved: Vec::new(),
            wifi_details: None,
            bluetooth: Devices::default(),
            data_usage: DataUsage::default(),
            app_data_usage: Vec::new(),
            app_battery_usage: Vec::new(),
            access_point: None,
            private_dns: PrivateDns::default(),
            certificates: Certificates::default(),
            vpns: Vpns::default(),
            looks: Looks::default(),
            tone_lengths: Arc::default(),
            tone_heard: None,
            family: Family::default(),
        }
    }
}

impl System {
    /// How calls over 4G stand: off with their switch, whatever the modem
    /// said last; and just turned on, not off any more.
    fn volte_standing(&self) -> VolteStanding {
        match (self.switches.volte, self.volte) {
            (Some(true), VolteStanding::Off) => VolteStanding::Registering,
            (Some(true), standing) => standing,
            _ => VolteStanding::Off,
        }
    }

    /// How those with pictures do: as calls over 4G, until these are there.
    fn video_standing(&self) -> VolteStanding {
        if self.switches.video_calls != Some(true) {
            return VolteStanding::Off;
        }
        match (self.volte_standing(), self.video_calls) {
            (VolteStanding::On, VolteStanding::Off) => VolteStanding::Registering,
            (VolteStanding::On, standing) | (standing, _) => standing,
        }
    }

    /// A setting as text.
    #[must_use]
    #[allow(clippy::too_many_lines, reason = "an arm for each setting")]
    pub fn get(&self, which: Setting) -> String {
        match which {
            Setting::Dark => self.dark.to_string(),
            Setting::Brightness => self.brightness.to_string(),
            Setting::Volume => self.volume.to_string(),
            Setting::Quiet => self.quiet.to_string(),
            Setting::Language => self.language.clone(),
            Setting::TimeZone => self.time_zone.clone(),
            Setting::RingVolume => self.options.ring_volume.to_string(),
            Setting::NotificationVolume => self.options.notification_volume.to_string(),
            Setting::AlarmVolume => self.options.alarm_volume.to_string(),
            Setting::VibrateCalls => self.options.vibrate_calls.to_string(),
            Setting::VibrateNotifications => self.options.vibrate_notifications.to_string(),
            Setting::VibrateAlarms => self.options.vibrate_alarms.to_string(),
            Setting::VibrateSilent => self.options.vibrate_silent.to_string(),
            Setting::VibrationStrength => self.options.vibration_strength.to_string(),
            Setting::Haptics => self.options.haptics.to_string(),
            Setting::KeyboardHaptics => self.options.keyboard_haptics.to_string(),
            Setting::TouchStrength => self.options.touch_strength.to_string(),
            Setting::Ringtone => self.options.ringtone.clone(),
            Setting::NotificationTone => self.options.notification_tone.clone(),
            Setting::AlarmTone => self.options.alarm_tone.clone(),
            Setting::DialTones => self.options.dial_tones.to_string(),
            Setting::KeyboardSound => self.options.keyboard_sound.to_string(),
            Setting::TapSounds => self.options.tap_sounds.to_string(),
            Setting::LockSound => self.options.lock_sound.to_string(),
            Setting::ScreenshotSound => self.options.screenshot_sound.to_string(),
            Setting::ChargerSound => self.options.charger_sound.to_string(),
            Setting::MonoAudio => self.options.mono_audio.to_string(),
            Setting::AudioBalance => self.options.audio_balance.to_string(),
            Setting::BatteryStyle => self.options.battery_style.clone(),
            Setting::ConnectionSpeed => self.options.connection_speed.to_string(),
            Setting::Clock24 => self.options.clock_24.to_string(),
            Setting::MirrorButtons => self.options.mirror_buttons.to_string(),
            Setting::DoubleTapSleep => self.options.double_tap_sleep.to_string(),
            Setting::DoubleTapWake => self.options.double_tap_wake.to_string(),
            Setting::RaiseToWake => self.options.raise_to_wake.to_string(),
            Setting::VolumeCamera => self.options.volume_camera.to_string(),
            Setting::AwakeCharging => self.options.awake_charging.to_string(),
            Setting::HoldDelay => self.options.hold_delay.clone(),
            Setting::PowerEndsCall => self.options.power_ends_call.to_string(),
            Setting::AutoTime => self.options.auto_time.to_string(),
            Setting::DeviceName => self.options.device_name.clone(),
            Setting::MemoryExtension => self.options.memory_extension.to_string(),
            Setting::Keyboards => self.options.keyboards.join(","),
            Setting::NetworkMode => self.options.network_mode.clone(),
            Setting::DataRoaming => self.options.data_roaming.to_string(),
            Setting::ReadingMode => self.options.reading_mode.to_string(),
            Setting::ReadingWarmth => self.options.reading_warmth.to_string(),
            Setting::DisplaySize => self.options.display_size.clone(),
            Setting::TextSize => self.options.text_size.to_string(),
            Setting::LockNotifications => self.options.lock_notifications.clone(),
            Setting::LockLeft => self.options.lock_left.clone(),
            Setting::LockRight => self.options.lock_right.clone(),
            Setting::DarkSchedule => self.options.dark_schedule.to_string(),
            Setting::DarkFrom => self.options.dark_from.to_string(),
            Setting::DarkUntil => self.options.dark_until.to_string(),
            Setting::ColourScheme => self.options.colour_scheme.clone(),
            Setting::ColourTemperature => self.options.colour_temperature.clone(),
            Setting::ColourCorrection => self.options.colour_correction.to_string(),
            Setting::CorrectionMode => self.options.correction_mode.clone(),
            Setting::ColourInversion => self.options.colour_inversion.to_string(),
            Setting::Magnification => self.options.magnification.to_string(),
            Setting::HighContrastText => self.options.high_contrast_text.to_string(),
            Setting::RemoveAnimations => self.options.remove_animations.to_string(),
            Setting::ActionTime => self.options.action_time.clone(),
            Setting::FlashCamera => self.options.flash_camera.to_string(),
            Setting::FlashScreen => self.options.flash_screen.to_string(),
            Setting::FlashColour => self.options.flash_colour.clone(),
            Setting::VolumeShortcut => self.options.volume_shortcut.clone(),
            Setting::VolumeShortcutLocked => self.options.volume_shortcut_locked.to_string(),
            Setting::AccessibilityMenu => self.options.accessibility_menu.to_string(),
            Setting::QuickBall => self.options.quick_ball.to_string(),
            Setting::SpeechRate => self.options.speech_rate.to_string(),
            Setting::SpeechPitch => self.options.speech_pitch.to_string(),
            Setting::SpeechVolume => self.options.speech_volume.to_string(),
            Setting::ScreenReader => self.options.screen_reader.to_string(),
            Setting::ScreenReaderSecrets => self.options.screen_reader_secrets.to_string(),
            Setting::QuietLocked => self.options.quiet_locked.to_string(),
            Setting::QuietCalls => self.options.quiet_calls.clone(),
            Setting::QuietRepeated => self.options.quiet_repeated.to_string(),
            Setting::QuietSchedule => self.options.quiet_schedule.to_string(),
            Setting::QuietFrom => self.options.quiet_from.to_string(),
            Setting::QuietUntil => self.options.quiet_until.to_string(),
            Setting::HotspotIdleOff => self.options.hotspot_idle_off.to_string(),
            Setting::HotspotLimit => self.options.hotspot_limit.to_string(),
            Setting::HotspotLimitSize => self.options.hotspot_limit_size.to_string(),
            Setting::HotspotLimitDoes => self.options.hotspot_limit_does.clone(),
            Setting::HotspotMost => self.options.hotspot_most.to_string(),
            Setting::Sos => self.options.sos.to_string(),
            Setting::SosNumber => self.options.sos_number.clone(),
            Setting::SosMessage => self.options.sos_message.to_string(),
            Setting::MedicalShown => self.options.medical_shown.to_string(),
            Setting::PowerTwice => self.options.power_twice.clone(),
            Setting::NfcReminders => self.options.nfc_reminders.clone(),
            Setting::AskOpenWifi => self.options.ask_open_wifi.to_string(),
            Setting::UpdateAtNight => self.options.update_at_night.to_string(),
            Setting::UpdateApps => self.options.update_apps.to_string(),
            Setting::CallFilter => self.options.call_filter.clone(),
            Setting::MessageGuard => self.options.message_guard.to_string(),
            Setting::Navigation => self.options.navigation.clone(),
            Setting::HideIndicator => self.options.hide_indicator.to_string(),
            Setting::RestButtons => self.options.rest_buttons.to_string(),
            Setting::HoldRecents => self.options.hold_recents.clone(),
            Setting::HoldHome => self.options.hold_home.clone(),
            Setting::HoldBack => self.options.hold_back.clone(),
            Setting::OneHanded => self.options.one_handed.to_string(),
            Setting::HoldToEdit => self.options.hold_to_edit.to_string(),
            Setting::HomeSearch => self.options.home_search.to_string(),
            Setting::HomeSwipeUp => self.options.home_swipe_up.clone(),
            Setting::HomeSwipeDown => self.options.home_swipe_down.clone(),
            Setting::FillHomeCells => self.options.fill_home_cells.to_string(),
            Setting::LockHomeLayout => self.options.lock_home_layout.to_string(),
            Setting::HideAppNames => self.options.hide_app_names.to_string(),
            Setting::HomeLayout => self.options.home_layout.clone(),
            Setting::RecentsLayout => self.options.recents_layout.clone(),
            Setting::FloatingWindows => self.options.floating_windows.to_string(),
            Setting::PullNotifications => self.options.pull_notifications.to_string(),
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
            _ => self.options.set(which, value)?,
        }
        Ok(())
    }
}

impl Options {
    /// One of the options changed to `value`.
    #[allow(clippy::too_many_lines, reason = "an arm for each option")]
    fn set(&mut self, which: Setting, value: &str) -> Result<(), String> {
        match which {
            Setting::RingVolume => self.ring_volume = percent(value, 0)?,
            Setting::NotificationVolume => self.notification_volume = percent(value, 0)?,
            Setting::AlarmVolume => self.alarm_volume = percent(value, 0)?,
            Setting::VibrateCalls => self.vibrate_calls = flag(value)?,
            Setting::VibrateNotifications => self.vibrate_notifications = flag(value)?,
            Setting::VibrateAlarms => self.vibrate_alarms = flag(value)?,
            Setting::VibrateSilent => self.vibrate_silent = flag(value)?,
            Setting::VibrationStrength => self.vibration_strength = percent(value, 10)?,
            Setting::Haptics => self.haptics = flag(value)?,
            Setting::KeyboardHaptics => self.keyboard_haptics = flag(value)?,
            Setting::TouchStrength => self.touch_strength = percent(value, 10)?,
            Setting::Ringtone => self.ringtone = tone_of(value, &RINGTONES)?,
            Setting::NotificationTone => {
                self.notification_tone = tone_of(value, &NOTIFICATION_TONES)?;
            }
            Setting::AlarmTone => self.alarm_tone = tone_of(value, &ALARM_TONES)?,
            Setting::DialTones => self.dial_tones = flag(value)?,
            Setting::KeyboardSound => self.keyboard_sound = flag(value)?,
            Setting::TapSounds => self.tap_sounds = flag(value)?,
            Setting::LockSound => self.lock_sound = flag(value)?,
            Setting::ScreenshotSound => self.screenshot_sound = flag(value)?,
            Setting::ChargerSound => self.charger_sound = flag(value)?,
            Setting::MonoAudio => self.mono_audio = flag(value)?,
            Setting::AudioBalance => self.audio_balance = percent(value, 0)?,
            Setting::BatteryStyle => self.battery_style = one_of(value, &BATTERY_STYLES)?,
            Setting::ConnectionSpeed => self.connection_speed = flag(value)?,
            Setting::Clock24 => self.clock_24 = flag(value)?,
            Setting::MirrorButtons => self.mirror_buttons = flag(value)?,
            Setting::DoubleTapSleep => self.double_tap_sleep = flag(value)?,
            Setting::DoubleTapWake => self.double_tap_wake = flag(value)?,
            Setting::RaiseToWake => self.raise_to_wake = flag(value)?,
            Setting::VolumeCamera => self.volume_camera = flag(value)?,
            Setting::AwakeCharging => self.awake_charging = flag(value)?,
            Setting::HoldDelay => self.hold_delay = one_of(value, &HOLD_DELAYS)?,
            Setting::PowerEndsCall => self.power_ends_call = flag(value)?,
            Setting::AutoTime => self.auto_time = flag(value)?,
            Setting::DeviceName => self.device_name = device_name(value)?,
            Setting::MemoryExtension => {
                self.memory_extension = value
                    .parse()
                    .ok()
                    .filter(|size| MEMORY_EXTENSIONS.contains(size))
                    .ok_or_else(|| format!("{value:?} is not a memory extension's size"))?;
            }
            Setting::Keyboards => self.keyboards = keyboards(value)?,
            Setting::NetworkMode => self.network_mode = one_of(value, &NETWORK_MODES)?,
            Setting::DataRoaming => self.data_roaming = flag(value)?,
            Setting::ReadingMode => self.reading_mode = flag(value)?,
            Setting::ReadingWarmth => self.reading_warmth = percent(value, 10)?,
            Setting::DisplaySize => self.display_size = one_of(value, &DISPLAY_SIZES)?,
            Setting::TextSize => self.text_size = within(value, TEXT_SIZES)?,
            Setting::LockNotifications => {
                self.lock_notifications = one_of(value, &LOCK_NOTIFICATIONS)?;
            }
            Setting::LockLeft => self.lock_left = one_of(value, &LOCK_SHORTCUTS)?,
            Setting::LockRight => self.lock_right = one_of(value, &LOCK_SHORTCUTS)?,
            Setting::DarkSchedule => self.dark_schedule = flag(value)?,
            Setting::DarkFrom => self.dark_from = hour(value)?,
            Setting::DarkUntil => self.dark_until = hour(value)?,
            Setting::ColourScheme => self.colour_scheme = one_of(value, &COLOUR_SCHEMES)?,
            Setting::ColourTemperature => {
                self.colour_temperature = one_of(value, &COLOUR_TEMPERATURES)?;
            }
            Setting::ColourCorrection => self.colour_correction = flag(value)?,
            Setting::CorrectionMode => self.correction_mode = one_of(value, &CORRECTION_MODES)?,
            Setting::ColourInversion => self.colour_inversion = flag(value)?,
            Setting::Magnification => self.magnification = flag(value)?,
            Setting::HighContrastText => self.high_contrast_text = flag(value)?,
            Setting::RemoveAnimations => self.remove_animations = flag(value)?,
            Setting::ActionTime => self.action_time = one_of(value, &ACTION_TIMES)?,
            Setting::FlashCamera => self.flash_camera = flag(value)?,
            Setting::FlashScreen => self.flash_screen = flag(value)?,
            Setting::FlashColour => self.flash_colour = one_of(value, &FLASH_COLOURS)?,
            Setting::VolumeShortcut => self.volume_shortcut = one_of(value, &VOLUME_SHORTCUTS)?,
            Setting::VolumeShortcutLocked => self.volume_shortcut_locked = flag(value)?,
            Setting::AccessibilityMenu => self.accessibility_menu = flag(value)?,
            Setting::QuickBall => self.quick_ball = flag(value)?,
            Setting::SpeechRate => self.speech_rate = within(value, SPEECH_RATES)?,
            Setting::SpeechPitch => self.speech_pitch = percent(value, 0)?,
            Setting::SpeechVolume => self.speech_volume = percent(value, 10)?,
            Setting::ScreenReader => self.screen_reader = flag(value)?,
            Setting::ScreenReaderSecrets => self.screen_reader_secrets = flag(value)?,
            Setting::QuietLocked => self.quiet_locked = flag(value)?,
            Setting::QuietCalls => self.quiet_calls = one_of(value, &QUIET_CALLS)?,
            Setting::QuietRepeated => self.quiet_repeated = flag(value)?,
            Setting::QuietSchedule => self.quiet_schedule = flag(value)?,
            Setting::QuietFrom => self.quiet_from = hour(value)?,
            Setting::QuietUntil => self.quiet_until = hour(value)?,
            Setting::HotspotIdleOff => self.hotspot_idle_off = flag(value)?,
            Setting::HotspotLimit => self.hotspot_limit = flag(value)?,
            Setting::HotspotLimitSize => {
                self.hotspot_limit_size = value
                    .parse()
                    .ok()
                    .filter(|size| (1..=HOTSPOT_LIMIT).contains(size))
                    .ok_or_else(|| format!("{value:?} is not from 1 to {HOTSPOT_LIMIT}"))?;
            }
            Setting::HotspotLimitDoes => {
                self.hotspot_limit_does = one_of(value, &HOTSPOT_LIMIT_DOES)?;
            }
            Setting::HotspotMost => self.hotspot_most = within(value, (0, HOTSPOT_MOST))?,
            Setting::Sos => self.sos = flag(value)?,
            Setting::SosNumber => self.sos_number = emergency::number_of(value)?,
            Setting::SosMessage => self.sos_message = flag(value)?,
            Setting::MedicalShown => self.medical_shown = flag(value)?,
            Setting::PowerTwice => self.power_twice = one_of(value, &POWER_TWICE)?,
            Setting::NfcReminders => self.nfc_reminders = one_of(value, &NFC_REMINDERS)?,
            Setting::AskOpenWifi => self.ask_open_wifi = flag(value)?,
            Setting::UpdateAtNight => self.update_at_night = flag(value)?,
            Setting::UpdateApps => self.update_apps = flag(value)?,
            Setting::CallFilter => self.call_filter = one_of(value, &CALL_FILTERS)?,
            Setting::MessageGuard => self.message_guard = flag(value)?,
            Setting::Navigation => self.navigation = one_of(value, &NAVIGATIONS)?,
            Setting::HideIndicator => self.hide_indicator = flag(value)?,
            Setting::RestButtons => self.rest_buttons = flag(value)?,
            Setting::HoldRecents => self.hold_recents = one_of(value, &BUTTON_HOLDS)?,
            Setting::HoldHome => self.hold_home = one_of(value, &BUTTON_HOLDS)?,
            Setting::HoldBack => self.hold_back = one_of(value, &BUTTON_HOLDS)?,
            Setting::OneHanded => self.one_handed = flag(value)?,
            Setting::HoldToEdit => self.hold_to_edit = flag(value)?,
            Setting::HomeSearch => self.home_search = flag(value)?,
            Setting::HomeSwipeUp => self.home_swipe_up = one_of(value, &HOME_SWIPES_UP)?,
            Setting::HomeSwipeDown => self.home_swipe_down = one_of(value, &HOME_SWIPES_DOWN)?,
            Setting::FillHomeCells => self.fill_home_cells = flag(value)?,
            Setting::LockHomeLayout => self.lock_home_layout = flag(value)?,
            Setting::HideAppNames => self.hide_app_names = flag(value)?,
            Setting::HomeLayout => self.home_layout = one_of(value, &HOME_LAYOUTS)?,
            Setting::RecentsLayout => self.recents_layout = one_of(value, &RECENTS_LAYOUTS)?,
            Setting::FloatingWindows => self.floating_windows = flag(value)?,
            Setting::PullNotifications => self.pull_notifications = flag(value)?,
            _ => return Err(format!("{which:?} is not an option")),
        }
        Ok(())
    }
}

/// What is medical, as an app is given it.
fn told(medical: Medical) -> system::Medical {
    let Medical { name, blood, allergies, medicines, notes } = medical;
    system::Medical { name, blood, allergies, medicines, notes }
}

/// An hour of the day, 0 to 23.
fn hour(value: &str) -> Result<u8, String> {
    value
        .parse::<u8>()
        .ok()
        .filter(|hour| *hour < 24)
        .ok_or_else(|| format!("{value:?} is not an hour from 0 to 23"))
}

fn one_of(value: &str, values: &[&str]) -> Result<String, String> {
    values
        .contains(&value)
        .then(|| value.to_owned())
        .ok_or_else(|| format!("{value:?} is not one of {values:?}"))
}

/// A tone chosen: one of the phone's, or a song of the shared files, by its
/// path within them.
fn tone_of(value: &str, values: &[&str]) -> Result<String, String> {
    match value.strip_prefix(SONG) {
        Some(song) if is_shared(song) => Ok(value.to_owned()),
        Some(song) => Err(format!("{song:?} is no shared file")),
        None => one_of(value, values),
    }
}

/// Whether `path` may be a file's of the shared folders: within them.
fn is_shared(path: &str) -> bool {
    let parts = || path.split('/');
    (1..=MAX_SONG).contains(&path.len())
        && parts().count() > 1
        && parts().all(|part| !part.is_empty() && part != "." && part != "..")
        && !path.contains(char::is_control)
}

impl AccessPoint {
    /// Whether it may be set: a name the network knows, fields of no more
    /// than `MAX_POINT` bytes, and one of `AUTHS`.
    fn is_good(&self) -> bool {
        let fields = [&self.name, &self.apn, &self.username, &self.password];
        !self.apn.trim().is_empty()
            && fields.iter().all(|field| field.len() <= MAX_POINT)
            && AUTHS.contains(&self.auth.as_str())
    }
}

/// The keyboards in `value`, by commas: of `KEYBOARDS`, one at least, each
/// once.
fn keyboards(value: &str) -> Result<Vec<String>, String> {
    let mut chosen: Vec<String> = Vec::new();
    for each in value.split(',') {
        let each = one_of(each.trim(), &KEYBOARDS)?;
        if chosen.contains(&each) {
            return Err(format!("{each:?} is twice in {value:?}"));
        }
        chosen.push(each);
    }
    Ok(chosen)
}

fn flag(value: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("{value:?} is not true or false")),
    }
}

/// A phone's name, its spaces around it taken away: 32 characters at most,
/// none of them a control character.
fn device_name(value: &str) -> Result<String, String> {
    let name = value.trim();
    if name.chars().count() > 32 || name.chars().any(char::is_control) {
        return Err(format!("{value:?} is not a name of 32 characters at most"));
    }
    Ok(name.to_owned())
}

/// A whole number from `least` to `most`.
fn within(value: &str, (least, most): (u8, u8)) -> Result<u8, String> {
    value
        .parse::<u8>()
        .ok()
        .filter(|number| (least..=most).contains(number))
        .ok_or_else(|| format!("{value:?} is not a number from {least} to {most}"))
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
        // Whether the store's apps update by themselves is the Store's too.
        let stores = which == Setting::UpdateApps && self.may("store");
        if !self.may("system") && !stores {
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

    fn get_screen_lock(&mut self) -> wasmtime::Result<LockKind> {
        Ok(self.context.system.screen_lock)
    }

    fn set_screen_lock(&mut self, kind: LockKind) -> wasmtime::Result<()> {
        if self.may("system") {
            self.requests.screen_lock = Some(kind);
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

    fn wifi_doing(&mut self) -> wasmtime::Result<system::WifiActivity> {
        let told = self.may("system");
        Ok(if told { self.context.system.wifi_doing.clone() } else { WifiDoing::Off }.into())
    }

    fn wifi_leave(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::WifiLeave);
        Ok(())
    }

    fn wifi_online(&mut self) -> wasmtime::Result<Option<bool>> {
        Ok(self.context.system.wifi_online)
    }

    fn share_wifi(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::ShareWifi);
        Ok(())
    }

    fn wifi_code(&mut self) -> wasmtime::Result<Option<String>> {
        Ok(self.context.system.wifi_code.clone().filter(|_| self.may("system")))
    }

    fn get_newer_system(&mut self) -> wasmtime::Result<Option<system::NewerSystem>> {
        let newer = self.context.system.newer_system.clone().filter(|_| self.may("system"));
        Ok(newer.map(Into::into))
    }

    fn fetch_update(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::FetchUpdate);
        Ok(())
    }

    fn pause_update(&mut self, on: bool) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::PauseUpdate(on));
        Ok(())
    }

    fn restart_into_update(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::RestartIntoUpdate);
        Ok(())
    }

    fn wifi_saved(&mut self) -> wasmtime::Result<Vec<system::SavedNetwork>> {
        if !self.may("system") {
            return Ok(Vec::new());
        }
        let saved = self.context.system.wifi_saved.iter().cloned();
        Ok(saved
            .map(|WifiSaved { name, secured, auto_connect, hidden }| system::SavedNetwork {
                name,
                secured,
                auto_connect,
                hidden,
            })
            .collect())
    }

    fn set_wifi_auto_connect(&mut self, name: String, on: bool) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME {
            self.ask_system(SystemAsk::WifiAutoConnect { name, on });
        }
        Ok(())
    }

    fn wifi_join_hidden(&mut self, name: String, passphrase: String) -> wasmtime::Result<()> {
        if !name.is_empty() && name.len() <= MAX_NAME && passphrase.len() <= MAX_PASSPHRASE {
            self.ask_system(SystemAsk::WifiJoinHidden { name, passphrase });
        }
        Ok(())
    }

    fn wifi_details(&mut self) -> wasmtime::Result<Option<system::NetworkDetails>> {
        if !self.may("system") {
            return Ok(None);
        }
        let details = self.context.system.wifi_details.clone();
        Ok(details.map(|details| system::NetworkDetails {
            name: details.name,
            technology: details.technology,
            frequency_mhz: details.frequency_mhz,
            security: details.security,
            signal_dbm: details.signal_dbm,
            link_mbps: details.link_mbps,
            address: details.address,
            hardware_address: details.hardware_address,
        }))
    }

    fn get_data_usage(&mut self) -> wasmtime::Result<system::DataUsage> {
        let DataUsage { mobile_today, wifi_today, mobile_month, wifi_month } =
            if self.may("system") { self.context.system.data_usage } else { DataUsage::default() };
        Ok(system::DataUsage { mobile_today, wifi_today, mobile_month, wifi_month })
    }

    fn get_app_data_usage(&mut self) -> wasmtime::Result<Vec<system::AppDataUsage>> {
        if !self.may("system") {
            return Ok(Vec::new());
        }
        let apps = self.context.system.app_data_usage.iter().cloned();
        let each =
            |AppDataUsage { name, mobile, wifi }| system::AppDataUsage { name, mobile, wifi };
        Ok(apps.map(each).collect())
    }

    fn get_app_battery_usage(&mut self) -> wasmtime::Result<Vec<system::AppBatteryUsage>> {
        if !self.may("system") {
            return Ok(Vec::new());
        }
        let apps = self.context.system.app_battery_usage.iter().cloned();
        let each = |AppBatteryUsage { name, share }| system::AppBatteryUsage { name, share };
        Ok(apps.map(each).collect())
    }

    fn get_access_point(&mut self) -> wasmtime::Result<Option<system::AccessPoint>> {
        if !self.may("system") {
            return Ok(None);
        }
        let point = self.context.system.access_point.clone();
        Ok(point.map(|AccessPoint { name, apn, username, password, auth }| system::AccessPoint {
            name,
            apn,
            username,
            password,
            auth,
        }))
    }

    fn set_access_point(&mut self, point: Option<system::AccessPoint>) -> wasmtime::Result<()> {
        if !self.may("system") {
            return Ok(());
        }
        let point = point.map(|system::AccessPoint { name, apn, username, password, auth }| {
            AccessPoint { name, apn, username, password, auth }
        });
        if point.as_ref().is_none_or(AccessPoint::is_good) {
            self.context.system.access_point = point;
            self.requests.system_changed = true;
        }
        Ok(())
    }

    fn reset_networks(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::ResetNetworks);
        Ok(())
    }

    fn wifi_join(&mut self, name: String, passphrase: String) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME && passphrase.len() <= MAX_PASSPHRASE {
            self.ask_system(SystemAsk::WifiJoin { name, passphrase });
        }
        Ok(())
    }

    fn get_switch(&mut self, which: Switch) -> wasmtime::Result<Option<bool>> {
        Ok(*self.context.system.switches.of(which))
    }

    fn set_switch(&mut self, which: Switch, on: bool) -> wasmtime::Result<()> {
        if !self.may("system") {
            return Ok(());
        }
        if let Some(switch) = self.context.system.switches.of(which) {
            *switch = on;
            self.requests.system_changed = true;
        }
        Ok(())
    }

    fn get_volte(&mut self) -> wasmtime::Result<VolteStanding> {
        Ok(self.context.system.volte_standing())
    }

    fn get_video_calls(&mut self) -> wasmtime::Result<VolteStanding> {
        Ok(self.context.system.video_standing())
    }

    fn get_mobile_network(&mut self) -> wasmtime::Result<Option<system::MobileNetwork>> {
        let network = self.context.system.mobile_network.clone();
        Ok(network.map(|MobileNetwork { operator, strength, kind, roaming }| {
            system::MobileNetwork { operator, strength, kind, roaming }
        }))
    }

    fn get_network_choice(&mut self) -> wasmtime::Result<system::NetworkChoice> {
        let choice = if self.may("system") {
            self.context.system.network_choice.clone()
        } else {
            NetworkChoice::default()
        };
        let found = choice.found.map(|found| {
            found
                .into_iter()
                .map(|FoundNetwork { code, name, kind, status }| system::FoundNetwork {
                    code,
                    name,
                    kind,
                    status,
                })
                .collect()
        });
        Ok(system::NetworkChoice { scanning: choice.scanning, found, chosen: choice.chosen })
    }

    fn get_hotspot(&mut self) -> wasmtime::Result<Option<system::Hotspot>> {
        let hotspot = self.context.system.hotspot.clone().filter(|_| self.may("system"));
        Ok(hotspot.map(|Hotspot { on, changing, setup, joined, blocked, failed }| {
            let HotspotSetup { name, password, band, metered } = setup;
            let told = |devices: Vec<JoinedDevice>| {
                let devices = devices.into_iter();
                let told = |JoinedDevice { address, name }| system::JoinedDevice { address, name };
                devices.map(told).collect()
            };
            system::Hotspot {
                on,
                changing,
                setup: system::HotspotSetup { name, password, band, metered },
                joined: told(joined),
                blocked: told(blocked),
                failed,
            }
        }))
    }

    fn set_hotspot(&mut self, setup: system::HotspotSetup) -> wasmtime::Result<Result<(), String>> {
        let system::HotspotSetup { name, password, band, metered } = setup;
        let setup = HotspotSetup { name, password, band, metered };
        let fits = setup.fits();
        if fits.is_ok() {
            self.ask_system(SystemAsk::SetHotspot(setup));
        }
        Ok(fits)
    }

    fn turn_hotspot(&mut self, on: bool) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::TurnHotspot(on));
        Ok(())
    }

    fn keep_off_hotspot(&mut self, address: String, off: bool) -> wasmtime::Result<()> {
        // It is one the phone told of.
        let hotspot = self.context.system.hotspot.iter();
        let mut known = hotspot.flat_map(|it| it.joined.iter().chain(&it.blocked));
        if known.any(|device| device.address == address) {
            self.ask_system(SystemAsk::KeepOffHotspot { address, off });
        }
        Ok(())
    }

    fn get_tethering(&mut self) -> wasmtime::Result<Option<system::Tethering>> {
        let tethering = self.context.system.tethering.clone().filter(|_| self.may("system"));
        Ok(tethering.map(|Tethering { on, changing, computer, failed }| system::Tethering {
            on,
            changing,
            computer,
            failed,
        }))
    }

    fn turn_tethering(&mut self, on: bool) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::TurnTethering(on));
        Ok(())
    }

    fn get_default_apps(&mut self) -> wasmtime::Result<Vec<system::DefaultApp>> {
        if !self.may("system") {
            return Ok(Vec::new());
        }
        let all = self.context.system.default_apps.iter().cloned();
        Ok(all
            .map(|DefaultApp { kind, app, able }| system::DefaultApp { kind, app, able })
            .collect())
    }

    fn set_default_app(&mut self, kind: String, app: String) -> wasmtime::Result<()> {
        let mut all = self.context.system.default_apps.iter();
        if all.any(|each| each.kind == kind && each.able.contains(&app)) {
            self.ask_system(SystemAsk::SetDefaultApp { kind, app });
        }
        Ok(())
    }

    fn get_medical(&mut self) -> wasmtime::Result<system::Medical> {
        if !self.may("system") {
            return Ok(told(Medical::default()));
        }
        Ok(told(self.context.system.medical.clone()))
    }

    fn set_medical(&mut self, medical: system::Medical) -> wasmtime::Result<Result<(), String>> {
        let system::Medical { name, blood, allergies, medicines, notes } = medical;
        let medical = Medical { name, blood, allergies, medicines, notes };
        Ok(medical.checked().map(|medical| self.ask_system(SystemAsk::SetMedical(medical))))
    }

    fn get_emergency_contacts(&mut self) -> wasmtime::Result<Vec<system::EmergencyContact>> {
        if !self.may("system") {
            return Ok(Vec::new());
        }
        let all = self.context.system.emergency_contacts.iter().cloned();
        Ok(all
            .map(|EmergencyContact { name, number }| system::EmergencyContact { name, number })
            .collect())
    }

    fn set_emergency_contacts(
        &mut self,
        contacts: Vec<system::EmergencyContact>,
    ) -> wasmtime::Result<()> {
        let contacts = contacts
            .into_iter()
            .map(|system::EmergencyContact { name, number }| EmergencyContact { name, number });
        self.ask_system(SystemAsk::SetEmergencyContacts(emergency::kept(contacts)));
        Ok(())
    }

    fn scan_networks(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::ScanNetworks);
        Ok(())
    }

    fn choose_network(&mut self, code: String) -> wasmtime::Result<()> {
        let fits = code.is_empty()
            || ((5..=6).contains(&code.len()) && code.bytes().all(|digit| digit.is_ascii_digit()));
        if fits {
            self.ask_system(SystemAsk::ChooseNetwork(code));
        }
        Ok(())
    }

    fn get_battery(&mut self) -> wasmtime::Result<Option<system::Battery>> {
        let battery = self.context.system.battery;
        Ok(battery.map(|Battery { percent, charging }| system::Battery { percent, charging }))
    }

    fn get_screen_timeout(&mut self) -> wasmtime::Result<u32> {
        Ok(self.context.system.screen_timeout)
    }

    fn set_screen_timeout(&mut self, seconds: u32) -> wasmtime::Result<()> {
        if self.may("system") && SCREEN_TIMEOUTS.contains(&seconds) {
            self.context.system.screen_timeout = seconds;
            self.requests.system_changed = true;
        }
        Ok(())
    }

    fn get_refresh_rates(&mut self) -> wasmtime::Result<Vec<u32>> {
        Ok(self.context.system.refresh_rates.clone())
    }

    fn get_refresh_rate(&mut self) -> wasmtime::Result<u32> {
        Ok(self.context.system.refresh_rate)
    }

    fn set_refresh_rate(&mut self, hertz: u32) -> wasmtime::Result<()> {
        if self.may("system") && self.context.system.refresh_rates.contains(&hertz) {
            self.context.system.refresh_rate = hertz;
            self.requests.system_changed = true;
        }
        Ok(())
    }

    fn get_wakers(&mut self) -> wasmtime::Result<system::Wakers> {
        let Wakers { double_tap, raised } = self.context.system.wakers;
        Ok(system::Wakers { double_tap, raised })
    }

    fn get_battery_saver(&mut self) -> wasmtime::Result<bool> {
        Ok(self.context.system.power.saver)
    }

    fn set_battery_saver(&mut self, on: bool) -> wasmtime::Result<()> {
        if self.may("system") {
            self.context.system.power.saver = on;
            self.requests.system_changed = true;
        }
        Ok(())
    }

    fn get_charging(&mut self) -> wasmtime::Result<Option<system::Charging>> {
        let charging = self.context.system.power.charging;
        Ok(charging.map(
            |Charging { charger, milliwatts, minutes_to_full, temperature, empties }| {
                system::Charging { charger, milliwatts, minutes_to_full, temperature, empties }
            },
        ))
    }

    fn get_battery_health(&mut self) -> wasmtime::Result<Option<system::BatteryHealth>> {
        let health = self.context.system.battery_health.clone();
        Ok(health.map(|health| system::BatteryHealth {
            design_mah: health.design_mah,
            full_mah: health.full_mah,
            technology: health.technology,
            millivolts: health.millivolts,
            temperature: health.temperature,
        }))
    }

    fn measure(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::Measure);
        Ok(())
    }

    fn get_storage(&mut self) -> wasmtime::Result<Option<system::Storage>> {
        if !self.may("system") {
            return Ok(None);
        }
        let storage = self.context.system.storage.clone();
        Ok(storage.map(|StorageUse { total, free, parts }| system::Storage { total, free, parts }))
    }

    fn get_memory_use(&mut self) -> wasmtime::Result<Option<system::MemoryUse>> {
        let used = self.context.system.memory_use.filter(|_| self.may("system"));
        Ok(used.map(|MemoryUse { size, stored, compressed }| system::MemoryUse {
            size,
            stored,
            compressed,
        }))
    }

    fn get_apps(&mut self) -> wasmtime::Result<Vec<system::AppInfo>> {
        if !self.may("system") {
            return Ok(Vec::new());
        }
        let apps = self.context.system.apps.iter().cloned();
        Ok(apps
            .map(|app| system::AppInfo {
                name: app.name,
                title: app.title,
                version: app.version,
                from_store: app.from_store,
                size: app.size,
                data: app.data,
                needs: app.needs,
                denied: app.denied,
                notifications: app.notifications,
                floating: app.floating,
                badges: app.badges,
                running: app.running,
            })
            .collect())
    }

    fn get_app_icon(&mut self, name: String) -> wasmtime::Result<Option<Vec<u8>>> {
        if !self.may("system") {
            return Ok(None);
        }
        let app = self.context.system.apps.iter().find(|app| app.name == name);
        Ok(app.and_then(|app| app.icon.as_deref()).map(<[u8]>::to_vec))
    }

    fn set_app_notifications(&mut self, name: String, on: bool) -> wasmtime::Result<()> {
        self.change_app(&name, |app| app.notifications = on);
        Ok(())
    }

    fn set_app_floating(&mut self, name: String, on: bool) -> wasmtime::Result<()> {
        self.change_app(&name, |app| app.floating = on);
        Ok(())
    }

    fn set_app_badges(&mut self, name: String, on: bool) -> wasmtime::Result<()> {
        self.change_app(&name, |app| app.badges = on);
        Ok(())
    }

    fn set_app_need(&mut self, name: String, need: String, allowed: bool) -> wasmtime::Result<()> {
        self.change_app(&name, |app| {
            if !app.needs.contains(&need) {
                return;
            }
            app.denied.retain(|denied| *denied != need);
            if !allowed {
                app.denied.push(need);
            }
        });
        Ok(())
    }

    fn get_local_time(&mut self) -> wasmtime::Result<system::LocalTime> {
        let told =
            if self.may("system") { self.context.system.local_time } else { LocalTime::default() };
        let LocalTime { year, month, day, hour, minute } = told;
        Ok(system::LocalTime { year, month, day, hour, minute })
    }

    fn set_local_time(&mut self, time: system::LocalTime) -> wasmtime::Result<()> {
        let system::LocalTime { year, month, day, hour, minute } = time;
        let time = LocalTime { year, month, day, hour, minute };
        if time.fits() {
            self.ask_system(SystemAsk::SetTime(time));
        }
        Ok(())
    }

    fn get_wellbeing(&mut self) -> wasmtime::Result<system::Wellbeing> {
        let Wellbeing { days, unlocks, notifications, apps } = if self.may("system") {
            self.context.system.wellbeing.clone()
        } else {
            Wellbeing::default()
        };
        Ok(system::Wellbeing { days, unlocks, notifications, apps })
    }

    fn preview_tone(&mut self, kind: ToneKind, name: String) -> wasmtime::Result<()> {
        if tone_of(&name, tones(kind)).is_ok() {
            self.ask_system(SystemAsk::PreviewTone { kind, name });
        }
        Ok(())
    }

    fn tone_length(&mut self, kind: ToneKind, name: String) -> wasmtime::Result<u32> {
        let lengths = &self.context.system.tone_lengths;
        let of = lengths.iter().find(|(each, called, _)| *each == kind && *called == name);
        Ok(of.map_or(0, |(_, _, length)| *length))
    }

    fn preview_heard(&mut self) -> wasmtime::Result<Option<(String, u8)>> {
        Ok(self.context.system.tone_heard.clone())
    }

    fn stop_preview(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::StopPreview);
        Ok(())
    }

    fn speak(&mut self, text: String) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::Speak(text.chars().take(MOST_SAID).collect()));
        Ok(())
    }

    fn stop_speaking(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::StopSpeaking);
        Ok(())
    }

    fn edit_look(&mut self, look: PhoneLook) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::EditLook(look));
        Ok(())
    }

    fn look_picture(&mut self, look: PhoneLook, into: u32) -> wasmtime::Result<Option<u32>> {
        let shown = self.may("system").then(|| self.show_look(look, into)).flatten();
        let asked = self.requests.system.contains(&SystemAsk::DrawLooks);
        if shown.is_none() && !asked {
            self.ask_system(SystemAsk::DrawLooks);
        }
        Ok(shown)
    }

    fn wallpapers(&mut self) -> wasmtime::Result<Vec<String>> {
        let grounds = self.context.system.looks.grounds.iter();
        Ok(grounds.map(|(name, _)| name.clone()).collect())
    }

    fn get_wallpaper(&mut self, look: PhoneLook) -> wasmtime::Result<String> {
        Ok(self.context.system.looks.ground_of(look).to_owned())
    }

    fn set_wallpaper(&mut self, look: PhoneLook, name: String) -> wasmtime::Result<()> {
        if self.context.system.looks.grounds.iter().any(|(each, _)| *each == name) {
            self.ask_system(SystemAsk::SetWallpaper { look, name });
        }
        Ok(())
    }

    fn wallpaper_picture(&mut self, name: String, into: u32) -> wasmtime::Result<Option<u32>> {
        let shown = self.may("system").then(|| self.show_ground(&name, into)).flatten();
        let asked = self.requests.system.contains(&SystemAsk::DrawWallpapers);
        if shown.is_none() && !asked {
            self.ask_system(SystemAsk::DrawWallpapers);
        }
        Ok(shown)
    }

    fn get_private_dns(&mut self) -> wasmtime::Result<system::PrivateDns> {
        let PrivateDns { mode, provider, standing } = if self.may("system") {
            self.context.system.private_dns.clone()
        } else {
            PrivateDns::default()
        };
        Ok(system::PrivateDns { mode, provider, standing })
    }

    fn set_private_dns(
        &mut self,
        mode: DnsMode,
        provider: String,
    ) -> wasmtime::Result<Result<(), String>> {
        Ok(PrivateDns::provider_of(mode, &provider).map(|provider| {
            self.ask_system(SystemAsk::SetPrivateDns { mode, provider });
        }))
    }

    fn get_certificates(&mut self) -> wasmtime::Result<Vec<system::Certificate>> {
        if !self.may("system") {
            return Ok(Vec::new());
        }
        let certificates = self.context.system.certificates.installed.iter().cloned();
        let each = |Certificate { sha256, name, issuer, since, until }| system::Certificate {
            sha256,
            name,
            issuer,
            since,
            until,
        };
        Ok(certificates.map(each).collect())
    }

    fn find_certificate_files(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::FindCertificateFiles);
        Ok(())
    }

    fn get_certificate_files(&mut self) -> wasmtime::Result<Vec<String>> {
        let may = self.may("system");
        Ok(if may { self.context.system.certificates.files.clone() } else { Vec::new() })
    }

    fn install_certificate(&mut self, file: String) -> wasmtime::Result<()> {
        if self.context.system.certificates.files.contains(&file) {
            self.ask_system(SystemAsk::InstallCertificate(file));
        }
        Ok(())
    }

    fn delete_certificate(&mut self, sha256: String) -> wasmtime::Result<()> {
        if self.context.system.certificates.installed.iter().any(|each| each.sha256 == sha256) {
            self.ask_system(SystemAsk::DeleteCertificate(sha256));
        }
        Ok(())
    }

    fn get_vpns(&mut self) -> wasmtime::Result<system::Vpns> {
        Ok(self.vpns())
    }

    fn turn_vpn(&mut self, on: bool) -> wasmtime::Result<()> {
        self.ask_vpn(VpnAsk::Turn(on));
        Ok(())
    }

    fn set_vpn_always(&mut self, always: bool) -> wasmtime::Result<()> {
        self.ask_vpn(VpnAsk::Always(always));
        Ok(())
    }

    fn choose_vpn(&mut self, id: u32) -> wasmtime::Result<()> {
        self.ask_vpn(VpnAsk::Choose(id));
        Ok(())
    }

    fn find_vpn_files(&mut self) -> wasmtime::Result<()> {
        self.ask_vpn(VpnAsk::FindFiles);
        Ok(())
    }

    fn add_vpn_file(&mut self, file: String) -> wasmtime::Result<()> {
        self.ask_vpn(VpnAsk::AddFile(file));
        Ok(())
    }

    fn add_vpn(&mut self, name: String, config: String, by_field: bool) -> wasmtime::Result<()> {
        self.add_vpn_text(&name, config, by_field);
        Ok(())
    }

    fn delete_vpn(&mut self, id: u32) -> wasmtime::Result<()> {
        self.ask_vpn(VpnAsk::Delete(id));
        Ok(())
    }

    fn stop_app(&mut self, name: String) -> wasmtime::Result<()> {
        if self.knows_app(&name) {
            self.ask_system(SystemAsk::StopApp(name));
        }
        Ok(())
    }

    fn clear_app_data(&mut self, name: String) -> wasmtime::Result<()> {
        if self.knows_app(&name) {
            self.ask_system(SystemAsk::ClearAppData(name));
        }
        Ok(())
    }

    fn uninstall_app(&mut self, name: String) -> wasmtime::Result<()> {
        let from_store =
            self.context.system.apps.iter().any(|app| app.name == name && app.from_store);
        if from_store {
            self.ask_system(SystemAsk::UninstallApp(name));
        }
        Ok(())
    }
}

impl AppState {
    pub(crate) fn ask_system(&mut self, ask: SystemAsk) {
        if self.may("system") {
            self.ask_any(ask);
        }
    }

    /// Of a kind the Store app may ask too.
    pub(crate) fn ask_any(&mut self, ask: SystemAsk) {
        let may = self.may("system") || self.may("store");
        if may && self.requests.system.len() < MAX_ASKS {
            self.requests.system.push(ask);
        }
    }

    /// Whether the phone has an app named `name`.
    pub(crate) fn knows_app(&self, name: &str) -> bool {
        self.context.system.apps.iter().any(|app| app.name == name)
    }

    /// The app named `name` changed by `change`, for the phone to take, if
    /// this app may change its settings and the phone has it.
    fn change_app(&mut self, name: &str, change: impl FnOnce(&mut AppInfo)) {
        if !self.may("system") {
            return;
        }
        if let Some(app) = self.context.system.apps.iter_mut().find(|app| app.name == name) {
            change(app);
            self.requests.system_changed = true;
        }
    }
}

/// What an app that may not change the phone's settings is told.
const NOT_SYSTEM: &str = "the app's manifest does not need system";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hotspot_is_named_and_its_password_long_enough() {
        let fits = |name: &str, password: &str, band: &str| {
            let (name, password, band) = (name.to_owned(), password.to_owned(), band.to_owned());
            HotspotSetup { name, password, band, metered: true }.fits().is_ok()
        };
        assert!(fits("Bek phone", "12345678", "2.4") && fits("Bek phone", "12345678", "5"));
        assert!(!fits("Bek phone", "12345678", "6"));
        assert!(!fits("", "12345678", "5") && !fits("a/b", "12345678", "5"));
        assert!(!fits("Bek phone", "1234567", "5") && !fits("Bek phone", "parolʻparol", "5"));
        let setup = HotspotSetup { password: "not to be said".to_owned(), ..Default::default() };
        let hotspot = Hotspot { setup, ..Hotspot::default() };
        assert!(!format!("{hotspot:?}").contains("not to be said"));
    }

    #[test]
    fn the_hotspots_limits_are_within_their_bounds() {
        let mut system = System::default();
        for (which, good, bad) in [
            (Setting::HotspotLimitSize, "1500", "0"),
            (Setting::HotspotLimitDoes, "tell", "none"),
            (Setting::HotspotMost, "6", "7"),
            (Setting::Sos, "true", "on"),
            (Setting::SosNumber, "103", "help"),
            (Setting::SosMessage, "false", "no"),
            (Setting::MedicalShown, "false", ""),
            (Setting::HotspotIdleOff, "true", "yes"),
        ] {
            assert!(system.set(which, bad).is_err());
            assert!(system.set(which, good).is_ok());
            assert_eq!(system.get(which), good);
        }
    }

    #[test]
    fn a_private_dns_provider_is_a_hosts_name() {
        let of = |typed| PrivateDns::provider_of(DnsMode::Provider, typed);
        assert_eq!(of(" DNS.Google. ").as_deref(), Ok("dns.google"));
        assert_eq!(of("one.one.one.one").as_deref(), Ok("one.one.one.one"));
        for typed in ["", "dns", "1.1.1.1", "dns..google", "-a.example", "a b.example", "ʻ.uz"] {
            assert!(of(typed).is_err(), "{typed}");
        }
        assert!(of("https://dns.google").is_err() && of("dns.google/x").is_err());
        assert!(of(&format!("{}.example", "a".repeat(64))).is_err());
        assert_eq!(PrivateDns::provider_of(DnsMode::Off, "").as_deref(), Ok(""));
    }

    #[test]
    fn a_time_set_by_hand_fits_its_bounds() {
        let time = LocalTime { year: 2026, month: 12, day: 22, hour: 17, minute: 5 };
        assert!(time.fits());
        assert!(!LocalTime { month: 13, ..time }.fits());
        assert!(!LocalTime { hour: 24, ..time }.fits());
        assert!(!LocalTime { year: 1999, ..time }.fits());
        assert!(!LocalTime::default().fits());
    }

    #[test]
    fn a_screen_lock_is_asked_for_only_by_an_app_that_needs_system() {
        let mut state = crate::calls::tests::state(&[]);
        state.set_screen_lock(LockKind::Pattern).unwrap();
        assert_eq!(state.requests.screen_lock, None);
        let mut state = crate::calls::tests::state(&["system"]);
        state.set_screen_lock(LockKind::Pattern).unwrap();
        state.set_screen_lock(LockKind::Password).unwrap();
        assert_eq!(state.requests.screen_lock, Some(LockKind::Password), "the last asked");
        assert_eq!(state.get_screen_lock().unwrap(), LockKind::None, "not set by asking");
    }

    #[test]
    fn a_kind_is_handed_only_to_an_app_that_opens_it() {
        let web = DefaultApp {
            kind: "web".to_owned(),
            app: "browser".to_owned(),
            able: vec!["browser".to_owned(), "surfer".to_owned()],
        };
        let asked = |needs: &[&str]| {
            let mut state = crate::calls::tests::state(needs);
            state.context.system.default_apps = vec![web.clone()];
            for (kind, app) in [("web", "notes"), ("camera", "surfer"), ("web", "surfer")] {
                state.set_default_app(kind.to_owned(), app.to_owned()).unwrap();
            }
            (state.get_default_apps().unwrap().len(), state.requests.system)
        };
        let surfer = SystemAsk::SetDefaultApp { kind: "web".to_owned(), app: "surfer".to_owned() };
        assert_eq!(asked(&["system"]), (1, vec![surfer]));
        assert_eq!(asked(&[]), (0, Vec::new()), "none of its business");
    }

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
    fn an_option_takes_only_its_values() {
        let mut system = System::default();
        assert!(system.set(Setting::RingVolume, "0").is_ok());
        assert!(system.set(Setting::AlarmVolume, "101").is_err());
        assert!(system.set(Setting::BatteryStyle, "beside").is_ok());
        assert!(system.set(Setting::BatteryStyle, "round").is_err());
        assert_eq!(system.get(Setting::BatteryStyle), "beside");
        assert!(system.set(Setting::HoldDelay, "long").is_ok());
        assert!(system.set(Setting::Haptics, "false").is_ok());
        assert_eq!(system.get(Setting::Haptics), "false");
    }

    #[test]
    fn the_sounds_are_the_phones_own_and_their_balance_a_percent() {
        let mut system = System::default();
        assert_eq!(system.get(Setting::Ringtone), "rise");
        assert!(system.set(Setting::Ringtone, "caravan").is_ok());
        assert!(system.set(Setting::Ringtone, "chime").is_err(), "a notification's");
        assert!(system.set(Setting::NotificationTone, "none").is_ok());
        assert!(system.set(Setting::AlarmTone, "").is_err());
        assert_eq!(system.get(Setting::DialTones), "true");
        assert!(system.set(Setting::TapSounds, "true").is_ok());
        assert_eq!(system.get(Setting::AudioBalance), "50");
        assert!(system.set(Setting::AudioBalance, "0").is_ok());
        assert!(system.set(Setting::AudioBalance, "101").is_err());
        assert!(system.set(Setting::MonoAudio, "both").is_err());
        for kind in [ToneKind::Ringtone, ToneKind::Notification, ToneKind::Alarm] {
            assert_eq!(tones(kind).last(), Some(&"none"));
        }
    }

    #[test]
    fn what_is_felt_has_a_strength_that_is_never_none() {
        let mut system = System::default();
        for strength in [Setting::VibrationStrength, Setting::TouchStrength] {
            assert!(system.set(strength, "10").is_ok());
            assert!(system.set(strength, "0").is_err(), "its switch turns it off");
            assert_eq!(system.get(strength), "10");
        }
        assert_eq!(system.get(Setting::KeyboardSound), "false");
        assert!(system.set(Setting::KeyboardSound, "true").is_ok());
        assert!(system.set(Setting::VibrateAlarms, "sometimes").is_err());
    }

    #[test]
    fn the_keyboards_are_one_at_least_each_once_in_their_order() {
        let mut system = System::default();
        assert_eq!(system.get(Setting::Keyboards), "uz,uz-new,uz-cyrl,ru,en");
        assert!(system.set(Setting::Keyboards, "en,ru").is_ok());
        assert_eq!(system.get(Setting::Keyboards), "en,ru");
        assert!(system.set(Setting::Keyboards, "").is_err());
        assert!(system.set(Setting::Keyboards, "en,en").is_err());
        assert!(system.set(Setting::Keyboards, "en,de").is_err());
        assert_eq!(system.get(Setting::Keyboards), "en,ru");
    }

    #[test]
    fn an_access_point_needs_its_networks_name_and_a_way_of_giving_a_password() {
        let point = AccessPoint {
            name: "Uzmobile".to_owned(),
            apn: "internet.example".to_owned(),
            username: String::new(),
            password: String::new(),
            auth: "none".to_owned(),
        };
        assert!(point.is_good());
        assert!(!AccessPoint { apn: " ".to_owned(), ..point.clone() }.is_good());
        assert!(!AccessPoint { auth: "md5".to_owned(), ..point.clone() }.is_good());
        let mut system = System::default();
        assert_eq!(system.get(Setting::NetworkMode), "4g");
        assert!(system.set(Setting::NetworkMode, "3g").is_ok());
        assert!(system.set(Setting::NetworkMode, "5g").is_err());
        assert!(system.set(Setting::DataRoaming, "true").is_ok());
        assert!(system.set(Setting::ReadingWarmth, "5").is_err());
        assert!(system.set(Setting::ReadingWarmth, "70").is_ok());
        assert!(system.set(Setting::DisplaySize, "large").is_ok());
        assert!(system.set(Setting::DisplaySize, "huge").is_err());
        assert!(system.set(Setting::DarkFrom, "23").is_ok());
        assert!(system.set(Setting::DarkUntil, "24").is_err());
        assert!(system.set(Setting::LockNotifications, "hidden").is_ok());
        assert!(system.set(Setting::ColourScheme, "vivid").is_ok());
        assert!(system.set(Setting::ColourTemperature, "hot").is_err());
        assert!(system.set(Setting::CorrectionMode, "grayscale").is_ok());
        assert!(system.set(Setting::ColourInversion, "true").is_ok());
        assert!(system.set(Setting::QuietCalls, "contacts").is_ok());
        assert!(system.set(Setting::QuietCalls, "friends").is_err());
        assert!(system.set(Setting::QuietUntil, "6").is_ok());
        assert!(system.set(Setting::PowerTwice, "torch").is_ok());
        assert!(system.set(Setting::TextSize, "130").is_ok());
        assert!(system.set(Setting::TextSize, "200").is_err());
        assert!(system.set(Setting::DeviceName, " Bek X3 ").is_ok());
        assert_eq!(system.get(Setting::DeviceName), "Bek X3");
        assert!(system.set(Setting::DeviceName, "a\tb").is_err());
        assert!(system.set(Setting::MemoryExtension, "3").is_ok());
        assert!(system.set(Setting::MemoryExtension, "5").is_err());
        assert!(system.set(Setting::LockRight, "camera").is_ok());
        assert!(system.set(Setting::LockLeft, "compass").is_err());
        assert!(system.set(Setting::PowerTwice, "wallet").is_err());
    }

    #[test]
    fn calls_over_4g_stand_as_the_modem_says_while_they_are_on() {
        let mut system = System { volte: VolteStanding::On, ..System::default() };
        assert_eq!(system.volte_standing(), VolteStanding::Off, "a phone without a modem");
        system.switches.volte = Some(false);
        assert_eq!(system.volte_standing(), VolteStanding::Off, "turned off");
        system.switches.volte = Some(true);
        assert_eq!(system.volte_standing(), VolteStanding::On);
        system.volte = VolteStanding::Off;
        assert_eq!(system.volte_standing(), VolteStanding::Registering, "just turned on");
    }

    #[test]
    fn calls_with_pictures_stand_as_calls_over_4g_until_these_are_there() {
        let mut system = System { volte: VolteStanding::Waiting, ..System::default() };
        system.switches.volte = Some(true);
        system.video_calls = VolteStanding::NotOffered;
        assert_eq!(system.video_standing(), VolteStanding::Off, "a phone without them");
        system.switches.video_calls = Some(true);
        assert_eq!(system.video_standing(), VolteStanding::Waiting);
        system.volte = VolteStanding::On;
        assert_eq!(system.video_standing(), VolteStanding::NotOffered);
        system.video_calls = VolteStanding::Off;
        assert_eq!(system.video_standing(), VolteStanding::Registering, "just turned on");
        system.switches.volte = Some(false);
        assert_eq!(system.video_standing(), VolteStanding::Off, "none without calls over 4G");
    }

    #[test]
    fn the_phone_is_gone_about_by_its_buttons_until_the_person_chooses_gestures() {
        let mut system = System::default();
        assert_eq!(system.get(Setting::Navigation), "buttons");
        assert!(system.set(Setting::Navigation, "gestures").is_ok());
        assert!(system.set(Setting::Navigation, "trackball").is_err());
        assert_eq!(system.get(Setting::Navigation), "gestures");
        assert!(system.set(Setting::HideIndicator, "true").is_ok());
        assert_eq!(system.get(Setting::HideIndicator), "true");
        assert_eq!(system.get(Setting::OneHanded), "false");
        assert!(system.set(Setting::OneHanded, "true").is_ok());
    }

    #[test]
    fn the_lock_screen_is_edited_by_a_hold_until_the_person_turns_that_off() {
        let mut system = System::default();
        assert_eq!(system.get(Setting::HoldToEdit), "true");
        assert!(system.set(Setting::HoldToEdit, "false").is_ok());
        assert_eq!(system.get(Setting::HoldToEdit), "false");
        assert!(system.set(Setting::HoldToEdit, "often").is_err());
    }

    #[test]
    fn apps_float_in_windows_until_the_person_turns_that_off() {
        let mut system = System::default();
        for switch in [Setting::FloatingWindows, Setting::PullNotifications] {
            assert_eq!(system.get(switch), "true");
            assert!(system.set(switch, "sometimes").is_err());
            assert!(system.set(switch, "false").is_ok());
            assert_eq!(system.get(switch), "false");
        }
    }

    #[test]
    fn the_home_screen_is_as_it_was_until_the_person_changes_it() {
        let mut system = System::default();
        let settings = [
            (Setting::HomeSearch, "true", "false", "maybe"),
            (Setting::HomeSwipeUp, "none", "app-finder", "notifications"),
            (Setting::HomeSwipeDown, "app-finder", "control-centre", "camera"),
            (Setting::FillHomeCells, "true", "false", ""),
            (Setting::LockHomeLayout, "false", "true", "1"),
            (Setting::HideAppNames, "false", "true", "yes"),
            (Setting::HomeLayout, "4x5", "5x6", "9x9"),
            (Setting::RecentsLayout, "horizontal", "vertical", "stacked"),
        ];
        for (which, first, other, wrong) in settings {
            assert_eq!(system.get(which), first, "{which:?}");
            assert!(system.set(which, wrong).is_err(), "{which:?}");
            assert!(system.set(which, other).is_ok(), "{which:?}");
            assert_eq!(system.get(which), other, "{which:?}");
        }
    }

    #[test]
    fn what_helps_who_sees_hears_or_moves_less_well_is_off_until_it_is_chosen() {
        let mut system = System::default();
        let switches = [
            Setting::Magnification,
            Setting::HighContrastText,
            Setting::RemoveAnimations,
            Setting::FlashCamera,
            Setting::FlashScreen,
            Setting::VolumeShortcutLocked,
            Setting::AccessibilityMenu,
            Setting::QuickBall,
            Setting::ScreenReader,
            Setting::ScreenReaderSecrets,
        ];
        for switch in switches {
            assert_eq!(system.get(switch), "false");
            assert!(system.set(switch, "true").is_ok());
            assert_eq!(system.get(switch), "true");
        }
        let choices: [(Setting, &[&str]); 3] = [
            (Setting::ActionTime, &ACTION_TIMES),
            (Setting::FlashColour, &FLASH_COLOURS),
            (Setting::VolumeShortcut, &VOLUME_SHORTCUTS),
        ];
        for (choice, values) in choices {
            assert_eq!(system.get(choice), values[0]);
            for value in values {
                assert!(system.set(choice, value).is_ok());
                assert_eq!(system.get(choice), *value);
            }
            assert!(system.set(choice, "talkback").is_err());
        }
    }

    #[test]
    fn the_voice_speaks_at_its_own_rate_and_pitch_until_others_are_chosen() {
        let mut system = System::default();
        let bounds = [
            (Setting::SpeechRate, "100", ["50", "250"], ["49", "251"]),
            (Setting::SpeechPitch, "50", ["0", "100"], ["-1", "101"]),
            (Setting::SpeechVolume, "80", ["10", "100"], ["9", "loud"]),
        ];
        for (setting, own, takes, refuses) in bounds {
            assert_eq!(system.get(setting), own);
            for value in takes {
                assert!(system.set(setting, value).is_ok());
                assert_eq!(system.get(setting), value);
            }
            assert!(refuses.iter().all(|value| system.set(setting, value).is_err()));
        }
    }

    #[test]
    fn each_button_held_does_what_was_chosen_for_it() {
        let mut system = System::default();
        for held in [Setting::HoldRecents, Setting::HoldHome, Setting::HoldBack] {
            assert_eq!(system.get(held), "none");
            assert!(system.set(held, "assistant").is_err());
        }
        assert!(system.set(Setting::HoldRecents, "last-app").is_ok());
        assert!(system.set(Setting::HoldHome, "torch").is_ok());
        assert!(system.set(Setting::HoldBack, "close-app").is_ok());
        assert_eq!(system.get(Setting::HoldRecents), "last-app");
        assert_eq!(system.get(Setting::HoldHome), "torch");
        assert_eq!(system.get(Setting::HoldBack), "close-app");
        assert!(system.set(Setting::RestButtons, "true").is_ok());
        assert_eq!(system.get(Setting::RestButtons), "true");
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

    #[test]
    fn each_switch_is_its_own_and_none_is_one_the_phone_has_not() {
        let mut switches =
            Switches { wifi: Some(true), silent: Some(false), ..Switches::default() };
        *switches.of(Switch::Silent) = Some(true);
        assert_eq!((switches.wifi, switches.silent), (Some(true), Some(true)));
        assert_eq!(*switches.of(Switch::Bluetooth), None);
        assert_eq!(*switches.of(Switch::MobileData), None);
    }

    #[test]
    fn the_screens_timeouts_go_from_short_to_long_and_then_for_ever() {
        let (last, timed) = SCREEN_TIMEOUTS.split_last().unwrap();
        assert_eq!(*last, 0);
        assert!(timed.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(SCREEN_TIMEOUTS.contains(&System::default().screen_timeout));
    }
}
