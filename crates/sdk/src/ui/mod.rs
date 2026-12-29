//! Bek UI's widgets, for an app written as Flutter's are: its state, a view
//! of widgets made from it, and messages that change it. The runtime puts
//! the view on the page and, after each message, changes the page only
//! where the new view differs. The widgets are Bek UI's components, the
//! same an app in any language writes in its markup, so either way looks
//! the same.
//!
//! ```ignore
//! use bek_sdk::ui::*;
//!
//! #[derive(Default)]
//! struct Counter { count: u32 }
//!
//! #[derive(Clone)]
//! enum Msg { Add }
//!
//! impl App for Counter {
//!     type Msg = Msg;
//!
//!     fn view(&self) -> Node<Msg> {
//!         page([
//!             title("Counter"),
//!             section([ListTile::new("Taps").value(self.count.to_string()).into()]),
//!             button("Add one", Weight::Filled, Msg::Add),
//!         ])
//!     }
//!
//!     fn update(&mut self, message: Msg) {
//!         match message {
//!             Msg::Add => self.count += 1,
//!         }
//!     }
//! }
//!
//! bek_sdk::run!(Counter);
//! ```

mod app;
mod caret;
mod controls;
mod days;
mod dom;
pub mod drawing;
mod found;
mod layout;
mod list;
pub mod native;
mod node;
mod overlays;
mod parts;
mod patch;
mod place;
mod wheel;

pub use app::{App, start, step};
pub use caret::Caret;
pub use controls::{
    FieldKind, Weight, button, chip, chips, field, iconed_button, progress, search, slider, switch,
    tab, tabs,
};
pub use days::{Marked, month, turning, week_strip};
pub use found::{found, marked};
pub use layout::{
    Tint, caption, caption_with, card, column, divider, heading, icon, page, row, section, spacer,
    text, tile, title,
};
pub use list::{ListTile, avatar, badge, check, empty, option};
pub use node::{Handler, Node, Pinch, Seen, Swipe, TurnedBack};
pub use overlays::{app_bar, dialog, fab, nav_bar, nav_item, sheet, snackbar};
pub use parts::{
    Soft, act, action, acts, alert, asking_sheet, foot, hero, note, soft_tile, tag, titled_sheet,
};
pub use place::Place;
pub use wheel::{Grip, Hand, Hands, Turn, round_of, time_wheels, turned, wheel, wheels};

/// Exports the app of widgets `$app` (an [`App`]) as the component's
/// `init` and `update`.
#[macro_export]
macro_rules! run {
    ($app:ty) => {
        struct BekUiApp;

        impl $crate::Guest for BekUiApp {
            fn init() {
                $crate::ui::start::<$app>();
            }

            fn update() {
                $crate::ui::step::<$app>();
            }
        }

        $crate::export!(BekUiApp);
    };
}
