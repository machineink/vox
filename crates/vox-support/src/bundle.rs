//! The support bundle as a zip: built from the manifest, the crash records and the log tails
//! within the caps of docs/design/support-bundles.md section 4, and read back by a checked reader.
//!
//! Only deflate is written. Every entry has the same fixed time (1980-01-01), so the same input
//! makes the same bytes. Native only: the zip crate is not built for the browser, which uses JSON.

use crate::crash::{CrashRecord, KEEP, RECORD_CAP};
use crate::manifest::Manifest;
use crate::scrub::{self, Homes};
use serde::Serialize;
use std::fmt;
use std::io::{self, Cursor, Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// The most the file may be: 2 MiB (design section 4).
pub const MAX_FILE: usize = 2 * 1024 * 1024;
/// The most all the entries may hold once unpacked: 8 MiB.
pub const MAX_UNPACKED: u64 = 8 * 1024 * 1024;
/// The most entries a bundle may hold.
pub const MAX_ENTRIES: usize = 16;
/// The end of each log file that is kept: 256 KiB.
pub const LOG_CAP: usize = 256 * 1024;
/// The manifest's cap: 16 KiB.
pub const MANIFEST_CAP: usize = 16 * 1024;
/// The summary's cap: 8 KiB.
pub const SUMMARY_CAP: usize = 8 * 1024;
/// The flags' cap: 8 KiB. A server's flags are a few lines; the cap only stops a huge command line.
pub const FLAGS_CAP: usize = 8 * 1024;

pub const MANIFEST: &str = "manifest.json";
pub const SUMMARY: &str = "summary.txt";
pub const LOG: &str = "log.txt";
pub const LOG_PREV: &str = "log.prev.txt";
/// The command-line flags a server was started with, secrets removed (one flag a line). Only a
/// server's bundle has it (vox-support's `server` module); a player's bundle never does.
pub const FLAGS: &str = "flags.txt";
/// The session's performance record (`perf::Record::to_json`). The desktop client writes it to its
/// Vox folder and the launcher's bundle reads it from the player's folder; a server's bundle has none.
pub const PERF: &str = "perf.json";
/// The most `perf.json` may be: the record's own cap, 256 KiB. A bigger one is left out whole.
pub const PERF_CAP: usize = crate::perf::JSON_CAP;
/// The performance capture: a timed run's numbers, histogram and worst frames (`crate::capture`),
/// written into the Vox folder when a run ends.
pub const CAPTURE: &str = "capture.json";
/// The most `capture.json` may be: the capture's own cap, 64 KiB.
pub const CAPTURE_CAP: usize = crate::capture::JSON_CAP;
/// The performance journal of a capture window, one JSON object a line (`crate::journal`): where the
/// time went. Written beside `capture.json`; the bundle takes it only with a capture.
pub const JOURNAL: &str = "journal.jsonl";
/// The most `journal.jsonl` may be unpacked: the journal's own cap, 4 MiB (it deflates well under
/// the 2 MiB of the file).
pub const JOURNAL_CAP: usize = crate::journal::JOURNAL_CAP;

/// What a bundle is built from. The log texts may be any length: only their ends are kept.
pub struct Input {
    pub manifest: Manifest,
    /// The crash records, oldest first. The newest [`KEEP`] are used.
    pub crashes: Vec<CrashRecord>,
    /// The text of `vox.log`.
    pub log: Option<String>,
    /// The text of `vox.prev.log`.
    pub log_prev: Option<String>,
    /// The folders the scrubber replaces.
    pub homes: Homes,
    /// The text of `perf.json`, when the folder has one (see [`read_perf`]). Left out of the bundle
    /// when it is over [`PERF_CAP`] or does not read back as a record.
    pub perf: Option<String>,
    /// The text of `capture.json`, when the folder has one (see [`read_capture`]). Left out when it
    /// is over [`CAPTURE_CAP`] or does not read back as a capture.
    pub capture: Option<String>,
    /// The text of `journal.jsonl`, when the folder has one (see [`read_journal`]). Left out when it
    /// is over [`JOURNAL_CAP`] or does not check (`journal::check`).
    pub journal: Option<String>,
}

/// Builds the bundle's zip file. The file stays within [`MAX_FILE`]: when it would not, the
/// previous log goes first, then the front of the log, then the older crash records, then the log
/// and the session record; the manifest and the newest record are never dropped.
pub fn build(input: &Input) -> io::Result<Vec<u8>> {
    build_parts(input, None)
}

/// As [`build`], with `flags` (already scrubbed by the caller, see `server::flags_text`) as the
/// `flags.txt` entry after the summary.
pub fn build_with_flags(input: &Input, flags: &str) -> io::Result<Vec<u8>> {
    build_parts(input, Some(&cap_head(flags, FLAGS_CAP)))
}

/// The manifest as it is written: its strings are scrubbed, and its commit is checked. The commit
/// comes from a crash record on disk, which another program could have written, so it keeps only
/// a commit's shape (lower-case hex, as `tools/dev/symbolicate.sh` checks) or `unknown`.
fn clean_manifest(m: &Manifest, homes: &Homes) -> Manifest {
    let mut m = m.clone();
    let clean = |s: &str| scrub::scrub(s, homes);
    m.build.version = clean(&m.build.version);
    m.build.target = clean(&m.build.target);
    m.build.profile = clean(&m.build.profile);
    m.machine.os = clean(&m.machine.os);
    m.machine.arch = clean(&m.machine.arch);
    m.machine.os_version = clean(&m.machine.os_version);
    m.machine.locale = clean(&m.machine.locale);
    let hex = (7..=40).contains(&m.build.commit.len()) && m.build.commit.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !hex && m.build.commit != "unknown" {
        m.build.commit = "unknown".into();
    }
    m
}

/// The text of `perf.json` as the bundle keeps it: scrubbed, and only when it is within [`PERF_CAP`]
/// and reads back as a record. A record over the cap, or one cut short, is left out whole rather
/// than kept as broken JSON.
fn perf_text(text: Option<&str>, homes: &Homes) -> Option<String> {
    let text = text.filter(|t| t.len() <= PERF_CAP)?;
    // read as a record and written again, so only the record's own fields go into the bundle
    let clean = crate::perf::Record::from_json(&scrub::scrub(text, homes)).ok()?.to_json();
    (clean.len() <= PERF_CAP).then_some(clean)
}

/// The session record in `dir` (`perf.json`), read as the bundle takes it: at most one byte more
/// than [`PERF_CAP`], so a file over the cap is seen to be over it and left out by [`build`]. `None`
/// when there is no such file or it cannot be read.
pub fn read_perf(dir: &Path) -> Option<String> {
    let file = std::fs::File::open(dir.join(PERF)).ok()?;
    let mut text = Vec::new();
    file.take(PERF_CAP as u64 + 1).read_to_end(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// The text of `capture.json` as the bundle keeps it: scrubbed, read back as a capture and written
/// again, so only the capture's own fields go in; `None` when it is over the cap or broken.
fn capture_text(text: Option<&str>, homes: &Homes) -> Option<String> {
    let text = text.filter(|t| t.len() <= CAPTURE_CAP)?;
    let clean = crate::capture::Capture::from_json(&scrub::scrub(text, homes)).ok()?.to_json();
    (clean.len() <= CAPTURE_CAP).then_some(clean)
}

/// The performance capture in `dir` (`capture.json`), read as the bundle takes it: at most one byte
/// more than [`CAPTURE_CAP`]. `None` when there is no such file or it cannot be read.
pub fn read_capture(dir: &Path) -> Option<String> {
    let file = std::fs::File::open(dir.join(CAPTURE)).ok()?;
    let mut text = Vec::new();
    file.take(CAPTURE_CAP as u64 + 1).read_to_end(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// The text of `journal.jsonl` as the bundle keeps it: scrubbed and checked; `None` when it is over
/// the cap or does not check.
fn journal_text(text: Option<&str>, homes: &Homes) -> Option<String> {
    crate::journal::clean(text?, homes).ok()
}

/// The performance journal in `dir` (`journal.jsonl`), read as the bundle takes it: at most one byte
/// more than [`JOURNAL_CAP`]. `None` when there is no such file or it cannot be read.
pub fn read_journal(dir: &Path) -> Option<String> {
    let file = std::fs::File::open(dir.join(JOURNAL)).ok()?;
    let mut text = Vec::new();
    file.take(JOURNAL_CAP as u64 + 1).read_to_end(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

fn build_parts(input: &Input, flags: Option<&str>) -> io::Result<Vec<u8>> {
    let manifest_value = clean_manifest(&input.manifest, &input.homes);
    let manifest = manifest_value.to_json();
    if manifest.len() > MANIFEST_CAP {
        return Err(io::Error::other("the manifest is over its cap"));
    }
    let last = crate::crash::latest(&input.crashes);
    let summary = cap_head(&scrub::scrub(&summary_text(&manifest_value, last), &input.homes), SUMMARY_CAP);

    let start = input.crashes.len().saturating_sub(KEEP);
    let mut crashes: Vec<(String, Vec<u8>)> = Vec::new();
    for record in &input.crashes[start..] {
        let scrubbed = record.scrubbed(&input.homes);
        let base = format!("{}/{}", crate::crash::CRASH_DIR, scrubbed.time);
        let mut name = format!("{base}.json");
        let mut n = 2;
        while crashes.iter().any(|(taken, _)| *taken == name) {
            name = format!("{base}-{n}.json");
            n += 1;
        }
        crashes.push((name, scrubbed.capped_json(RECORD_CAP)));
    }

    let mut log = input.log.as_deref().map(|t| scrub::scrub(tail_text(t, LOG_CAP), &input.homes));
    let mut prev = input.log_prev.as_deref().map(|t| scrub::scrub(tail_text(t, LOG_CAP), &input.homes));
    let mut perf = perf_text(input.perf.as_deref(), &input.homes);
    // a few KiB, and what a performance report is for: it goes last of all
    let mut capture = capture_text(input.capture.as_deref(), &input.homes);
    // the journal goes with a capture (it is that run's detail), and is the first thing to give way
    // when the file is over its size
    let mut journal = capture.as_ref().and(journal_text(input.journal.as_deref(), &input.homes));
    loop {
        let bytes = assemble(&manifest, &summary, flags, Extras { perf: perf.as_deref(), capture: capture.as_deref(), journal: journal.as_deref() }, &crashes, log.as_deref(), prev.as_deref())?;
        if bytes.len() <= MAX_FILE {
            return Ok(bytes);
        }
        if journal.is_some() {
            journal = None;
        } else if prev.is_some() {
            prev = None;
        } else if let Some(text) = log.as_ref().filter(|t| t.len() > 1024) {
            let keep = tail_text(text, text.len() / 2).to_string();
            log = Some(keep);
        } else if crashes.len() > 1 {
            crashes.remove(0);
        } else if log.is_some() {
            log = None;
        } else if perf.is_some() {
            perf = None;
        } else if capture.is_some() {
            capture = None;
        } else {
            return Err(io::Error::other("the bundle is over 2 MiB with only its manifest, summary and newest record"));
        }
    }
}

/// The performance entries of a bundle, either of which may be absent.
struct Extras<'a> {
    perf: Option<&'a str>,
    capture: Option<&'a str>,
    journal: Option<&'a str>,
}

/// The zip of the given entries, in order.
fn assemble(
    manifest: &[u8],
    summary: &str,
    flags: Option<&str>,
    extras: Extras<'_>,
    crashes: &[(String, Vec<u8>)],
    log: Option<&str>,
    prev: Option<&str>,
) -> io::Result<Vec<u8>> {
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let put = |w: &mut ZipWriter<Cursor<Vec<u8>>>, name: &str, bytes: &[u8]| -> io::Result<()> {
        w.start_file(name, opts).map_err(io::Error::other)?;
        w.write_all(bytes)
    };
    put(&mut w, MANIFEST, manifest)?;
    put(&mut w, SUMMARY, summary.as_bytes())?;
    if let Some(text) = flags {
        put(&mut w, FLAGS, text.as_bytes())?;
    }
    if let Some(text) = extras.perf {
        put(&mut w, PERF, text.as_bytes())?;
    }
    if let Some(text) = extras.capture {
        put(&mut w, CAPTURE, text.as_bytes())?;
    }
    if let Some(text) = extras.journal {
        put(&mut w, JOURNAL, text.as_bytes())?;
    }
    for (name, bytes) in crashes {
        put(&mut w, name, bytes)?;
    }
    if let Some(text) = log {
        put(&mut w, LOG, text.as_bytes())?;
    }
    if let Some(text) = prev {
        put(&mut w, LOG_PREV, text.as_bytes())?;
    }
    Ok(w.finish().map_err(io::Error::other)?.into_inner())
}

/// `, protocol N`, or nothing when the protocol is not known (0: the launcher does not link the
/// wire protocol).
fn protocol_text(protocol: u32) -> String {
    if protocol == 0 { String::new() } else { format!(", protocol {protocol}") }
}

/// The summary, for a person: the build, the machine, how the last run ended and its panic.
/// The machine on one line: the system, its architecture, CPUs, and the memory and language when known.
fn machine_text(m: &crate::manifest::Machine) -> String {
    let os = if m.os_version.is_empty() { m.os.clone() } else { format!("{} ({})", m.os, m.os_version) };
    let mut s = format!("{os}, {}, {} logical CPUs", m.arch, m.cpus);
    if let Some(mb) = m.ram_mb {
        s.push_str(&format!(", {} GiB memory", (mb as f32 / 1024.0).round()));
    }
    if !m.locale.is_empty() {
        s.push_str(&format!(", language {}", m.locale));
    }
    s
}

fn summary_text(m: &Manifest, last: Option<&CrashRecord>) -> String {
    let b = &m.build;
    let steam = if b.steam { ", started by Steam" } else { "" };
    let mut lines = vec![
        format!("Vox {} (commit {}{proto}, {}, {}{steam})", b.version, b.commit, b.target, b.profile, proto = protocol_text(b.protocol)),
        machine_text(&m.machine),
        format!("Last exit: {}", m.last_exit.word()),
    ];
    if let Some(r) = last {
        let at = if r.location.is_empty() { String::new() } else { format!(" at {}", r.location) };
        lines.push(format!("Last run: {}{at}", r.kind.last_exit().word()));
        if let Some(first) = r.message.lines().next() {
            lines.push(format!("Message: {first}"));
        }
    }
    lines.join("\n") + "\n"
}

/// The first `max` bytes of `text`, on a character boundary.
fn cap_head(text: &str, max: usize) -> String {
    crate::crash::truncate_head(text, max)
}

/// The last `max` bytes of `text`, starting after a line break, so no line is cut in half. Text
/// that is already short is returned whole.
pub fn tail_text(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    match text[start..].find('\n') {
        Some(i) => &text[start + i + 1..],
        None => "",
    }
}

/// The last `n` lines of `text`, without their line breaks.
pub fn last_lines(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.to_string()).collect()
}

/// Whether `name` is one of the fixed entry names: the fixed files (manifest, summary, flags, perf, capture, journal, the logs), or `crash/<time>.json` (or
/// `crash/<time>-<n>.json`, digits only). Anything else, a folder or a path, is refused.
pub fn allowed_name(name: &str) -> bool {
    if matches!(name, MANIFEST | SUMMARY | FLAGS | PERF | CAPTURE | JOURNAL | LOG | LOG_PREV) {
        return true;
    }
    let Some(stem) = name.strip_prefix("crash/").and_then(|s| s.strip_suffix(".json")) else {
        return false;
    };
    stem.len() <= 40
        && stem.starts_with(|c: char| c.is_ascii_digit())
        && stem.chars().all(|c| c.is_ascii_digit() || c == '-')
}

/// The number of entries the end of the central directory declares, read from the bytes. The zip
/// crate keeps one entry per name, so a repeated name is hidden from its count: this count is the
/// check. `None` when there is no end record (the zip crate then refuses the file anyway).
fn declared_entries(bytes: &[u8]) -> Option<usize> {
    const SIG: &[u8] = b"PK\x05\x06";
    // the record is 22 bytes, plus a comment of at most 65535
    let start = bytes.len().saturating_sub(22 + u16::MAX as usize);
    let at = start + bytes[start..].windows(SIG.len()).rposition(|w| w == SIG)?;
    let field = bytes.get(at + 10..at + 12)?;
    Some(u16::from_le_bytes([field[0], field[1]]) as usize)
}

/// The name of an entry as text. A name that is not UTF-8 is refused (as a bad name).
fn entry_name<R: Read + io::Seek>(f: &zip::read::ZipFile<'_, R>) -> Result<String, ReadError> {
    match f.name() {
        Ok(n) => Ok(n.to_string()),
        Err(_) => Err(ReadError::BadName("(not UTF-8)".into())),
    }
}

/// What a player is shown before a bundle is saved or sent: the summary text and each file with
/// its size (design section 5, "show what will be sent, then ask").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Preview {
    pub summary: String,
    pub files: Vec<FileSize>,
}

/// One entry of a bundle and its size in bytes, as the preview lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FileSize {
    pub name: String,
    pub bytes: usize,
}

/// The preview of a bundle's zip, read back with the checked reader.
pub fn preview(bytes: &[u8]) -> Result<Preview, ReadError> {
    let bundle = read(bytes)?;
    let summary = String::from_utf8_lossy(bundle.get(SUMMARY).unwrap_or_default()).into_owned();
    let files = bundle.entries.iter().map(|(name, data)| FileSize { name: name.clone(), bytes: data.len() }).collect();
    Ok(Preview { summary, files })
}

/// A bundle read back: its entries, checked.
#[derive(Debug, Default)]
pub struct Bundle {
    /// The entries in the order the file holds them.
    pub entries: Vec<(String, Vec<u8>)>,
}

impl Bundle {
    /// The bytes of the entry called `name`.
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.entries.iter().find(|(n, _)| n == name).map(|(_, b)| b.as_slice())
    }

    /// The manifest, read as the schema this code knows.
    pub fn manifest(&self) -> Result<Manifest, String> {
        let bytes = self.get(MANIFEST).ok_or_else(|| "no manifest.json".to_string())?;
        Manifest::from_json(bytes)
    }
}

/// Why a bundle was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    TooBig,
    NotZip,
    TooManyEntries(usize),
    BadName(String),
    Duplicate(String),
    TooLarge,
    Missing(&'static str),
    Corrupt(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::TooBig => write!(f, "the file is over 2 MiB"),
            ReadError::NotZip => write!(f, "not a zip file"),
            ReadError::TooManyEntries(n) => write!(f, "{n} entries; at most {MAX_ENTRIES}"),
            ReadError::BadName(n) => write!(f, "entry name not allowed: {n:?}"),
            ReadError::Duplicate(n) => write!(f, "entry name given twice: {n}"),
            ReadError::TooLarge => write!(f, "the entries unpack to more than 8 MiB"),
            ReadError::Missing(n) => write!(f, "no {n}"),
            ReadError::Corrupt(e) => write!(f, "damaged entry: {e}"),
        }
    }
}

/// Reads a bundle with its caps: at most 2 MiB, at most 16 entries, fixed names only, no repeat,
/// at most 8 MiB unpacked (the declared sizes are checked before any entry is read, and each read
/// is cut at the cap, so a lying header cannot make it read more), and a manifest.
pub fn read(bytes: &[u8]) -> Result<Bundle, ReadError> {
    if bytes.len() > MAX_FILE {
        return Err(ReadError::TooBig);
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| ReadError::NotZip)?;
    let count = archive.len();
    if count > MAX_ENTRIES {
        return Err(ReadError::TooManyEntries(count));
    }
    // the zip crate would hide a repeated name; the directory's own count shows it
    if let Some(declared) = declared_entries(bytes).filter(|&d| d != count) {
        return Err(ReadError::Duplicate(format!("{declared} entries in the directory, {count} names")));
    }
    let mut names: Vec<String> = Vec::with_capacity(count);
    let mut declared: u64 = 0;
    for i in 0..count {
        let f = archive.by_index_raw(i).map_err(|e| ReadError::Corrupt(e.to_string()))?;
        let name = entry_name(&f)?;
        if !allowed_name(&name) || f.is_dir() {
            return Err(ReadError::BadName(name));
        }
        if names.contains(&name) {
            return Err(ReadError::Duplicate(format!("{name:?}")));
        }
        declared = declared.saturating_add(f.size());
        if declared > MAX_UNPACKED {
            return Err(ReadError::TooLarge);
        }
        names.push(name);
    }
    if !names.iter().any(|n| n == MANIFEST) {
        return Err(ReadError::Missing(MANIFEST));
    }
    let mut entries = Vec::with_capacity(count);
    let mut total: u64 = 0;
    for i in 0..count {
        let mut f = archive.by_index(i).map_err(|e| ReadError::Corrupt(e.to_string()))?;
        let name = entry_name(&f)?;
        let room = MAX_UNPACKED - total + 1;
        let mut buf = Vec::new();
        (&mut f).take(room).read_to_end(&mut buf).map_err(|e| ReadError::Corrupt(e.to_string()))?;
        total += buf.len() as u64;
        if total > MAX_UNPACKED {
            return Err(ReadError::TooLarge);
        }
        entries.push((name, buf));
    }
    Ok(Bundle { entries })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crash::Kind;
    use crate::manifest::{Build, LastExit, Machine, SCHEMA};

    fn manifest() -> Manifest {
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
            started: None,
        }
    }

    fn crash(time: u64) -> CrashRecord {
        CrashRecord {
            kind: Kind::Panic,
            time,
            commit: "abc1234".into(),
            thread: "main".into(),
            message: "index out of bounds\nsecond line".into(),
            location: "crates/vox-world/src/lib.rs:10:5".into(),
            frames: Vec::new(),
            backtrace: "   0: vox_client::main\n".into(),
            log_tail: vec!["10:00:00 started".into()],
        }
    }

    fn input(log: Option<String>) -> Input {
        Input { manifest: manifest(), crashes: vec![crash(1_800_000_000)], log, log_prev: None, homes: Homes::default(), perf: None, capture: None, journal: None }
    }

    /// Pseudo-random printable text with a line break about every 80 bytes: a log that does not
    /// compress well, so the caps are really tested.
    fn noisy_log(bytes: usize) -> String {
        let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut out = String::with_capacity(bytes + 100);
        while out.len() < bytes {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let c = (x % 94) as u8 + 33;
            out.push(if x.is_multiple_of(80) { '\n' } else { c as char });
        }
        out
    }

    fn entry_names(b: &Bundle) -> Vec<&str> {
        b.entries.iter().map(|(n, _)| n.as_str()).collect()
    }

    #[test]
    fn a_bundle_round_trips_with_its_manifest_summary_and_crash_record() {
        let bytes = build(&input(Some("10:00:00 hello\n".into()))).unwrap();
        let back = read(&bytes).unwrap();
        assert_eq!(entry_names(&back), vec!["manifest.json", "summary.txt", "crash/1800000000.json", "log.txt"]);
        assert_eq!(back.manifest().unwrap(), manifest());
        let summary = String::from_utf8(back.get(SUMMARY).unwrap().to_vec()).unwrap();
        assert!(summary.contains("Vox 0.4.0 (commit abc1234, protocol 17"), "{summary}");
        assert!(summary.contains("Last exit: panic"), "{summary}");
        assert!(summary.contains("Last run: panic at crates/vox-world/src/lib.rs:10:5"), "{summary}");
        assert!(summary.contains("Message: index out of bounds\n"), "{summary}");
        assert!(!summary.contains("second line"));
        let rec = CrashRecord::from_json(back.get("crash/1800000000.json").unwrap()).unwrap();
        assert_eq!(rec.message, "index out of bounds\nsecond line");
    }

    #[test]
    fn the_manifest_strings_are_scrubbed_and_the_commit_is_hex_or_unknown() {
        let mut m = manifest();
        m.build.commit = "C:\\Users\\jo\\x".into();
        m.build.target = "x86_64 from 203.0.113.7".into();
        m.machine.os = "linux /home/jo".into();
        let input = Input { manifest: m, crashes: Vec::new(), log: None, log_prev: None, homes: Homes::default(), perf: None, capture: None, journal: None };
        let back = read(&build(&input).unwrap()).unwrap().manifest().unwrap();
        assert_eq!(back.build.commit, "unknown", "a commit that is not hex is not written");
        assert!(!back.build.target.contains("203.0.113.7"), "{}", back.build.target);
        assert_eq!(back.machine.os, "linux ~");
        // the shape symbolicate.sh accepts stays: seven to forty lower-case hex digits
        let mut m = manifest();
        m.build.commit = "0123456789abcdef0123456789abcdef01234567".into();
        assert_eq!(clean_manifest(&m, &Homes::default()).build.commit, m.build.commit);
        m.build.commit = "ABCDEF1".into();
        assert_eq!(clean_manifest(&m, &Homes::default()).build.commit, "unknown", "upper case is not a commit here");
    }

    #[test]
    fn the_same_input_makes_the_same_bytes() {
        let a = build(&input(Some("10:00:00 same\n".into()))).unwrap();
        let b = build(&input(Some("10:00:00 same\n".into()))).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn a_bundle_with_a_20_mb_log_stays_under_2_mib_and_keeps_the_end_of_the_log() {
        let mut log = noisy_log(20 * 1024 * 1024);
        log.push_str("10:59:59 the last line\n");
        let bytes = build(&input(Some(log))).unwrap();
        assert!(bytes.len() < MAX_FILE, "{} bytes", bytes.len());
        let back = read(&bytes).unwrap();
        let kept = String::from_utf8(back.get(LOG).unwrap().to_vec()).unwrap();
        assert!(kept.len() <= LOG_CAP, "{}", kept.len());
        assert!(kept.ends_with("10:59:59 the last line\n"));
    }

    #[test]
    fn the_log_is_scrubbed_before_it_is_written() {
        let log = "10:00:00 /home/jo/vox token=secret123 steam 76561198012345678\n".to_string();
        let bytes = build(&input(Some(log))).unwrap();
        let back = read(&bytes).unwrap();
        let text = String::from_utf8(back.get(LOG).unwrap().to_vec()).unwrap();
        assert_eq!(text, "10:00:00 ~/vox token=[removed] steam [removed]\n");
    }

    #[test]
    fn the_crash_record_is_capped_and_scrubbed_in_the_bundle() {
        let mut inp = input(None);
        inp.crashes[0].log_tail = (0..50).map(|i| format!("line {i} {}", "y".repeat(3000))).collect();
        inp.crashes[0].message = "panic at /home/jo/src/lib.rs".into();
        let bytes = build(&inp).unwrap();
        let back = read(&bytes).unwrap();
        let raw = back.get("crash/1800000000.json").unwrap();
        assert!(raw.len() <= RECORD_CAP);
        let rec = CrashRecord::from_json(raw).unwrap();
        assert_eq!(rec.message, "panic at ~/src/lib.rs");
    }

    #[test]
    fn only_the_newest_three_crash_records_are_kept() {
        let mut inp = input(None);
        inp.crashes = (1..=5).map(|t| crash(1_800_000_000 + t)).collect();
        let back = read(&build(&inp).unwrap()).unwrap();
        let names: Vec<&str> = back.entries.iter().map(|(n, _)| n.as_str()).filter(|n| n.starts_with("crash/")).collect();
        assert_eq!(names, vec!["crash/1800000003.json", "crash/1800000004.json", "crash/1800000005.json"]);
    }

    #[test]
    fn the_preview_shows_the_summary_and_every_file_with_its_size() {
        let bytes = build(&input(Some("ok\n".into()))).unwrap();
        let shown = preview(&bytes).unwrap();
        assert!(shown.summary.starts_with("Vox 0.4.0 (commit abc1234"), "{}", shown.summary);
        assert!(shown.summary.contains("Last exit: panic"));
        let names: Vec<&str> = shown.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names[0], MANIFEST);
        assert!(names.contains(&SUMMARY) && names.contains(&LOG));
        assert!(shown.files.iter().all(|f| f.bytes > 0));
        assert!(preview(b"not a zip").is_err());
    }

    fn zip_of(names: &[&str]) -> Vec<u8> {
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut z = ZipWriter::new(Cursor::new(Vec::new()));
        for n in names {
            z.start_file(*n, opts).unwrap();
            z.write_all(b"{}").unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    #[test]
    fn the_reader_refuses_more_than_16_entries() {
        let names: Vec<String> = (1..=17).map(|i| format!("crash/{i}.json")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(read(&zip_of(&refs)).unwrap_err(), ReadError::TooManyEntries(17));
    }

    #[test]
    fn the_reader_refuses_more_than_8_mib_unpacked() {
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut z = ZipWriter::new(Cursor::new(Vec::new()));
        let zeros = vec![0u8; 3 * 1024 * 1024];
        for n in ["manifest.json", "crash/1.json", "crash/2.json"] {
            z.start_file(n, opts).unwrap();
            z.write_all(&zeros).unwrap();
        }
        let bytes = z.finish().unwrap().into_inner();
        assert!(bytes.len() < MAX_FILE, "the test file itself is small");
        assert_eq!(read(&bytes).unwrap_err(), ReadError::TooLarge);
    }

    #[test]
    fn the_reader_refuses_bad_names() {
        for bad in ["../x.json", "/abs.json", "crash/../x.json", "sub/log.txt", "crash/x.json", "crash\\1.json", "manifest.json.exe"] {
            let bytes = zip_of(&["manifest.json", bad]);
            match read(&bytes) {
                Err(ReadError::BadName(n)) => assert_eq!(n, bad),
                other => panic!("{bad}: {other:?}"),
            }
        }
    }

    #[test]
    fn the_reader_refuses_a_repeated_name() {
        // the zip writer refuses a repeated name, so the second name is written differently and
        // its bytes changed afterwards (the names are the same length, so the file stays valid).
        // The zip crate keeps one entry per name, so its count is one: the directory's own count
        // of two is what shows the repeat.
        let mut bytes = zip_of(&["manifest.json", "manifest.jsoX"]);
        for at in 0..bytes.len().saturating_sub(4) {
            if &bytes[at..at + 4] == b"jsoX" {
                bytes[at..at + 4].copy_from_slice(b"json");
            }
        }
        assert!(matches!(read(&bytes), Err(ReadError::Duplicate(_))), "{:?}", read(&bytes).map(|b| b.entries.len()));
    }

    #[test]
    fn the_reader_refuses_a_missing_manifest() {
        assert_eq!(read(&zip_of(&["summary.txt"])).unwrap_err(), ReadError::Missing(MANIFEST));
    }

    #[test]
    fn the_reader_refuses_what_is_not_a_zip() {
        assert_eq!(read(b"not a zip").unwrap_err(), ReadError::NotZip);
        assert_eq!(read(&vec![0u8; MAX_FILE + 1]).unwrap_err(), ReadError::TooBig);
    }

    /// A session record as the client writes it: one second and one event.
    fn record_json() -> String {
        let mut r = crate::perf::Record::new();
        r.push_second(crate::perf::Second {
            t: 1.0,
            frames: 60,
            frame_ms_min: 15.0,
            frame_ms_med: 16.6,
            frame_ms_max: 20.0,
            cpu_ms: None,
            gpu_ms: None,
            mesh_ms: 0.5,
            mesh_backlog: 0,
            chunks_in: 2,
            bytes_in: 900,
            light_in: 0,
        });
        r.push_event(0.5, crate::perf::EventKind::Connected, "connected to the world", &Homes::default());
        r.to_json()
    }

    #[test]
    fn a_bundle_carries_the_session_record_as_perf_json() {
        let mut inp = input(None);
        inp.perf = Some(record_json());
        let back = read(&build(&inp).unwrap()).unwrap();
        let text = std::str::from_utf8(back.get(PERF).expect("perf.json")).unwrap();
        let record = crate::perf::Record::from_json(text).unwrap();
        assert_eq!(record.seconds.len(), 1);
        assert_eq!(record.events[0].text, "connected to the world");
    }

    #[test]
    fn a_perf_record_over_its_cap_or_not_a_record_is_left_out_whole() {
        let big = format!(
            r#"{{"schema":{},"machine":null,"seconds":[],"events":[{{"t":0.0,"kind":"note","text":"{}"}}]}}"#,
            crate::perf::SCHEMA,
            "x".repeat(PERF_CAP)
        );
        assert!(big.len() > PERF_CAP && crate::perf::Record::from_json(&big).is_ok(), "valid, and over the cap");
        let mut inp = input(None);
        inp.perf = Some(big);
        assert!(read(&build(&inp).unwrap()).unwrap().get(PERF).is_none());
        inp.perf = Some("{\"schema\":1,\"seconds\":[".into());
        assert!(read(&build(&inp).unwrap()).unwrap().get(PERF).is_none(), "cut-off JSON is not kept");
    }

    /// A capture as the client writes it: a hundred frames, one of them slow.
    fn capture_json() -> String {
        let mut r = crate::capture::Recorder::new();
        for i in 0..100 {
            r.push(crate::capture::Frame { t: f64::from(i) / 60.0, ms: if i == 50 { 586.0 } else { 16.6 }, ..Default::default() });
        }
        let device = crate::capture::Device { adapter: "AMD Custom GPU 0405".into(), steam_deck: true, ..Default::default() };
        r.finish("menu", 30.0, device, &Homes::default()).to_json()
    }

    #[test]
    fn a_bundle_carries_the_capture_as_capture_json() {
        let mut inp = input(None);
        inp.perf = Some(record_json());
        inp.capture = Some(capture_json());
        let bytes = build(&inp).unwrap();
        let back = read(&bytes).unwrap();
        let text = std::str::from_utf8(back.get(CAPTURE).expect("capture.json")).unwrap();
        let c = crate::capture::Capture::from_json(text).unwrap();
        assert_eq!((c.stats.frames, c.stats.max_ms, c.device.steam_deck), (100, 586.0, true));
        assert!(preview(&bytes).unwrap().files.iter().any(|f| f.name == CAPTURE), "the screen lists it");
    }

    #[test]
    fn a_capture_that_does_not_read_back_is_left_out() {
        let mut inp = input(None);
        inp.capture = Some("{\"schema\":1,\"stats\":".into());
        assert!(read(&build(&inp).unwrap()).unwrap().get(CAPTURE).is_none());
        inp.capture = Some(" ".repeat(CAPTURE_CAP + 1));
        assert!(read(&build(&inp).unwrap()).unwrap().get(CAPTURE).is_none());
    }

    /// A journal as the client writes it: a window of frames with spans.
    fn journal_text_for_tests() -> String {
        let mut c = crate::journal::Collector::new(serde_json::json!({"profile": "deck"}));
        for n in 0..300u32 {
            c.span(1, "extract_meshes", 10, 400 + u64::from(n));
            c.end_frame(n, &crate::capture::Frame { t: f64::from(n) / 60.0, ms: 16.6, ..Default::default() }, &[("render/main/elapsed_gpu".into(), 2.0)]);
        }
        c.finish()
    }

    #[test]
    fn a_bundle_carries_the_journal_with_its_capture_only() {
        let mut inp = input(None);
        inp.capture = Some(capture_json());
        inp.journal = Some(journal_text_for_tests());
        let bytes = build(&inp).unwrap();
        assert!(bytes.len() <= MAX_FILE);
        let back = read(&bytes).unwrap();
        let text = std::str::from_utf8(back.get(JOURNAL).expect("journal.jsonl")).unwrap();
        assert_eq!(crate::journal::check(text), Ok(()));
        assert!(preview(&bytes).unwrap().files.iter().any(|f| f.name == JOURNAL));
        // the journal is that run's detail: without its capture it is not sent
        inp.capture = None;
        assert!(read(&build(&inp).unwrap()).unwrap().get(JOURNAL).is_none());
        // a journal that does not check is left out, and so is one over its cap
        inp.capture = Some(capture_json());
        inp.journal = Some("not a journal\n".into());
        assert!(read(&build(&inp).unwrap()).unwrap().get(JOURNAL).is_none());
        inp.journal = Some(" ".repeat(JOURNAL_CAP + 1));
        assert!(read(&build(&inp).unwrap()).unwrap().get(JOURNAL).is_none());
    }

    #[test]
    fn journal_jsonl_is_a_name_a_bundle_holds() {
        assert!(allowed_name(JOURNAL));
        assert!(!allowed_name("journal.jsonl.gz"));
    }

    #[test]
    fn capture_json_is_a_name_a_bundle_holds() {
        assert!(allowed_name(CAPTURE));
        assert!(!allowed_name("capture.json.exe"));
    }

    #[test]
    fn the_perf_record_fits_within_the_entry_count() {
        let mut inp = input(Some("a\n".into()));
        inp.crashes = (1..=5).map(|t| crash(1_800_000_000 + t)).collect();
        inp.log_prev = Some("b\n".into());
        inp.perf = Some(record_json());
        inp.capture = Some(capture_json());
        let back = read(&build(&inp).unwrap()).unwrap();
        assert!(back.entries.len() <= MAX_ENTRIES, "{:?}", entry_names(&back));
        assert!(back.get(PERF).is_some());
        assert!(back.get(CAPTURE).is_some());
    }

    #[test]
    fn tail_text_keeps_whole_lines_only() {
        assert_eq!(tail_text("a\nbb\nccc\n", 6), "ccc\n");
        assert_eq!(tail_text("short", 100), "short");
        assert_eq!(tail_text("no break here", 4), "");
    }

    #[test]
    fn allowed_names_are_the_fixed_ones() {
        assert!(allowed_name("crash/1800000000.json"));
        assert!(allowed_name("crash/1800000000-2.json"));
        assert!(allowed_name("log.prev.txt"));
        assert!(allowed_name("perf.json"));
        assert!(!allowed_name("perf.json.part"));
        assert!(!allowed_name("crash/a.json"));
        assert!(!allowed_name("crash/.json"));
        assert!(!allowed_name("notes.txt"));
    }
}
