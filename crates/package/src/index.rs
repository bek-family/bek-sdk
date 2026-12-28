//! A repository's index: the apps it has, each its package's file, size
//! and SHA-256, what its manifest says, and the publisher who signed it;
//! JSON, signed whole by the repository's key (Ed25519) in a file beside
//! it. A package is installed only as its index lists it.

use std::fmt::Write as _;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::Manifest;
use crate::page::{Front, Page, Said};

/// The apps a repository has, and the phone's system, when it has one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub apps: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemEntry>,
    /// The front page a store shows of it, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front: Option<Front>,
}

/// The phone's system as the index lists it: its version, and its image's
/// file, size and SHA-256. The index's signature vouches for the image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemEntry {
    pub version: String,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    /// The day it came out, `2026-12-25`, and what is new in it, in each
    /// language; none for not said.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub released: String,
    #[serde(default, skip_serializing_if = "Said::is_empty")]
    pub news: Said<Vec<SystemNews>>,
}

/// One of what is new in a system: a picture of Material Symbols, a name,
/// and a line under it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemNews {
    pub icon: String,
    pub title: String,
    pub text: String,
}

impl SystemEntry {
    /// The entry for `image`, served as `file`.
    #[must_use]
    pub fn of(image: &[u8], version: &str, file: &str) -> Self {
        Self {
            version: version.to_owned(),
            file: file.to_owned(),
            size: image.len() as u64,
            sha256: sha256(image),
            released: String::new(),
            news: Said::new(),
        }
    }

    /// Whether `image` is, byte for byte, the one this entry lists.
    ///
    /// # Errors
    ///
    /// When it is not.
    pub fn check(&self, image: &[u8]) -> Result<(), String> {
        if image.len() as u64 == self.size && sha256(image) == self.sha256 {
            Ok(())
        } else {
            Err(format!("{} is not the system image the index lists", self.file))
        }
    }
}

/// One app as the index lists it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// What its package's manifest section says.
    pub manifest: bek_manifest::Manifest,
    /// The publisher whose key signed its package (ADR-1).
    pub publisher: String,
    /// Its package's file, beside the index.
    pub file: String,
    pub size: u64,
    /// The package's SHA-256, in hexadecimal.
    pub sha256: String,
    /// Its page in a store, when the repository has one for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Page>,
}

impl Index {
    /// The index as a repository serves it: its JSON, and the repository
    /// key's signature over that JSON.
    ///
    /// # Errors
    ///
    /// When it cannot be written as JSON.
    pub fn signed(&self, key: &SigningKey) -> Result<(Vec<u8>, Vec<u8>), String> {
        let json = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        let signature = key.sign(&json).to_bytes().to_vec();
        Ok((json, signature))
    }

    /// The index in `json`, when `signature` is `key`'s over it.
    ///
    /// # Errors
    ///
    /// When the signature does not hold, or the JSON is not an index.
    pub fn open(json: &[u8], signature: &[u8], key: &VerifyingKey) -> Result<Self, String> {
        let signature = Signature::from_slice(signature)
            .map_err(|_| "the index's signature is not a signature".to_owned())?;
        key.verify(json, &signature)
            .map_err(|_| "the index is not signed by the repository's key".to_owned())?;
        serde_json::from_slice(json).map_err(|error| format!("the index cannot be read: {error}"))
    }

    /// The app named `name`.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.apps.iter().find(|entry| entry.manifest.name == name)
    }
}

impl Entry {
    /// The entry for `package`, a signed component served as `file`.
    ///
    /// # Errors
    ///
    /// When it has no manifest, or nobody signed it.
    pub fn of(package: &[u8], file: &str) -> Result<Self, String> {
        let inspected = bek_manifest::inspect(package)?;
        let manifest = inspected.manifest.ok_or("the package has no manifest")?;
        let bek_manifest::SignedBy::Publisher(publisher) = inspected.signed_by else {
            return Err("nobody signed the package".to_owned());
        };
        Ok(Self {
            manifest,
            publisher,
            file: file.to_owned(),
            size: package.len() as u64,
            sha256: sha256(package),
            page: None,
        })
    }

    /// The app as the phone reads its manifest.
    #[must_use]
    pub fn app(&self) -> Manifest {
        Manifest::unpacked(self.manifest.clone(), self.publisher.clone())
    }

    /// The app in `package`, when it is the one this entry lists: its
    /// size and its SHA-256 the same, its signature holding, by the same
    /// publisher, its manifest the same.
    ///
    /// # Errors
    ///
    /// When any of it is not, saying which.
    pub fn check(&self, package: &[u8]) -> Result<Manifest, String> {
        if package.len() as u64 != self.size || sha256(package) != self.sha256 {
            return Err(format!("{} is not the package the index lists", self.file));
        }
        let manifest = Manifest::of_component(package)?;
        if manifest.publisher != self.publisher {
            return Err(format!("{} is not signed by its publisher", self.file));
        }
        if manifest != self.app() {
            return Err(format!("{} says other than the index of itself", self.file));
        }
        Ok(manifest)
    }
}

/// Whether version `a` is newer than `b`, compared as dotted numbers:
/// `10` is newer than `9`, `1.2.10` than `1.2.9`.
#[must_use]
pub fn newer(a: &str, b: &str) -> bool {
    let numbers = |version: &str| -> Vec<u64> {
        version.split('.').map(|part| part.trim().parse().unwrap_or(0)).collect()
    };
    numbers(a) > numbers(b)
}

/// `bytes`' SHA-256 in hexadecimal.
pub(crate) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().fold(String::with_capacity(64), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";

    /// A package of `name` at `version`, signed by `key`.
    fn packed(name: &str, version: &str, key: &SigningKey) -> Vec<u8> {
        let mut manifest = Manifest::named(name, version);
        manifest.needs.push("storage".to_owned());
        let packed = bek_manifest::with_manifest(COMPONENT, &manifest.packed()).unwrap();
        bek_manifest::sign(&packed, key).unwrap()
    }

    #[test]
    fn an_index_opens_only_with_the_repository_key() {
        let (repository, other) =
            (SigningKey::from_bytes(&[1; 32]), SigningKey::from_bytes(&[2; 32]));
        let package = packed("keeper", "1", &SigningKey::from_bytes(&[3; 32]));
        let image = b"the system".to_vec();
        let system = Some(SystemEntry::of(&image, "2", "system-2.img"));
        let index = Index {
            apps: vec![Entry::of(&package, "keeper-1.wasm").unwrap()],
            system,
            front: None,
        };
        let (json, signature) = index.signed(&repository).unwrap();
        assert_eq!(Index::open(&json, &signature, &repository.verifying_key()).unwrap(), index);
        assert!(Index::open(&json, &signature, &other.verifying_key()).is_err());
        let mut changed = json.clone();
        changed[10] ^= 1;
        assert!(Index::open(&changed, &signature, &repository.verifying_key()).is_err());
    }

    #[test]
    fn a_package_installs_only_as_its_index_lists_it() {
        let publisher = SigningKey::from_bytes(&[3; 32]);
        let package = packed("keeper", "1", &publisher);
        let entry = Entry::of(&package, "keeper-1.wasm").unwrap();
        assert_eq!(entry.check(&package).unwrap().name, "keeper");
        let mut changed = package.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(entry.check(&changed).is_err(), "a byte changed");
        assert!(entry.check(&package[..package.len() - 1]).is_err(), "cut short");
        let impostor = packed("keeper", "1", &SigningKey::from_bytes(&[4; 32]));
        let listed_so = Entry { size: impostor.len() as u64, sha256: sha256(&impostor), ..entry };
        assert!(listed_so.check(&impostor).is_err(), "another publisher's");
    }

    #[test]
    fn a_system_image_is_the_one_listed_or_none() {
        let entry = SystemEntry::of(b"the system", "2", "system-2.img");
        assert!(entry.check(b"the system").is_ok());
        assert!(entry.check(b"the system!").is_err());
        assert!(entry.check(b"the systen").is_err());
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(newer("10", "9"));
        assert!(newer("1.2.10", "1.2.9"));
        assert!(!newer("2", "2"));
        assert!(!newer("1.9", "1.10"));
    }
}
