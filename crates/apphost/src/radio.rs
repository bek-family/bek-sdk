//! What the phone's Wi-Fi is doing, told for an app to say in its own
//! words, and whether the internet answers through it.

use crate::bindings::bek::phone::system as wit;
pub use crate::bindings::bek::phone::system::WifiTrouble;

/// What the Wi-Fi is doing, the networks by their names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum WifiDoing {
    #[default]
    Off,
    /// Joined to nothing, and joining nothing.
    Idle,
    Looking,
    Joining(String),
    Joined(String),
    Failed(String, WifiTrouble),
}

impl From<WifiDoing> for wit::WifiActivity {
    fn from(doing: WifiDoing) -> Self {
        match doing {
            WifiDoing::Off => Self::Off,
            WifiDoing::Idle => Self::Idle,
            WifiDoing::Looking => Self::Looking,
            WifiDoing::Joining(name) => Self::Joining(name),
            WifiDoing::Joined(name) => Self::Joined(name),
            WifiDoing::Failed(name, why) => Self::Failed((name, why)),
        }
    }
}
