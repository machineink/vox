//! Profiles: named sets of options for starting the game, kept in `profiles.json` in the
//! launcher's data folder.
//!
//! A profile names a channel and the world to start (`--world`), a game folder (`VOX_HOME`) and
//! the resource packs to enable, in order. The graphics options (detail, far settings, the intro)
//! are not in a profile any more: they live in the game folder's `settings.toml`, and [`migrate`]
//! moved the ones an older `profiles.json` held. Everything is checked on load and on save, and the
//! arguments are built here from those checked values only: no text from the page reaches the
//! command line otherwise. A file that fails the checks is renamed to `profiles.json.bad` and
//! replaced by one default profile, so a bad file never stops the launcher.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use vox_settings::Graphics;

use crate::{packs, settings};

const FILE: &str = "profiles.json";
const FILE_MAX: u64 = 1024 * 1024;
const PROFILES_MAX: usize = 64;
const PACKS_MAX: usize = 64;
const FAR_MAX: usize = 16;
const GAME_DIR_MAX: usize = 1024;
const WORLD_MAX: usize = 256;

/// The detail names `vox-client --detail` takes (`vox_world::detail::Profile::parse`).
pub const DETAILS: [&str; 5] = ["desktop", "browser", "mobile", "high", "deck"];
/// The far-field settings `--far-<key>` takes (`vox_world::detail::OVERRIDE_KEYS`).
pub const FAR_KEYS: [&str; 17] = [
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
    "haze",
    "clouds",
    "cloud_shadows",
    "foliage",
];

fn yes() -> bool {
    true
}

fn is_true(on: &bool) -> bool {
    *on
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
    /// Legacy: an older file's detail, read so [`migrate`] can move it. Written only while a move
    /// is pending (see [`write`]); the move clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Legacy: an older file's far-field overrides, `key` to `value`. Written only while a move is
    /// pending, like `detail`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub far: BTreeMap<String, String>,
    /// Legacy: an older file's intro switch (false meant `--no-intro`). Written only while a move is
    /// pending, and only as `false`, like `detail`.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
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
    /// Installations whose graphics the move did not put into their folder's `settings.toml`,
    /// because that folder already holds other graphics (its own, or those of another installation
    /// that uses it): they share those settings now. The page shows
    /// the names until the player dismisses the note ([`dismiss_not_moved`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_moved: Vec<String>,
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
            not_moved: Vec::new(),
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

/// The arguments for `vox-client`, in a fixed order: `--world`, then `--pack <dir>` for each
/// enabled pack. The graphics options are not flags here: the game reads its `settings.toml`, so
/// the detail, far settings and intro a profile still holds are left out on purpose. Call it with a
/// validated profile; the values are then free of anything a command line could take for a flag.
pub fn game_args(p: &Profile, packs_dir: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    if let Some(world) = &p.world {
        args.extend(["--world".into(), world.into()]);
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

/// The graphics a profile sets, in the form `settings.toml` keeps them. Intro is only moved as
/// `false`: a file without the key plays the intro, so `true` has nothing to carry.
fn graphics_of(p: &Profile) -> Graphics {
    Graphics { detail: p.detail.clone(), intro: (!p.intro).then_some(false), far: p.far.clone(), ..Default::default() }
}

/// Whether the profile sets a graphics option the move has to carry.
fn has_graphics(p: &Profile) -> bool {
    graphics_of(p) != Graphics::default()
}

/// Whether `book` still holds graphics options, as an older launcher wrote them.
pub fn needs_move(book: &Profiles) -> bool {
    book.profiles.iter().any(has_graphics)
}

/// Whether every value in `own` is what `merged` (a folder's graphics after the move) holds.
fn held(own: &Graphics, merged: &Graphics) -> bool {
    own.detail.as_ref().is_none_or(|d| merged.detail.as_ref() == Some(d))
        && own.intro.is_none_or(|i| merged.intro == Some(i))
        && own.far.iter().all(|(key, value)| merged.far.get(key) == Some(value))
}

/// The name the old file is kept under: `profiles.json.v1`, or the first free `profiles.json.v1-<n>`,
/// so an earlier backup is never overwritten.
fn backup_name(root: &Path) -> PathBuf {
    let first = root.join(format!("{FILE}.v1"));
    if !first.exists() {
        return first;
    }
    let mut n = 2;
    loop {
        let next = root.join(format!("{FILE}.v1-{n}"));
        if !next.exists() {
            return next;
        }
        n += 1;
    }
}

/// Moves the graphics options out of `book` into the game folders' `settings.toml`, once.
///
/// Each folder the profiles use (the player's folder, and each `game_dir`) takes the values of the
/// profile selected among its users, or the first of them when the selected one is not among them.
/// Each key is written only where the folder's file has none; a value the file already holds stays.
/// A profile with a graphics option the folder does not hold afterwards is listed in `not_moved`.
/// The order is the safety: every folder's settings are written first, then the old file is kept (as
/// `profiles.json.v1`, or the next free `profiles.json.v1-<n>`), then the new file replaces it. A
/// crash before the last step only repeats the move (the same values then count as held). A folder
/// whose `settings.toml` does not read cleanly stops the move before anything is replaced, unless no
/// profile sets graphics for it: such a folder is not read at all. The rewrite of that file (see
/// `settings::fill_graphics`) replaces its `[graphics]` table, so a key inside that table this version
/// does not know is lost; other tables are kept. Until the move finishes, the profiles keep their
/// graphics fields, and the game (which reads only its `settings.toml`) does not get them.
pub fn migrate(root: &Path, player: &Path, book: &Profiles, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for p in &book.profiles {
        let folder = home_for(p, player);
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    let mut not_moved = Vec::new();
    for folder in &folders {
        // the profiles of this folder that set graphics; a folder none of them uses is not read
        let givers: Vec<&Profile> = book
            .profiles
            .iter()
            .filter(|p| home_for(p, player) == *folder && has_graphics(p))
            .collect();
        let Some(&first) = givers.first() else { continue };
        let chosen = givers.iter().copied().find(|p| p.id == book.selected).unwrap_or(first);
        let merged = settings::fill_graphics(folder, &graphics_of(chosen))?;
        not_moved.extend(givers.iter().filter(|p| !held(&graphics_of(p), &merged)).map(|p| p.name.clone()));
    }
    let backup = backup_name(root);
    fs::copy(root.join(FILE), &backup)
        .map_err(|e| format!("could not keep the old profiles.json as {}: {e}", backup.display()))?;
    let mut moved = book.clone();
    for p in &mut moved.profiles {
        p.detail = None;
        p.far.clear();
        p.intro = true;
    }
    moved.not_moved = not_moved;
    write(root, &moved)?;
    log(&format!("moved the installations' graphics settings into their game folders' settings.toml; the old profiles.json is kept as {}", backup.display()));
    if !moved.not_moved.is_empty() {
        log(&format!("these installations had their own graphics settings and now share their folder's: {}", moved.not_moved.join(", ")));
    }
    Ok(moved)
}

/// The profiles. No file is the default; a bad file is renamed to `profiles.json.bad` (an older
/// `.bad` is replaced) and the default is written in its place. `log` gets one line for that. A
/// file with graphics options in it is moved (see [`migrate`]) when the player's folder is known.
pub fn load(root: &Path, log: &dyn Fn(&str)) -> Profiles {
    load_in(root, player_now().as_deref(), log)
}

/// The player's folder, when it is known.
fn player_now() -> Option<PathBuf> {
    crate::game::player_dir().ok()
}

/// [`load`] with the player's folder given (`None` when it is not known: the move waits).
fn load_in(root: &Path, player: Option<&Path>, log: &dyn Fn(&str)) -> Profiles {
    let installed = packs::installed(root);
    match read_book(root, &installed) {
        Ok(Some(book)) if needs_move(&book) => match player {
            Some(player) => match migrate(root, player, &book, log) {
                Ok(moved) => moved,
                Err(why) => {
                    log(&format!("installations not moved yet: {why}"));
                    book
                }
            },
            None => {
                log("installations not moved yet: the player's folder is not known");
                book
            }
        },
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

/// Checks `book` and writes it: to a temporary file, then renamed over `profiles.json`. A profile's
/// graphics fields are written only while they hold a value (see [`Profile`]), so a save made while a
/// move is pending keeps them, and a finished move leaves none in the file.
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
pub fn upsert(root: &Path, profile: Profile, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    upsert_in(root, player_now().as_deref(), profile, log)
}

/// [`upsert`] with the player's folder given.
fn upsert_in(root: &Path, player: Option<&Path>, mut profile: Profile, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    let mut book = load_in(root, player, log);
    if profile.id.is_empty() {
        profile.id = new_id(&profile.name, &book.profiles);
    }
    match book.profiles.iter_mut().find(|p| p.id == profile.id) {
        Some(slot) => {
            // the graphics a pending move still holds are the file's, not the page's to change
            profile.detail = slot.detail.clone();
            profile.far = slot.far.clone();
            profile.intro = slot.intro;
            *slot = profile;
        }
        None => {
            // a new profile has no file graphics to carry, so it never holds the page's legacy values:
            // they would be written, and the next load would move them again
            profile.detail = None;
            profile.far.clear();
            profile.intro = true;
            book.profiles.push(profile);
        }
    }
    write(root, &book)?;
    Ok(book)
}

/// Deletes a profile; never the last one. If it was selected, the first one left is.
pub fn delete(root: &Path, id: &str, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    delete_in(root, player_now().as_deref(), id, log)
}

/// [`delete`] with the player's folder given.
fn delete_in(root: &Path, player: Option<&Path>, id: &str, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    let mut book = load_in(root, player, log);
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
    select_in(root, player_now().as_deref(), id, log)
}

/// [`select`] with the player's folder given.
fn select_in(root: &Path, player: Option<&Path>, id: &str, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    let mut book = load_in(root, player, log);
    if !book.profiles.iter().any(|p| p.id == id) {
        return Err("that profile does not exist".to_string());
    }
    book.selected = id.to_string();
    write(root, &book)?;
    Ok(book)
}

/// Clears the note that lists installations whose graphics were not moved, once the player has seen it.
pub fn dismiss_not_moved(root: &Path, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    dismiss_not_moved_in(root, player_now().as_deref(), log)
}

/// [`dismiss_not_moved`] with the player's folder given.
fn dismiss_not_moved_in(root: &Path, player: Option<&Path>, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    let mut book = load_in(root, player, log);
    book.not_moved.clear();
    write(root, &book)?;
    Ok(book)
}

/// Turns the pack `hash` on in the selected profile, and in every profile that had one of
/// `replaces` (an older version of it), in that one's place. Packs not installed are left alone
/// (`load` drops them).
pub fn enable_pack(root: &Path, hash: &str, replaces: &[String], log: &dyn Fn(&str)) -> Result<Profiles, String> {
    enable_pack_in(root, player_now().as_deref(), hash, replaces, log)
}

fn enable_pack_in(root: &Path, player: Option<&Path>, hash: &str, replaces: &[String], log: &dyn Fn(&str)) -> Result<Profiles, String> {
    let mut book = load_in(root, player, log);
    let selected = book.selected.clone();
    for p in &mut book.profiles {
        let had_old = p.packs.iter().any(|h| replaces.contains(h));
        p.packs.retain(|h| !replaces.contains(h));
        if (had_old || p.id == selected) && !p.packs.iter().any(|h| h == hash) {
            p.packs.push(hash.to_string());
        }
    }
    write(root, &book)?;
    Ok(book)
}

/// Removes an installed pack and drops it from every profile.
pub fn remove_pack(root: &Path, hash: &str, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    remove_pack_in(root, player_now().as_deref(), hash, log)
}

/// [`remove_pack`] with the player's folder given.
fn remove_pack_in(root: &Path, player: Option<&Path>, hash: &str, log: &dyn Fn(&str)) -> Result<Profiles, String> {
    packs::remove(root, hash)?;
    // `load` already leaves out a pack that is gone; writing keeps that
    let mut book = load_in(root, player, log);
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
    use vox_settings::Settings;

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
        p.packs = vec!["aa".into(), "bb".into()];
        // graphics are not flags any more: a profile that still holds them passes none
        p.detail = Some("browser".into());
        p.far.insert("march".into(), "0".into());
        p.intro = false;
        let got: Vec<String> = game_args(&p, Path::new("/d/packs"))
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            got,
            ["--world", "ws://127.0.0.1:7780/ws", "--pack", "/d/packs/aa", "--pack", "/d/packs/bb"]
        );
        assert_eq!(home_for(&p, Path::new("/player")), PathBuf::from("/player"));
        p.game_dir = Some("/games/vox".into());
        assert_eq!(home_for(&p, Path::new("/player")), PathBuf::from("/games/vox"));
        // a trailing slash is the same folder: the move groups folders by path, which compares parts
        p.game_dir = Some("/games/vox/".into());
        assert_eq!(home_for(&p, Path::new("/player")), PathBuf::from("/games/vox"));
    }

    /// A data folder and a player folder, both new, for the move tests. The game folders the tests
    /// name sit beside them, outside the data folder.
    fn move_dirs(tag: &str) -> (PathBuf, PathBuf) {
        let base = packs::tests::scratch(&format!("move-{tag}"));
        let (root, player) = (base.join("data"), base.join("player"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&player).unwrap();
        (root, player)
    }

    /// Writes `profiles.json` in the shape the launcher wrote before the move (the graphics fields
    /// in every profile) and returns its bytes.
    fn old_file(root: &Path, selected: &str, profiles: serde_json::Value) -> Vec<u8> {
        let text = serde_json::json!({"schema": 1, "selected": selected, "profiles": profiles}).to_string();
        fs::write(root.join(FILE), &text).unwrap();
        text.into_bytes()
    }

    /// One profile in the old shape.
    fn old_profile(id: &str, detail: Option<&str>, far: &[(&str, &str)], intro: bool, game_dir: Option<&str>) -> serde_json::Value {
        let far: serde_json::Map<String, serde_json::Value> = far.iter().map(|(k, v)| (k.to_string(), serde_json::json!(v))).collect();
        serde_json::json!({
            "id": id, "name": id, "channel": "stable", "world": null,
            "detail": detail, "far": far, "intro": intro, "game_dir": game_dir, "packs": [],
        })
    }

    #[test]
    fn the_move_writes_the_selected_profiles_graphics_into_each_folder() {
        let (root, player) = move_dirs("basic");
        let games = player.parent().unwrap().join("games").join("vox");
        let games_text = games.to_string_lossy().into_owned();
        let old = old_file(&root, "main", serde_json::json!([
            old_profile("main", Some("mobile"), &[("march", "0"), ("view_m", "96")], false, None),
            old_profile("own", Some("browser"), &[], true, Some(games_text.as_str())),
        ]));
        let log = |_: &str| {};
        let book = load_in(&root, Some(&player), &log);
        // the player's folder takes main's graphics: detail, far keys and the intro switch
        let main = Settings::load(&player).0.graphics;
        assert_eq!(main.detail.as_deref(), Some("mobile"));
        assert_eq!(main.far.get("march").map(String::as_str), Some("0"));
        assert_eq!(main.far.get("view_m").map(String::as_str), Some("96"));
        assert_eq!(main.intro, Some(false));
        // the game folder takes its own profile's, and nothing it does not set
        let own = Settings::load(&games).0.graphics;
        assert_eq!(own.detail.as_deref(), Some("browser"));
        assert_eq!((own.intro, own.far.len()), (None, 0));
        assert!(book.not_moved.is_empty());
        // the old file is kept byte for byte, and the new one has none of the three fields
        assert_eq!(fs::read(root.join("profiles.json.v1")).unwrap(), old);
        let text = fs::read_to_string(root.join(FILE)).unwrap();
        assert!(!text.contains("\"detail\"") && !text.contains("\"far\"") && !text.contains("\"intro\""), "{text}");
        assert!(book.profiles.iter().all(|p| p.detail.is_none() && p.far.is_empty() && p.intro));
        // and the file reads back to the same book
        assert_eq!(load_in(&root, Some(&player), &log), book);
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn a_value_the_folder_already_has_is_kept_and_the_profile_is_listed() {
        let (root, player) = move_dirs("kept");
        fs::write(player.join("settings.toml"), "[graphics]\ndetail = \"desktop\"\n[graphics.far]\nmarch = \"0\"\n").unwrap();
        old_file(&root, "main", serde_json::json!([
            old_profile("main", Some("mobile"), &[("march", "1"), ("view_m", "96")], true, None),
        ]));
        let log = |_: &str| {};
        let book = load_in(&root, Some(&player), &log);
        // key by key: the file's detail and march stay, the key it lacks is added
        let got = Settings::load(&player).0.graphics;
        assert_eq!(got.detail.as_deref(), Some("desktop"));
        assert_eq!(got.far.get("march").map(String::as_str), Some("0"));
        assert_eq!(got.far.get("view_m").map(String::as_str), Some("96"));
        // main's values are not all there, so it is listed; the move still finishes
        assert_eq!(book.not_moved, ["main"]);
        assert!(root.join("profiles.json.v1").exists());
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn the_selected_profile_of_a_folder_gives_its_values() {
        let (root, player) = move_dirs("selected");
        let games = player.parent().unwrap().join("games").join("vox");
        let games_text = games.to_string_lossy().into_owned();
        old_file(&root, "b", serde_json::json!([
            old_profile("a", Some("mobile"), &[], true, None),
            old_profile("b", Some("browser"), &[], true, None),
        ]));
        let log = |_: &str| {};
        let book = load_in(&root, Some(&player), &log);
        assert_eq!(Settings::load(&player).0.graphics.detail.as_deref(), Some("browser"));
        assert_eq!(book.not_moved, ["a"]);
        let _ = fs::remove_dir_all(root.parent().unwrap());

        // when the selected profile does not use the folder, the first of its users gives the values
        let (root, player) = move_dirs("first");
        old_file(&root, "a", serde_json::json!([
            old_profile("a", None, &[], true, None),
            old_profile("b", Some("browser"), &[], true, Some(games_text.as_str())),
            old_profile("c", Some("desktop"), &[], true, Some(games_text.as_str())),
        ]));
        let book = load_in(&root, Some(&player), &log);
        assert_eq!(Settings::load(&games).0.graphics.detail.as_deref(), Some("browser"));
        assert_eq!(book.not_moved, ["c"]);
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn a_folder_that_does_not_read_stops_the_move_and_nothing_is_replaced() {
        let (root, player) = move_dirs("unread");
        // a settings file that cannot be read (here, a folder with its name)
        fs::create_dir(player.join("settings.toml")).unwrap();
        let old = old_file(&root, "main", serde_json::json!([
            old_profile("main", Some("mobile"), &[], true, None),
        ]));
        let notes = RefCell::new(Vec::new());
        let log = |m: &str| notes.borrow_mut().push(m.to_string());
        let book = load_in(&root, Some(&player), &log);
        assert_eq!(fs::read(root.join(FILE)).unwrap(), old, "profiles.json is left as it was");
        assert!(!root.join("profiles.json.v1").exists());
        assert_eq!(book.selected().unwrap().detail.as_deref(), Some("mobile"), "the book is read as it is");
        assert!(notes.borrow().iter().any(|m| m.contains("not moved yet")), "{:?}", notes.borrow());
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn a_pending_move_keeps_its_graphics_through_a_save() {
        let (root, player) = move_dirs("pending");
        let games = player.parent().unwrap().join("games").join("vox");
        let games_text = games.to_string_lossy().into_owned();
        // a settings file that cannot be read: the move waits
        fs::create_dir(player.join("settings.toml")).unwrap();
        old_file(&root, "main", serde_json::json!([
            old_profile("main", Some("mobile"), &[("march", "0")], false, None),
            old_profile("other", None, &[], true, Some(games_text.as_str())),
        ]));
        let log = |_: &str| {};
        // the page selects another profile and saves main from its own copy, which has no graphics
        select_in(&root, Some(&player), "other", &log).unwrap();
        let book = upsert_in(&root, Some(&player), base(), &log).unwrap();
        let main = book.profiles.iter().find(|p| p.id == "main").unwrap();
        assert_eq!((main.detail.as_deref(), main.intro), (Some("mobile"), false));
        assert_eq!(main.far.get("march").map(String::as_str), Some("0"));
        let text = fs::read_to_string(root.join(FILE)).unwrap();
        assert!(text.contains("\"mobile\"") && text.contains("\"march\""), "{text}");
        // once the folder reads, the move takes main's values, as they were
        fs::remove_dir(player.join("settings.toml")).unwrap();
        let book = load_in(&root, Some(&player), &log);
        assert_eq!(Settings::load(&player).0.graphics.detail.as_deref(), Some("mobile"));
        assert!(!needs_move(&book));
        assert!(root.join("profiles.json.v1").exists());
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn an_older_backup_is_not_overwritten() {
        let (root, player) = move_dirs("backup");
        fs::write(root.join("profiles.json.v1"), b"the first backup").unwrap();
        let old = old_file(&root, "main", serde_json::json!([
            old_profile("main", Some("mobile"), &[], true, None),
        ]));
        let log = |_: &str| {};
        load_in(&root, Some(&player), &log);
        assert_eq!(fs::read(root.join("profiles.json.v1")).unwrap(), b"the first backup".to_vec());
        assert_eq!(fs::read(root.join("profiles.json.v1-2")).unwrap(), old);
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn the_move_repeats_safely_after_a_crash_before_the_last_step() {
        let (root, player) = move_dirs("crash");
        let old = old_file(&root, "main", serde_json::json!([
            old_profile("main", Some("mobile"), &[("march", "0")], false, None),
            old_profile("other", Some("browser"), &[], true, None),
        ]));
        let log = |_: &str| {};
        let first = load_in(&root, Some(&player), &log);
        let settings = fs::read(player.join("settings.toml")).unwrap();
        // the crash: the folder was written, and the old profiles.json is still there
        fs::write(root.join(FILE), &old).unwrap();
        let again = load_in(&root, Some(&player), &log);
        assert_eq!(fs::read(player.join("settings.toml")).unwrap(), settings, "the same values, written once");
        assert_eq!(again, first);
        assert_eq!(again.not_moved, ["other"]);
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn a_book_without_graphics_is_left_alone_and_both_shapes_read() {
        let (root, player) = move_dirs("plain");
        // the old shape with the defaults, as an older launcher wrote every profile
        let old = old_file(&root, "main", serde_json::json!([old_profile("main", None, &[], true, None)]));
        let log = |_: &str| {};
        let book = load_in(&root, Some(&player), &log);
        assert!(!needs_move(&book));
        assert_eq!(book.selected().unwrap().id, "main");
        assert!(!root.join("profiles.json.v1").exists());
        assert!(!player.join("settings.toml").exists());
        assert_eq!(fs::read(root.join(FILE)).unwrap(), old);
        // the new shape, without the fields, reads with the defaults
        let new: Profiles = serde_json::from_str(r#"{"schema":1,"selected":"default","profiles":[{"id":"default","name":"Default","channel":"stable"}]}"#).unwrap();
        assert_eq!(new, Profiles::default_book());
        assert!(!needs_move(&new));
        let _ = fs::remove_dir_all(root.parent().unwrap());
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
    fn a_new_profile_does_not_carry_the_page_graphics() {
        let root = scratch("new-graphics");
        let log = |_: &str| {};
        let mut page = base();
        page.id = String::new();
        page.name = "Fresh".into();
        page.detail = Some("mobile".into());
        page.far.insert("march".into(), "0".into());
        page.intro = false;
        let book = upsert(&root, page, &log).unwrap();
        let fresh = book.profiles.iter().find(|p| p.name == "Fresh").unwrap();
        assert_eq!((fresh.detail.as_deref(), fresh.far.len(), fresh.intro), (None, 0, true));
        assert!(!needs_move(&book));
        assert_eq!(load(&root, &log), book);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_not_moved_note_stays_until_it_is_dismissed() {
        let root = scratch("not-moved");
        let log = |_: &str| {};
        let mut book = Profiles::default_book();
        book.not_moved = vec!["Main".into()];
        write(&root, &book).unwrap();
        assert_eq!(load_in(&root, None, &log).not_moved, ["Main"]);
        // a save does not clear it
        let kept = upsert_in(&root, None, base(), &log).unwrap();
        assert_eq!(kept.not_moved, ["Main"]);
        let cleared = dismiss_not_moved_in(&root, None, &log).unwrap();
        assert!(cleared.not_moved.is_empty());
        assert_eq!(load_in(&root, None, &log), cleared);
        // the page gets no list at all once it is empty
        assert!(!serde_json::to_string(&cleared).unwrap().contains("not_moved"));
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
        // (the graphics fields are kept only while a move is pending: see `Profile`)
        let mut edited = book.profiles[1].clone();
        edited.name = "Big Screen Edited".into();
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
