//! The support bundle of a server (`vox-server`, `vox-host`, `vox-directory`): the panic hook that
//! writes a crash record into the server's data folder, and the bundle that `--support-bundle` and
//! the operator route build from it (docs/design/support-bundles.md, sections 2, 3 and 11, step S5).
//!
//! A server keeps no run marker and no log file (its stderr goes to the container's log), so its
//! bundle holds the build, the machine, the command line with the secrets removed, and its crash
//! records. A bundle never reads a database: a world's players, chat and entities are not in it.

use crate::bundle;
use crate::crash::{self, CrashRecord, Frame, Kind};
use crate::manifest::{self, LastExit, Manifest};
use crate::scrub::{self, Homes};
use std::io::{self};
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The commit the build was made from, or `unknown` (`build.rs`, as the client's).
pub const COMMIT: &str = env!("VOX_COMMIT");

/// The most crash records one run writes (the same limit as the client's hook).
const RECORDS_PER_RUN: usize = 3;
/// The most lines of a backtrace a record keeps when the text comes from the standard library.
const BACKTRACE_LINES: usize = 128;
/// Whether this system's libc declares `backtrace(3)` and `dladdr(3)` (see the client's applog).
const FRAMES_OK: bool = cfg!(all(unix, any(target_env = "gnu", target_vendor = "apple")));
/// The most frames a record takes (the text is made from them).
#[cfg(all(unix, any(target_env = "gnu", target_vendor = "apple")))]
const MAX_FRAMES: usize = 64;

/// The text a flag's secret value becomes in `flags.txt`.
pub const REMOVED: &str = "<removed>";

/// The data folder of a database: the folder it is in (`.` for a bare file name, so the folder is
/// the working directory, as the server's own files are).
pub fn data_dir_of(db: &Path) -> PathBuf {
    match db.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The build as the manifest names it. A server is not started by Steam, so `steam` is false. The
/// target is `<arch>-<os>`, not the full triple: a build script for the triple is not in this crate.
pub fn build_info(protocol: u32) -> manifest::Build {
    manifest::Build {
        version: env!("CARGO_PKG_VERSION").into(),
        commit: COMMIT.into(),
        protocol,
        target: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        profile: if cfg!(debug_assertions) { "debug" } else { "release" }.into(),
        steam: false,
    }
}

fn machine() -> manifest::Machine {
    manifest::Machine {
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        cpus: std::thread::available_parallelism().map_or(1, |n| u32::try_from(n.get()).unwrap_or(u32::MAX)),
    }
}

/// The frames of the current stack, as the client's hook takes them (see its `capture_frames`).
#[cfg(all(unix, any(target_env = "gnu", target_vendor = "apple")))]
fn capture_frames() -> Vec<Frame> {
    let mut ips: [*mut libc::c_void; MAX_FRAMES] = [std::ptr::null_mut(); MAX_FRAMES];
    // SAFETY: backtrace writes at most the number of entries it is given, which is the array's
    // length, so it never writes past the array.
    let n = unsafe { libc::backtrace(ips.as_mut_ptr(), MAX_FRAMES as libc::c_int) };
    let n = usize::try_from(n).unwrap_or(0).min(MAX_FRAMES);
    ips[..n].iter().filter_map(|&ip| frame_at(ip)).collect()
}

/// Not on other systems: the text backtrace is what there is.
#[cfg(not(all(unix, any(target_env = "gnu", target_vendor = "apple"))))]
fn capture_frames() -> Vec<Frame> {
    Vec::new()
}

#[cfg(all(unix, any(target_env = "gnu", target_vendor = "apple")))]
fn frame_at(ip: *mut libc::c_void) -> Option<Frame> {
    // SAFETY: `info` is plain C data; all zeros is a valid value, and dladdr fills it in or returns
    // 0 without touching it.
    let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };
    // SAFETY: `ip` is an address `backtrace` returned; dladdr reads the address and writes `info`,
    // which lives for the call.
    if unsafe { libc::dladdr(ip, &mut info) } == 0 || info.dli_fname.is_null() {
        return None;
    }
    // SAFETY: dladdr sets dli_fname to a NUL-terminated string that lives as long as the library.
    let module = unsafe { std::ffi::CStr::from_ptr(info.dli_fname) }.to_string_lossy().into_owned();
    let name = if info.dli_sname.is_null() {
        None
    } else {
        // SAFETY: as above; dli_sname is checked for null first.
        Some(unsafe { std::ffi::CStr::from_ptr(info.dli_sname) }.to_string_lossy().into_owned())
    };
    let base = info.dli_fbase as usize as u64;
    let addr = ip as usize as u64;
    Some(Frame { module, base, offset: addr.wrapping_sub(base), name })
}

/// The backtrace text: one line a frame when the frames were taken, else the standard library's.
fn backtrace_text(frames: &[Frame]) -> String {
    if FRAMES_OK {
        return frames
            .iter()
            .enumerate()
            .map(|(i, f)| format!("{i:>4}: {} at {}+{:#x}", f.name.as_deref().unwrap_or("?"), f.module, f.offset))
            .collect::<Vec<_>>()
            .join("\n");
    }
    std::backtrace::Backtrace::force_capture().to_string().lines().take(BACKTRACE_LINES).collect::<Vec<_>>().join("\n")
}

/// The crash record of a panic: its message and place, the thread, the backtrace. A server keeps
/// no log file, so the record has no log lines.
fn record(info: &PanicHookInfo<'_>) -> CrashRecord {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the panic's message is not text".to_string());
    let location = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
    let frames = capture_frames();
    let backtrace = backtrace_text(&frames);
    CrashRecord {
        kind: Kind::Panic,
        time: now_secs(),
        commit: COMMIT.into(),
        thread: std::thread::current().name().unwrap_or("unnamed").to_string(),
        message: crash::truncate_head(&message, crash::MESSAGE_CAP),
        location,
        frames,
        backtrace,
        log_tail: Vec::new(),
    }
}

/// Installs the panic hook: it writes a crash record into `dir` (the first [`RECORDS_PER_RUN`]
/// panics of the run), then runs the previous hook, which prints the panic to stderr. A record that
/// cannot be written says so on stderr, and the panic is still printed. Call once, first thing.
pub fn install_panic_hook(dir: &Path) {
    let dir = dir.to_path_buf();
    let previous = std::panic::take_hook();
    let tried = AtomicUsize::new(0);
    std::panic::set_hook(Box::new(move |info| {
        if tried.fetch_add(1, Ordering::Relaxed) < RECORDS_PER_RUN {
            match crash::write_record(&dir, &record(info)) {
                Ok(path) => eprintln!("vox: crash record written to {}", path.display()),
                Err(e) => eprintln!("vox: could not write the crash record in {}: {e}", dir.display()),
            }
        }
        previous(info);
    }));
}

/// Flags whose value names an account and is never written, whatever its words are: a name such
/// as `Sam Hill` has no secret word, so [`scrub::secret_name`] does not take it.
const NAME_FLAGS: [&str; 1] = ["pack-moderator"];

/// Whether a flag's value is left out of `flags.txt`: a secret flag, or one of [`NAME_FLAGS`].
fn hides_value(name: &str) -> bool {
    scrub::secret_name(name) || NAME_FLAGS.contains(&name)
}

/// The text of `flags.txt`: the command line after the program's name, one flag a line, with its
/// value after it. The value of a secret flag (one whose name has a secret word, as
/// `--directory-key` or `--signed-packs-official-key`), and of a name flag ([`NAME_FLAGS`]), becomes
/// [`REMOVED`]; so does every word after it up to the next flag, since an unquoted name (`Sam Hill`
/// on the command line) runs on into the next word. `--name=value` keeps its name. Every other
/// value goes through the scrubber (folders, URLs, addresses, tokens). Environment variables are
/// never read.
pub fn flags_text(args: &[String], homes: &Homes) -> String {
    let mut lines: Vec<String> = Vec::new();
    // the last line is a flag still waiting for its value
    let mut takes_value = false;
    // the words since the last flag are a hidden value
    let mut hidden = false;
    for arg in args.iter().skip(1) {
        if let Some(rest) = arg.strip_prefix("--") {
            let (name, inline) = match rest.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (rest, None),
            };
            let name = scrub::scrub(name, homes).replace('\n', " ");
            hidden = hides_value(&name);
            match inline {
                Some(value) => {
                    lines.push(format!("--{name}={}", value_text(value, hidden, homes)));
                    takes_value = false;
                }
                None => {
                    lines.push(format!("--{name}"));
                    takes_value = true;
                }
            }
        } else {
            let value = value_text(arg, hidden, homes);
            match lines.last_mut() {
                Some(last) if takes_value => {
                    last.push(' ');
                    last.push_str(&value);
                }
                _ => lines.push(value),
            }
            takes_value = false;
        }
    }
    lines.join("\n") + "\n"
}

fn value_text(value: &str, secret: bool, homes: &Homes) -> String {
    if secret { REMOVED.to_string() } else { scrub::scrub(value, homes).replace('\n', " ") }
}

/// The bundle of a server whose data folder is `dir`, for a run with the command line `args`
/// (`protocol` is `vox_core::wire::PROTOCOL`). It holds the manifest, the summary, the flags and the
/// newest crash records. The last exit is `unknown` when there is no crash record: a server keeps
/// no run marker, so a clean exit is not recorded.
pub fn bundle_bytes(dir: &Path, protocol: u32, args: &[String]) -> Result<Vec<u8>, String> {
    let crashes = crash::pending(dir);
    let last_exit = crash::latest(&crashes).map_or(LastExit::Unknown, |r| r.kind.last_exit());
    let input = bundle::Input {
        manifest: Manifest {
            schema: manifest::SCHEMA,
            made: now_secs(),
            build: build_info(protocol),
            machine: machine(),
            last_exit,
            started: None,
        },
        crashes,
        log: None,
        log_prev: None,
        homes: Homes::from_env(dir, &std::env::temp_dir()),
        // a server keeps no session record (its performance numbers are the client's)
        perf: None,
        capture: None,
        journal: None,
    };
    let flags = flags_text(args, &Homes::from_env(dir, &std::env::temp_dir()));
    bundle::build_with_flags(&input, &flags).map_err(|e: io::Error| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        std::iter::once("vox-server").chain(s.split_whitespace()).map(String::from).collect()
    }

    fn homes() -> Homes {
        Homes { home: vec!["/home/ops".into()], vox: Some("/srv/vox".into()), temp: Some("/tmp".into()) }
    }

    #[test]
    fn support_flags_drop_secret_values() {
        let text = flags_text(
            &args("--listen 0.0.0.0:7780 --directory-key /srv/vox/directory.key.pub --world-secret abc --guests --api-token=xyz --max-players 40"),
            &homes(),
        );
        assert!(text.contains("--listen "), "{text}");
        assert!(text.contains("--directory-key <removed>"), "{text}");
        assert!(text.contains("--world-secret <removed>"), "{text}");
        assert!(text.contains("--api-token=<removed>"), "{text}");
        assert!(text.contains("--guests\n"), "{text}");
        assert!(text.contains("--max-players 40"), "{text}");
        assert!(!text.contains("directory.key.pub") && !text.contains("abc") && !text.contains("xyz"), "{text}");
    }

    #[test]
    fn support_flags_scrub_folders_and_tokens() {
        let text = flags_text(&args("--db /home/ops/world.db --link-base ws://vox.example:7780 --note password=hunter2"), &homes());
        assert!(text.contains("--db <vox>") || text.contains("--db ~"), "{text}");
        assert!(!text.contains("/home/ops") && !text.contains("vox.example"), "{text}");
        assert!(!text.contains("hunter2"), "{text}");
    }

    #[test]
    fn support_flags_drop_the_names_of_accounts_and_the_userinfo_of_urls() {
        let words: Vec<String> = [
            "vox-directory",
            "--db",
            "/srv/vox/directory.db",
            "--pack-moderator",
            "Samuel Hilltop",
            "--pack-moderator=Anabel Leeward",
            "--pack-moderator",
            "Boris",
            "Smythe",
            "--instances-at",
            "http://sam:hunter2@127.0.0.1:7790",
            "--packs-dir",
            "/srv/vox/packs",
        ]
        .map(String::from)
        .to_vec();
        let text = flags_text(&words, &homes());
        for name in ["Samuel", "Hilltop", "Anabel", "Leeward", "Boris", "Smythe", "hunter2", "sam:"] {
            assert!(!text.contains(name), "{name} is in {text}");
        }
        assert!(text.contains("--pack-moderator <removed>"), "{text}");
        assert!(text.contains("--packs-dir <vox>/packs"), "{text}");
    }

    #[test]
    fn a_panic_writes_a_record_whose_text_the_bundle_scrubs() {
        let dir = std::env::temp_dir().join(format!("vox-support-panic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a test folder");
        install_panic_hook(&dir);
        let caught = std::panic::catch_unwind(|| panic!("failed at /home/ops/vox/x.rs with token=hunter2abc from 203.0.113.7"));
        // the default hook comes back, so no later panic writes into this test's folder
        let _ = std::panic::take_hook();
        assert!(caught.is_err());
        let bytes = bundle_bytes(&dir, 17, &args("--listen 127.0.0.1:7780")).expect("bundle");
        let read = bundle::read(&bytes).expect("reads back");
        let record = read.entries.iter().find(|(n, _)| n.starts_with("crash/")).expect("a crash record");
        let text = String::from_utf8_lossy(&record.1).into_owned();
        assert!(text.contains("failed at"), "{text}");
        for secret in ["/home/ops", "hunter2abc", "203.0.113.7"] {
            assert!(!text.contains(secret), "{secret} is in {text}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn support_bundle_of_an_empty_folder_reads_back() {
        let dir = std::env::temp_dir().join(format!("vox-support-empty-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let bytes = bundle_bytes(&dir, 17, &args("--listen 127.0.0.1:7780 --directory-key 00ff")).expect("bundle");
        let read = bundle::read(&bytes).expect("reads back");
        let flags = String::from_utf8_lossy(read.get(bundle::FLAGS).expect("flags.txt")).into_owned();
        assert!(flags.contains("--directory-key <removed>") && !flags.contains("00ff"), "{flags}");
        let manifest = read.manifest().expect("manifest");
        assert_eq!(manifest.last_exit, LastExit::Unknown);
        assert_eq!(manifest.build.protocol, 17);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
