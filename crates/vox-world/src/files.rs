//! The game's files: data (blocks, levels) and assets (block tiles).
//!
//! On the desktop they're read from disk, under [`base`]. In the browser there is no disk:
//! the files a world needs are fetched before it starts ([`put`]), and others on demand
//! ([`want`], then [`read`] again on a later frame).
//!
//! Resource packs (`vox-client --pack <dir>`) sit over `assets/`: a file under it that a pack lists
//! is read from the pack instead ([`set_overlays`], [`overlay_path`]), the last pack first.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

static BASE: OnceLock<PathBuf> = OnceLock::new();
static USER: OnceLock<PathBuf> = OnceLock::new();
static OVERLAYS: OnceLock<Vec<PackOverlay>> = OnceLock::new();
static LOOK_PACKS: OnceLock<Vec<LookPackFiles>> = OnceLock::new();
static LOGGER: OnceLock<fn(&str)> = OnceLock::new();
static FETCHED: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None);
static WANTED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// An environment variable under its current name, else under the name it had before a rename
/// (the stream app's `VOX_STREAM_*` were `VOX_AVATAR_*` and, before that, `BLOCK_AVATAR_*`), so setups that use the old name still
/// work.
pub fn env_var_renamed(name: &str, old: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).or_else(|| std::env::var_os(old))
}

/// Where `data/` and `assets/` are (set by the host app; the working directory otherwise).
pub fn base() -> PathBuf {
    BASE.get_or_init(|| {
        // not set (tests, tools): the nearest folder up from here with the game's data
        if cfg!(target_arch = "wasm32") {
            return PathBuf::new();
        }
        let here = std::env::current_dir().unwrap_or_default();
        here.ancestors().find(|d| d.join("data/blocks.json").exists()).map(Path::to_path_buf).unwrap_or_default()
    })
    .clone()
}

pub fn set_base(p: PathBuf) {
    let _ = BASE.set(p);
}

/// The folder that holds the game's files (`data/`, `assets/`): the first of the working folder and
/// the executable's `exe_levels` nearest folders (its own folder, then the ones above it) that
/// `marker` accepts, made absolute. `None` if none does. The browser has no disk, so it has no search.
#[cfg(not(target_arch = "wasm32"))]
pub fn find_root(marker: impl Fn(&Path) -> bool, exe_levels: usize) -> Option<PathBuf> {
    let mut tries = vec![PathBuf::from(".")];
    if let Ok(exe) = std::env::current_exe() {
        // skip(1): the first ancestor is the executable's own path, a file, not a folder
        tries.extend(exe.ancestors().skip(1).take(exe_levels).map(Path::to_path_buf));
    }
    first_root(tries, marker)
}

/// The first of `tries` that `marker` accepts, made absolute, so that a log shows the real folder.
/// Split out of [`find_root`] so that the search can be tested on a temporary tree.
#[cfg(not(target_arch = "wasm32"))]
fn first_root(tries: Vec<PathBuf>, marker: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    tries.into_iter().find(|p| marker(p)).map(|p| plain(p.canonicalize().unwrap_or(p)))
}

/// `canonicalize` on Windows gives a verbatim path (`\\?\C:\…`); the avatar hands its root to
/// native code (the speech model) and Bevy as text, so a drive path loses the prefix. A verbatim
/// UNC path (`\\?\UNC\…`) is left as it is.
#[cfg(not(target_arch = "wasm32"))]
fn plain(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with(r"UNC\") && rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => p,
    }
}

/// A resource pack's folder and the paths, relative to `assets/`, it replaces. Only those paths are
/// served from it: the folder's other contents are never looked at.
#[derive(Clone, Debug, Default)]
pub struct PackOverlay {
    pub dir: PathBuf,
    pub files: HashSet<String>,
    /// where in the pack a replaced path's file is, when it is not the same path: a schema 2 pack
    /// keeps `look/tiles/x.png` for `blocks/tiles/x.png` (`vox_dist::pack::asset_path`)
    pub alias: HashMap<String, String>,
}

/// Put resource packs over `assets/`, in the order they were given (the last one wins). Set once,
/// before anything reads a file.
pub fn set_overlays(packs: Vec<PackOverlay>) {
    let _ = OVERLAYS.set(packs);
}

/// The look parts of an installed pack (ADR 0022): its models and worn items, read from its
/// folder under the asset path `lookpack/<hash>/<path>` and nowhere else. Only listed files are
/// served, so nothing else in the folder is reachable.
#[derive(Clone, Debug)]
pub struct LookPackFiles {
    /// the pack's name: the BLAKE3 of its `pack.json`
    pub hash: String,
    pub dir: PathBuf,
    /// the pack's own paths, like `look/wardrobe/santa.glb`
    pub files: HashSet<String>,
}

/// The asset path a look pack's file is loaded under.
pub fn look_asset_path(hash: &str, rel: &str) -> String {
    format!("lookpack/{hash}/{rel}")
}

/// Make installed packs' look files loadable. Set once, before anything reads a file.
pub fn set_look_packs(packs: Vec<LookPackFiles>) {
    let _ = LOOK_PACKS.set(packs);
}

/// Where `lookpack/<hash>/<path>` is read from, if an installed pack lists that file.
fn look_pack_path(rel: &str) -> Option<PathBuf> {
    let rest = rel.strip_prefix("lookpack/")?;
    let (hash, path) = rest.split_once('/')?;
    LOOK_PACKS.get()?.iter().find(|p| p.hash == hash && p.files.contains(path)).map(|p| p.dir.join(path))
}

/// Whether any pack is in use (the asset server's reader is only replaced when one is).
pub fn has_overlays() -> bool {
    OVERLAYS.get().is_some_and(|o| !o.is_empty()) || LOOK_PACKS.get().is_some_and(|o| !o.is_empty())
}

/// Where `rel` (a path under `assets/`, with `/`, like `blocks/tiles/grass_top.png`) is read from
/// when a pack replaces it: the last pack that lists it. `None` means the base file. A path
/// `lookpack/<hash>/<path>` is a look pack's own file.
pub fn overlay_path(rel: &str) -> Option<PathBuf> {
    look_pack_path(rel).or_else(|| lookup(OVERLAYS.get()?, rel))
}

/// [`overlay_path`] over a given list. Exact match on the listed path, so `..` never gets through.
fn lookup(packs: &[PackOverlay], rel: &str) -> Option<PathBuf> {
    packs.iter().rev().find(|p| p.files.contains(rel)).map(|p| p.dir.join(p.alias.get(rel).map_or(rel, String::as_str)))
}

/// `p` relative to `assets/`, if it is under the base's `assets/` folder.
fn assets_rel(p: &Path) -> Option<String> {
    let rel = p.strip_prefix(base().join("assets")).or_else(|_| p.strip_prefix("assets")).ok()?;
    Some(rel.to_string_lossy().replace('\\', "/"))
}

/// The pack's file for `p`, if a pack replaces it.
fn overlaid(p: &Path) -> Option<PathBuf> {
    if !has_overlays() {
        return None;
    }
    overlay_path(&assets_rel(p)?)
}

/// The player's own folder (their own levels), if any.
pub fn user_dir() -> PathBuf {
    USER.get().cloned().unwrap_or_else(base)
}

pub fn set_user_dir(p: PathBuf) {
    let _ = USER.set(p);
}

/// Where [`crate::note!`] lines go.
pub fn set_logger(f: fn(&str)) {
    let _ = LOGGER.set(f);
}

pub fn log(s: &str) {
    match LOGGER.get() {
        Some(f) => f(s),
        None => bevy::log::info!("{s}"),
    }
}

/// The key a path is kept under in the browser: relative to the base, with `/`.
fn key(p: &Path) -> String {
    let p = p.strip_prefix(base()).unwrap_or(p);
    p.to_string_lossy().replace('\\', "/").trim_start_matches("./").trim_start_matches('/').to_string()
}

/// Keep a fetched file (the browser client does this before the world starts).
pub fn put(path: &str, bytes: Vec<u8>) {
    FETCHED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(path.trim_start_matches('/').to_string(), bytes);
}

/// Forget the fetched files under a path prefix (a pack's `packs/<id hex>/` when a world's list no
/// longer holds that pack). Files on disk are not touched.
/// `prefix` should end in `/` so `packs/ab` does not also forget `packs/abc...`.
pub fn forget(prefix: &str) {
    let prefix = prefix.trim_start_matches('/');
    if let Some(m) = FETCHED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.retain(|k, _| !k.starts_with(prefix));
    }
}

/// A file's bytes.
pub fn read(p: &Path) -> Option<Vec<u8>> {
    if let Some(b) = FETCHED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key(p)).cloned()) {
        return Some(b);
    }
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    // a pack file that can't be read falls back to the base's
    if let Some(b) = overlaid(p).and_then(|o| std::fs::read(o).ok()) {
        return Some(b);
    }
    std::fs::read(p).ok()
}

pub fn read_string(p: &Path) -> Option<String> {
    read(p).and_then(|b| String::from_utf8(b).ok())
}

pub fn exists(p: &Path) -> bool {
    if FETCHED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| m.contains_key(&key(p))) {
        return true;
    }
    // in the browser a level may be fetched later: say yes for the built-in ones
    if cfg!(target_arch = "wasm32") {
        return key(p).starts_with("data/levels/");
    }
    overlaid(p).is_some() || p.exists()
}

/// Ask for a file that isn't here yet (in the browser; on the desktop everything is).
pub fn want(p: &Path) {
    if cfg!(target_arch = "wasm32") {
        let k = key(p);
        // a file already kept is not fetched again: a failed fetch would put an empty file over it
        // (a pack's files are kept this way, and the page has no such URL). A failed fetch is
        // empty, so asking again after one still works.
        let kept = FETCHED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&k)).is_some_and(|b| !b.is_empty());
        if kept {
            return;
        }
        WANTED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(k);
    }
}

/// The files asked for since last time (the browser client fetches them).
pub fn take_wanted() -> Vec<String> {
    WANTED.lock().unwrap_or_else(|e| e.into_inner()).take().map(|s| s.into_iter().collect()).unwrap_or_default()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod root_tests {
    use super::*;

    /// A scratch tree, emptied first: `outer/assets/models` and `outer/inner/deep`.
    fn tree(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vox-root-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("outer/assets/models")).unwrap();
        std::fs::create_dir_all(d.join("outer/inner/deep")).unwrap();
        d
    }

    fn has_models(d: &Path) -> bool {
        d.join("assets/models").is_dir()
    }

    #[test]
    fn first_root_walks_up_to_the_marked_folder() {
        let t = tree("up");
        let tries = vec![t.join("outer/inner/deep"), t.join("outer/inner"), t.join("outer")];
        assert_eq!(first_root(tries, has_models), Some(t.join("outer").canonicalize().unwrap()));
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn first_root_takes_the_nearest_marked_folder() {
        let t = tree("near");
        std::fs::create_dir_all(t.join("outer/inner/assets/models")).unwrap();
        let tries = vec![t.join("outer/inner/deep"), t.join("outer/inner"), t.join("outer")];
        assert_eq!(first_root(tries, has_models), Some(t.join("outer/inner").canonicalize().unwrap()));
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn first_root_is_none_when_no_folder_is_marked() {
        let t = tree("none");
        let tries = vec![t.join("outer/inner/deep"), t.join("outer/inner")];
        assert_eq!(first_root(tries, has_models), None);
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn a_verbatim_drive_path_loses_its_prefix() {
        assert_eq!(plain(PathBuf::from(r"\\?\C:\Vox")), PathBuf::from(r"C:\Vox"));
        assert_eq!(plain(PathBuf::from(r"\\?\UNC\srv\share")), PathBuf::from(r"\\?\UNC\srv\share"));
        assert_eq!(plain(PathBuf::from("/home/vox")), PathBuf::from("/home/vox"));
    }

    #[test]
    fn find_root_tries_the_working_folder_first() {
        assert_eq!(find_root(|d| d == Path::new("."), 0), Path::new(".").canonicalize().ok());
        assert_eq!(find_root(|_| false, 8), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetched_files_come_first() {
        put("data/test-fetched.txt", b"hello".to_vec());
        assert_eq!(read_string(&base().join("data/test-fetched.txt")).as_deref(), Some("hello"));
        assert!(exists(Path::new("data/test-fetched.txt")));
        assert!(read(Path::new("data/no-such-file.txt")).is_none());
    }

    fn pack(dir: &str, files: &[&str]) -> PackOverlay {
        PackOverlay { dir: PathBuf::from(dir), files: files.iter().map(|f| f.to_string()).collect(), ..Default::default() }
    }

    #[test]
    fn overlay_last_pack_wins() {
        let packs = [pack("/a", &["blocks/tiles/x.png", "fonts/f.ttf"]), pack("/b", &["blocks/tiles/x.png"])];
        assert_eq!(lookup(&packs, "blocks/tiles/x.png"), Some(PathBuf::from("/b/blocks/tiles/x.png")));
        // only the first pack lists the font
        assert_eq!(lookup(&packs, "fonts/f.ttf"), Some(PathBuf::from("/a/fonts/f.ttf")));
    }

    #[test]
    fn overlay_unlisted_path_falls_through() {
        let packs = [pack("/a", &["blocks/tiles/x.png"])];
        assert_eq!(lookup(&packs, "blocks/tiles/y.png"), None);
        assert_eq!(lookup(&packs, "blocks/tiles/../tiles/x.png"), None);
        assert_eq!(lookup(&[], "blocks/tiles/x.png"), None);
    }

    #[test]
    fn overlay_only_under_assets() {
        let b = base();
        assert_eq!(assets_rel(&b.join("assets/blocks/tiles/x.png")).as_deref(), Some("blocks/tiles/x.png"));
        assert_eq!(assets_rel(Path::new("assets/fonts/f.ttf")).as_deref(), Some("fonts/f.ttf"));
        assert_eq!(assets_rel(&b.join("data/blocks.json")), None);
        assert_eq!(assets_rel(Path::new("/elsewhere/assets/blocks/tiles/x.png")), None);
    }

    #[test]
    fn overlay_replaces_reads_and_exists() {
        let dir = std::env::temp_dir().join(format!("vox-overlay-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("blocks/tiles")).unwrap();
        std::fs::write(dir.join("blocks/tiles/overlay_test_only.png"), b"from the pack").unwrap();
        set_overlays(vec![pack(&dir.to_string_lossy(), &["blocks/tiles/overlay_test_only.png"])]);
        let p = base().join("assets/blocks/tiles/overlay_test_only.png");
        assert!(exists(&p));
        assert_eq!(read(&p).as_deref(), Some(&b"from the pack"[..]));
        // a path outside assets/ with the same tail is not overlaid
        assert!(read(&base().join("data/blocks/tiles/overlay_test_only.png")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
