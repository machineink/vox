//! The launcher's own preferences, `launcher.json` in its data folder: what the player chose on the
//! Settings page that is about the launcher, not one profile's game. Two things: send
//! the game's error and performance reports without asking (`auto_reports`), and capture one
//! performance report on the next launch (`capture_next`, which clears itself when the game starts,
//! so it is one run).
//!
//! With `auto_reports` on, the launcher starts the game with `VOX_AUTO_REPORT=1`, so the game never
//! opens its Send a report screen, and when the game stops the launcher builds the support bundle
//! (the same one the banner shows) and sends it to vox.fail on its own (`auto_send`). The banner is
//! not shown then. A file that is missing or does not read is the defaults: off.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

/// The file, in the launcher's data folder.
pub const FILE: &str = "launcher.json";
/// The variable that tells the game the launcher sends its reports.
pub const AUTO_REPORT_ENV: &str = "VOX_AUTO_REPORT";

/// What the Settings page shows and saves.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Prefs {
    /// send error and performance reports when the game stops, without asking
    pub auto_reports: bool,
    /// capture performance on the next launch only, and send it when the game stops, without
    /// asking: the game gets the same `VOX_AUTO_REPORT=1`, so it captures on its own after the world
    /// settles. Cleared once the game has started ([`consume_capture`])
    pub capture_next: bool,
}

impl Prefs {
    /// Whether the run to start is one the launcher sends the report of.
    pub fn sends(&self) -> bool {
        self.auto_reports || self.capture_next
    }
}

fn path(root: &Path) -> PathBuf {
    root.join(FILE)
}

/// The preferences in `root`, or the defaults when there is no file or it does not read.
pub fn load(root: &Path) -> Prefs {
    std::fs::read(path(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Writes `prefs` to `root` through a temporary file, so a crash mid-write leaves the old file.
pub fn save(root: &Path, prefs: &Prefs) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| format!("could not make the launcher's folder: {e}"))?;
    let text = serde_json::to_vec_pretty(prefs).map_err(|e| e.to_string())?;
    let tmp = root.join(format!(".{FILE}.tmp"));
    std::fs::write(&tmp, &text).map_err(|e| format!("could not write {FILE}: {e}"))?;
    std::fs::rename(&tmp, path(root)).map_err(|e| format!("could not write {FILE}: {e}"))
}

/// Tells the game, through its environment, that the launcher sends its reports.
pub fn apply(cmd: &mut Command, prefs: &Prefs) {
    if prefs.sends() {
        cmd.env(AUTO_REPORT_ENV, "1");
    }
}

/// Turns `capture_next` off once the run it was for has started. A failure is only logged by the
/// caller: the worst case is one more captured run.
pub fn consume_capture(root: &Path) -> Result<(), String> {
    let now = load(root);
    if !now.capture_next {
        return Ok(());
    }
    save(root, &Prefs { capture_next: false, ..now })
}

/// Whether a run that started at `started` left something worth sending in the game's folder
/// `home`: a crash record not yet seen, or a performance record the run wrote.
pub fn worth_sending(home: &Path, started: SystemTime) -> bool {
    if !vox_support::crash::unseen(home).is_empty() {
        return true;
    }
    std::fs::metadata(home.join(vox_support::bundle::PERF))
        .and_then(|m| m.modified())
        .is_ok_and(|modified| modified >= started)
}

/// After a run with `auto_reports` on: builds the support bundle of `home` and sends it to `base`,
/// then marks the crash records it held as seen, so neither the banner nor the next send shows
/// them again. Answers with the support id, or `None` when the run left nothing to send.
pub fn auto_send(base: &str, home: &Path, started: SystemTime, credential: Option<&str>) -> Result<Option<String>, String> {
    if !worth_sending(home, started) {
        return Ok(None);
    }
    let newest = vox_support::crash::latest(&vox_support::crash::pending(home)).map(|r| r.time);
    let bytes = crate::game::support_bundle(home)?;
    let id = crate::game::send_support(base, &bytes, credential)?;
    if let Some(time) = newest {
        vox_support::crash::mark_seen(home, time).map_err(|e| format!("sent {id}, but could not remember it: {e}"))?;
    }
    Ok(Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn dir(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("vox-prefs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    #[test]
    fn prefs_default_off_and_round_trip() {
        let d = dir("round");
        assert_eq!(load(&d.0), Prefs::default());
        assert!(!load(&d.0).auto_reports);
        save(&d.0, &Prefs { auto_reports: true, ..Prefs::default() }).unwrap();
        assert!(load(&d.0).auto_reports);
        assert!(!d.0.join(format!(".{FILE}.tmp")).exists());
    }

    #[test]
    fn prefs_that_do_not_read_are_the_defaults() {
        let d = dir("bad");
        std::fs::write(d.0.join(FILE), b"not json").unwrap();
        assert_eq!(load(&d.0), Prefs::default());
        std::fs::write(d.0.join(FILE), b"{\"later\": 3}").unwrap();
        assert_eq!(load(&d.0), Prefs::default());
    }

    #[test]
    fn the_game_is_told_only_when_on() {
        let env = |p: Prefs| {
            let mut cmd = Command::new("x");
            apply(&mut cmd, &p);
            cmd.get_envs().any(|(k, v)| k == AUTO_REPORT_ENV && v == Some("1".as_ref()))
        };
        assert!(!env(Prefs::default()));
        assert!(env(Prefs { auto_reports: true, ..Prefs::default() }));
        assert!(env(Prefs { capture_next: true, ..Prefs::default() }), "a capture asks the game for it too");
    }

    #[test]
    fn a_capture_is_one_run() {
        let d = dir("capture");
        save(&d.0, &Prefs { capture_next: true, auto_reports: true }).unwrap();
        consume_capture(&d.0).unwrap();
        assert_eq!(load(&d.0), Prefs { auto_reports: true, capture_next: false }, "only the capture is cleared");
        consume_capture(&d.0).unwrap();
    }

    #[test]
    fn a_run_that_left_nothing_sends_nothing() {
        let d = dir("nothing");
        let before = SystemTime::now() - Duration::from_secs(60);
        assert!(!worth_sending(&d.0, before));
        assert_eq!(auto_send("https://vox.fail", &d.0, before, None), Ok(None));
        // a performance record from this run is worth sending; one from before it is not
        std::fs::write(d.0.join(vox_support::bundle::PERF), b"{}").unwrap();
        assert!(worth_sending(&d.0, before));
        assert!(!worth_sending(&d.0, SystemTime::now() + Duration::from_secs(60)));
    }
}
