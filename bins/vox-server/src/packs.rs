//! A world's content packs (docs/design/content-packs.md, section e): the required list from the
//! world's `vox::Settings` entity, each pack loaded by hash from the `--packs` folder, and the
//! merged palette every consumer reads (`vox_core::pack`).
//!
//! Everything the world has ever required is kept in the `packs` row of `meta` as a list of
//! `{ "id", "offset", "version", "blake3", "names", "state" }` (section d), so a pack removed from
//! the list keeps its ids reserved. `resolve` compares that row with the required list at start
//! and refuses a start that would give a saved id a new meaning.
//!
//! A pack that is missing, whose bytes do not match its name, or that does not pass the checks
//! stops the world from starting: its ids would mean nothing, and the world would save them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use vox_core::entity::EntityId;
use vox_core::pack::{self, Merged, PackBlocks, RangeTable};
use vox_core::trigger::{MAX_OFF, MAX_PACK_TRIGGERS_FILE, PackTrigger, PackTriggers, is_stem};
use vox_dist::pack::{PackKind, PackManifest, check_dir};

use crate::scripting::{CALL_POINTS, Deadline, Instance, PACK_MEMORY, Vm};

/// Script packs one world loads (scripting.md, The VMs). A script pack after the fourth still
/// loads its props; its triggers are not bound.
pub(crate) const MAX_SCRIPT_PACKS: usize = 4;

/// Most `.luau` files one pack's `scripts/` may hold (content-packs.md, l).
pub(crate) const MAX_SCRIPTS: usize = 32;

/// How long one script's top level may run at start. Loads happen at start, not on a tick, so
/// this is a backstop against a loop, not a budget.
const LOAD_TIME: Duration = Duration::from_secs(1);

/// Packs one world may require (content-packs.md, f).
pub(crate) const MAX_REQUIRED: usize = 16;

/// One entry of the required list: the pack's id and the BLAKE3 of its `pack.json`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Required {
    pub id: String,
    pub blake3: String,
}

/// Whether a pack in the row is required now (content-packs.md, d).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Required,
    /// left out of the required list; its range stays reserved
    Removed,
    /// its cells were made air (`--drop-pack`, step 4c); its range stays reserved
    Dropped,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            State::Required => "required",
            State::Removed => "removed",
            State::Dropped => "dropped",
        }
    }

    fn parse(s: &str) -> Option<State> {
        match s {
            "required" => Some(State::Required),
            "removed" => Some(State::Removed),
            "dropped" => Some(State::Dropped),
            _ => None,
        }
    }
}

/// One pack of the `packs` row: a range the world holds, and the pack it was last held by.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub id: String,
    /// the range's first id: `2048 + 255 * k`
    pub offset: usize,
    pub version: String,
    pub blake3: String,
    /// the plain block names in order; a new version of the pack must start with these
    pub names: Vec<String>,
    pub state: State,
}

/// What a world with packs holds: the merged palette and the row that made it.
#[derive(Debug)]
pub(crate) struct Active {
    pub merged: Merged,
    /// every range the world has reserved, lowest first
    pub entries: Vec<Entry>,
    /// the unpacked folder of each pack the world requires now, by pack id: where its
    /// `props/catalogue.json` and `props/<hash>.voxp` are read (`PropLibrary::add_pack`)
    pub prop_folders: Vec<(String, std::path::PathBuf)>,
    /// the scripts of each script pack the world binds (at most `MAX_SCRIPT_PACKS`), in the
    /// order the required list gives them
    #[allow(dead_code)]
    pub scripts: Vec<Arc<PackScripts>>,
    /// what the world runs of those scripts: their triggers, bindings and instances
    pub runtime: Runtime,
}

impl Active {
    /// The ids of the packs the world requires now (`prune` keeps their pack prop rows).
    pub fn required_ids(&self) -> Vec<String> {
        self.entries.iter().filter(|e| e.state == State::Required).map(|e| e.id.clone()).collect()
    }

    /// The `packs` row as the world saves it.
    pub fn row(&self) -> Result<String, String> {
        let list: Vec<serde_json::Value> = self
            .entries
            .iter()
            .map(|e| {
                serde_json::json!({
                    "id": e.id, "offset": e.offset, "version": e.version, "blake3": e.blake3,
                    "names": e.names, "state": e.state.as_str(),
                })
            })
            .collect();
        serde_json::to_string(&list).map_err(|e| e.to_string())
    }

    /// The packs a joining client is told of: the required ones, with their ranges. A pack with
    /// no blocks has no range to send: it goes as `offset` 0 and `count` 0, so a client still
    /// loads it (for its props) and merges no blocks from it (content-packs.md, f).
    pub fn refs(&self) -> Vec<vox_core::wire::PackRef> {
        self.entries
            .iter()
            .filter(|e| e.state == State::Required)
            .filter_map(|e| {
                let (offset, count) = if e.names.is_empty() { (0, 0) } else { (u16::try_from(e.offset).ok()?, u16::try_from(e.names.len()).ok()?) };
                Some(vox_core::wire::PackRef { id: e.id.clone(), version: e.version.clone(), blake3: e.blake3.clone(), offset, count })
            })
            .collect()
    }

    /// The pack identity a snapshot records: a hash of the row's `{ id, offset, blake3 }` list.
    /// None when the world holds no pack.
    pub fn identity(&self) -> Option<vox_format::Hash> {
        if self.entries.is_empty() {
            return None;
        }
        let list: Vec<serde_json::Value> =
            self.entries.iter().map(|e| serde_json::json!({ "id": e.id, "offset": e.offset, "blake3": e.blake3 })).collect();
        let hex = vox_dist::pack::pack_hash(serde_json::to_string(&list).ok()?.as_bytes());
        vox_format::Hash::from_hex(&hex[..32]).ok()
    }
}

/// The `"packs"` list of the Settings entity's JSON. No Settings, or no such key, requires
/// nothing. Settings text that is not JSON requires nothing either, as the rest of the world
/// reads it; a `packs` key that is not a list of `{ id, blake3 }` is an error.
pub(crate) fn required(settings_json: &str) -> Result<Vec<Required>, String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(settings_json) else { return Ok(Vec::new()) };
    let Some(list) = v.get("packs") else { return Ok(Vec::new()) };
    let list = list.as_array().ok_or("settings: `packs` must be a list")?;
    if list.len() > MAX_REQUIRED {
        return Err(format!("settings: {} packs required; at most {MAX_REQUIRED}", list.len()));
    }
    let mut out = Vec::with_capacity(list.len());
    for entry in list {
        let text = |k: &str| entry.get(k).and_then(|s| s.as_str()).map(String::from);
        let (Some(id), Some(blake3)) = (text("id"), text("blake3")) else {
            return Err("settings: each pack needs an `id` and a `blake3`".into());
        };
        if !pack::valid_pack_id(&id) {
            return Err(format!("settings: `{id}` is not a pack id"));
        }
        if !hash_ok(&blake3) {
            return Err(format!("settings: pack `{id}` has a bad `blake3` (64 lowercase hex digits)"));
        }
        out.push(Required { id, blake3 });
    }
    Ok(out)
}

/// 64 lowercase hex digits. Checked before the text names a folder, so it cannot climb out of
/// the `--packs` folder.
fn hash_ok(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Loads pack `r` from the unpacked folder `<dir>/<blake3>/` and returns its blocks. The folder's
/// `pack.json` must hash to its name, be a content pack with the id the world gave, and pass
/// `check_dir` (exactly the listed files, with their pinned sizes and SHA-256).
fn load(dir: &Path, r: &Required) -> Result<(PackBlocks, String), String> {
    let fail = |why: String| format!("pack `{}` ({}): {why}", r.id, r.blake3);
    let folder = dir.join(&r.blake3);
    if !folder.is_dir() {
        return Err(fail(format!("not found in {}", dir.display())));
    }
    let manifest_path = folder.join("pack.json");
    let bytes = read_capped(&manifest_path, vox_dist::pack::PACK_JSON_MAX as u64).map_err(&fail)?;
    let (m, hash) = PackManifest::parse(&bytes).map_err(|e| fail(e.to_string()))?;
    if hash != r.blake3 {
        return Err(fail(format!("its pack.json hashes to {hash}")));
    }
    if m.kind != PackKind::Content {
        return Err(fail("not a content pack".into()));
    }
    if m.id != r.id {
        return Err(fail(format!("its pack.json is for `{}`", m.id)));
    }
    // the version goes into the packs row and the wire, so it must be one a `PackRef` takes
    let as_ref = vox_core::wire::PackRef { id: r.id.clone(), version: m.version.clone(), blake3: r.blake3.clone(), offset: pack::offset(0) as u16, count: 1 };
    if !as_ref.valid() {
        return Err(fail(format!("`{}` is not a version (1 to 32 of A-Z, a-z, 0-9, `.`, `+` and `-`)", m.version)));
    }
    check_dir(&folder, &m).map_err(|e| fail(e.to_string()))?;
    // a pack of props alone has no blocks.json
    let Some(file) = m.files.iter().find(|f| f.path == "blocks.json") else {
        return PackBlocks::parse(&r.id, r#"{"blocks":[]}"#).map(|b| (b, m.version.clone()));
    };
    if file.size > vox_format::pack::BLOCKS_JSON_MAX {
        return Err(fail(format!("blocks.json is {} bytes, the limit is {}", file.size, vox_format::pack::BLOCKS_JSON_MAX)));
    }
    let text = read_capped(&folder.join("blocks.json"), vox_format::pack::BLOCKS_JSON_MAX).map_err(&fail)?;
    let text = String::from_utf8(text).map_err(|_| fail("blocks.json is not UTF-8".into()))?;
    PackBlocks::parse(&r.id, &text).map(|b| (b, m.version.clone()))
}

/// A file's bytes, refused when it is over `cap` (the size is read first, so a huge file is not
/// loaded to be measured).
fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let len = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?.len();
    if len > cap {
        return Err(format!("{} is {len} bytes, the limit is {cap}", path.display()));
    }
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The entries of the `packs` row. No row is an empty list. A row that does not read is an
/// error, not an empty list: a range forgotten would be given to another pack.
pub(crate) fn read_row(row: Option<&str>) -> Result<Vec<Entry>, String> {
    let Some(row) = row else { return Ok(Vec::new()) };
    let list: Vec<serde_json::Value> = serde_json::from_str(row).map_err(|e| format!("the saved packs row: {e}"))?;
    let mut out: Vec<Entry> = Vec::with_capacity(list.len());
    for entry in list {
        let text = |k: &str| entry.get(k).and_then(|v| v.as_str()).map(String::from);
        let id = text("id").ok_or("the saved packs row has an entry with no id")?;
        let bad = |what: &str| format!("the saved packs row has no valid {what} for `{id}`");
        let offset = entry
            .get("offset")
            .and_then(|v| v.as_u64())
            .and_then(|o| usize::try_from(o).ok())
            .ok_or_else(|| bad("offset"))?;
        let version = text("version").ok_or_else(|| bad("version"))?;
        let blake3 = text("blake3").ok_or_else(|| bad("blake3"))?;
        let state = text("state").and_then(|s| State::parse(&s)).ok_or_else(|| bad("state"))?;
        let mut names = Vec::new();
        for n in entry.get("names").and_then(|v| v.as_array()).ok_or_else(|| bad("names"))? {
            names.push(n.as_str().filter(|n| pack::valid_block_name(n)).ok_or_else(|| bad("block name"))?.to_string());
        }
        if names.len() > pack::RANGE || names.iter().enumerate().any(|(i, n)| names[..i].contains(n)) {
            return Err(bad("names"));
        }
        // the id, version, hash and offset (`2048 + 255 * k`, k below 64) by the wire's own rules
        let as_ref = vox_core::wire::PackRef {
            id: id.clone(),
            version: version.clone(),
            blake3: blake3.clone(),
            offset: u16::try_from(offset).map_err(|_| bad("offset"))?,
            count: 1,
        };
        if !as_ref.valid() {
            return Err(format!("the saved packs row has a bad entry for `{id}`"));
        }
        if out.iter().any(|e| e.id == id || e.offset == offset) {
            return Err(format!("the saved packs row names `{id}` or its range twice"));
        }
        out.push(Entry { id, offset, version, blake3, names, state });
    }
    Ok(out)
}

/// The ranges of `entries`, as the range table `vox_core::pack` reads.
fn table_of(entries: &[Entry]) -> Result<RangeTable, String> {
    let map: serde_json::Map<String, serde_json::Value> = entries
        .iter()
        .map(|e| (e.id.clone(), serde_json::Value::from((e.offset - pack::offset(0)) / pack::RANGE)))
        .collect();
    // RangeTable's own reader; `with_required` checks the entries again before they are used
    serde_json::from_value(serde_json::Value::Object(map)).map_err(|e| format!("the saved packs row: {e}"))
}

/// Reads the world's packs and merges them with the base palette: `base_json` is `data/blocks.json`
/// and `base_names` the expanded palette the world uses (`cfg.palette`). `saved` is the
/// `packs` row, `required` the Settings list, `dir` the `--packs` folder. None when the world
/// has never held a pack and requires none: then nothing about it changes.
///
/// The row is compared with the required list as content-packs.md, d, says: a new pack takes the
/// next range; a pack whose BLAKE3 changed may only append blocks; a pack no longer required is
/// `removed` and keeps its range; one required again takes its own range back.
pub(crate) fn resolve(
    base_json: Option<&str>,
    base_names: &[String],
    saved: Option<&str>,
    required: &[Required],
    dir: Option<&Path>,
) -> Result<Option<Active>, String> {
    let mut entries = read_row(saved)?;
    if required.is_empty() && entries.is_empty() {
        return Ok(None);
    }
    let Some(base_json) = base_json else {
        return Err("it has packs but no blocks.json text to merge them with".into());
    };
    let ids: Vec<&str> = required.iter().map(|r| r.id.as_str()).collect();
    let table = table_of(&entries)?.with_required(&ids)?;
    let mut blocks = Vec::with_capacity(required.len());
    let mut prop_folders = Vec::new();
    let mut scripts = Vec::new();
    if !required.is_empty() {
        let Some(dir) = dir else {
            return Err(format!("it requires {} pack(s) but there is no --packs folder", required.len()));
        };
        for r in required {
            let (b, version) = load(dir, r)?;
            prop_folders.push((r.id.clone(), dir.join(&r.blake3)));
            // a pack with triggers.json is a script pack; past the cap its props load and its
            // triggers are left unbound, and the log says so
            let folder = dir.join(&r.blake3);
            if folder.join("triggers.json").is_file() {
                if scripts.len() < MAX_SCRIPT_PACKS {
                    scripts.push(Arc::new(load_scripts(&folder, &r.id)?));
                } else {
                    tracing::warn!("pack `{}` is not bound: a world binds scripts from at most {MAX_SCRIPT_PACKS} packs", r.id);
                }
            }
            match entries.iter_mut().find(|e| e.id == r.id) {
                Some(e) => {
                    if e.blake3 == r.blake3 {
                        // the same bytes cannot have other block names: the row was changed
                        if e.names != b.names() {
                            return Err(format!("pack `{}`: the saved block names do not match the pack ({})", r.id, r.blake3));
                        }
                    } else {
                        pack::check_upgrade(&e.names, &b).map_err(|why| format!("{why} (saved {}, now {})", e.blake3, r.blake3))?;
                    }
                    e.blake3 = r.blake3.clone();
                    e.version = version;
                    e.names = b.names().to_vec();
                    e.state = State::Required;
                }
                None => {
                    let k = table.range(&r.id).ok_or_else(|| format!("pack `{}` has no range", r.id))?;
                    entries.push(Entry { id: r.id.clone(), offset: pack::offset(k), version, blake3: r.blake3.clone(), names: b.names().to_vec(), state: State::Required });
                }
            }
            blocks.push(b);
        }
    }
    for e in entries.iter_mut().filter(|e| e.state == State::Required) {
        if !required.iter().any(|r| r.id == e.id) {
            e.state = State::Removed;
        }
    }
    entries.sort_by_key(|e| e.offset);
    let merged = pack::merge(base_json, base_names, &table, &blocks)?;
    let runtime = Runtime::new(&scripts);
    Ok(Some(Active { merged, entries, prop_folders, scripts, runtime }))
}

/// A script pack's triggers and scripts, checked at start (content-packs.md, l). Its triggers are
/// kept for binding to props; a trigger whose script does not compile is listed in `off`.
#[allow(dead_code)]
pub(crate) struct PackScripts {
    /// the pack's id
    pub(crate) pack: String,
    /// the pack's own VM, of `PACK_MEMORY` (scripting.md, The VMs): a pack can hurt only itself
    pub(crate) vm: Vm,
    /// the triggers of `triggers.json`, in file order
    pub(crate) triggers: Vec<PackTrigger>,
    /// the sources of the scripts that passed `script::check`, by stem
    pub(crate) sources: BTreeMap<String, String>,
    /// the reason each trigger that is off at load, by trigger name
    pub(crate) off: BTreeMap<String, String>,
}

impl fmt::Debug for PackScripts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // the VM has no Debug; the rest says what the pack holds
        f.debug_struct("PackScripts")
            .field("pack", &self.pack)
            .field("triggers", &self.triggers.len())
            .field("off", &self.off)
            .finish_non_exhaustive()
    }
}

/// Loads a script pack from its unpacked `folder` (already checked by `load`): its
/// `triggers.json`, size-capped and parsed, and its `scripts/`, each checked and compiled in the
/// pack's own VM. A trigger whose script is refused or does not compile is switched off, and the
/// others stay on. A `triggers.json` that is too large or does not parse stops the world.
fn load_scripts(folder: &Path, id: &str) -> Result<PackScripts, String> {
    let fail = |why: String| format!("pack `{id}`: {why}");
    let bytes = read_capped(&folder.join("triggers.json"), MAX_PACK_TRIGGERS_FILE as u64).map_err(&fail)?;
    let parsed = PackTriggers::parse(&bytes).map_err(&fail)?;
    let vm = Vm::new(PACK_MEMORY).map_err(|e| fail(e.to_string()))?;
    let mut sources = BTreeMap::new();
    let mut refused = BTreeMap::new();
    for (stem, read) in read_scripts(&folder.join("scripts")).map_err(&fail)? {
        match read {
            Ok(text) => {
                sources.insert(stem, text);
            }
            Err(why) => {
                refused.insert(stem, why);
            }
        }
    }
    // one verdict per script, however many triggers name it: its top level runs once
    let mut verdicts: BTreeMap<String, Result<(), String>> = BTreeMap::new();
    let mut off = BTreeMap::new();
    for t in &parsed.triggers {
        if !verdicts.contains_key(&t.script) {
            let verdict = match (sources.get(&t.script), refused.get(&t.script)) {
                (Some(text), _) => compile(&vm, text),
                (None, Some(why)) => Err(switch_off("not a script", why)),
                (None, None) => Err("no such script".to_owned()),
            };
            verdicts.insert(t.script.clone(), verdict);
        }
        if let Err(why) = &verdicts[&t.script] {
            tracing::info!("pack {id}: trigger {} is switched off: {why}", t.name);
            off.insert(t.name.clone(), why.clone());
        }
    }
    Ok(PackScripts { pack: id.to_owned(), vm, triggers: parsed.triggers, sources, off })
}

/// Makes an instance of `text` in `vm` and drops it, so that a compile error, or an error in the
/// top level, is found at start. The compiled function is kept by the VM (per hash), so the
/// instances that bind later do not compile again.
fn compile(vm: &Vm, text: &str) -> Result<(), String> {
    let hash = vox_format::script::hash(text.as_bytes()).hex();
    Instance::load(vm, &hash, text, CALL_POINTS, Deadline::after(LOAD_TIME))
        .map(|_| ())
        .map_err(|e| switch_off("would not compile", &e.to_string()))
}

/// The `scripts/` folder read by stem: each file's source, or the reason it is refused (too
/// large, not UTF-8, or a control character), so that only the triggers naming it are switched
/// off. A file that is not `<stem>.luau`, or more than `MAX_SCRIPTS` files, is a malformed pack.
fn read_scripts(dir: &Path) -> Result<BTreeMap<String, Result<String, String>>, String> {
    let mut out = BTreeMap::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    let shown = |e: std::io::Error| format!("{}: {e}", dir.display());
    for entry in fs::read_dir(dir).map_err(shown)? {
        let entry = entry.map_err(shown)?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let stem = name
            .strip_suffix(".luau")
            .filter(|s| is_stem(s))
            .ok_or_else(|| format!("scripts/{name} is not a `<stem>.luau` file"))?
            .to_owned();
        if out.len() >= MAX_SCRIPTS {
            return Err(format!("it has more than {MAX_SCRIPTS} scripts"));
        }
        // the size is read first, so a huge file is refused without being loaded
        let len = fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?.len();
        let read = if len > vox_format::script::MAX_SCRIPT as u64 {
            Err(vox_format::script::ScriptError::TooLarge { len: usize::try_from(len).unwrap_or(usize::MAX) }.to_string())
        } else {
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            vox_format::script::check(&bytes)
                .map_err(|e| e.to_string())
                .and_then(|()| String::from_utf8(bytes).map_err(|e| e.to_string()))
        };
        out.insert(stem, read);
    }
    Ok(out)
}

/// A switch-off's reason: `head`, and the message in brackets. The message loses its control
/// characters and the whole is cut to `MAX_OFF` characters (scripting.md, Failure and switch-off).
fn switch_off(head: &str, message: &str) -> String {
    let message: String = message.chars().filter(|c| !c.is_control()).collect();
    let room = MAX_OFF.saturating_sub(head.chars().count() + " ()".len());
    let cut: String = message.chars().take(room).collect();
    format!("{head} ({cut})")
}

/// Most props one pack trigger may be bound to (content-packs.md, l).
pub(crate) const MAX_PROPS_PER_TRIGGER: usize = 64;

/// Most bindings one world holds (content-packs.md, l).
pub(crate) const MAX_BINDINGS: usize = 512;

/// The ids the world gives its virtual triggers. Entity ids count up from 1, far below
/// `PACK_TRIGGER_BASE`, so the three ranges never meet, and `triggers::Index`, which keys its
/// watches by id, takes all of them alike.
pub(crate) const PACK_TRIGGER_BASE: u32 = 0x4000_0000;
/// The first id of a binding (a pack trigger bound to one prop, see `Bindings`).
pub(crate) const BINDING_BASE: u32 = 0x8000_0000;

/// Whether `id` is a pack trigger: the unit its failures, failure window and switch-off are kept
/// per (pack, trigger).
pub(crate) fn is_pack_trigger(id: EntityId) -> bool {
    (PACK_TRIGGER_BASE..BINDING_BASE).contains(&id.0)
}

/// Whether `id` is a binding of a pack trigger to a prop: what the index watches and the calls
/// are made for.
pub(crate) fn is_binding(id: EntityId) -> bool {
    id.0 >= BINDING_BASE
}

/// One trigger of a required script pack as the world holds it: its id, and where its trigger is
/// in the pack's `triggers`.
#[derive(Clone)]
pub(crate) struct PackTrig {
    pub id: EntityId,
    pub scripts: Arc<PackScripts>,
    pub at: usize,
}

impl PackTrig {
    pub(crate) fn trigger(&self) -> &PackTrigger {
        &self.scripts.triggers[self.at]
    }

    pub(crate) fn pack(&self) -> &str {
        &self.scripts.pack
    }

    /// The key its switch-off and last error are kept under in `trigger_state`: `p<pack>/<name>`.
    pub(crate) fn key(&self) -> String {
        format!("p{}/{}", self.pack(), self.trigger().name)
    }

    /// The key its state for one bound prop is kept under: `p<pack>/<name>/<prop>`.
    pub(crate) fn prop_key(&self, prop: EntityId) -> String {
        format!("{}/{}", self.key(), prop.0)
    }
}

/// The bindings of pack triggers to props (content-packs.md, l): one for each (pack trigger, prop),
/// with the virtual id the index watches the prop by. Capped at `MAX_PROPS_PER_TRIGGER` props per
/// trigger and `MAX_BINDINGS` in the world.
#[derive(Debug, Default)]
pub(crate) struct Bindings {
    /// (pack trigger, prop) to the binding's virtual id
    by_pair: BTreeMap<(EntityId, EntityId), EntityId>,
    /// the binding's virtual id to its (pack trigger, prop)
    by_id: BTreeMap<EntityId, (EntityId, EntityId)>,
}

impl Bindings {
    pub(crate) fn len(&self) -> usize {
        self.by_id.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// The (pack trigger, prop) a virtual id stands for.
    pub(crate) fn pair(&self, id: EntityId) -> Option<(EntityId, EntityId)> {
        self.by_id.get(&id).copied()
    }

    /// The pack triggers bound to `prop`.
    pub(crate) fn triggers_of(&self, prop: EntityId) -> Vec<EntityId> {
        self.by_pair.keys().filter(|(_, p)| *p == prop).map(|(t, _)| *t).collect()
    }

    /// Every prop some pack trigger is bound to, once each.
    pub(crate) fn props(&self) -> Vec<EntityId> {
        let mut props: Vec<EntityId> = self.by_pair.keys().map(|(_, p)| *p).collect();
        props.sort();
        props.dedup();
        props
    }

    /// Binds pack trigger `trigger` to `prop`, and returns the virtual id. Refused, with the reason,
    /// when the trigger has `MAX_PROPS_PER_TRIGGER` props or the world has `MAX_BINDINGS`.
    pub(crate) fn bind(&mut self, trigger: EntityId, prop: EntityId) -> Result<EntityId, String> {
        if let Some(id) = self.by_pair.get(&(trigger, prop)) {
            return Ok(*id);
        }
        let mine = self.by_pair.range((trigger, EntityId(0))..).take_while(|((t, _), _)| *t == trigger).count();
        if mine >= MAX_PROPS_PER_TRIGGER {
            return Err(format!("its pack trigger has {MAX_PROPS_PER_TRIGGER} props already"));
        }
        // a slot is free while fewer than MAX_BINDINGS hold one, so the search ends at the cap
        let free = (0..MAX_BINDINGS as u32).map(|s| EntityId(BINDING_BASE | s)).find(|id| !self.by_id.contains_key(id));
        let Some(id) = free else {
            return Err(format!("the world has {MAX_BINDINGS} bindings already"));
        };
        self.by_pair.insert((trigger, prop), id);
        self.by_id.insert(id, (trigger, prop));
        Ok(id)
    }

    /// Removes the binding of `trigger` to `prop`, and returns its virtual id.
    pub(crate) fn unbind(&mut self, trigger: EntityId, prop: EntityId) -> Option<EntityId> {
        let id = self.by_pair.remove(&(trigger, prop))?;
        self.by_id.remove(&id);
        Some(id)
    }
}

/// What a world runs of its script packs' triggers (content-packs.md, l), kept with the packs it
/// belongs to: every trigger of a script pack, the bindings of those triggers to props, and one
/// instance of each trigger that has been called (one per trigger, not per prop).
#[derive(Default)]
pub(crate) struct Runtime {
    pub triggers: Vec<PackTrig>,
    pub bindings: Bindings,
    pub insts: BTreeMap<EntityId, Instance>,
    /// the pack triggers switched off in this run. Kept here as well as in `trigger_state`, so a
    /// switch-off whose state could not be saved still stops the trigger (`World::pack_switch_off`).
    pub off: BTreeSet<EntityId>,
}

impl Runtime {
    /// The runtime of `scripts`: each trigger gets its id in pack order, from `PACK_TRIGGER_BASE`.
    fn new(scripts: &[Arc<PackScripts>]) -> Runtime {
        let mut triggers = Vec::new();
        for s in scripts {
            for at in 0..s.triggers.len() {
                let id = EntityId(PACK_TRIGGER_BASE + triggers.len() as u32);
                triggers.push(PackTrig { id, scripts: Arc::clone(s), at });
            }
        }
        Runtime { triggers, ..Runtime::default() }
    }
}

impl fmt::Debug for Runtime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // an instance has no Debug; the counts say what the runtime holds
        f.debug_struct("Runtime")
            .field("triggers", &self.triggers.len())
            .field("bindings", &self.bindings.len())
            .field("instances", &self.insts.len())
            .finish()
    }
}

/// The defined blocks of a merged palette as `(name, id)` pairs, for `build_palette`.
pub(crate) fn defined_blocks(merged: &Merged) -> Vec<(String, u16)> {
    merged
        .names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| u16::try_from(i + 1).ok().filter(|id| merged.is_defined(*id)).map(|id| (n.clone(), id)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    /// A one-block base: the palette's names are its names.
    const TEST_BASE: &str = r#"{"blocks":[{"name":"grass","top":"grass"}]}"#;

    fn test_names() -> Vec<String> {
        vec!["grass".into()]
    }

    #[test]
    fn the_required_list_is_read_from_the_settings() {
        assert_eq!(required("{}").unwrap(), vec![]);
        assert_eq!(required("not json").unwrap(), vec![]);
        let json = format!(r#"{{ "packs": [{{ "id": "cave-stone", "blake3": "{HASH}" }}] }}"#);
        assert_eq!(required(&json).unwrap(), vec![Required { id: "cave-stone".into(), blake3: HASH.into() }]);
    }

    #[test]
    fn a_bad_required_list_is_refused() {
        for bad in [
            r#"{ "packs": "cave-stone" }"#.to_string(),
            r#"{ "packs": [{ "id": "cave-stone" }] }"#.to_string(),
            format!(r#"{{ "packs": [{{ "id": "Cave", "blake3": "{HASH}" }}] }}"#),
            r#"{ "packs": [{ "id": "cave-stone", "blake3": "../../etc" }] }"#.to_string(),
            format!(r#"{{ "packs": [{{ "id": "cave-stone", "blake3": "{}" }}] }}"#, HASH.to_uppercase()),
        ] {
            assert!(required(&bad).is_err(), "{bad} was taken");
        }
        let many: Vec<_> = (0..=MAX_REQUIRED).map(|i| serde_json::json!({ "id": format!("pack-{i}"), "blake3": HASH })).collect();
        assert!(required(&serde_json::json!({ "packs": many }).to_string()).is_err());
    }

    fn entry(id: &str, offset: usize, names: &[&str], state: State) -> Entry {
        Entry { id: id.into(), offset, version: "1.0.0".into(), blake3: HASH.into(), names: names.iter().map(|n| n.to_string()).collect(), state }
    }

    #[test]
    fn the_packs_row_round_trips() {
        let a = Active {
            merged: pack::merge(TEST_BASE, &test_names(), &RangeTable::default(), &[]).unwrap(),
            entries: vec![entry("cave-stone", 2048, &["slate", "chalk"], State::Required), entry("lunar-dust", 2303, &[], State::Removed)],
            prop_folders: Vec::new(),
            scripts: Vec::new(),
            runtime: Runtime::default(),
        };
        let row = a.row().unwrap();
        assert_eq!(read_row(Some(&row)).unwrap(), a.entries);
        assert_eq!(read_row(None).unwrap(), vec![]);
        // the refs carry the range and the count; a removed pack is not sent
        let refs = a.refs();
        assert_eq!(refs.len(), 1);
        assert_eq!((refs[0].offset, refs[0].count), (2048, 2));
        assert!(vox_core::wire::sane_packs(&refs));
        assert!(a.identity().is_some());
    }

    #[test]
    fn a_pack_with_props_alone_is_announced_with_no_range() {
        let a = Active {
            merged: pack::merge(TEST_BASE, &test_names(), &RangeTable::default(), &[]).unwrap(),
            entries: vec![
                entry("cave-stone", 2048, &["slate"], State::Required),
                entry("props-only", 2303, &[], State::Required),
                entry("props-gone", 2558, &[], State::Removed),
            ],
            prop_folders: Vec::new(),
            scripts: Vec::new(),
            runtime: Runtime::default(),
        };
        let refs = a.refs();
        assert_eq!(refs.iter().map(|r| (r.id.as_str(), r.offset, r.count)).collect::<Vec<_>>(), [("cave-stone", 2048, 1), ("props-only", 0, 0)]);
        assert!(vox_core::wire::sane_packs(&refs));
    }

    #[test]
    fn a_props_only_pack_is_required_announced_and_its_folder_kept() {
        let dir = std::env::temp_dir().join(format!("vox-packs-props-only-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cat = br#"{"props":{}}"#;
        let manifest = serde_json::json!({
            "schema": 1, "id": "props-only", "version": "1.0.0", "kind": "content", "name": "Props",
            "protocol": { "min": 1, "max": 99 },
            "files": [{ "path": "props/catalogue.json", "sha256": vox_dist::sha256_hex(cat), "size": cat.len() }],
        })
        .to_string();
        let hash = vox_dist::pack::pack_hash(manifest.as_bytes());
        fs::create_dir_all(dir.join(&hash).join("props")).unwrap();
        fs::write(dir.join(&hash).join("pack.json"), manifest).unwrap();
        fs::write(dir.join(&hash).join("props/catalogue.json"), cat).unwrap();
        let req = Required { id: "props-only".into(), blake3: hash.clone() };
        let a = resolve(Some(TEST_BASE), &test_names(), None, &[req], Some(&dir)).unwrap().expect("active");
        let refs = a.refs();
        assert_eq!(refs.iter().map(|r| (r.id.as_str(), r.offset, r.count)).collect::<Vec<_>>(), [("props-only", 0, 0)]);
        assert!(vox_core::wire::sane_packs(&refs));
        assert_eq!(a.prop_folders, vec![("props-only".to_string(), dir.join(&hash))]);
        // dropped from the list, it is no longer announced and its props are no longer added
        let saved = a.row().unwrap();
        let b = resolve(Some(TEST_BASE), &test_names(), Some(&saved), &[], Some(&dir)).unwrap().expect("active");
        assert!(b.refs().is_empty());
        assert!(b.prop_folders.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_row_that_does_not_read_is_an_error() {
        let good = |extra: &str| format!(r#"[{{"id":"cave-stone","offset":2048,"version":"1.0.0","blake3":"{HASH}","names":["a"],"state":"required"{extra}}}]"#);
        assert!(read_row(Some(&good(""))).is_ok());
        for bad in [
            "{}".to_string(),
            "not json".to_string(),
            r#"[{"id":"cave-stone","offset":300}]"#.to_string(),
            r#"[{"id":"cave-stone"}]"#.to_string(),
            good("").replace("2048", "300"),
            good("").replace("required", "gone"),
            good("").replace(r#""names":["a"]"#, r#""names":["a","a"]"#),
            good("").replace(r#""names":["a"]"#, r#""names":["A b"]"#),
            good("").replace("1.0.0", "no spaces"),
            good("").replace(HASH, "abc"),
            format!("[{},{}]", &good("")[1..good("").len() - 1], &good("")[1..good("").len() - 1]),
        ] {
            assert!(read_row(Some(&bad)).is_err(), "{bad} was read");
        }
    }

    #[test]
    fn nothing_required_and_nothing_saved_is_no_packs() {
        assert!(resolve(Some("{}"), &[], None, &[], None).unwrap().is_none());
    }

    const GOOD: &str = "local uses = 0\nfunction on_use(ctx)\n\tuses = uses + 1\nend\n";
    // a function whose parameter list is never closed: a compile error
    const BROKEN: &str = "function on_use(ctx\n  return\n";

    #[test]
    fn pack_script_bindings_are_capped_per_trigger_and_per_world() {
        let mut b = Bindings::default();
        let triggers = MAX_BINDINGS / MAX_PROPS_PER_TRIGGER;
        for k in 0..triggers as u32 {
            let t = EntityId(PACK_TRIGGER_BASE + k);
            for p in 1..=MAX_PROPS_PER_TRIGGER as u32 {
                b.bind(t, EntityId(p)).expect("under both caps");
            }
        }
        assert_eq!(b.len(), MAX_BINDINGS);
        let first = EntityId(PACK_TRIGGER_BASE);
        assert!(b.bind(first, EntityId(1000)).is_err(), "a 65th prop was bound to one trigger");
        let next = EntityId(PACK_TRIGGER_BASE + triggers as u32);
        assert!(b.bind(next, EntityId(1)).is_err(), "a 513th binding was made in one world");
        // a binding that goes frees its slot for another
        assert!(b.unbind(first, EntityId(1)).is_some(), "the binding was not there to remove");
        assert!(b.bind(next, EntityId(1)).is_ok(), "the freed slot was not reused");
    }

    fn pack_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("vox-packs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// A content pack's folder under `dir`: its `pack.json` lists `files`, as a pack's does, and
    /// its BLAKE3 names the folder. Returns the required entry for it.
    fn write_pack(dir: &Path, id: &str, files: &[(&str, &[u8])]) -> Required {
        let listed: Vec<_> = files
            .iter()
            .map(|(p, b)| serde_json::json!({ "path": p, "sha256": vox_dist::sha256_hex(b), "size": b.len() }))
            .collect();
        let manifest = serde_json::json!({
            "schema": 1, "id": id, "version": "1.0.0", "kind": "content", "name": id,
            "protocol": { "min": 17, "max": 99 }, "files": listed,
        })
        .to_string();
        let hash = vox_dist::pack::pack_hash(manifest.as_bytes());
        let folder = dir.join(&hash);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("pack.json"), manifest).unwrap();
        for (path, bytes) in files {
            let file = folder.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, bytes).unwrap();
        }
        Required { id: id.into(), blake3: hash }
    }

    /// A `triggers.json` with one trigger per (name, script stem), all watching one prop.
    fn triggers_file(list: &[(&str, &str)]) -> String {
        let items: Vec<_> = list
            .iter()
            .map(|(name, script)| {
                serde_json::json!({
                    "name": name, "script": script, "fn": "on_use", "on": ["use"],
                    "watch": { "prop": "0123456789abcdef0123456789abcdef" },
                })
            })
            .collect();
        serde_json::json!({ "triggers": items }).to_string()
    }

    #[test]
    fn pack_vm_a_script_pack_loads_with_its_own_vm() {
        let dir = pack_dir("pack-vm-loads");
        let triggers = triggers_file(&[("count-uses", "count")]);
        let req = write_pack(&dir, "count-pack", &[("triggers.json", triggers.as_bytes()), ("scripts/count.luau", GOOD.as_bytes())]);
        let a = resolve(Some(TEST_BASE), &test_names(), None, &[req], Some(&dir)).unwrap().expect("active");
        assert_eq!(a.scripts.len(), 1);
        let ps = &a.scripts[0];
        assert_eq!(ps.pack, "count-pack");
        assert_eq!(ps.triggers.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["count-uses"]);
        assert_eq!(ps.sources.get("count").map(String::as_str), Some(GOOD));
        assert!(ps.off.is_empty(), "{:?}", ps.off);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn pack_vm_a_bad_script_switches_off_only_its_trigger() {
        let dir = pack_dir("pack-vm-bad");
        let triggers = triggers_file(&[("good-one", "count"), ("also-good", "count"), ("bad-one", "broken"), ("gone-one", "nothing")]);
        let files: [(&str, &[u8]); 3] = [
            ("triggers.json", triggers.as_bytes()),
            ("scripts/count.luau", GOOD.as_bytes()),
            ("scripts/broken.luau", BROKEN.as_bytes()),
        ];
        let req = write_pack(&dir, "mixed-pack", &files);
        let a = resolve(Some(TEST_BASE), &test_names(), None, &[req], Some(&dir)).unwrap().expect("active");
        let ps = &a.scripts[0];
        assert_eq!(ps.triggers.len(), 4);
        assert_eq!(ps.off.keys().map(String::as_str).collect::<Vec<_>>(), ["bad-one", "gone-one"]);
        assert!(ps.off["bad-one"].starts_with("would not compile ("), "{}", ps.off["bad-one"]);
        assert_eq!(ps.off["gone-one"], "no such script");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn pack_vm_a_fifth_script_pack_is_not_bound() {
        let dir = pack_dir("pack-vm-fifth");
        let triggers = triggers_file(&[("count-uses", "count")]);
        let reqs: Vec<Required> = (1..=5)
            .map(|i| write_pack(&dir, &format!("script-pack-{i}"), &[("triggers.json", triggers.as_bytes()), ("scripts/count.luau", GOOD.as_bytes())]))
            .collect();
        let a = resolve(Some(TEST_BASE), &test_names(), None, &reqs, Some(&dir)).unwrap().expect("active");
        let bound: Vec<&str> = a.scripts.iter().map(|s| s.pack.as_str()).collect();
        assert_eq!(bound, ["script-pack-1", "script-pack-2", "script-pack-3", "script-pack-4"]);
        // the fifth pack's props still load; only its triggers are left out
        assert_eq!(a.prop_folders.len(), 5);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn pack_vm_caps_refuse_an_oversized_triggers_file() {
        let dir = pack_dir("pack-vm-caps");
        let big = vec![b' '; MAX_PACK_TRIGGERS_FILE + 1];
        let req = write_pack(&dir, "big-triggers", &[("triggers.json", big.as_slice()), ("scripts/count.luau", GOOD.as_bytes())]);
        let why = load_scripts(&dir.join(&req.blake3), "big-triggers").expect_err("refused");
        assert!(why.contains("the limit is"), "{why}");
        assert!(resolve(Some(TEST_BASE), &test_names(), None, &[req], Some(&dir)).is_err());

        // a script over the source cap is refused, and only the trigger naming it is off
        let huge = vec![b'a'; vox_format::script::MAX_SCRIPT + 1];
        let triggers = triggers_file(&[("too-big", "huge"), ("fine", "count")]);
        let files: [(&str, &[u8]); 3] = [("triggers.json", triggers.as_bytes()), ("scripts/huge.luau", huge.as_slice()), ("scripts/count.luau", GOOD.as_bytes())];
        let req = write_pack(&dir, "huge-script", &files);
        let ps = load_scripts(&dir.join(&req.blake3), "huge-script").expect("loads");
        assert_eq!(ps.off.keys().map(String::as_str).collect::<Vec<_>>(), ["too-big"]);
        assert!(ps.off["too-big"].starts_with("not a script ("), "{}", ps.off["too-big"]);
        let _ = fs::remove_dir_all(dir);
    }
}
