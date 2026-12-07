//! Profiles: named sets of options for starting the game, kept in `profiles.json` in the
//! launcher's data folder.
//!
//! A profile names a channel and the options the client already takes as flags (`--world`,
//! `--detail`, `--far-<key>`, `--no-intro`, `--pack`), a game folder (`VOX_HOME`) and the resource
//! packs to enable, in order. Everything is checked on load and on save, and the arguments are
//! built here from those checked values only: no text from the page reaches the command line
//! otherwise. A file that fails the checks is renamed to `profiles.json.bad` and replaced by one
//! default profile, so a bad file never stops the launcher.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::packs;

const FILE: &str = "profiles.json";
const FILE_MAX: u64 = 1024 * 1024;
const PROFILES_MAX: usize = 64;
const PACKS_MAX: usize = 64;
const FAR_MAX: usize = 16;
const GAME_DIR_MAX: usize = 1024;
const WORLD_MAX: usize = 256;

/// The detail names `vox-client --detail` takes (`vox_world::detail::Profile::parse`).
pub const DETAILS: [&str; 4] = ["desktop", "browser", "mobile", "high"];
/// The far-field settings `--far-<key>` takes (`vox_world::detail::OVERRIDE_KEYS`).
pub const FAR_KEYS: [&str; 13] = [
    "far",
    "view_m",
    "march",
    "march_m",
    "march_steps",
    "footprint_px",
    "tree_mb",
    "far_depth",
    "far_kbps",
    "far_mb",
    "far_ambient",
    "tex",
    "water",
];

fn yes() -> bool {
    true
}

/// One profile, as the page edits it and the file keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// `a-z`, `0-9` and `-`, 1 to 32. Empty in a profile the page is adding: [`upsert`] makes one.
    pub id: String,
    pub name: String,
    pub channel: String,
    #[serde(default)]
    pub world: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    /// Far-field overrides, `key` to `value`.
    #[serde(default)]
    pub far: BTreeMap<String, String>,
    /// false starts the client with `--no-intro`.
    #[serde(default = "yes")]
    pub intro: bool,
    /// The folder the game uses as `VOX_HOME`; None is the player's own folder.
    #[serde(default)]
    pub game_dir: Option<String>,
    /// Installed resource packs to enable, in order; the client reads the last one first.
    #[serde(default)]
    pub packs: Vec<String>,
}

/// The whole file.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Profiles {
    pub schema: u32,
    pub selected: String,
    pub profiles: Vec<Profile>,
}

impl Profile {
    /// "Default", on the stable channel, with no options.
    pub fn default_profile() -> Profile {
        Profile {
            id: "default".to_string(),
            name: "Default".to_string(),
            channel: "stable".to_string(),
            world: None,
            detail: None,
            far: BTreeMap::new(),
            intro: true,
            game_dir: None,
            packs: Vec::new(),
        }
    }
}

impl Profiles {
    pub fn default_book() -> Profiles {
        Profiles {
            schema: 1,
            selected: "default".to_string(),
            profiles: vec![Profile::default_profile()],
        }
    }

    /// The selected profile. `validate` guarantees it exists.
    pub fn selected(&self) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == self.selected)
    }
}

/// What the checks need to know: the launcher's data folder and the installed pack hashes.
pub struct Ctx<'a> {
    pub data_dir: &'a Path,
    pub installed: &'a [String],
}

fn slug_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn world_ok(w: &str) -> Result<(), String> {
    if w.len() > WORLD_MAX {
        return Err(format!("the world address is over {WORLD_MAX} bytes"));
    }
    if w.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("the world address has a space or a control character".to_string());
    }
    let url = url::Url::parse(w).map_err(|_| "the world address is not a URL".to_string())?;
    if !matches!(url.scheme(), "ws" | "wss") || url.host_str().is_none_or(str::is_empty) {
        return Err("the world address must be ws:// or wss:// with a host".to_string());
    }
    Ok(())
}

/// The folder must be absolute, hold no `..`, lie outside the launcher's data folder, and be an
/// existing folder or one that can be made (its nearest existing parent is a folder).
fn game_dir_ok(dir: &str, data_dir: &Path) -> Result<(), String> {
    if dir.is_empty() || dir.len() > GAME_DIR_MAX || dir.chars().any(char::is_control) {
        return Err("the game folder is empty, too long or has a control character".to_string());
    }
    let path = Path::new(dir);
    if !path.is_absolute() {
        return Err("the game folder must be an absolute path".to_string());
    }
    // `components()` already drops interior `.` parts, so `..` is the one to refuse
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("the game folder must not hold .. parts".to_string());
    }
    let inside = |inner: &Path, outer: &Path| inner.starts_with(outer);
    if inside(path, data_dir) {
        return Err("the game folder cannot be inside the launcher's own folder".to_string());
    }
    // the nearest folder that exists: it must be a folder, and (resolved through links) not
    // inside the launcher's own folder either
    let mut near = path;
    while !near.exists() {
        match near.parent() {
            Some(parent) => near = parent,
            None => return Err("the game folder has no existing parent".to_string()),
        }
    }
    if !near.is_dir() {
        return Err("the game folder (or a parent of it) is a file".to_string());
    }
    if let (Ok(real), Ok(data)) = (near.canonicalize(), data_dir.canonicalize())
        && inside(&real, &data)
    {
        return Err("the game folder cannot be inside the launcher's own folder".to_string());
    }
    Ok(())
}

/// Checks one profile against every rule.
pub fn validate_profile(p: &Profile, ctx: &Ctx) -> Result<(), String> {
    if !slug_ok(&p.id) {
        return Err("a profile id is 1 to 32 of a-z, 0-9 and -".to_string());
    }
    let name_len = p.name.chars().count();
    if !(1..=40).contains(&name_len) || p.name.trim().is_empty() || p.name.chars().any(char::is_control) {
        return Err("a profile name is 1 to 40 printable characters".to_string());
    }
    if !slug_ok(&p.channel) {
        return Err("a channel is 1 to 32 of a-z, 0-9 and -".to_string());
    }
    if let Some(world) = &p.world {
        world_ok(world)?;
    }
    if let Some(detail) = &p.detail
        && !DETAILS.contains(&detail.as_str())
    {
        return Err(format!("the detail must be one of {}", DETAILS.join(", ")));
    }
    if p.far.len() > FAR_MAX {
        return Err(format!("at most {FAR_MAX} far settings"));
    }
    for (key, value) in &p.far {
        if !FAR_KEYS.contains(&key.as_str()) {
            return Err(format!("{key:?} is not a far setting"));
        }
        let ok = (1..=16).contains(&value.len())
            && value.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        if !ok {
            return Err(format!("far {key} must be 1 to 16 digits or dots"));
        }
    }
    if let Some(dir) = &p.game_dir {
        game_dir_ok(dir, ctx.data_dir)?;
    }
    if p.packs.len() > PACKS_MAX {
        return Err(format!("at most {PACKS_MAX} packs"));
    }
    for (i, hash) in p.packs.iter().enumerate() {
        if !ctx.installed.contains(hash) {
            return Err("a pack in this profile is not installed".to_string());
        }
        if p.packs[..i].contains(hash) {
            return Err("a pack is listed twice".to_string());
        }
    }
    Ok(())
}

/// Checks the whole file: its schema, unique ids, the selection, and each profile.
pub fn validate(book: &Profiles, ctx: &Ctx) -> Result<(), String> {
    if book.schema != 1 {
        return Err(format!("profiles.json has schema {}, this launcher reads 1", book.schema));
    }
    if book.profiles.is_empty() || book.profiles.len() > PROFILES_MAX {
        return Err(format!("there must be 1 to {PROFILES_MAX} profiles"));
    }
    for (i, p) in book.profiles.iter().enumerate() {
        if book.profiles[..i].iter().any(|q| q.id == p.id) {
            return Err(format!("the id {:?} is used twice", p.id));
        }
        validate_profile(p, ctx).map_err(|e| format!("profile {:?}: {e}", p.name))?;
    }
    if book.selected().is_none() {
        return Err("the selected profile does not exist".to_string());
    }
    Ok(())
}

/// The arguments for `vox-client`, in a fixed order: `--world`, `--detail`, `--far-<key>` (by
/// key), `--no-intro`, then `--pack <dir>` for each enabled pack. Call it with a validated
/// profile; the values are then free of anything a command line could take for a flag.
pub fn game_args(p: &Profile, packs_dir: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    if let Some(world) = &p.world {
        args.extend(["--world".into(), world.into()]);
    }
    if let Some(detail) = &p.detail {
        args.extend(["--detail".into(), detail.into()]);
    }
    for (key, value) in &p.far {
        args.extend([format!("--far-{key}").into(), value.into()]);
    }
    if !p.intro {
        args.push("--no-intro".into());
    }
    for hash in &p.packs {
        args.extend(["--pack".into(), packs_dir.join(hash).into_os_string()]);
    }
    args
}

/// Where the game keeps its own files for `p`: its game folder, else `player_dir`.
pub fn home_for(p: &Profile, player_dir: &Path) -> PathBuf {
    p.game_dir.as_ref().map_or_else(|| player_dir.to_path_buf(), PathBuf::from)
}

fn ctx_for<'a>(root: &'a Path, installed: &'a [String]) -> Ctx<'a> {
    Ctx { data_dir: root, installed }
}

fn read_capped(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(FILE_MAX + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Reads and checks the file. Packs that are no longer installed (a folder removed by hand) are
/// dropped from the profiles first, so that does not make the whole file bad.
fn read_book(root: &Path, installed: &[String]) -> Result<Option<Profiles>, String> {
    let bytes = match read_capped(&root.join(FILE)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("could not read it: {e}")),
    };
    if bytes.len() as u64 > FILE_MAX {
        return Err("it is over 1 MiB".to_string());
    }
    let mut book: Profiles = serde_json::from_slice(&bytes).map_err(|e| format!("it does not parse: {e}"))?;
    for p in &mut book.profiles {
        p.packs.retain(|h| installed.contains(h));
    }
    validate(&book, &ctx_for(root, installed))?;
    Ok(Some(book))
}

/// The profiles. No file is the default; a bad file is renamed to `profiles.json.bad` (an older
/// `.bad` is replaced) and the default is written in its place. `log` gets one line for that.
pub fn load(root: &Path, log: &dyn Fn(&str)) -> Profiles {
    let installed = packs::installed(root);
    match read_book(root, &installed) {
        Ok(Some(book)) => book,
        Ok(None) => Profiles::default_book(),
        Err(why) => {
            let from = root.join(FILE);
            let to = root.join(format!("{FILE}.bad"));
            // Windows will not rename onto a file that is there
            let _ = fs::remove_file(&to);
            match fs::rename(&from, &to) {
                Ok(()) => log(&format!("profiles.json was bad ({why}); kept as profiles.json.bad")),
                Err(e) => log(&format!("profiles.json was bad ({why}) and could not be moved: {e}")),
            }
            let book = Profiles::default_book();
            if let Err(e) = write(root, &book) {
                log(&format!("could not write a default profiles.json: {e}"));
            }
            book
        }
    }
}

/// Checks `book` and writes it: to a temporary file, then renamed over `profiles.json`.
pub fn write(root: &Path, book: &Profiles) -> Result<(), String> {
    let installed = packs::installed(root);
    validate(book, &ctx_for(root, &installed))?;
    fs::create_dir_all(root).map_err(|e| format!("could not make the folder: {e}"))?;
    let text = serde_json::to_vec_pretty(book).map_err(|e| e.to_string())?;
    let tmp = root.join(format!("{FILE}.tmp"));
    fs::write(&tmp, text).map_err(|e| format!("could not write the profiles: {e}"))?;
    fs::rename(&tmp, root.join(FILE)).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("could not save the profiles: {e}")
    })
}

/// An id for a new profile from its name: `a-z`, `0-9` and `-`, kept short and not in use.
fn new_id(name: &str, taken: &[Profile]) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    let base: String = if slug.is_empty() { "profile".to_string() } else { slug.chars().take(26).collect() };
    let base = base.trim_end_matches('-').to_string();
    let mut candidate = base.clone();
    let mut n = 2;
    while taken.iter().any(|p| p.id == candidate) {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    candidate
}

/// Adds the profile, or replaces the one with its id. An empty id makes a new profile. Returns
/// the file as saved. A new profile does not change the selection.
pub fn upsert(root: &Path, mut profile: Profile, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    let mut book = load(root, log);
    if profile.id.is_empty() {
        profile.id = new_id(&profile.name, &book.profiles);
    }
    match book.profiles.iter_mut().find(|p| p.id == profile.id) {
        Some(slot) => *slot = profile,
        None => book.profiles.push(profile),
    }
    write(root, &book)?;
    Ok(book)
}

/// Deletes a profile; never the last one. If it was selected, the first one left is.
pub fn delete(root: &Path, id: &str, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    let mut book = load(root, log);
    if !book.profiles.iter().any(|p| p.id == id) {
        return Err("that profile does not exist".to_string());
    }
    if book.profiles.len() == 1 {
        return Err("the last profile cannot be deleted".to_string());
    }
    book.profiles.retain(|p| p.id != id);
    if book.selected == id {
        book.selected = book.profiles[0].id.clone();
    }
    write(root, &book)?;
    Ok(book)
}

/// Makes `id` the profile Play uses.
pub fn select(root: &Path, id: &str, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    let mut book = load(root, log);
    if !book.profiles.iter().any(|p| p.id == id) {
        return Err("that profile does not exist".to_string());
    }
    book.selected = id.to_string();
    write(root, &book)?;
    Ok(book)
}

/// Removes an installed pack and drops it from every profile.
pub fn remove_pack(root: &Path, hash: &str, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    packs::remove(root, hash)?;
    // `load` already leaves out a pack that is gone; writing keeps that
    let mut book = load(root, log);
    for p in &mut book.profiles {
        p.packs.retain(|h| h != hash);
    }
    write(root, &book)?;
    Ok(book)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packs::tests::{resource_zip, scratch};
    use std::cell::RefCell;

    fn ctx<'a>(data: &'a Path, installed: &'a [String]) -> Ctx<'a> {
        Ctx { data_dir: data, installed }
    }

    fn base() -> Profile {
        Profile { id: "main".into(), name: "Main".into(), ..Profile::default_profile() }
    }

    #[test]
    fn a_plain_profile_is_valid_and_each_rule_refuses() {
        let data = scratch("rules");
        let hash = "a".repeat(64);
        let installed = vec![hash.clone()];
        let c = ctx(&data, &installed);
        assert!(validate_profile(&base(), &c).is_ok());
        let bad = |f: &dyn Fn(&mut Profile)| {
            let mut p = base();
            f(&mut p);
            validate_profile(&p, &c).is_err()
        };
        assert!(bad(&|p| p.id = String::new()));
        assert!(bad(&|p| p.id = "Main".into()));
        assert!(bad(&|p| p.id = "a".repeat(33)));
        assert!(bad(&|p| p.name = String::new()));
        assert!(bad(&|p| p.name = "   ".into()));
        assert!(bad(&|p| p.name = "x".repeat(41)));
        assert!(bad(&|p| p.name = "a\nb".into()));
        assert!(bad(&|p| p.channel = "Beta".into()));
        assert!(bad(&|p| p.channel = String::new()));
        assert!(bad(&|p| p.world = Some("http://x/ws".into())));
        assert!(bad(&|p| p.world = Some("ws://".into())));
        assert!(bad(&|p| p.world = Some("--pack".into())));
        assert!(bad(&|p| p.world = Some("ws://a b/ws".into())));
        assert!(bad(&|p| p.world = Some(format!("ws://h/{}", "x".repeat(300)))));
        assert!(bad(&|p| p.detail = Some("ultra".into())));
        assert!(bad(&|p| p.detail = Some("Desktop".into())));
        assert!(bad(&|p| { p.far.insert("nope".into(), "1".into()); }));
        assert!(bad(&|p| { p.far.insert("march".into(), "".into()); }));
        assert!(bad(&|p| { p.far.insert("march".into(), "1e3".into()); }));
        assert!(bad(&|p| { p.far.insert("march".into(), "1".repeat(17)); }));
        assert!(bad(&|p| p.game_dir = Some("relative/dir".into())));
        assert!(bad(&|p| p.game_dir = Some(data.join("inside").to_string_lossy().into_owned())));
        assert!(bad(&|p| p.game_dir = Some(format!("{}/../x", data.display()))));
        assert!(bad(&|p| p.packs = vec!["b".repeat(64)]));
        assert!(bad(&|p| p.packs = vec![hash.clone(), hash.clone()]));
        // and the good forms
        let mut p = base();
        p.world = Some("wss://vox.fail/w/void/ws".into());
        p.detail = Some("mobile".into());
        p.far.insert("march_m".into(), "1500".into());
        p.far.insert("far_ambient".into(), "0.5".into());
        p.packs = vec![hash];
        p.game_dir = Some(std::env::temp_dir().join("vox-launcher-new-game-dir").to_string_lossy().into_owned());
        assert!(validate_profile(&p, &c).is_ok());
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_game_folder_must_be_a_folder_or_makeable() {
        let data = scratch("gamedir-data");
        let other = scratch("gamedir-other");
        let c = ctx(&data, &[]);
        let ok = |d: &Path| game_dir_ok(&d.to_string_lossy(), c.data_dir).is_ok();
        assert!(ok(&other));
        assert!(ok(&other.join("new").join("deeper")));
        fs::write(other.join("file"), b"x").unwrap();
        assert!(!ok(&other.join("file")));
        assert!(!ok(&other.join("file").join("sub")));
        assert!(!ok(&data));
        let _ = fs::remove_dir_all(&data);
        let _ = fs::remove_dir_all(&other);
    }

    #[test]
    fn the_book_needs_unique_ids_and_a_selection() {
        let data = scratch("book");
        let c = ctx(&data, &[]);
        let mut book = Profiles::default_book();
        assert!(validate(&book, &c).is_ok());
        book.profiles.push(Profile::default_profile());
        assert!(validate(&book, &c).unwrap_err().contains("twice"));
        book.profiles.pop();
        book.selected = "gone".into();
        assert!(validate(&book, &c).is_err());
        book.selected = "default".into();
        book.schema = 2;
        assert!(validate(&book, &c).is_err());
        book.schema = 1;
        book.profiles.clear();
        assert!(validate(&book, &c).is_err());
        let _ = fs::remove_dir_all(&data);
    }

    /// The double-quoted strings in `src` from `start` up to `end`, in order.
    fn quoted_between(src: &'static str, start: &str, end: &str) -> Vec<&'static str> {
        let from = src.find(start).unwrap_or_else(|| panic!("{start:?} is not in detail.rs"));
        let rest = &src[from..];
        let to = rest
            .find(end)
            .unwrap_or_else(|| panic!("{end:?} is not after {start:?} in detail.rs"));
        rest[..to].split('"').skip(1).step_by(2).collect()
    }

    #[test]
    fn the_names_match_the_client_crate() {
        // The launcher cannot depend on vox-world, so its lists are copies. Reading the client's
        // source here makes a new name fail this test, rather than be refused by the launcher.
        const DETAIL_RS: &str = include_str!("../../../crates/vox-world/src/detail.rs");
        assert_eq!(quoted_between(DETAIL_RS, "pub const OVERRIDE_KEYS", "];"), FAR_KEYS.to_vec());
        assert_eq!(quoted_between(DETAIL_RS, "pub fn parse(", "_ => None"), DETAILS.to_vec());
    }

    #[test]
    fn the_arguments_are_exact() {
        let mut p = base();
        assert!(game_args(&p, Path::new("/d/packs")).is_empty());
        p.world = Some("ws://127.0.0.1:7780/ws".into());
        p.detail = Some("browser".into());
        p.far.insert("march".into(), "0".into());
        p.far.insert("far".into(), "1".into());
        p.intro = false;
        p.packs = vec!["aa".into(), "bb".into()];
        let got: Vec<String> = game_args(&p, Path::new("/d/packs"))
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            got,
            [
                "--world", "ws://127.0.0.1:7780/ws", "--detail", "browser", "--far-far", "1",
                "--far-march", "0", "--no-intro", "--pack", "/d/packs/aa", "--pack", "/d/packs/bb",
            ]
        );
        assert_eq!(home_for(&p, Path::new("/player")), PathBuf::from("/player"));
        p.game_dir = Some("/games/vox".into());
        assert_eq!(home_for(&p, Path::new("/player")), PathBuf::from("/games/vox"));
    }

    #[test]
    fn a_missing_file_is_the_default_and_a_bad_one_is_kept_aside() {
        let root = scratch("load");
        let notes = RefCell::new(Vec::new());
        let log = |m: &str| notes.borrow_mut().push(m.to_string());
        assert_eq!(load(&root, &log), Profiles::default_book());
        assert!(!root.join(FILE).exists());
        for (n, junk) in ["not json", r#"{"schema":1,"selected":"x","profiles":[]}"#].iter().enumerate() {
            fs::write(root.join(FILE), junk).unwrap();
            assert_eq!(load(&root, &log), Profiles::default_book());
            assert_eq!(fs::read_to_string(root.join("profiles.json.bad")).unwrap(), *junk);
            // the default was written, and reads back
            assert_eq!(load(&root, &log), Profiles::default_book());
            assert_eq!(notes.borrow().len(), n + 1);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn profiles_are_saved_selected_and_deleted() {
        let root = scratch("crud");
        let log = |_: &str| {};
        let mut gaming = base();
        gaming.id = String::new();
        gaming.name = "Big Screen!".into();
        let book = upsert(&root, gaming.clone(), &log).unwrap();
        assert_eq!(book.profiles.len(), 2);
        assert_eq!(book.profiles[1].id, "big-screen");
        // the same name again gets another id
        let book = upsert(&root, gaming, &log).unwrap();
        assert_eq!(book.profiles[2].id, "big-screen-2");
        // saving with an id replaces
        let mut edited = book.profiles[1].clone();
        edited.detail = Some("mobile".into());
        let book = upsert(&root, edited, &log).unwrap();
        assert_eq!(book.profiles.len(), 3);
        assert_eq!(load(&root, &log), book);
        // a bad profile is refused and the file is unchanged
        let mut bad = book.profiles[0].clone();
        bad.channel = "NO".into();
        assert!(upsert(&root, bad, &log).is_err());
        assert_eq!(load(&root, &log), book);
        assert!(select(&root, "nope", &log).is_err());
        let book = select(&root, "big-screen", &log).unwrap();
        assert_eq!(book.selected().unwrap().id, "big-screen");
        let book = delete(&root, "big-screen", &log).unwrap();
        assert_eq!(book.selected, "default");
        delete(&root, "big-screen-2", &log).unwrap();
        assert!(delete(&root, "default", &log).unwrap_err().contains("last"));
        assert!(!root.join("profiles.json.tmp").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn removing_a_pack_drops_it_from_every_profile() {
        let root = scratch("drop");
        let log = |_: &str| {};
        let a = packs::add_bytes(&root, &resource_zip("pack-a", &[])).unwrap();
        let b = packs::add_bytes(&root, &resource_zip("pack-b", &[("fonts/x.ttf", b"font")])).unwrap();
        assert_ne!(a.hash, b.hash);
        let mut one = base();
        one.packs = vec![a.hash.clone(), b.hash.clone()];
        let mut two = base();
        two.id = "two".into();
        two.packs = vec![b.hash.clone(), a.hash.clone()];
        upsert(&root, one, &log).unwrap();
        upsert(&root, two, &log).unwrap();
        // a profile cannot name a pack that is not installed
        let mut stray = base();
        stray.id = "stray".into();
        stray.packs = vec!["c".repeat(64)];
        assert!(upsert(&root, stray, &log).is_err());
        let book = remove_pack(&root, &a.hash, &log).unwrap();
        assert!(book.profiles.iter().all(|p| !p.packs.contains(&a.hash)));
        assert_eq!(book.profiles.iter().find(|p| p.id == "main").unwrap().packs, vec![b.hash.clone()]);
        assert_eq!(packs::installed(&root), vec![b.hash.clone()]);
        // it is on disk too, not only in the answer
        let text = fs::read_to_string(root.join(FILE)).unwrap();
        assert!(!text.contains(&a.hash));
        assert!(text.contains(&b.hash));
        // a pack folder removed by hand is dropped on the next load, not a bad file
        fs::remove_dir_all(packs::packs_dir(&root).join(&b.hash)).unwrap();
        let book = load(&root, &log);
        assert!(book.profiles.iter().all(|p| p.packs.is_empty()));
        assert!(!root.join("profiles.json.bad").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
