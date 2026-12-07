//! The channel each product the launcher installs follows, kept in `products.json` in the
//! launcher's data folder (launcher-v2.md, "Vox Avatar as a product"): `{"vox-avatar": {"channel":
//! "stable"}}`. Vox's own channel stays in the installation's profile, as before. A missing file or
//! a missing entry means `stable`. The file is written whole and atomically, and only over a file
//! that reads as the right shape: a damaged file is reported, not replaced, so no other entry is
//! lost by a write.

use std::path::Path;

use serde_json::{Map, Value, json};

use crate::dl;

/// The file's name in the launcher's data folder.
pub const FILE: &str = "products.json";
/// Vox Avatar's key in the file.
pub const AVATAR: &str = "vox-avatar";
/// The channel a product follows until the player picks another.
pub const DEFAULT_CHANNEL: &str = "stable";

/// The file's entries; an empty map when there is no file.
fn read(root: &Path) -> Result<Map<String, Value>, String> {
    let text = match std::fs::read_to_string(root.join(FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("could not read {FILE}: {e}")),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(format!("{FILE} is not an object")),
        Err(e) => Err(format!("{FILE} is not valid JSON: {e}")),
    }
}

/// The channel `product` follows: `stable` if the file or the entry is missing. A channel name that
/// is not valid is an error, since a channel names a folder of the index.
pub fn channel(root: &Path, product: &str) -> Result<String, String> {
    let map = read(root)?;
    let Some(entry) = map.get(product) else {
        return Ok(DEFAULT_CHANNEL.to_string());
    };
    let name = entry
        .get("channel")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{FILE}: {product} has no channel"))?;
    dl::valid_channel(name).map_err(|e| format!("{FILE}: {e}"))?;
    Ok(name.to_string())
}

/// Records the channel `product` follows. The other entries are kept as they are.
pub fn set_channel(root: &Path, product: &str, channel: &str) -> Result<(), String> {
    dl::valid_channel(channel)?;
    let mut map = read(root)?;
    map.insert(product.to_string(), json!({ "channel": channel }));
    let text = serde_json::to_string_pretty(&Value::Object(map)).map_err(|e| e.to_string())?;
    vox_settings::write_atomic(root, FILE, &text)
        .map_err(|e| format!("could not write {FILE}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A folder under the system's temporary folder, removed when dropped.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> TempDir {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "vox-products-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_missing_file_or_entry_means_stable() {
        let tmp = TempDir::new();
        assert_eq!(channel(&tmp.0, AVATAR).unwrap(), "stable");
        std::fs::write(tmp.0.join(FILE), br#"{"other": {"channel": "beta"}}"#).unwrap();
        assert_eq!(channel(&tmp.0, AVATAR).unwrap(), "stable");
    }

    #[test]
    fn a_channel_is_set_and_read_back_keeping_the_other_entries() {
        let tmp = TempDir::new();
        std::fs::write(tmp.0.join(FILE), br#"{"other": {"channel": "beta"}}"#).unwrap();
        set_channel(&tmp.0, AVATAR, "beta").unwrap();
        assert_eq!(channel(&tmp.0, AVATAR).unwrap(), "beta");
        let text = std::fs::read_to_string(tmp.0.join(FILE)).unwrap();
        let map: Map<String, Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(map["other"]["channel"], "beta");
    }

    #[test]
    fn a_bad_channel_is_refused_and_not_written() {
        let tmp = TempDir::new();
        assert!(set_channel(&tmp.0, AVATAR, "../x").is_err());
        assert!(!tmp.0.join(FILE).exists());
        std::fs::write(
            tmp.0.join(FILE),
            br#"{"vox-avatar": {"channel": "Stable!"}}"#,
        )
        .unwrap();
        assert!(channel(&tmp.0, AVATAR).is_err());
    }

    #[test]
    fn a_damaged_file_is_reported_and_kept() {
        let tmp = TempDir::new();
        std::fs::write(tmp.0.join(FILE), b"{not json").unwrap();
        assert!(channel(&tmp.0, AVATAR).is_err());
        assert!(set_channel(&tmp.0, AVATAR, "stable").is_err());
        assert_eq!(std::fs::read(tmp.0.join(FILE)).unwrap(), b"{not json");
        std::fs::write(tmp.0.join(FILE), b"[1, 2]").unwrap();
        assert!(set_channel(&tmp.0, AVATAR, "stable").is_err());
    }
}
