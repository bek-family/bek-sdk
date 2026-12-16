//! `bek-app`: a Bek OS app made, from its first files to its signed
//! package. `new` begins one from a template; `build` makes its package
//! (its component, its own files and its manifest); `preview` shows it on
//! this computer as the phone does, live; `test` runs its headless tests;
//! `lint` holds it to the rules every app keeps; `pack` signs it for a
//! repository, with its publisher's key, which `key` makes. The phone's own
//! build (bek-os's xtask) builds its apps with this library too.

pub mod build;
pub mod c;
pub mod csharp;
pub mod lint;
pub mod new;
pub mod pack;
pub mod pages;
pub mod python;
