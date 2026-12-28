//! An app's package and the repository it comes from. A package is one
//! component carrying its manifest and its publisher's signature, as
//! bek-host's ADR-1 has it; a repository lists its packages in an index
//! signed by the repository's key, which a phone knows beforehand. A phone
//! installs a package only when the index's signature holds and the
//! package is, byte for byte, the one the index lists, signed by the
//! publisher it names. A package carries the app's own files too
//! ([`resources`]). The index tells a store of its apps too ([`page`]).

mod index;
mod manifest;
mod origins;
pub mod page;
pub mod resources;

pub use bek_manifest::{Key, publisher_id, sign, with_manifest};
pub use ed25519_dalek::VerifyingKey;
pub use index::{Entry, Index, SystemEntry, SystemNews, newer};
pub use manifest::Manifest;
pub use origins::lists;
