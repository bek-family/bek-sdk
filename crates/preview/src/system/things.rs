//! The invented phone's radios, battery, storage and apps.

use apphost::{ALARM_TONES, NOTIFICATION_TONES, RINGTONES};
use apphost::{
    AppBatteryUsage, AppDataUsage, AppInfo, Battery, BatteryHealth, BluetoothDevice, BluetoothKind,
    BluetoothState, DataUsage, DefaultApp, EmergencyContact, Hotspot, HotspotSetup, JoinedDevice,
    LocalTime, LockKind, MobileNetwork, StorageUse, Stored, Switches, System, Tethering, ToneKind,
    VolteStanding, Wellbeing, WifiDetails, WifiDoing, WifiNetwork, WifiSaved,
};

const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;

pub fn fill(system: &mut System) {
    radios(system);
    networks(system);
    usage(system);
    system.brightness = 63;
    system.volume = 38;
    system.screen_lock = LockKind::Pin;
    system.refresh_rates = vec![120, 60];
    system.refresh_rate = 120;
    system.local_time = LocalTime { year: 2026, month: 11, day: 10, hour: 12, minute: 0 };
    system.battery = Some(Battery { percent: 72, charging: false });
    system.battery_health = Some(BatteryHealth {
        design_mah: 5160,
        full_mah: 4720,
        technology: "Li-poly".to_owned(),
        millivolts: 4012,
        temperature: Some(291),
    });
    system.about = about();
    system.apps = apps();
    system.default_apps = default_apps();
    system.emergency_contacts =
        vec![EmergencyContact { name: "Onam".to_owned(), number: "+998900000001".to_owned() }];
    system.tone_lengths = tone_lengths().into();
}

fn about() -> Vec<(String, String)> {
    let line = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    vec![
        line("Model", "Bek Phone"),
        line("Version", "1.1.0"),
        line("Kernel", "6.12"),
        line("Processor", "8 cores"),
        line("Memory", "5.6 GB"),
    ]
}

fn radios(system: &mut System) {
    system.switches = Switches {
        wifi: Some(true),
        mobile_data: Some(true),
        bluetooth: Some(true),
        airplane: Some(false),
        silent: Some(false),
        rotate: Some(false),
        nfc: Some(true),
        volte: Some(false),
        video_calls: Some(false),
    };
    // What the page says once each switch is turned on.
    (system.volte, system.video_calls) = (VolteStanding::On, VolteStanding::On);
    system.mobile_network = Some(MobileNetwork {
        operator: "Aloqa".to_owned(),
        strength: 3,
        kind: "4G".to_owned(),
        roaming: false,
    });
    system.hotspot = Some(Hotspot {
        setup: HotspotSetup {
            name: "Bek Phone".to_owned(),
            password: "misol-parol".to_owned(),
            ..HotspotSetup::default()
        },
        joined: vec![JoinedDevice {
            address: "02:00:00:00:00:07".to_owned(),
            name: "Noutbuk".to_owned(),
        }],
        ..Hotspot::default()
    });
    system.tethering = Some(Tethering::default());
    system.bluetooth.all = devices();
}

fn devices() -> Vec<BluetoothDevice> {
    let device = |address: &str, name: &str, kind, paired, state| BluetoothDevice {
        address: address.to_owned(),
        name: name.to_owned(),
        kind,
        paired,
        state,
    };
    vec![
        device(
            "02:00:00:00:00:01",
            "Quloqchin",
            BluetoothKind::Headphones,
            true,
            BluetoothState::Connected,
        ),
        device(
            "02:00:00:00:00:02",
            "Oshxona karnayi",
            BluetoothKind::Speaker,
            false,
            BluetoothState::Apart,
        ),
    ]
}

fn networks(system: &mut System) {
    let network = |name: &str, secured, strength, connected| WifiNetwork {
        name: name.to_owned(),
        secured,
        strength,
        connected,
    };
    let joined = "Karvon_5G";
    system.wifi_networks = vec![
        network(joined, true, 4, true),
        network("Qoʻshni_24", true, 3, false),
        network("TP-Link_A1F0", true, 2, false),
        network("Kafe Mehmon", false, 2, false),
    ];
    system.wifi_doing = WifiDoing::Joined(joined.to_owned());
    system.wifi_online = Some(true);
    system.wifi_details = Some(WifiDetails {
        name: joined.to_owned(),
        technology: "Wi-Fi 5".to_owned(),
        frequency_mhz: 5180,
        security: "WPA2".to_owned(),
        signal_dbm: -48,
        link_mbps: 433,
        address: "192.168.1.23".to_owned(),
        hardware_address: "02:00:00:00:00:05".to_owned(),
    });
    let saved = |name: &str, secured, auto_connect| WifiSaved {
        name: name.to_owned(),
        secured,
        auto_connect,
        hidden: false,
    };
    system.wifi_saved = vec![saved(joined, true, true), saved("Maktab", true, false)];
}

fn usage(system: &mut System) {
    let minutes = |name: &str, minutes: u32| (name.to_owned(), minutes);
    system.wellbeing = Wellbeing {
        days: vec![175, 210, 128, 164, 196, 195, 172],
        unlocks: 24,
        notifications: 31,
        apps: vec![
            minutes("messages", 61),
            minutes("music", 45),
            minutes("photos", 38),
            minutes("notes", 18),
            minutes("weather", 10),
        ],
    };
    system.storage = Some(StorageUse {
        total: 107 * GIB,
        free: 72 * GIB,
        parts: vec![
            (Stored::Apps, 1200 * MIB),
            (Stored::Images, 9 * GIB),
            (Stored::Audio, 3 * GIB),
            (Stored::Video, 14 * GIB),
            (Stored::Documents, 500 * MIB),
            (Stored::Other, 300 * MIB),
            (Stored::System, 7 * GIB),
        ],
    });
    system.data_usage = DataUsage {
        mobile_today: 84 * MIB,
        wifi_today: 640 * MIB,
        mobile_month: 2300 * MIB,
        wifi_month: 21 * GIB,
    };
    let data = |name: &str, mobile, wifi| AppDataUsage { name: name.to_owned(), mobile, wifi };
    system.app_data_usage =
        vec![data("weather", 12 * MIB, 40 * MIB), data("", 200 * MIB, 900 * MIB)];
    let share = |name: &str, share| AppBatteryUsage { name: name.to_owned(), share };
    system.app_battery_usage = vec![share("music", 1840), share("messages", 920), share("", 3100)];
}

fn apps() -> Vec<AppInfo> {
    let app = |name: &str, title: &str, needs: &[&str], from_store| AppInfo {
        name: name.to_owned(),
        title: title.to_owned(),
        version: "0.1.0".to_owned(),
        from_store,
        size: 900 * 1024,
        data: 240 * 1024,
        needs: needs.iter().map(|need| (*need).to_owned()).collect(),
        notifications: true,
        floating: true,
        badges: true,
        ..AppInfo::default()
    };
    vec![
        app("calculator", "Kalkulyator", &["storage"], false),
        app("calendar", "Taqvim", &["storage", "notify", "background"], false),
        app("camera", "Kamera", &["camera", "files"], false),
        app("clock", "Soat", &["alarm", "notify", "background"], false),
        app("contacts", "Kontaktlar", &["contacts"], false),
        app("files", "Fayllar", &["files"], false),
        app("messages", "Xabarlar", &["messaging", "contacts"], false),
        app("music", "Musiqa", &["files", "notify"], false),
        app("notes", "Qaydlar", &["storage"], false),
        app("phone", "Telefon", &["telephony", "contacts"], false),
        app("photos", "Galereya", &["files"], false),
        app("weather", "Ob-havo", &["storage", "network"], true),
    ]
}

fn default_apps() -> Vec<DefaultApp> {
    let opens = |kind: &str, app: &str| DefaultApp {
        kind: kind.to_owned(),
        app: app.to_owned(),
        able: vec![app.to_owned()],
    };
    vec![opens("image", "photos"), opens("audio", "music")]
}

/// Each tone a few seconds long.
fn tone_lengths() -> Vec<(ToneKind, String, u32)> {
    let kinds = [
        (ToneKind::Ringtone, &RINGTONES[..]),
        (ToneKind::Notification, &NOTIFICATION_TONES[..]),
        (ToneKind::Alarm, &ALARM_TONES[..]),
    ];
    let long = |at: usize| 6_000 + 1_700 * u32::try_from(at).unwrap_or_default();
    let names = |(kind, names): (ToneKind, &'static [&'static str])| {
        let sounding = names.iter().filter(|name| **name != "none").enumerate();
        sounding.map(move |(at, name)| (kind, (*name).to_owned(), long(at)))
    };
    kinds.into_iter().flat_map(names).collect()
}
