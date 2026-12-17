//! vox-dist: the launcher's download format, checked before anything is trusted.
//!
//! The launcher fetches a signed index of game versions (`index.json`), then one manifest per
//! version and platform, then the files each manifest lists by hash. This crate holds the rules
//! for those documents, as `docs/design/launcher.md` ("Formats (as built)") gives them:
//!
//! - [`index`]: the index, and its signature, checked over the exact bytes before parsing.
//! - [`manifest`]: a platform's manifest, pinned by the index's hash and size.
//! - [`path`]: which relative paths a manifest may name, and which sets of paths can unpack
//!   without two files landing on one name.
//! - [`pack`]: a resource or content pack's `pack.json` (named by its BLAKE3), and the check of
//!   an unpacked pack folder against it.
//! - [`store`]: downloaded files kept by hash, and [`install`]: a checked manifest unpacked from
//!   them into `versions/<id>` in one step.
//!
//! The parsing takes bytes and returns checked values. It does no network work; the launcher's
//! own modules do that. Everything here comes from the network, so every size limit is checked
//! before the bytes are parsed. `store` and `install` write only under the folder they are given.

pub mod index;
pub mod install;
pub mod look;
pub mod manifest;
pub mod pack;
pub mod path;
pub mod store;

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use ed25519_dalek::{SigningKey, VerifyingKey};
pub use index::{Index, PlatformRef, Version};
pub use manifest::{FileEntry, Manifest};
pub use pack::{PackKind, PackManifest};

/// The index, `index.json`, at most this many bytes.
pub const INDEX_MAX: usize = 1024 * 1024;
/// Versions listed in one index.
pub const VERSIONS_MAX: usize = 256;
/// A manifest, at most this many bytes.
pub const MANIFEST_MAX: usize = 4 * 1024 * 1024;
/// Files listed in one manifest.
pub const FILES_MAX: usize = 20_000;
/// One file, in bytes.
pub const FILE_MAX: u64 = 1 << 30;
/// All the files of one version, in bytes.
pub const VERSION_TOTAL_MAX: u64 = 4 << 30;
/// A relative path, in bytes.
pub const PATH_MAX: usize = 1024;
/// One component of a path (between two slashes), in bytes.
pub const NAME_MAX: usize = 255;

/// Why a document was refused. The detail says what was wrong, for the launcher's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Not JSON, or JSON of the wrong shape.
    Json(String),
    /// Over a size or count limit.
    Limit(String),
    /// The signature is missing, malformed, or does not match the bytes.
    Signature(String),
    /// Breaks a rule of the format: a hash, a version id, a channel, a path, a file.
    Invalid(String),
    /// The file system refused a read or a write (the store and the install folders).
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Json(d) => write!(f, "not valid JSON: {d}"),
            Error::Limit(d) => write!(f, "over a limit: {d}"),
            Error::Signature(d) => write!(f, "signature: {d}"),
            Error::Invalid(d) => write!(f, "invalid: {d}"),
            Error::Io(d) => write!(f, "file system: {d}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e.to_string())
    }
}

/// The platforms a manifest can be for. The names are the ones in the release files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Platform {
    #[serde(rename = "windows-x64")]
    WindowsX64,
    #[serde(rename = "linux-x64")]
    LinuxX64,
    #[serde(rename = "macos-universal")]
    MacosUniversal,
}

impl Platform {
    /// The name used in the index and in manifest file names.
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::WindowsX64 => "windows-x64",
            Platform::LinuxX64 => "linux-x64",
            Platform::MacosUniversal => "macos-universal",
        }
    }

    /// The platform with this name, if it is one of the three.
    pub fn parse(name: &str) -> Option<Platform> {
        [
            Platform::WindowsX64,
            Platform::LinuxX64,
            Platform::MacosUniversal,
        ]
        .into_iter()
        .find(|p| p.as_str() == name)
    }

    /// The platform this program was built for, if it is one of the three.
    pub fn current() -> Option<Platform> {
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            Some(Platform::WindowsX64)
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(Platform::LinuxX64)
        } else if cfg!(target_os = "macos") {
            // The macOS build is universal: one app for Intel and Apple Silicon.
            Some(Platform::MacosUniversal)
        } else {
            None
        }
    }
}

/// A product the launcher installs. Each has its own signed index and manifests under its own
/// path on the site, and its own folders under the launcher's data folder (launcher-v2.md,
/// "Vox Stream as a product"). The files themselves (`/dl/o/<sha256>`) are shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Product {
    /// Vox, the game. Index and manifests under `/dl/`, folders directly under the data folder.
    Game,
    /// Vox Stream. Index and manifests under `/dl/stream/`, folders under `stream/`. It speaks
    /// no world protocol, so its versions carry protocol 0, and it has no macOS build.
    Stream,
}

impl Product {
    /// The site path the product's `index.json`, `index.json.sig` and manifests sit under.
    pub fn base_path(self) -> &'static str {
        match self {
            Product::Game => "/dl/",
            Product::Stream => "/dl/stream/",
        }
    }

    /// The platforms the product ships. An index entry for any other platform is dropped.
    pub fn platforms(self) -> &'static [Platform] {
        match self {
            Product::Game => &[
                Platform::WindowsX64,
                Platform::LinuxX64,
                Platform::MacosUniversal,
            ],
            Product::Stream => &[Platform::WindowsX64, Platform::LinuxX64],
        }
    }

    /// Whether a version of this product may carry `protocol`. The game speaks a world protocol
    /// (never 0); the stream speaks none, so its protocol is 0 and the launcher skips the check.
    pub fn takes_protocol(self, protocol: u32) -> bool {
        match self {
            Product::Game => protocol != 0,
            Product::Stream => protocol == 0,
        }
    }

    /// The folder for this product's versions under the launcher's data folder `data`:
    /// `versions/` for the game, `stream/versions/` for the stream.
    pub fn versions_dir(self, data: &Path) -> PathBuf {
        self.under(data, "versions")
    }

    /// The folder for this product's pinned manifests under `data`: `manifests/` for the game,
    /// `stream/manifests/` for the stream.
    pub fn manifests_dir(self, data: &Path) -> PathBuf {
        self.under(data, "manifests")
    }

    fn under(self, data: &Path, leaf: &str) -> PathBuf {
        match self {
            Product::Game => data.join(leaf),
            Product::Stream => data.join("stream").join(leaf),
        }
    }
}

/// SHA-256 of `bytes`, as 64 lowercase hex digits. This is how objects, manifests and files are named.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether `s` is 64 lowercase hex digits, the form every hash in the formats takes.
pub fn is_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `id` is a version id: `v` and then 1 to 63 of letters, digits, `.`, `_` or `-`, ending
/// in a letter or digit. It must not end in `.ok`, `.tmp` or `.old` (ignoring case): those are the
/// suffixes of another id's marker, staging and backup names, and Windows drops a trailing dot.
pub fn valid_version_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix('v') else {
        return false;
    };
    let lower = id.to_ascii_lowercase();
    (1..=63).contains(&rest.len())
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && rest
            .bytes()
            .last()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && ![".ok", ".tmp", ".old"].iter().any(|s| lower.ends_with(s))
}

/// A public key from its 64 hex digits (as built into the launcher, `vox_core::auth::public_hex` form).
pub fn verifying_key_from_hex(hex: &str) -> Result<VerifyingKey, Error> {
    let bytes = decode_hex::<32>(hex.trim())
        .ok_or_else(|| Error::Signature("a public key is 64 hex digits".into()))?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| Error::Signature("not a public key".into()))
}

/// `N` bytes from exactly `2 * N` hex digits (either case). Only ASCII hex is accepted: `u8::from_str_radix`
/// also takes a leading `+`, which would let a short or odd string through.
pub(crate) fn decode_hex<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != 2 * N || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_names_round_trip() {
        for p in [
            Platform::WindowsX64,
            Platform::LinuxX64,
            Platform::MacosUniversal,
        ] {
            assert_eq!(Platform::parse(p.as_str()), Some(p));
            let json = serde_json::to_string(&p).unwrap();
            assert_eq!(json, format!("\"{}\"", p.as_str()));
            assert_eq!(serde_json::from_str::<Platform>(&json).unwrap(), p);
        }
        assert_eq!(Platform::parse("plan9-x64"), None);
        assert_eq!(Platform::parse("Linux-x64"), None);
    }

    #[test]
    fn sha256_of_empty_input() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn hash_form() {
        assert!(is_hash(&sha256_hex(b"x")));
        assert!(!is_hash(&sha256_hex(b"x").to_uppercase()));
        assert!(!is_hash(&sha256_hex(b"x")[1..]));
        assert!(!is_hash(&format!("{}g", &sha256_hex(b"x")[1..])));
    }

    #[test]
    fn version_ids() {
        assert!(valid_version_id("v0.3.0"));
        assert!(valid_version_id("v1_beta-2"));
        assert!(valid_version_id(&format!("v{}", "a".repeat(63))));
        assert!(!valid_version_id(&format!("v{}", "a".repeat(64))));
        assert!(!valid_version_id("v"));
        assert!(!valid_version_id("0.3.0"));
        assert!(!valid_version_id("V0.3.0"));
        assert!(!valid_version_id("v0/3"));
        assert!(!valid_version_id("v0 3"));
        assert!(valid_version_id("v0.3.1-RC1"));
        assert!(!valid_version_id("v1.ok"));
        assert!(!valid_version_id("v1.TMP"));
        assert!(!valid_version_id("v1.old"));
        assert!(!valid_version_id("v1."));
        assert!(!valid_version_id("v1-"));
    }

    #[test]
    fn public_key_hex_round_trip() {
        let key = SigningKey::from_bytes(&[7u8; 32]).verifying_key();
        let hex: String = key.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(verifying_key_from_hex(&hex).unwrap(), key);
        assert_eq!(verifying_key_from_hex(&format!("{hex}\n")).unwrap(), key);
        assert!(verifying_key_from_hex(&hex[1..]).is_err());
        assert!(verifying_key_from_hex(&format!("+{}", &hex[1..])).is_err());
    }

    #[test]
    fn products_have_their_own_paths_and_platforms() {
        assert_eq!(Product::Game.base_path(), "/dl/");
        assert_eq!(Product::Stream.base_path(), "/dl/stream/");
        assert_eq!(
            Product::Stream.platforms(),
            &[Platform::WindowsX64, Platform::LinuxX64]
        );
        assert_eq!(Product::Game.platforms().len(), 3);
        assert!(Product::Stream.takes_protocol(0));
        assert!(!Product::Stream.takes_protocol(18));
        assert!(Product::Game.takes_protocol(18));
        assert!(!Product::Game.takes_protocol(0));
        let data = Path::new("data");
        assert_eq!(Product::Game.versions_dir(data), Path::new("data/versions"));
        assert_eq!(
            Product::Game.manifests_dir(data),
            Path::new("data/manifests")
        );
        assert_eq!(
            Product::Stream.versions_dir(data),
            Path::new("data/stream/versions")
        );
        assert_eq!(
            Product::Stream.manifests_dir(data),
            Path::new("data/stream/manifests")
        );
    }
}
