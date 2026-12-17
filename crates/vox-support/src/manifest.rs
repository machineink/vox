//! The bundle's `manifest.json`: which build made the bundle, the machine it ran on, and how the
//! last run ended. Plain data with serde and no I/O, so it builds for wasm32 too.
//!
//! Only the fields the desktop client can fill in S1 are here. The graphics, session and frame
//! parts of design section 2 need the running renderer and come later.

use serde::{Deserialize, Serialize};

/// The manifest's schema number. A reader meets a newer one only if the format changed, so it
/// refuses it rather than guess at fields it does not know.
pub const SCHEMA: u32 = 1;

/// How the last run ended (design section 2, "Last exit").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LastExit {
    Clean,
    Panic,
    DeviceLost,
    Unknown,
}

impl LastExit {
    /// The word the summary and the manifest use.
    pub fn word(self) -> &'static str {
        match self {
            LastExit::Clean => "clean",
            LastExit::Panic => "panic",
            LastExit::DeviceLost => "device-lost",
            LastExit::Unknown => "unknown",
        }
    }
}

/// The build: what was compiled, and how it was started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub version: String,
    /// The commit the build was made from, or `unknown`.
    pub commit: String,
    /// The wire protocol number (`vox_core::wire::PROTOCOL`).
    pub protocol: u32,
    pub target: String,
    pub profile: String,
    /// Whether Steam started the program (its app id is in the environment).
    pub steam: bool,
}

/// The machine: what `std` can say without a system crate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    pub os: String,
    pub arch: String,
    /// Logical CPUs, as `std::thread::available_parallelism` counts them (1 if it cannot tell).
    pub cpus: u32,
    /// The system's own name for itself ("Arch Linux", read from `os-release`), where `std` and
    /// the files can say; empty when not. Added after schema 1: older bundles read as empty.
    #[serde(default)]
    pub os_version: String,
    /// Installed memory, MiB (Linux: `/proc/meminfo`); none where not read.
    #[serde(default)]
    pub ram_mb: Option<u32>,
    /// The language of the locale only (`en`, from `LANG`), never the region or the user's name.
    #[serde(default)]
    pub locale: String,
}

impl Machine {
    /// This machine, as far as `std` and a few world-readable files say. Best effort: a field it
    /// cannot read is left empty (or none), as in the browser.
    pub fn here() -> Machine {
        Machine {
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            cpus: std::thread::available_parallelism().map_or(1, |n| u32::try_from(n.get()).unwrap_or(u32::MAX)),
            os_version: os_version(),
            ram_mb: ram_mb(),
            locale: locale(),
        }
    }
}

fn os_version() -> String {
    if cfg!(target_arch = "wasm32") {
        return String::new();
    }
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    text.lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim().trim_matches('"').chars().filter(|c| !c.is_control()).take(80).collect())
        .unwrap_or_default()
}

fn ram_mb() -> Option<u32> {
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: u64 = text.lines().find_map(|l| l.strip_prefix("MemTotal:"))?.trim().trim_end_matches("kB").trim().parse().ok()?;
    u32::try_from(kb / 1024).ok()
}

fn locale() -> String {
    if cfg!(target_arch = "wasm32") {
        return String::new();
    }
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    let lang: String = raw.chars().take_while(|c| c.is_ascii_alphabetic()).take(3).collect();
    lang.to_ascii_lowercase()
}

/// The manifest itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    /// Unix seconds when the bundle was made.
    pub made: u64,
    pub build: Build,
    pub machine: Machine,
    pub last_exit: LastExit,
    /// Unix seconds when the run that `last_exit` describes started, if it is known.
    pub started: Option<u64>,
}

impl Manifest {
    /// The manifest as pretty JSON, the bytes of `manifest.json`.
    pub fn to_json(&self) -> Vec<u8> {
        // a plain struct of strings and numbers: serialising it cannot fail
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    /// Reads a manifest back. A schema this code does not know is an error.
    pub fn from_json(bytes: &[u8]) -> Result<Manifest, String> {
        let m: Manifest = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if m.schema != SCHEMA {
            return Err(format!("manifest schema {} is not {SCHEMA}", m.schema));
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Manifest {
        Manifest {
            schema: SCHEMA,
            made: 1_800_000_000,
            build: Build {
                version: "0.4.0".into(),
                commit: "abc1234".into(),
                protocol: 17,
                target: "x86_64-unknown-linux-gnu".into(),
                profile: "release".into(),
                steam: false,
            },
            machine: Machine { os: "linux".into(), arch: "x86_64".into(), cpus: 8, os_version: String::new(), ram_mb: None, locale: String::new() },
            last_exit: LastExit::Panic,
            started: Some(1_799_999_000),
        }
    }

    #[test]
    fn a_manifest_round_trips_through_json() {
        let m = sample();
        let back = Manifest::from_json(&m.to_json()).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn the_last_exit_words_are_the_design_words() {
        assert_eq!(LastExit::Clean.word(), "clean");
        assert_eq!(LastExit::Panic.word(), "panic");
        assert_eq!(LastExit::DeviceLost.word(), "device-lost");
        assert_eq!(LastExit::Unknown.word(), "unknown");
        let json = String::from_utf8(sample().to_json()).unwrap();
        assert!(json.contains("\"last_exit\": \"panic\""), "{json}");
    }

    #[test]
    fn a_newer_schema_is_refused() {
        let mut m = sample();
        m.schema = SCHEMA + 1;
        assert!(Manifest::from_json(&m.to_json()).is_err());
    }
}
