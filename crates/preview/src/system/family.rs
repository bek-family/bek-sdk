//! The invented phone's screen time and family.

use apphost::{
    AppLimit, Family, Focus, Household, Limits, LocalTime, Parent, SleepHours, Wellbeing, Wish,
    WishAnswer,
};

pub fn fill(family: &mut Family) {
    let parent =
        |name: &str, number: &str| Parent { name: name.to_owned(), number: number.to_owned() };
    family.household = Household {
        name: "Karimovlar oilasi".to_owned(),
        owner: "Aziza Karimova".to_owned(),
        born: 2013,
        parents: vec![parent("Onam", "+998900000001"), parent("Dadam", "+998900000002")],
        guards_time: true,
        guards_apps: true,
        ..Household::default()
    };
    let limit = |app: &str, minutes, extra| AppLimit { app: app.to_owned(), minutes, extra };
    family.limits = Limits {
        daily: 240,
        extra: 0,
        apps: vec![limit("music", 60, 0), limit("photos", 45, 15), limit("messages", 90, 0)],
        always: ["phone", "clock"].map(str::to_owned).to_vec(),
    };
    family.sleep = SleepHours {
        on: true,
        sound: "rain".to_owned(),
        apps: ["phone", "clock", "music"].map(str::to_owned).to_vec(),
        ..SleepHours::default()
    };
    family.focus = Focus {
        paused: ["photos", "music", "messages"].map(str::to_owned).to_vec(),
        hushes: true,
        ..Focus::default()
    };
    family.wishes = wishes();
}

pub fn set_pin(household: &mut Household) {
    household.pin = true;
}

/// An app of the repository's, `vault`, asked for a while ago, and what
/// became of it.
pub fn wish_for_app(family: &mut Family, answer: WishAnswer) {
    let answered = (answer != WishAnswer::Waiting).then(|| at(10, 11, 18));
    let reply = match answer {
        WishAnswer::Waiting => "",
        WishAnswer::Allowed => "Yaxshi ilova ekan. Kuniga bir soatdan oshirma.",
        WishAnswer::Refused => "Avval eslatmalarni sinab koʻr, keyin yana gaplashamiz.",
    };
    let wish = Wish {
        id: 5,
        app: "vault".to_owned(),
        title: "Seyf".to_owned(),
        minutes: None,
        to: "Onam".to_owned(),
        note: "Parollarimni yodda tutolmayapman".to_owned(),
        at: at(10, 10, 40),
        told: true,
        answer,
        reply: reply.to_owned(),
        answered,
        until: None,
        used: false,
    };
    family.wishes.insert(0, wish);
}

/// The day's time all gone.
pub fn spend(family: &mut Family, used: &mut Wellbeing) {
    family.limits.daily = 172;
    if let Some(today) = used.days.last_mut() {
        *today = 172;
    }
}

fn at(day: u8, hour: u8, minute: u8) -> LocalTime {
    LocalTime { year: 2026, month: 11, day, hour, minute }
}

fn wishes() -> Vec<Wish> {
    let wish = |id, (app, title): (&str, &str), minutes, answer| Wish {
        id,
        app: app.to_owned(),
        title: title.to_owned(),
        minutes,
        to: "Onam".to_owned(),
        note: String::new(),
        at: at(10, 11, 40),
        told: true,
        answer,
        reply: String::new(),
        answered: None,
        until: None,
        used: false,
    };
    let (allowed, refused) = (WishAnswer::Allowed, WishAnswer::Refused);
    vec![
        Wish {
            note: "Mashqlarni bajarib boʻldim".to_owned(),
            ..wish(4, ("photos", "Galereya"), Some(15), WishAnswer::Waiting)
        },
        Wish {
            at: at(9, 18, 40),
            answered: Some(at(9, 18, 52)),
            until: Some(at(9, 19, 7)),
            reply: "Yaxshi, lekin keyin dars".to_owned(),
            ..wish(3, ("music", "Musiqa"), Some(15), allowed)
        },
        Wish {
            at: at(8, 21, 10),
            answered: Some(at(8, 21, 14)),
            reply: "Endi uxlash vaqti".to_owned(),
            ..wish(2, ("", ""), Some(30), refused)
        },
        Wish {
            at: at(7, 16, 5),
            answered: Some(at(7, 17, 30)),
            ..wish(1, ("weather", "Ob-havo"), None, allowed)
        },
    ]
}
