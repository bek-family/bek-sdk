//! Bek OS apps in Rust: the phone's world (apphost's `wit/`) as Rust, and Bek UI's
//! widgets ([`ui`]) for an app written as Flutter's are. An app calls
//! the system through its interfaces (`bek::host::dom`, `bek::phone::notify`,
//! …) and exports its `init` and `update` with [`export!`]:
//!
//! ```ignore
//! use bek_sdk::bek::host::dom;
//!
//! struct App;
//!
//! impl bek_sdk::Guest for App {
//!     fn init() {
//!         dom::set_markup(dom::root(), "<h1>Hello</h1>");
//!     }
//!
//!     fn update() {}
//! }
//!
//! bek_sdk::export!(App);
//! ```

/// The bindings, in a module of their own: wit-bindgen's export macro is
/// made at the crate's root, and its name would meet itself there. The
/// code is wit-bindgen's, so the project's lints are not asked of it.
#[allow(clippy::all, clippy::pedantic, unused_qualifications)]
mod world {
    wit_bindgen::generate!({
        world: "phone-app",
        path: "../apphost/wit",
        // The world includes bek-host's, from wit/deps.
        generate_all,
        // `export!` is the apps' to call, from their own crates.
        pub_export_macro: true,
        default_bindings_module: "bek_sdk",
        // For an app to see whether what it was told has changed.
        additional_derives: [PartialEq],
    });
}

pub use world::*;

pub mod date;
pub mod i18n;
pub mod moving;
pub mod number;
pub mod people;
pub mod rtc;
pub mod share;
pub mod ui;
pub mod video;
pub mod when;

/// The text of the app's own file at `path` in its folder (`ui/main.html`,
/// `i18n/uz.ftl`), as its package carries it; none when it has none.
#[must_use]
pub fn resource(path: &str) -> Option<String> {
    bek::phone::resources::get(path)
}
