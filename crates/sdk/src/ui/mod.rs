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
mod controls;
mod dom;
mod layout;
mod list;
mod node;
mod overlays;
mod patch;

pub use app::{App, start, step};
pub use controls::{
    FieldKind, Weight, button, chip, chips, field, progress, search, slider, switch, tab, tabs,
};
pub use layout::{
    Tint, caption, card, column, divider, heading, icon, page, row, section, spacer, text, tile,
    title,
};
pub use list::{ListTile, avatar, badge, empty};
pub use node::{Handler, Node, Swipe};
pub use overlays::{app_bar, dialog, fab, nav_bar, nav_item, sheet, snackbar};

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
