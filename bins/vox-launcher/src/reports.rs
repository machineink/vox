//! The reports this launcher has sent, `reports.json` in its data folder: the support id, when,
//! which game version, how it was sent and whether it got through. The Settings page lists them, so
//! a player who sent a report on its own (the launcher does that with no window) can still find its
//! id, and quote it when adding a note. Only these four things are kept: no names, paths or
//! addresses. The list is the newest 50; a file that is missing or does not read is an empty list.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// The file, in the launcher's data folder.
pub const FILE: &str = "reports.json";
/// How many reports are kept, newest first.
pub const KEEP: usize = 50;

/// How a report was sent.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// the player pressed Send on the Send a report screen
    Manual,
    /// the game stopped and the launcher sent it ("Send reports automatically")
    Automatic,
    /// the player asked for a capture on the next launch, and it was sent when the game stopped
    Capture,
}

/// One send.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// the support id (`S-` and eight letters), empty when the send failed
    pub id: String,
    /// unix seconds
    pub at: u64,
    /// the game version that ran, or `unknown`
    pub version: String,
    pub how: How,
    /// `sent`, or `failed` (with `note` saying why, scrubbed and short)
    pub status: String,
    #[serde(default)]
    pub note: String,
}

fn path(root: &Path) -> PathBuf {
    root.join(FILE)
}

/// The list, newest first; empty when there is no file or it does not read.
pub fn load(root: &Path) -> Vec<Entry> {
    std::fs::read(path(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Puts `entry` first and keeps the newest [`KEEP`], through a temporary file.
pub fn record(root: &Path, entry: Entry) -> Result<(), String> {
    let mut all = load(root);
    all.insert(0, entry);
    all.truncate(KEEP);
    std::fs::create_dir_all(root).map_err(|e| format!("could not make the launcher's folder: {e}"))?;
    let text = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?;
    let tmp = root.join(format!(".{FILE}.tmp"));
    std::fs::write(&tmp, &text).map_err(|e| format!("could not write {FILE}: {e}"))?;
    std::fs::rename(&tmp, path(root)).map_err(|e| format!("could not write {FILE}: {e}"))
}

/// The version of the game last started, for the entries of the run that follows.
static STARTED: Mutex<String> = Mutex::new(String::new());

/// Remembers the game version just started.
pub fn note_started(version: &str) {
    *STARTED.lock().unwrap_or_else(|e| e.into_inner()) = version.chars().filter(|c| c.is_ascii_alphanumeric() || ".-+_".contains(*c)).take(32).collect();
}

/// The game version last started, or `unknown`.
pub fn started_version() -> String {
    let v = STARTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if v.is_empty() { "unknown".into() } else { v }
}

/// An entry for a send that has just ended, with `result` its answer. A failure keeps only the
/// first 120 characters of its reason; the caller scrubs it first.
pub fn entry(result: &Result<String, String>, how: How, at: u64) -> Entry {
    let (id, status, note) = match result {
        Ok(id) => (id.clone(), "sent", String::new()),
        Err(e) => (String::new(), "failed", e.chars().take(120).collect()),
    };
    Entry { id, at, version: started_version(), how, status: status.into(), note }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn dir(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("vox-reports-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    #[test]
    fn newest_first_and_capped() {
        let d = dir("cap");
        assert!(load(&d.0).is_empty());
        for n in 0..KEEP as u64 + 5 {
            record(&d.0, entry(&Ok(format!("S-{n:08}")), How::Automatic, n)).unwrap();
        }
        let all = load(&d.0);
        assert_eq!(all.len(), KEEP);
        assert_eq!(all[0].at, KEEP as u64 + 4, "the newest is first");
        assert!(!d.0.join(format!(".{FILE}.tmp")).exists());
    }

    #[test]
    fn a_failure_keeps_a_short_reason_and_no_id() {
        let e = entry(&Err("x".repeat(500)), How::Capture, 7);
        assert_eq!((e.id.as_str(), e.status.as_str(), e.note.len(), e.how), ("", "failed", 120, How::Capture));
    }

    #[test]
    fn a_file_that_does_not_read_is_an_empty_list() {
        let d = dir("bad");
        std::fs::write(d.0.join(FILE), b"nope").unwrap();
        assert!(load(&d.0).is_empty());
    }

    #[test]
    fn the_version_keeps_only_version_characters() {
        note_started("0.8.3\n/home/me ");
        assert_eq!(started_version(), "0.8.3homeme");
    }
}
