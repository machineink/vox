//! The signed index of game versions (`/dl/index.json`): which versions exist, which one each
//! channel points at, and the hash and size of each platform's manifest.
//!
//! [`Index::parse_verified`] checks the Ed25519 signature over the exact bytes before any JSON
//! is read. [`Index::parse_unverified`] runs the same rules without a signature; the launcher
//! must not use it on anything it fetched, but tools that write an index can use it to check
//! what they wrote.

use std::collections::{BTreeMap, HashSet};

use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    Error, INDEX_MAX, MANIFEST_MAX, Platform, Product, VERSIONS_MAX, decode_hex, is_hash,
    valid_version_id,
};

/// The index. Unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Index {
    /// Must be 1.
    pub schema: u32,
    /// Seconds since 1970.
    pub generated: u64,
    /// Channel name (`stable`, `beta`) to the id of the version it points at.
    pub channels: BTreeMap<String, String>,
    pub versions: Vec<Version>,
}

/// One game version.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Version {
    pub id: String,
    /// The wire protocol this build speaks; the launcher starts only a matching one. 0 for a
    /// product that speaks none (Vox Avatar); see [`Product::takes_protocol`].
    pub protocol: u32,
    /// Seconds since 1970.
    pub released: u64,
    /// Platform name to the manifest it pins. Names of platforms this launcher doesn't know are
    /// dropped, and their values are not read.
    #[serde(deserialize_with = "known_platforms")]
    pub platforms: BTreeMap<String, PlatformRef>,
}

/// A manifest, pinned by its hash and size.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PlatformRef {
    /// SHA-256 of the manifest's bytes, 64 lowercase hex digits.
    pub sha256: String,
    /// The manifest's length in bytes.
    pub size: u64,
}

fn known_platforms<'de, D>(d: D) -> Result<BTreeMap<String, PlatformRef>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = BTreeMap::<String, serde_json::Value>::deserialize(d)?;
    let mut out = BTreeMap::new();
    for (name, value) in raw {
        if Platform::parse(&name).is_some() {
            let r = PlatformRef::deserialize(value).map_err(serde::de::Error::custom)?;
            out.insert(name, r);
        }
    }
    Ok(out)
}

/// Channel names: 1 to 32 of `a`-`z`, `0`-`9` and `-`.
fn valid_channel(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Index {
    /// Parse the game's index without checking a signature. The launcher uses
    /// [`Index::parse_verified`].
    pub fn parse_unverified(bytes: &[u8]) -> Result<Index, Error> {
        Index::parse_unverified_for(bytes, Product::Game)
    }

    /// Parse `product`'s index without checking a signature.
    pub fn parse_unverified_for(bytes: &[u8], product: Product) -> Result<Index, Error> {
        if bytes.len() > INDEX_MAX {
            return Err(Error::Limit(format!(
                "index.json is {} bytes, the limit is {INDEX_MAX}",
                bytes.len()
            )));
        }
        let mut index: Index =
            serde_json::from_slice(bytes).map_err(|e| Error::Json(format!("index.json: {e}")))?;
        index.check()?;
        index.restrict(product)?;
        Ok(index)
    }

    /// Check the game's index: the signature over the exact bytes, then the parse. See
    /// [`Index::parse_verified_for`].
    pub fn parse_verified(
        bytes: &[u8],
        sig_text: &str,
        key: &VerifyingKey,
    ) -> Result<Index, Error> {
        Index::parse_verified_for(bytes, sig_text, key, Product::Game)
    }

    /// Check `bytes` against the signature in `sig_text` and `key`, then parse them as
    /// `product`'s index.
    ///
    /// `sig_text` is the content of `index.json.sig`: 128 hex digits, with at most one trailing
    /// `\n` or `\r\n`. The signature is checked with `verify_strict` over the exact bytes, and
    /// nothing is parsed until it passes.
    pub fn parse_verified_for(
        bytes: &[u8],
        sig_text: &str,
        key: &VerifyingKey,
        product: Product,
    ) -> Result<Index, Error> {
        if bytes.len() > INDEX_MAX {
            return Err(Error::Limit(format!(
                "index.json is {} bytes, the limit is {INDEX_MAX}",
                bytes.len()
            )));
        }
        let sig_hex = sig_text
            .strip_suffix("\r\n")
            .or_else(|| sig_text.strip_suffix('\n'))
            .unwrap_or(sig_text);
        let sig_bytes = decode_hex::<64>(sig_hex)
            .ok_or_else(|| Error::Signature("index.json.sig must be 128 hex digits".into()))?;
        let sig = Signature::from_bytes(&sig_bytes);
        key.verify_strict(bytes, &sig)
            .map_err(|_| Error::Signature("index.json does not match its signature".into()))?;
        Index::parse_unverified_for(bytes, product)
    }

    /// The index as compact JSON with a trailing newline. The signature is made over these bytes,
    /// so `vox-dist sign` and `verify` read them back as they are.
    pub fn to_json(&self) -> Vec<u8> {
        // Plain strings, numbers and maps: serializing them cannot fail.
        let mut out = serde_json::to_vec(self).expect("an index always serializes");
        out.push(b'\n');
        out
    }

    /// The version a channel points at.
    pub fn channel(&self, name: &str) -> Option<&Version> {
        self.channels.get(name).and_then(|id| self.version(id))
    }

    /// The version with this id.
    pub fn version(&self, id: &str) -> Option<&Version> {
        self.versions.iter().find(|v| v.id == id)
    }

    /// Keep only what `product` ships: the platforms it has builds for (other names are dropped,
    /// as unknown names are), and a protocol it takes. A bad protocol refuses the whole index,
    /// since it was signed that way.
    fn restrict(&mut self, product: Product) -> Result<(), Error> {
        for v in &mut self.versions {
            v.platforms.retain(|name, _| {
                Platform::parse(name).is_some_and(|p| product.platforms().contains(&p))
            });
            if !product.takes_protocol(v.protocol) {
                return Err(Error::Invalid(format!(
                    "version {} has protocol {}, which this product does not take",
                    v.id, v.protocol
                )));
            }
        }
        Ok(())
    }

    fn check(&self) -> Result<(), Error> {
        if self.schema != 1 {
            return Err(Error::Invalid(format!(
                "index.json has schema {}, this launcher reads 1",
                self.schema
            )));
        }
        if self.versions.len() > VERSIONS_MAX {
            return Err(Error::Limit(format!(
                "index lists {} versions, the limit is {VERSIONS_MAX}",
                self.versions.len()
            )));
        }
        let mut ids = HashSet::new();
        for v in &self.versions {
            if !valid_version_id(&v.id) {
                return Err(Error::Invalid(format!(
                    "version id {:?} is not valid",
                    v.id
                )));
            }
            // ignoring case: each version is a folder, and Windows and macOS folders ignore case
            if !ids.insert(v.id.to_ascii_lowercase()) {
                return Err(Error::Invalid(format!("version {} is listed twice", v.id)));
            }
            for r in v.platforms.values() {
                if !is_hash(&r.sha256) {
                    return Err(Error::Invalid(format!(
                        "version {}: a manifest hash is not 64 lowercase hex digits",
                        v.id
                    )));
                }
                if r.size > MANIFEST_MAX as u64 {
                    return Err(Error::Limit(format!(
                        "version {}: a manifest is {} bytes, the limit is {MANIFEST_MAX}",
                        v.id, r.size
                    )));
                }
            }
        }
        for (channel, target) in &self.channels {
            if !valid_channel(channel) {
                return Err(Error::Invalid(format!(
                    "channel name {channel:?} is not valid"
                )));
            }
            if !self.versions.iter().any(|v| v.id == *target) {
                return Err(Error::Invalid(format!(
                    "channel {channel} names {target}, which the index does not list"
                )));
            }
        }
        Ok(())
    }
}

impl Version {
    /// This version's manifest for `platform`, if it has one.
    pub fn platform(&self, platform: Platform) -> Option<&PlatformRef> {
        self.platforms.get(platform.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const HASH: &str = "ab00000000000000000000000000000000000000000000000000000000000001";

    fn key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The signature text for `bytes`, as `index.json.sig` holds it.
    fn sig_for(bytes: &[u8]) -> String {
        hex(&key().sign(bytes).to_bytes())
    }

    fn good_json() -> String {
        format!(
            r#"{{ "schema": 1, "generated": 1795700000,
              "channels": {{ "stable": "v0.3.0", "beta": "v0.3.1" }},
              "versions": [
                {{ "id": "v0.3.0", "protocol": 14, "released": 1795700000,
                   "platforms": {{ "linux-x64": {{ "sha256": "{HASH}", "size": 12345 }} }} }},
                {{ "id": "v0.3.1", "protocol": 14, "released": 1795800000,
                   "platforms": {{
                     "windows-x64": {{ "sha256": "{HASH}", "size": 1 }},
                     "plan9-x64": {{ "sha256": "not a hash", "size": "unread" }} }} }}
              ] }}"#
        )
    }

    fn with(json: &str) -> Vec<u8> {
        json.as_bytes().to_vec()
    }

    #[test]
    fn good_index_verifies() {
        let bytes = with(&good_json());
        let sig = sig_for(&bytes);
        let index = Index::parse_verified(&bytes, &sig, &key().verifying_key()).unwrap();
        assert_eq!(index.schema, 1);
        assert_eq!(index.channel("stable").unwrap().id, "v0.3.0");
        assert_eq!(index.channel("beta").unwrap().id, "v0.3.1");
        assert!(index.channel("nightly").is_none());
        let v = index.version("v0.3.0").unwrap();
        assert_eq!(v.protocol, 14);
        assert_eq!(v.platform(Platform::LinuxX64).unwrap().size, 12345);
        assert!(v.platform(Platform::WindowsX64).is_none());
        // the unknown platform was dropped, not read
        let b = index.version("v0.3.1").unwrap();
        assert_eq!(b.platforms.len(), 1);
        assert_eq!(b.platform(Platform::WindowsX64).unwrap().size, 1);
    }

    #[test]
    fn trailing_newline_on_signature_is_allowed() {
        let bytes = with(&good_json());
        let sig = sig_for(&bytes);
        let vk = key().verifying_key();
        assert!(Index::parse_verified(&bytes, &format!("{sig}\n"), &vk).is_ok());
        assert!(Index::parse_verified(&bytes, &format!("{sig}\r\n"), &vk).is_ok());
        assert!(Index::parse_verified(&bytes, &format!("{sig}\n\n"), &vk).is_err());
        assert!(Index::parse_verified(&bytes, &format!(" {sig}"), &vk).is_err());
    }

    #[test]
    fn flipped_byte_fails_signature() {
        let bytes = with(&good_json());
        let sig = sig_for(&bytes);
        let mut bad = bytes.clone();
        let i = bad.iter().position(|&b| b == b'1').unwrap();
        bad[i] = b'2';
        let err = Index::parse_verified(&bad, &sig, &key().verifying_key()).unwrap_err();
        assert!(matches!(err, Error::Signature(_)), "{err}");
    }

    #[test]
    fn wrong_key_fails_signature() {
        let bytes = with(&good_json());
        let sig = sig_for(&bytes);
        let other = SigningKey::from_bytes(&[8u8; 32]).verifying_key();
        assert!(Index::parse_verified(&bytes, &sig, &other).is_err());
    }

    #[test]
    fn signature_of_wrong_length_fails() {
        let bytes = with(&good_json());
        let sig = sig_for(&bytes);
        let vk = key().verifying_key();
        assert!(Index::parse_verified(&bytes, &sig[1..], &vk).is_err());
        assert!(Index::parse_verified(&bytes, &format!("{sig}00"), &vk).is_err());
        assert!(Index::parse_verified(&bytes, "", &vk).is_err());
        // a leading + is not hex, even though from_str_radix would take it
        assert!(Index::parse_verified(&bytes, &format!("+{}", &sig[1..]), &vk).is_err());
    }

    #[test]
    fn index_over_limit_fails_before_parsing() {
        let big = vec![b' '; INDEX_MAX + 1];
        assert!(matches!(
            Index::parse_unverified(&big),
            Err(Error::Limit(_))
        ));
    }

    #[test]
    fn channel_naming_missing_version_fails() {
        let json = good_json().replace(r#""beta": "v0.3.1""#, r#""beta": "v9.9.9""#);
        let err = Index::parse_unverified(&with(&json)).unwrap_err();
        assert!(err.to_string().contains("v9.9.9"), "{err}");
    }

    #[test]
    fn channels_match_ids_exactly_and_ids_clash_ignoring_case() {
        // capitals are allowed, and a channel names its version as written
        let json = good_json().replace("v0.3.1", "v0.3.1-RC1");
        let index = Index::parse_unverified(&with(&json)).unwrap();
        assert_eq!(index.channel("beta").unwrap().id, "v0.3.1-RC1");
        let json = good_json()
            .replace(r#""id": "v0.3.1""#, r#""id": "v0.3.1-RC1""#)
            .replace(r#""beta": "v0.3.1""#, r#""beta": "v0.3.1-rc1""#);
        assert!(Index::parse_unverified(&with(&json)).is_err());
        // two ids that differ only by case would share a folder on Windows and macOS
        let json = good_json()
            .replace(r#""id": "v0.3.1""#, r#""id": "V0.3.0""#)
            .replace(r#""beta": "v0.3.1""#, r#""beta": "v0.3.0""#);
        assert!(Index::parse_unverified(&with(&json)).is_err());
    }

    #[test]
    fn duplicate_ids_fail() {
        let json = good_json().replace(r#""id": "v0.3.1""#, r#""id": "v0.3.0""#);
        assert!(Index::parse_unverified(&with(&json)).is_err());
    }

    #[test]
    fn bad_version_id_fails() {
        let json = good_json().replace(r#""id": "v0.3.1""#, r#""id": "0.3.1""#);
        assert!(Index::parse_unverified(&with(&json)).is_err());
    }

    #[test]
    fn bad_channel_name_fails() {
        let json = good_json().replace(r#""beta""#, r#""Beta""#);
        assert!(Index::parse_unverified(&with(&json)).is_err());
    }

    #[test]
    fn bad_schema_fails() {
        let json = good_json().replace(r#""schema": 1"#, r#""schema": 2"#);
        assert!(Index::parse_unverified(&with(&json)).is_err());
    }

    #[test]
    fn bad_manifest_hash_fails() {
        let json = good_json().replacen(HASH, "ABCDEF", 1);
        assert!(Index::parse_unverified(&with(&json)).is_err());
    }

    #[test]
    fn manifest_over_limit_fails() {
        let json = good_json().replacen("12345", "4194305", 1);
        assert!(Index::parse_unverified(&with(&json)).is_err());
    }

    #[test]
    fn too_many_versions_fails() {
        let one = r#"{"id": "v1", "protocol": 1, "released": 0, "platforms": {}}"#;
        let list = vec![one; VERSIONS_MAX + 1].join(",");
        let json =
            format!(r#"{{"schema": 1, "generated": 0, "channels": {{}}, "versions": [{list}]}}"#);
        assert!(Index::parse_unverified(&with(&json)).is_err());
    }

    #[test]
    fn avatar_index_takes_protocol_zero_and_its_two_platforms() {
        let json = format!(
            r#"{{ "schema": 1, "generated": 1795700000,
              "channels": {{ "stable": "v0.1.0" }},
              "versions": [ {{ "id": "v0.1.0", "protocol": 0, "released": 1795700000,
                 "platforms": {{
                   "windows-x64": {{ "sha256": "{HASH}", "size": 10 }},
                   "linux-x64": {{ "sha256": "{HASH}", "size": 11 }},
                   "macos-universal": {{ "sha256": "{HASH}", "size": 12 }} }} }} ] }}"#
        );
        let bytes = with(&json);
        let sig = sig_for(&bytes);
        let vk = key().verifying_key();
        let index = Index::parse_verified_for(&bytes, &sig, &vk, Product::Avatar).unwrap();
        let v = index.channel("stable").unwrap();
        assert_eq!(v.protocol, 0);
        assert_eq!(v.platforms.len(), 2, "the avatar has no macOS build");
        assert!(v.platform(Platform::MacosUniversal).is_none());
        assert_eq!(v.platform(Platform::LinuxX64).unwrap().size, 11);
        // the game takes no protocol 0, and it keeps the macOS entry
        assert!(Index::parse_verified(&bytes, &sig, &vk).is_err());
    }

    #[test]
    fn avatar_refuses_a_world_protocol_and_game_keeps_macos() {
        assert!(Index::parse_unverified_for(&with(&good_json()), Product::Avatar).is_err());
        let json = good_json().replace("\"linux-x64\"", "\"macos-universal\"");
        let game = Index::parse_unverified(&with(&json)).unwrap();
        assert!(
            game.version("v0.3.0")
                .unwrap()
                .platform(Platform::MacosUniversal)
                .is_some()
        );
    }
}
