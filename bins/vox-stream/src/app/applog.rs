//! Where Vox Stream keeps your files, and its log.
//!
//! Vox Stream uses the Vox folder the game uses (`vox_world::appdir`), in an `Stream` folder inside
//! it, so the game's `vox.log` and settings never share a file with the avatar's:
//! - next to the program when that folder is writable, the install is not managed (a portable
//!   copy, or running from source) and `VOX_HOME` is not set: the files go there, as before;
//! - otherwise `%APPDATA%\Vox\Stream` on Windows, `~/Library/Application Support/Vox/Stream` on
//!   macOS, and `$XDG_DATA_HOME/vox/Stream` (or `~/.local/share/vox/Stream`) elsewhere.
//!
//! Your settings, questions, clips, gags and sounds live in that folder. `VOX_STREAM_HOME` (or the old `VOX_STREAM_HOME`) overrides
//! all of these and is the folder itself (the old `BLOCK_AVATAR_HOME` still works). `VOX_HOME`
//! moves the Vox folder, and so the `Stream` folder in it, as it does for the game.
//!
//! The older Block Avatar folder (`%APPDATA%\Block Avatar`, or `~/.local/share/block-avatar`) is
//! moved into `Stream` the first time that folder is chosen and the old one exists (see
//! `vox_world::appdir::migrate`). A folder that already has files is never written to.
//!
//! Everything the app reports goes to `stream.log` there (the previous run's is kept as
//! `stream.prev.log`), so the windowless Windows build still has a record; the latest problems
//! are also shown on the control page.

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
use vox_world::appdir::{self, Migration, Sink};

/// The most `stream.log` takes before it stops: 8 MB, as the game's log does, so a long session
/// can't fill the disk.
const CAP: u64 = 8 * 1024 * 1024;

/// What the folder move did, for the log (which opens after the folder is chosen): whether it is
/// a problem, and the text. Set once, by [`user_dir`].
static MOVE_NOTE: OnceLock<(bool, String)> = OnceLock::new();

/// The folder for your settings and everything the app saves.
pub fn user_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(choose_dir).clone()
}

/// Chooses the folder (once, see [`user_dir`]). Does not log: the log opens through this function.
fn choose_dir() -> PathBuf {
    if let Some(h) = vox_world::files::env_var_renamed("VOX_STREAM_HOME", "VOX_AVATAR_HOME").or_else(|| std::env::var_os("BLOCK_AVATAR_HOME")) {
        let p = PathBuf::from(h);
        let _ = std::fs::create_dir_all(&p);
        return p;
    }
    let base = crate::asset_base();
    let exe = std::env::current_exe().ok();
    let managed = appdir::is_managed_here(exe.as_deref());
    // as the game does: `VOX_HOME` names the Vox folder even over a writable program folder
    let vox_home = std::env::var_os("VOX_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    // a portable copy, or running from source: the program's folder, as before
    if vox_home.is_none() && !managed && appdir::writable(&base) {
        return base;
    }
    // the Vox folder the game uses, with the avatar's own folder inside it
    let dir = appdir::vox_dir_from_env(vox_home, &base, managed).join("Stream");
    // the app's older name: its folder was Avatar/, its settings stream_settings.txt
    if !dir.exists() {
        if let Some(old) = dir.parent().map(|p| p.join("Avatar")).filter(|o| o.is_dir()) {
            let _ = std::fs::rename(old, &dir);
        }
    }
    let (old_settings, new_settings) = (dir.join("stream_settings.txt"), dir.join(crate::SETTINGS_FILE));
    if old_settings.is_file() && !new_settings.exists() {
        let _ = std::fs::rename(old_settings, new_settings);
    }
    let mut chosen = dir.clone();
    if let Some(old) = old_dir() {
        let note = match appdir::migrate(&old, &dir) {
            Migration::Unchanged => None,
            Migration::Moved | Migration::Copied => Some((false, format!("Moved your Block Avatar files from {} to {}", old.display(), dir.display()))),
            Migration::CopiedOldKept => Some((
                false,
                format!("Copied your Block Avatar files from {} to {}; the old folder could not be removed (see MOVED-TO-VOX.txt there)", old.display(), dir.display()),
            )),
            Migration::UseOld(why) => {
                chosen = old.clone();
                Some((true, format!("Could not move {} to {} ({why}); using the old folder", old.display(), dir.display())))
            }
        };
        if let Some(n) = note {
            let _ = MOVE_NOTE.set(n);
        }
    }
    let _ = std::fs::create_dir_all(&chosen);
    chosen
}

/// The folder the older Block Avatar kept its files in, from before the rename and before the
/// shared Vox folder: `%APPDATA%\Block Avatar` on Windows, and `$XDG_DATA_HOME/block-avatar` (or
/// `~/.local/share/block-avatar`) elsewhere, macOS included.
fn old_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Block Avatar"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .map(|d| d.join("block-avatar"))
    }
}

struct Log {
    sink: Sink,
    problems: VecDeque<String>,
}

fn log() -> &'static Mutex<Log> {
    static L: OnceLock<Mutex<Log>> = OnceLock::new();
    L.get_or_init(|| {
        let dir = user_dir();
        let mut l = Log {
            sink: appdir::open_in(&dir, "stream.log", "stream.prev.log", CAP),
            problems: VecDeque::new(),
        };
        // user_dir ran just above, so a note from the folder move is ready now
        if let Some((problem, msg)) = MOVE_NOTE.get() {
            record(&mut l, *problem, msg);
        }
        Mutex::new(l)
    })
}

fn stamp() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        % 86400;
    format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
}

pub fn write(problem: bool, msg: &str) {
    if problem {
        eprintln!("{msg}");
    } else {
        println!("{msg}");
    }
    if let Ok(mut l) = log().lock() {
        record(&mut l, problem, msg);
    }
}

/// Appends one line to `stream.log`; a problem also goes on the control page's list. The line is
/// the sink's, so control characters in `msg` (text that can come from the network) are removed.
fn record(l: &mut Log, problem: bool, msg: &str) {
    let text = if problem { format!("PROBLEM {msg}") } else { msg.to_string() };
    l.sink.push(&stamp(), &text);
    if problem {
        l.problems.push_back(format!("{} {msg}", stamp()));
        while l.problems.len() > 12 {
            l.problems.pop_front();
        }
    }
}

/// The latest problems, newest last, for the control page.
pub fn problems() -> Vec<String> {
    log()
        .lock()
        .map(|l| l.problems.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn clear_problems() {
    if let Ok(mut l) = log().lock() {
        l.problems.clear();
    }
}

/// Something worth knowing (also in stream.log).
#[macro_export]
macro_rules! note {
    ($($t:tt)*) => { $crate::applog::write(false, &format!($($t)*)) };
}

/// Something went wrong that you should see: log file and the control page's problem list.
#[macro_export]
macro_rules! problem {
    ($($t:tt)*) => { $crate::applog::write(true, &format!($($t)*)) };
}

/// Opens a web page in your browser.
pub fn open_url(url: &str) {
    let r = if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(e) = r {
        note!("Open {url} in your browser ({e})");
    }
}

/// Opens a folder in Explorer / Finder / the file manager.
pub fn open_folder(p: &std::path::Path) {
    let _ = std::fs::create_dir_all(p);
    let prog = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(e) = std::process::Command::new(prog).arg(p).spawn() {
        problem!("Couldn't open {}: {e}", p.display());
    }
}

/// The Windows build has no console window; when it's started from a terminal with a
/// command-line option (`--list-mics`, `--analyze`), borrow the terminal's console so the output
/// shows up there.
pub fn attach_console_for_cli() {
    #[cfg(any(windows, winchk))]
    {
        let cli = std::env::args().any(|a| a == "--list-mics" || a == "--analyze" || a == "--help");
        if cli {
            // SAFETY: plain Win32 call with a constant argument
            unsafe {
                windows_sys::Win32::System::Console::AttachConsole(
                    windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS,
                );
            }
        }
    }
}
