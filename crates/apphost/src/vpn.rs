//! The phone's VPNs, as Settings is told them and asks for them. Their keys
//! go one way: in, with the text of one the person adds, which is never
//! printed; no more is told of one than who its server is and what goes
//! through it.

use std::fmt;

use crate::bindings::bek::phone::system;
use crate::state::AppState;
use crate::system::SystemAsk;

pub use crate::bindings::bek::phone::system::VpnStanding;

/// The longest text of a VPN's an app may give, and the longest name, in
/// characters.
const LONGEST: usize = 64 * 1024;
const LONGEST_NAME: usize = 32;

/// A VPN the person gave the phone, without its keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vpn {
    /// What it is told from the others by.
    pub id: u32,
    pub name: String,
    /// Its servers, each with its port.
    pub servers: Vec<String>,
    /// The phone's addresses in it.
    pub addresses: Vec<String>,
    /// The name servers asked through it, and whether it names them itself.
    pub dns: Vec<String>,
    pub own_dns: bool,
    /// Whether it takes all that goes to the internet, or what is for the
    /// networks.
    pub whole: bool,
    pub networks: Vec<String>,
    pub ipv6: bool,
}

/// The phone's VPNs, and how the one that is on goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vpns {
    pub on: bool,
    /// Whether nothing leaves the phone but through it.
    pub always: bool,
    pub chosen: Option<u32>,
    pub standing: VpnStanding,
    /// When its server last answered, in milliseconds since 1970.
    pub answered: Option<i64>,
    pub received: u64,
    pub sent: u64,
    pub kept: Vec<Vpn>,
    /// The shared files that may be one's, as they were last looked for.
    pub files: Vec<String>,
    /// Why the last one given was not taken; empty when it was.
    pub refused: String,
}

impl Default for Vpns {
    fn default() -> Self {
        Self {
            on: false,
            always: false,
            chosen: None,
            standing: VpnStanding::Off,
            answered: None,
            received: 0,
            sent: 0,
            kept: Vec::new(),
            files: Vec::new(),
            refused: String::new(),
        }
    }
}

/// A VPN's text, as the person gave it: its keys are in it, so it is not
/// printed.
#[derive(Clone, PartialEq, Eq)]
pub struct VpnText(pub String);

impl fmt::Debug for VpnText {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "VpnText({} bytes)", self.0.len())
    }
}

/// What an app asks of the phone's VPNs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VpnAsk {
    /// The one chosen turned on, or off.
    Turn(bool),
    /// Nothing to leave the phone but through it, or as before.
    Always(bool),
    Choose(u32),
    /// The shared files that may be one's looked for again, and the one in
    /// a file of them kept.
    FindFiles,
    AddFile(String),
    /// One given as its text, under a name; made of its fields, filled in
    /// one by one by a person who sees no lines, or whole.
    Add {
        name: String,
        text: VpnText,
        by_field: bool,
    },
    Delete(u32),
}

impl AppState {
    /// The VPNs as the app may see them.
    pub(crate) fn vpns(&self) -> system::Vpns {
        let vpns =
            if self.may("system") { self.context.system.vpns.clone() } else { Vpns::default() };
        let Vpns { on, always, chosen, standing, answered, received, sent, kept, files, refused } =
            vpns;
        let each = |Vpn { id, name, servers, addresses, dns, own_dns, whole, networks, ipv6 }| {
            system::Vpn { id, name, servers, addresses, dns, own_dns, whole, networks, ipv6 }
        };
        let kept = kept.into_iter().map(each).collect();
        system::Vpns {
            on,
            always,
            chosen,
            standing,
            answered,
            received,
            sent,
            kept,
            files,
            refused,
        }
    }

    /// `ask` asked of the phone, if it is of something there is.
    pub(crate) fn ask_vpn(&mut self, ask: VpnAsk) {
        let vpns = &self.context.system.vpns;
        let fits = match &ask {
            VpnAsk::Choose(id) | VpnAsk::Delete(id) => vpns.kept.iter().any(|vpn| vpn.id == *id),
            VpnAsk::AddFile(file) => vpns.files.contains(file),
            VpnAsk::Turn(_) | VpnAsk::Always(_) | VpnAsk::FindFiles | VpnAsk::Add { .. } => true,
        };
        if fits {
            // Why the one before was not done says nothing of this one.
            self.context.system.vpns.refused.clear();
            self.ask_system(SystemAsk::Vpn(ask));
        }
    }

    /// A VPN given as its text kept, under `name` as far as one goes.
    pub(crate) fn add_vpn_text(&mut self, name: &str, mut text: String, by_field: bool) {
        let plain = name.trim().chars().filter(|each| !each.is_control());
        let name = plain.take(LONGEST_NAME).collect();
        // One longer is none; cut, it is refused as too long by the phone.
        let longest = text.floor_char_boundary(LONGEST + 1);
        text.truncate(longest);
        self.ask_vpn(VpnAsk::Add { name, text: VpnText(text), by_field });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vpns_text_is_never_printed() {
        let text = VpnText("PrivateKey = x".to_owned());
        let ask = VpnAsk::Add { name: "Home".to_owned(), text, by_field: true };
        let said = format!("{:?}", SystemAsk::Vpn(ask));
        assert_eq!(said, "Vpn(Add { name: \"Home\", text: VpnText(14 bytes), by_field: true })");
    }
}
