//! The phone's screen time and its family, as Settings sees them
//! (`family`): the limits of a day, the hours the phone sleeps, a time to
//! be left alone, whose phone it is and their parents, and what was asked
//! of one. The app only asks: what is a parent's to change, the embedder
//! changes only while one is here.

use crate::bindings::bek::phone::family as wit;
use crate::bindings::bek::phone::system as wit_system;
use crate::emergency::number_of;
use crate::state::AppState;
use crate::system::{LocalTime, SystemAsk};

pub use wit::Answer as WishAnswer;

/// The most parents there are, the longest a name is, and the longest what
/// is said to one or by one, in characters.
pub const PARENTS: usize = 4;
const MAX_NAME: usize = 64;
const MAX_WORDS: usize = 200;
/// The most apps in a list of them.
const MAX_APPS: usize = 200;
/// The minutes of a day.
const DAY: u32 = 24 * 60;
/// What is heard as the phone falls asleep.
pub const SLEEP_SOUNDS: [&str; 4] = ["none", "rain", "waves", "wind"];

/// Someone who allows: a contact of the phone's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parent {
    pub name: String,
    pub number: String,
}

/// Whose phone it is, their parents, and what is theirs to allow.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each is told on its own")]
pub struct Household {
    pub name: String,
    pub owner: String,
    /// The year they were born; 0 for not said.
    pub born: u16,
    pub parents: Vec<Parent>,
    /// Whether a parent's PIN is set, whether one gave it a while ago, and
    /// whether it opens the phone too.
    pub pin: bool,
    pub here: bool,
    pub opens_phone: bool,
    /// Whether more time, and apps installed, are theirs to allow.
    pub guards_time: bool,
    pub guards_apps: bool,
}

/// How long an app may be in front on a day, in minutes, and how many more
/// it was allowed today.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppLimit {
    pub app: String,
    pub minutes: u32,
    pub extra: u32,
}

/// The same of the whole phone, 0 for no limit; the apps', and those no
/// limit closes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    pub daily: u32,
    pub extra: u32,
    pub apps: Vec<AppLimit>,
    pub always: Vec<String>,
}

/// The hours the phone sleeps, as minutes of the day.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each is a switch of Settings'")]
pub struct SleepHours {
    pub on: bool,
    pub from: u32,
    pub until: u32,
    pub dims: bool,
    pub hushes: bool,
    /// One of `SLEEP_SOUNDS`.
    pub sound: String,
    /// What opens in them all the same.
    pub apps: Vec<String>,
    /// Whether it is one of them now.
    pub now: bool,
}

impl Default for SleepHours {
    fn default() -> Self {
        Self {
            on: false,
            from: 22 * 60,
            until: 7 * 60,
            dims: true,
            hushes: true,
            sound: SLEEP_SOUNDS[0].to_owned(),
            apps: Vec::new(),
            now: false,
        }
    }
}

/// A time to be left alone by some apps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Focus {
    pub on: bool,
    /// How many minutes more; 0 until it is turned off.
    pub left: u32,
    pub paused: Vec<String>,
    pub hushes: bool,
}

/// Something asked of a parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wish {
    pub id: u32,
    /// The app it is for, and its title; empty for the whole phone.
    pub app: String,
    pub title: String,
    /// So many minutes more today; none to install it.
    pub minutes: Option<u32>,
    pub to: String,
    pub note: String,
    pub at: LocalTime,
    /// Whether a message asked them.
    pub told: bool,
    pub answer: WishAnswer,
    pub reply: String,
    pub answered: Option<LocalTime>,
    pub until: Option<LocalTime>,
    /// Whether the app it allowed was installed: it allows that once.
    pub used: bool,
}

/// All of it, as the phone gives it to an app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Family {
    pub household: Household,
    pub limits: Limits,
    pub sleep: SleepHours,
    pub focus: Focus,
    /// The newest first.
    pub wishes: Vec<Wish>,
}

/// What an app asked of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FamilyAsk {
    SetHousehold {
        name: String,
        owner: String,
        born: u16,
        parents: Vec<Parent>,
    },
    SetGuards {
        time: bool,
        apps: bool,
    },
    SetOpensPhone(bool),
    /// A parent's PIN set, or taken away, on the phone's own pad.
    SetPin,
    DropPin,
    /// A parent asked for, and gone again.
    AskParent,
    LeaveParent,
    /// 0 for none.
    SetDailyLimit(u32),
    SetAppLimit {
        app: String,
        minutes: u32,
    },
    SetSleep(SleepHours),
    SetFocus {
        paused: Vec<String>,
        hushes: bool,
    },
    /// So many minutes, 0 until it is turned off.
    StartFocus(u32),
    EndFocus,
    MakeWish {
        app: String,
        minutes: Option<u32>,
        to: String,
        note: String,
        tell: bool,
    },
    WithdrawWish(u32),
    AnswerWish {
        id: u32,
        minutes: Option<u32>,
        reply: String,
    },
}

/// `text` on one line, its spaces round it taken away, of `most` characters
/// at most.
fn words(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().filter(|each| !each.is_control()).take(most).collect()
}

/// Those with a number, each once, and no more than `PARENTS`.
fn parents(asked: Vec<wit::Parent>) -> Vec<Parent> {
    let mut kept: Vec<Parent> = Vec::new();
    for wit::Parent { name, number } in asked {
        let Ok(number) = number_of(&number) else {
            continue;
        };
        if !kept.iter().any(|each| each.number == number) {
            kept.push(Parent { name: words(&name, MAX_NAME), number });
        }
    }
    kept.truncate(PARENTS);
    kept
}

impl AppState {
    /// What an app that needs `system` is told, and what the Store app is.
    fn family(&self) -> Option<&Family> {
        (self.may("system") || self.may("store")).then_some(&self.context.system.family)
    }

    fn ask_family(&mut self, ask: FamilyAsk) {
        self.ask_system(SystemAsk::Family(ask));
    }

    /// The apps of `names` the phone has, each once.
    fn known_apps(&self, names: Vec<String>) -> Vec<String> {
        let mut known: Vec<String> = Vec::new();
        for name in names.into_iter().take(MAX_APPS) {
            if self.context.system.apps.iter().any(|app| app.name == name) && !known.contains(&name)
            {
                known.push(name);
            }
        }
        known
    }
}

fn told_time(time: LocalTime) -> wit_system::LocalTime {
    let LocalTime { year, month, day, hour, minute } = time;
    wit_system::LocalTime { year, month, day, hour, minute }
}

impl From<Wish> for wit::Wish {
    fn from(wish: Wish) -> Self {
        Self {
            id: wish.id,
            app: wish.app,
            title: wish.title,
            minutes: wish.minutes,
            to: wish.to,
            note: wish.note,
            at: told_time(wish.at),
            told: wish.told,
            answer: wish.answer,
            reply: wish.reply,
            answered: wish.answered.map(told_time),
            until: wish.until.map(told_time),
            used: wish.used,
        }
    }
}

impl wit::Host for AppState {
    fn get_household(&mut self) -> wasmtime::Result<wit::Household> {
        let told = self.family().map(|family| family.household.clone()).unwrap_or_default();
        let parent = |Parent { name, number }| wit::Parent { name, number };
        Ok(wit::Household {
            name: told.name,
            owner: told.owner,
            born: told.born,
            parents: told.parents.into_iter().map(parent).collect(),
            pin: told.pin,
            here: told.here,
            opens_phone: told.opens_phone,
            guards_time: told.guards_time,
            guards_apps: told.guards_apps,
        })
    }

    fn set_household(
        &mut self,
        name: String,
        owner: String,
        born: u16,
        asked: Vec<wit::Parent>,
    ) -> wasmtime::Result<()> {
        let (name, owner) = (words(&name, MAX_NAME), words(&owner, MAX_NAME));
        let parents = parents(asked);
        self.ask_family(FamilyAsk::SetHousehold { name, owner, born, parents });
        Ok(())
    }

    fn set_guards(&mut self, time: bool, apps: bool) -> wasmtime::Result<()> {
        self.ask_family(FamilyAsk::SetGuards { time, apps });
        Ok(())
    }

    fn set_opens_phone(&mut self, on: bool) -> wasmtime::Result<()> {
        self.ask_family(FamilyAsk::SetOpensPhone(on));
        Ok(())
    }

    fn set_parents_pin(&mut self) -> wasmtime::Result<()> {
        self.ask_family(FamilyAsk::SetPin);
        Ok(())
    }

    fn drop_parents_pin(&mut self) -> wasmtime::Result<()> {
        self.ask_family(FamilyAsk::DropPin);
        Ok(())
    }

    fn ask_parent(&mut self) -> wasmtime::Result<()> {
        self.ask_family(FamilyAsk::AskParent);
        Ok(())
    }

    fn leave_parent(&mut self) -> wasmtime::Result<()> {
        self.ask_family(FamilyAsk::LeaveParent);
        Ok(())
    }

    fn get_limits(&mut self) -> wasmtime::Result<wit::Limits> {
        let told = self.family().map(|family| family.limits.clone()).unwrap_or_default();
        let limit = |AppLimit { app, minutes, extra }| wit::Limit { app, minutes, extra };
        Ok(wit::Limits {
            daily: told.daily,
            extra: told.extra,
            apps: told.apps.into_iter().map(limit).collect(),
            always: told.always,
        })
    }

    fn set_daily_limit(&mut self, minutes: u32) -> wasmtime::Result<()> {
        self.ask_family(FamilyAsk::SetDailyLimit(minutes.min(DAY)));
        Ok(())
    }

    fn set_app_limit(&mut self, app: String, minutes: u32) -> wasmtime::Result<()> {
        if let Some(app) = self.known_apps(vec![app]).pop() {
            self.ask_family(FamilyAsk::SetAppLimit { app, minutes: minutes.min(DAY) });
        }
        Ok(())
    }

    fn get_sleep(&mut self) -> wasmtime::Result<wit::Sleep> {
        let SleepHours { on, from, until, dims, hushes, sound, apps, now } =
            self.family().map(|family| family.sleep.clone()).unwrap_or_default();
        Ok(wit::Sleep { on, from, until, dims, hushes, sound, apps, now })
    }

    fn set_sleep(&mut self, sleep: wit::Sleep) -> wasmtime::Result<()> {
        let wit::Sleep { on, from, until, dims, hushes, sound, apps, now } = sleep;
        if from < DAY && until < DAY && SLEEP_SOUNDS.contains(&sound.as_str()) {
            let apps = self.known_apps(apps);
            let hours = SleepHours { on, from, until, dims, hushes, sound, apps, now };
            self.ask_family(FamilyAsk::SetSleep(hours));
        }
        Ok(())
    }

    fn get_focus(&mut self) -> wasmtime::Result<wit::Focus> {
        let Focus { on, left, paused, hushes } =
            self.family().map(|family| family.focus.clone()).unwrap_or_default();
        Ok(wit::Focus { on, left, paused, hushes })
    }

    fn set_focus(&mut self, paused: Vec<String>, hushes: bool) -> wasmtime::Result<()> {
        let paused = self.known_apps(paused);
        self.ask_family(FamilyAsk::SetFocus { paused, hushes });
        Ok(())
    }

    fn start_focus(&mut self, minutes: u32) -> wasmtime::Result<()> {
        self.ask_family(FamilyAsk::StartFocus(minutes.min(DAY)));
        Ok(())
    }

    fn end_focus(&mut self) -> wasmtime::Result<()> {
        self.ask_family(FamilyAsk::EndFocus);
        Ok(())
    }

    fn get_wishes(&mut self) -> wasmtime::Result<Vec<wit::Wish>> {
        let wishes = self.family().map(|family| family.wishes.clone()).unwrap_or_default();
        Ok(wishes.into_iter().map(Into::into).collect())
    }

    fn make_wish(
        &mut self,
        app: String,
        minutes: Option<u32>,
        to: String,
        note: String,
        tell: bool,
    ) -> wasmtime::Result<()> {
        // Installed, or more of the whole phone, or of an app it has.
        let there = minutes.is_none() || app.is_empty() || self.knows_app(&app);
        let minutes = minutes.map(|minutes| minutes.min(DAY));
        if app.len() <= MAX_NAME && there && minutes != Some(0) {
            let note = words(&note, MAX_WORDS);
            self.ask_any(SystemAsk::Family(FamilyAsk::MakeWish { app, minutes, to, note, tell }));
        }
        Ok(())
    }

    fn withdraw_wish(&mut self, id: u32) -> wasmtime::Result<()> {
        self.ask_any(SystemAsk::Family(FamilyAsk::WithdrawWish(id)));
        Ok(())
    }

    fn answer_wish(
        &mut self,
        id: u32,
        minutes: Option<u32>,
        reply: String,
    ) -> wasmtime::Result<()> {
        let (minutes, reply) = (minutes.map(|minutes| minutes.min(DAY)), words(&reply, MAX_WORDS));
        self.ask_family(FamilyAsk::AnswerWish { id, minutes, reply });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::wit::Host as _;
    use super::*;
    use crate::calls::tests::state;
    use crate::system::AppInfo;

    fn with_app(needs: &[&str]) -> AppState {
        let mut app = state(needs);
        app.context.system.apps = vec![AppInfo { name: "music".to_owned(), ..AppInfo::default() }];
        app.context.system.family.household.owner = "Ann".to_owned();
        app
    }

    fn asked(app: &mut AppState) -> Vec<SystemAsk> {
        std::mem::take(&mut app.requests.system)
    }

    #[test]
    fn the_household_is_told_to_settings_and_the_store_and_changed_by_settings_alone() {
        for (needs, told, asks) in [("system", "Ann", 1), ("store", "Ann", 0), ("files", "", 0)] {
            let mut app = with_app(&[needs]);
            assert_eq!(app.get_household().unwrap().owner, told);
            app.set_daily_limit(180).unwrap();
            assert_eq!(asked(&mut app).len(), asks, "{needs}");
        }
    }

    #[test]
    fn parents_are_kept_once_each_with_a_number_and_four_at_most() {
        let one = |number: &str| wit::Parent { name: " A\nB ".into(), number: number.into() };
        let kept = parents(vec![one("555 0100"), one("5550100"), one("none")]);
        assert_eq!(kept, [Parent { name: "A B".into(), number: "5550100".into() }]);
        let many = (0..9).map(|each| one(&format!("555010{each}"))).collect();
        assert_eq!(parents(many).len(), PARENTS);
    }

    #[test]
    fn a_wish_is_for_an_app_there_is_or_one_to_install() {
        let mut app = with_app(&["store"]);
        let mut wish = |name: &str, minutes| {
            app.make_wish(name.into(), minutes, "5550100".into(), String::new(), false).unwrap();
            asked(&mut app).len()
        };
        assert_eq!(wish("music", Some(15)), 1);
        assert_eq!(wish("", Some(15)), 1, "the whole phone");
        assert_eq!(wish("chess", Some(15)), 0, "not there");
        assert_eq!(wish("chess", None), 1, "to install it");
        assert_eq!(wish("music", Some(0)), 0, "no time at all");
    }

    #[test]
    fn sleep_is_kept_within_a_day_and_opens_only_apps_there_are() {
        let mut app = with_app(&["system"]);
        let mut hours = app.get_sleep().unwrap();
        hours.apps = vec!["music".into(), "music".into(), "chess".into()];
        app.set_sleep(hours.clone()).unwrap();
        let apps = vec!["music".to_owned()];
        let wanted = SleepHours { apps, ..SleepHours::default() };
        assert_eq!(asked(&mut app), [SystemAsk::Family(FamilyAsk::SetSleep(wanted))]);
        hours.until = DAY;
        app.set_sleep(hours).unwrap();
        assert_eq!(asked(&mut app), []);
    }
}
