//! The headphones and the speakers the phone plays into without a cable, as
//! Settings is told of them and asks for them.

use crate::bindings::bek::phone::bluetooth as wit;
use crate::state::AppState;
use crate::system::SystemAsk;

pub use wit::{Kind as BluetoothKind, State as BluetoothState, Why as BluetoothWhy};

/// The longest address an app may ask for, in characters: `00:11:22:33:44:55`.
const LONGEST: usize = 17;

/// A device paired with the phone, or one it hears.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BluetoothDevice {
    /// What it is asked for by.
    pub address: String,
    /// As it calls itself; empty until it said.
    pub name: String,
    pub kind: BluetoothKind,
    pub paired: bool,
    pub state: BluetoothState,
}

/// What the phone knows of the devices about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub all: Vec<BluetoothDevice>,
    /// Whether it looks for more now.
    pub looking: bool,
    /// The last one asked for that could not be connected, and why.
    pub failed: Option<(String, BluetoothWhy)>,
}

/// What Settings asked of the phone's Bluetooth, the devices by their
/// addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BluetoothAsk {
    /// Those about looked for.
    Look,
    Connect(String),
    Disconnect(String),
    /// Let go, and no longer paired.
    Forget(String),
}

impl wit::Host for AppState {
    fn devices(&mut self) -> wasmtime::Result<Vec<wit::Device>> {
        let known = self.bluetooth().map_or(&[][..], |devices| &devices.all);
        Ok(known
            .iter()
            .cloned()
            .map(|BluetoothDevice { address, name, kind, paired, state }| wit::Device {
                address,
                name,
                kind,
                paired,
                state,
            })
            .collect())
    }

    fn looking(&mut self) -> wasmtime::Result<bool> {
        Ok(self.bluetooth().is_some_and(|devices| devices.looking))
    }

    fn failed(&mut self) -> wasmtime::Result<Option<(String, BluetoothWhy)>> {
        Ok(self.bluetooth().and_then(|devices| devices.failed.clone()))
    }

    fn look(&mut self) -> wasmtime::Result<()> {
        self.ask_system(SystemAsk::Bluetooth(BluetoothAsk::Look));
        Ok(())
    }

    fn connect(&mut self, address: String) -> wasmtime::Result<()> {
        self.ask_bluetooth(address, BluetoothAsk::Connect);
        Ok(())
    }

    fn disconnect(&mut self, address: String) -> wasmtime::Result<()> {
        self.ask_bluetooth(address, BluetoothAsk::Disconnect);
        Ok(())
    }

    fn forget(&mut self, address: String) -> wasmtime::Result<()> {
        self.ask_bluetooth(address, BluetoothAsk::Forget);
        Ok(())
    }
}

impl AppState {
    /// The devices, for an app that may hear of them.
    fn bluetooth(&self) -> Option<&Devices> {
        self.may("system").then_some(&self.context.system.bluetooth)
    }

    fn ask_bluetooth(&mut self, address: String, ask: fn(String) -> BluetoothAsk) {
        if address.len() <= LONGEST {
            self.ask_system(SystemAsk::Bluetooth(ask(address)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::wit::Host as _;
    use super::*;
    use crate::calls::tests::state;

    #[test]
    fn the_devices_are_told_and_asked_for_by_settings_alone() {
        let speaker = BluetoothDevice {
            address: "00:11:22:33:44:55".to_owned(),
            name: "Kitchen".to_owned(),
            kind: BluetoothKind::Speaker,
            paired: true,
            state: BluetoothState::Apart,
        };
        for (needs, told) in [(&["system"][..], 1), (&["files"][..], 0)] {
            let mut state = state(needs);
            state.context.system.bluetooth.all = vec![speaker.clone()];
            assert_eq!(state.devices().unwrap().len(), told);
            state.connect(speaker.address.clone()).unwrap();
            state.connect("no address so long as this".to_owned()).unwrap();
            assert_eq!(state.requests.system.len(), told);
        }
    }
}
