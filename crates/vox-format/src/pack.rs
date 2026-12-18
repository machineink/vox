//! Packs from a zip: the native reader that unpacks a stranger's pack into a folder, and only if
//! it passes every rule. A content pack follows `docs/design/content-packs.md` section i; a
//! resource pack may hold only the files `vox_dist::pack::resource_path_ok` names (block tiles,
//! ambience sounds, fonts), so a shader or any other file is refused.
//!
//! Nothing in the zip is trusted before it is checked. The entries' names, types and declared
//! sizes are checked first; then each entry is read with a cap and its bytes are counted, since a
//! header can lie. `pack.json` is parsed and checked by `vox_dist::pack` (the same rules as the
//! launcher's), and the staged folder is checked by `vox_dist::pack::check_dir`. The folder is
//! staged under a private name in the destination and renamed to the pack's BLAKE3 only when
//! every check has passed; on any error the staging folder is removed.
//!
//! Native only. The servers and the launcher read zips; the browser fetches the unpacked files.

use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use vox_core::trigger::{PackTriggers, is_stem};
use vox_dist::pack::{LookPart, Part, PackKind, PackManifest, check_dir, look_file_max, part_of, resource_path_ok};
use vox_dist::path;
use zip::ZipArchive;

use crate::{Error, script};

/// The whole zip, compressed, in bytes.
pub const ZIP_MAX: usize = 16 * 1024 * 1024;
/// Entries in the zip, files and folders together.
pub const ENTRIES_MAX: usize = 1024;
/// All the files of a pack together, uncompressed, in bytes.
pub const TOTAL_MAX: u64 = 64 * 1024 * 1024;
/// The most bytes one entry may expand to per byte it takes in the zip.
pub const RATIO_MAX: u64 = 100;
/// `pack.json`, in bytes.
pub const PACK_JSON_MAX: u64 = 64 * 1024;
/// `blocks.json`, in bytes, and its block entries.
pub const BLOCKS_JSON_MAX: u64 = 256 * 1024;
pub const BLOCKS_MAX: usize = 255;
/// The props catalogue and palette, in bytes each; the catalogue's props.
pub const CATALOGUE_MAX: u64 = 256 * 1024;
pub const PROPS_MAX: usize = 256;
/// One block tile PNG, in bytes; its side in pixels.
pub const TILE_MAX: u64 = 96 * 1024;
pub const TILE_PX: u32 = 128;
/// One `.voxp`, in bytes.
pub const VOXP_MAX: u64 = 1024 * 1024;
/// One prop thumbnail PNG, in bytes; its side in pixels.
pub const THUMB_MAX: u64 = 128 * 1024;
pub const THUMB_PX: u32 = 256;
/// One ambience `.wav` and one font `.ttf` of a resource pack, in bytes. The base game's own are
/// 400 KiB and 120 KiB; these leave room without letting one file fill the zip.
pub const AMBIENCE_MAX: u64 = 8 * 1024 * 1024;
pub const FONT_MAX: u64 = 4 * 1024 * 1024;
/// One `scripts/<stem>.luau` of a content pack, in bytes (the script module's cap), and how many
/// a pack may hold; `triggers.json`, in bytes (the trigger module's file cap).
pub const SCRIPT_MAX: u64 = script::MAX_SCRIPT as u64;
pub const SCRIPTS_MAX: usize = 32;
pub const TRIGGERS_MAX: u64 = vox_core::trigger::MAX_PACK_TRIGGERS_FILE as u64;

const PACK_JSON: &str = "pack.json";
const BLOCKS_JSON: &str = "blocks.json";
const CATALOGUE: &str = "props/catalogue.json";
const PALETTE: &str = "props/palette.json";
const TRIGGERS_JSON: &str = "triggers.json";
/// The first wire protocol that has triggers; a pack with scripts or triggers must say so.
const SCRIPTS_PROTOCOL: u32 = 17;
/// The first eight bytes of every PNG file.
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// The file-type bits of a zip entry's Unix mode.
const S_IFMT: u32 = 0o170000;
const S_IFREG: u32 = 0o100000;
const S_IFDIR: u32 = 0o040000;
const S_IFLNK: u32 = 0o120000;

/// Unpack the content pack in `zip_bytes`: [`unpack_kind`] with [`PackKind::Content`].
pub fn unpack(zip_bytes: &[u8], dest_parent: &Path) -> Result<(String, PathBuf), Error> {
    unpack_kind(zip_bytes, dest_parent, PackKind::Content)
}

/// Unpack the pack of `kind` in `zip_bytes` into a folder named by its BLAKE3 inside
/// `dest_parent`, and return that name and the folder's path. The folder holds exactly the
/// files `pack.json` lists, and each has the size and SHA-256 it pins. A pack of the other kind
/// is refused.
///
/// If a folder of that name already holds the same pack and passes the checks, it is kept and
/// returned. Any refusal leaves nothing behind in `dest_parent`.
///
/// Callers must serialise unpacks into one `dest_parent`. Each unpack first removes the staging
/// folders of earlier unpacks that are over an hour old, and two unpacks of the same pack at once
/// can remove each other's folders.
pub fn unpack_kind(
    zip_bytes: &[u8],
    dest_parent: &Path,
    kind: PackKind,
) -> Result<(String, PathBuf), Error> {
    if zip_bytes.len() > ZIP_MAX {
        return refuse(format!(
            "the zip is {} bytes, the limit is {ZIP_MAX}",
            zip_bytes.len()
        ));
    }
    let mut zip = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| Error(format!("not a zip file: {e}")))?;
    // The reader keeps one entry per name, so a repeated name would vanish from `zip.len()`;
    // the count the end record declares shows it.
    let declared = declared_entries(zip_bytes)?;
    if declared != zip.len() {
        return refuse(format!(
            "the zip lists {declared} entries but has {} different names: a name is repeated",
            zip.len()
        ));
    }
    let files = scan(&mut zip, zip_bytes.len() as u64, kind)?;
    fs::create_dir_all(dest_parent)?;
    sweep_stale_staging(dest_parent);
    let staging = staging_dir(dest_parent)?;
    let placed = stage(&mut zip, &files, &staging, kind)
        .and_then(|(hash, m, pack_json)| place(&staging, dest_parent, &hash, &m, &pack_json));
    if placed.is_err() {
        // the staging folder is ours and may hold partial files; it goes whatever failed
        let _ = fs::remove_dir_all(&staging);
    }
    placed
}

/// The entry count the zip's end record declares. Zip64 archives are refused: a pack is under
/// 16 MiB and its entry count is under 1,024, so they are never needed.
fn declared_entries(bytes: &[u8]) -> Result<usize, Error> {
    const END: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
    // the record is 22 bytes and may be followed by a comment of up to 65,535 bytes
    let start = bytes.len().saturating_sub(22 + 0xFFFF);
    let at = bytes[start..]
        .windows(END.len())
        .rposition(|w| w == END)
        .map(|i| i + start)
        .ok_or_else(|| Error("not a zip file: no end record".into()))?;
    let count = match (bytes.get(at + 10), bytes.get(at + 11)) {
        (Some(&lo), Some(&hi)) => u16::from_le_bytes([lo, hi]),
        _ => return Err(Error("not a zip file: a short end record".into())),
    };
    if count == u16::MAX {
        return refuse("a zip64 archive is not accepted".into());
    }
    Ok(count as usize)
}

/// One file entry of the zip that passed the name, type and header checks.
struct Entry {
    index: usize,
    name: String,
    /// The most bytes this file may hold, from its name ([`cap_of`]).
    cap: u64,
    /// The sizes the zip header declares. Checked again against what is read.
    size: u64,
    compressed: u64,
}

/// Pass one: every entry's name, type, declared size and declared data range, before any byte
/// is read. Returns the file entries; folders are checked and dropped (they are implied by the
/// files under them). `zip_len` is the zip's length in bytes; `kind` decides which names are
/// allowed.
fn scan(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    zip_len: u64,
    kind: PackKind,
) -> Result<Vec<Entry>, Error> {
    if zip.len() > ENTRIES_MAX {
        return refuse(format!(
            "the pack has {} entries, the limit is {ENTRIES_MAX}",
            zip.len()
        ));
    }
    let mut files = Vec::new();
    let mut folders = Vec::new();
    let mut exact = HashSet::new();
    let mut lower = HashSet::new();
    let mut declared: u64 = 0;
    let mut packed: u64 = 0;
    let mut scripts = 0usize;
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    for index in 0..zip.len() {
        // the raw entry: its header only, nothing decompressed yet
        let f = zip
            .by_index_raw(index)
            .map_err(|e| Error(format!("entry {index}: {e}")))?;
        // a name that is not valid text is refused, never guessed at
        let raw = f
            .name()
            .map_err(|e| Error(format!("entry {index}'s name: {e}")))?
            .into_owned();
        let mode = f.unix_mode();
        let size = f.size();
        let compressed = f.compressed_size();
        // set by `by_index_raw` when it read the local header
        let start = f.data_start();
        drop(f);
        let Some(start) = start else {
            return refuse(format!("{raw:?}'s data has no known start"));
        };

        // The data the header declares must lie inside the zip: a claim past its end is a lie,
        // since the zip cannot hold that data. Ranges are compared below for overlap.
        let Some(end) = start.checked_add(compressed).filter(|&e| e <= zip_len) else {
            return refuse(format!("{raw:?}'s data runs past the end of the zip"));
        };
        packed = packed
            .checked_add(compressed)
            .filter(|&p| p <= zip_len)
            .ok_or_else(|| {
                Error(format!(
                    "the entries' declared sizes add up to more than the zip's {zip_len} bytes"
                ))
            })?;
        ranges.push((start, end));

        if raw.contains('\\') {
            return refuse(format!("{raw:?} has a backslash"));
        }
        if raw.starts_with('/') {
            return refuse(format!("{raw:?} is an absolute path"));
        }
        let file_type = mode.map(|m| m & S_IFMT);
        if file_type == Some(S_IFLNK) {
            return refuse(format!("{raw:?} is a link; a pack cannot contain links"));
        }
        if let Some(t) = file_type.filter(|&t| t != 0 && t != S_IFREG && t != S_IFDIR) {
            return refuse(format!(
                "{raw:?} is not a regular file or folder (type {t:o})"
            ));
        }
        let is_dir = raw.ends_with('/') || file_type == Some(S_IFDIR);
        let name = raw.strip_suffix('/').unwrap_or(&raw).to_owned();
        path::check(&name).map_err(|e| Error(format!("entry {raw:?}: {e}")))?;
        if !exact.insert(name.clone()) {
            return refuse(format!("{name:?} is in the pack twice"));
        }
        if !lower.insert(name.to_lowercase()) {
            return refuse(format!("{name:?} clashes with another name in case"));
        }
        if is_dir {
            if size != 0 {
                return refuse(format!("folder {name:?} holds data"));
            }
            folders.push(name);
            continue;
        }
        let Some(cap) = cap_of(kind, &name) else {
            return refuse(match kind {
                PackKind::Content => format!(
                    "{name:?} is not a file a content pack may hold (docs/design/content-packs.md, i)"
                ),
                PackKind::Resource => format!(
                    "{name:?} is not a file a resource pack may hold (block tiles, ambience sounds and fonts only)"
                ),
            });
        };
        if name.starts_with("scripts/") {
            scripts += 1;
            if scripts > SCRIPTS_MAX {
                return refuse(format!("a pack holds at most {SCRIPTS_MAX} scripts"));
            }
        }
        if size > cap {
            return refuse(format!("{name:?} is {size} bytes, the limit is {cap}"));
        }
        if size > RATIO_MAX.saturating_mul(compressed) {
            return refuse(format!(
                "{name:?} expands more than {RATIO_MAX} to 1 (compression ratio)"
            ));
        }
        declared = declared
            .checked_add(size)
            .filter(|&t| t <= TOTAL_MAX)
            .ok_or_else(|| Error(format!("the pack is over {TOTAL_MAX} bytes in total")))?;
        files.push(Entry {
            index,
            name,
            cap,
            size,
            compressed,
        });
    }
    // sorted by start, each range must begin at or after the end of the one before it
    ranges.sort_unstable();
    let mut reach = 0u64;
    for &(start, end) in &ranges {
        if start < reach {
            return refuse("two entries' data overlap in the zip".into());
        }
        reach = reach.max(end);
    }
    path::check_set(files.iter().map(|f| f.name.as_str()))
        .map_err(|e| Error(format!("the pack's names: {e}")))?;
    for d in &folders {
        let under = format!("{d}/");
        if !files.iter().any(|f| f.name.starts_with(&under)) {
            return refuse(format!("folder {d:?} holds no file of the pack"));
        }
    }
    Ok(files)
}

/// The largest file a pack of `kind` may hold under `name`, or `None` if the name is not one it
/// may hold: for content the paths in docs/design/content-packs.md section i, for a resource
/// pack the paths `resource_path_ok` accepts.
fn cap_of(kind: PackKind, name: &str) -> Option<u64> {
    // schema 2's look parts (ADR 0022). A local zip (a resource unpack) may hold only tiles,
    // ambience and fonts; the directory's unpack takes the rest, to be approved.
    if let Some(Part::Look(lp)) = part_of(name) {
        let sideload = matches!(lp, LookPart::Tiles | LookPart::Ambience | LookPart::Fonts);
        return (kind == PackKind::Content || sideload).then(|| look_file_max(name));
    }
    if kind == PackKind::Resource {
        return match name {
            PACK_JSON => Some(PACK_JSON_MAX),
            _ if !resource_path_ok(name) => None,
            _ if name.starts_with("blocks/tiles/") => Some(TILE_MAX),
            _ if name.starts_with("sounds/") => Some(AMBIENCE_MAX),
            _ => Some(FONT_MAX),
        };
    }
    match name {
        PACK_JSON => Some(PACK_JSON_MAX),
        BLOCKS_JSON => Some(BLOCKS_JSON_MAX),
        CATALOGUE | PALETTE => Some(CATALOGUE_MAX),
        TRIGGERS_JSON => Some(TRIGGERS_MAX),
        _ if name.starts_with("blocks/tiles/") => resource_path_ok(name).then_some(TILE_MAX),
        _ if name.starts_with("scripts/") => script_path_ok(name).then_some(SCRIPT_MAX),
        _ => {
            // props/<32 lowercase hex>.voxp and props/<32 lowercase hex>.png
            let (stem, ext) = name.strip_prefix("props/")?.rsplit_once('.')?;
            let hex = stem.len() == 32
                && stem
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            match (hex, ext) {
                (true, "voxp") => Some(VOXP_MAX),
                (true, "png") => Some(THUMB_MAX),
                _ => None,
            }
        }
    }
}

/// Read one file entry with its cap. The read takes one byte past the cap, so an entry that is
/// longer than its header said shows itself. The expansion is checked on the bytes read, against
/// the compressed size the header declares. A header can lie about that size, so `scan` checks
/// that every declared data range lies inside the zip and that no two overlap: the declared sizes
/// then add up to at most the zip's bytes. A single entry can still claim the rest of the zip, so
/// the total and per-file caps are the hard bounds on what a lying header can cost.
fn read_entry(zip: &mut ZipArchive<Cursor<&[u8]>>, e: &Entry) -> Result<Vec<u8>, Error> {
    let mut f = zip
        .by_index(e.index)
        .map_err(|err| Error(format!("{:?}: {err}", e.name)))?;
    let mut out = Vec::new();
    (&mut f)
        .take(e.cap + 1)
        .read_to_end(&mut out)
        .map_err(|err| Error(format!("{:?}: cannot read: {err}", e.name)))?;
    let n = out.len() as u64;
    if n > e.cap {
        return refuse(format!("{:?} is over its {} byte limit", e.name, e.cap));
    }
    if n != e.size {
        return refuse(format!(
            "{:?} holds {n} bytes, its header says {}",
            e.name, e.size
        ));
    }
    if n > RATIO_MAX.saturating_mul(e.compressed) {
        return refuse(format!(
            "{:?} expands more than {RATIO_MAX} to 1 (compression ratio)",
            e.name
        ));
    }
    Ok(out)
}

/// Pass two: read `pack.json` first (it names the files), check it and the zip against it, then
/// read, check and write every file into the staging folder, and check the folder. Returns the
/// pack's BLAKE3, its manifest and its exact bytes.
fn stage(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    files: &[Entry],
    staging: &Path,
    kind: PackKind,
) -> Result<(String, PackManifest, Vec<u8>), Error> {
    let pj = files
        .iter()
        .find(|e| e.name == PACK_JSON)
        .ok_or_else(|| Error("pack.json is missing".into()))?;
    let pack_json = read_entry(zip, pj)?;
    let (m, hash) =
        PackManifest::parse(&pack_json).map_err(|e| Error(format!("pack.json: {e}")))?;
    if m.schema == 2 {
        // schema 2 has no kind: the content reader (the directory) takes any pack; the resource
        // reader (a local zip) takes only what may be sideloaded (ADR 0022 decision 1)
        if kind == PackKind::Resource && !m.sideloadable() {
            return refuse(
                "this pack has parts that need the directory's approval (world parts, worn items, characters or emotes); only tiles, ambience and fonts can be added from a file".into(),
            );
        }
    } else if m.kind != kind {
        return refuse(match kind {
            PackKind::Content => {
                "the pack is a resource pack; the content reader takes content packs only".into()
            }
            PackKind::Resource => {
                "the pack is a content pack; the resource reader takes resource packs only".into()
            }
        });
    }

    // the zip's files and the manifest's must be the same set: no unknown file, none missing
    let listed: HashSet<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
    let in_zip: HashSet<&str> = files
        .iter()
        .filter(|e| e.name != PACK_JSON)
        .map(|e| e.name.as_str())
        .collect();
    if let Some(extra) = in_zip.iter().find(|n| !listed.contains(**n)) {
        return refuse(format!(
            "{extra:?} is in the zip but not listed in pack.json"
        ));
    }
    if let Some(missing) = listed.iter().find(|p| !in_zip.contains(**p)) {
        return refuse(format!("{missing:?} is listed in pack.json but missing"));
    }
    for f in &m.files {
        // the zip's entry already passed its cap; the pinned size must too
        let cap = cap_of(kind, &f.path).unwrap_or(0);
        if f.size > cap {
            return refuse(format!(
                "{:?} is pinned at {} bytes, the limit is {cap}",
                f.path, f.size
            ));
        }
    }

    write_file(staging, PACK_JSON, &pack_json)?;
    let mut total = pack_json.len() as u64;
    for e in files.iter().filter(|e| e.name != PACK_JSON) {
        let bytes = read_entry(zip, e)?;
        total += bytes.len() as u64;
        if total > TOTAL_MAX {
            return refuse(format!("the pack is over {TOTAL_MAX} bytes in total"));
        }
        check_image(&e.name, &bytes)?;
        match e.name.as_str() {
            BLOCKS_JSON => count_list(&e.name, &bytes, "blocks", BLOCKS_MAX)?,
            CATALOGUE => count_list(&e.name, &bytes, "props", PROPS_MAX)?,
            _ => {}
        }
        write_file(staging, &e.name, &bytes)?;
    }
    check_dir(staging, &m).map_err(|e| Error(format!("the unpacked pack: {e}")))?;
    check_extras(staging, &m)?;
    Ok((hash, m, pack_json))
}

/// `scripts/<stem>.luau`, with the stem rule the triggers use.
fn script_path_ok(name: &str) -> bool {
    name.strip_prefix("scripts/")
        .and_then(|r| r.strip_suffix(".luau"))
        .is_some_and(is_stem)
}

/// The rules on a pack's scripts and triggers, checked on a folder that [`check_dir`] has just
/// passed (or kept): each script is read and checked by [`script::check`], never run; the
/// `triggers.json` is parsed by [`PackTriggers::parse`], and each trigger's script must be one the
/// pack lists, and each `watch.prop` a hash in its `props/catalogue.json` (the server binds a
/// trigger to that prop, and the catalogue is the only place the pack names one). A pack with
/// either file must say its `protocol.min` is 17 or more, since triggers
/// exist from that protocol.
fn check_extras(dir: &Path, m: &PackManifest) -> Result<(), Error> {
    let listed = |p: &str| m.files.iter().any(|f| f.path == p);
    let scripts: Vec<&str> = m
        .files
        .iter()
        .map(|f| f.path.as_str())
        .filter(|p| p.starts_with("scripts/"))
        .collect();
    if (listed(TRIGGERS_JSON) || !scripts.is_empty()) && m.protocol.min < SCRIPTS_PROTOCOL {
        return refuse(format!(
            "a pack with scripts or {TRIGGERS_JSON} needs protocol.min {SCRIPTS_PROTOCOL} or more, this one says {}",
            m.protocol.min
        ));
    }
    for name in &scripts {
        let bytes = fs::read(dir.join(name))?;
        script::check(&bytes).map_err(|e| Error(format!("{name:?}: {e}")))?;
    }
    if listed(TRIGGERS_JSON) {
        let bytes = fs::read(dir.join(TRIGGERS_JSON))?;
        let triggers =
            PackTriggers::parse(&bytes).map_err(|e| Error(format!("{TRIGGERS_JSON}: {e}")))?;
        let props: Vec<[u8; 16]> = if listed(CATALOGUE) {
            let bytes = fs::read(dir.join(CATALOGUE))?;
            crate::prop::Catalogue::decode(&bytes)?
                .props
                .values()
                .map(|e| e.hash.0)
                .collect()
        } else {
            Vec::new()
        };
        for t in &triggers.triggers {
            let want = format!("scripts/{}.luau", t.script);
            if !scripts.contains(&want.as_str()) {
                return refuse(format!(
                    "trigger {:?} names script {:?}, which the pack does not list in scripts/",
                    t.name, t.script
                ));
            }
            if !props.contains(&t.prop) {
                return refuse(format!(
                    "trigger {:?} watches a prop that the pack's catalogue does not list",
                    t.name
                ));
            }
        }
    }
    Ok(())
}

/// Move a checked staging folder to `dest_parent/<hash>`. A folder already there is kept if it
/// holds the same `pack.json` and passes [`check_dir`]; otherwise it is replaced, since its name
/// is its hash.
fn place(
    staging: &Path,
    dest_parent: &Path,
    hash: &str,
    m: &PackManifest,
    pack_json: &[u8],
) -> Result<(String, PathBuf), Error> {
    let target = dest_parent.join(hash);
    if fs::symlink_metadata(&target).is_ok() {
        let same = fs::read(target.join(PACK_JSON)).is_ok_and(|b| b == pack_json);
        if same && check_dir(&target, m).is_ok() && check_extras(&target, m).is_ok() {
            fs::remove_dir_all(staging)?;
            return Ok((hash.to_owned(), target));
        }
        fs::remove_dir_all(&target)?;
    }
    // staged privately; the checked folder gets the usual mode for a folder others may read
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(staging, fs::Permissions::from_mode(0o755))?;
    }
    fs::rename(staging, &target)?;
    Ok((hash.to_owned(), target))
}

/// Remove the staging folders a dead unpack left in `dest_parent` (a crash or a kill skips the
/// cleanup): the `.<name>.tmp` folders over an hour old. Best effort; a folder that cannot be
/// read or removed is left alone, and nothing here stops the unpack.
fn sweep_stale_staging(dest_parent: &Path) {
    const STALE: Duration = Duration::from_secs(60 * 60);
    let Ok(entries) = fs::read_dir(dest_parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !(name.starts_with('.') && name.ends_with(".tmp")) {
            continue;
        }
        // symlink_metadata: a link is never followed, so nothing outside is removed
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let old = meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= STALE);
        if old {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// A fresh, private staging folder `dest_parent/.<random>.tmp`. `create_dir` makes it new, so
/// nothing already there can be reused.
fn staging_dir(dest_parent: &Path) -> Result<PathBuf, Error> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    for _ in 0..32 {
        // a name nobody can guess from outside: the process, the clock and a counter, hashed
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seed = format!(
            "{}:{nanos}:{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        let hex = blake3::hash(seed.as_bytes()).to_hex();
        let p = dest_parent.join(format!(".{}.tmp", &hex[..16]));
        match fs::create_dir(&p) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if let Err(e) = fs::set_permissions(&p, fs::Permissions::from_mode(0o700)) {
                        let _ = fs::remove_dir(&p);
                        return Err(e.into());
                    }
                }
                return Ok(p);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    refuse("no free name for the staging folder".into())
}

/// Write one checked file into the staging folder. The names passed [`path::check`], so every
/// folder in them is one this function creates; `create_new` refuses to reuse anything.
fn write_file(staging: &Path, name: &str, bytes: &[u8]) -> Result<(), Error> {
    let p = staging.join(name);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p)?;
    f.write_all(bytes)?;
    Ok(())
}

/// A block tile is 128 by 128 pixels in 8-bit RGBA, as the loader takes it; a height or glow map
/// beside it is 128 by 128 in any colour type (the base game's are 8-bit grayscale), in either kind
/// of pack, since the loader expands them. A prop thumbnail is 256 by 256 (its size only). Their
/// PNG headers are read, not decoded, so a small file cannot stand for a huge picture.
fn check_image(name: &str, bytes: &[u8]) -> Result<(), Error> {
    let block_tile = name.starts_with("blocks/tiles/") || name.starts_with("look/tiles/");
    let map = block_tile && (name.ends_with(".height.png") || name.ends_with(".glow.png"));
    let want = if block_tile {
        TILE_PX
    } else if name.starts_with("props/") && name.ends_with(".png") {
        THUMB_PX
    } else {
        return Ok(());
    };
    let Some(h) = png_head(bytes) else {
        return refuse(format!("{name:?} is not a PNG"));
    };
    if h.w != want || h.h != want {
        return refuse(format!(
            "{name:?} is {}x{} pixels, it must be {want}x{want}",
            h.w, h.h
        ));
    }
    // colour type 6 is RGBA; bit depth 8 is what the loader expects of it
    if block_tile && !map && (h.depth, h.colour) != (8, 6) {
        return refuse(format!(
            "{name:?} is {}-bit, colour type {}; a tile must be 8-bit RGBA (colour type 6)",
            h.depth, h.colour
        ));
    }
    Ok(())
}

/// What a PNG's IHDR says about its picture.
struct Ihdr {
    w: u32,
    h: u32,
    depth: u8,
    colour: u8,
}

/// The IHDR chunk, the first chunk after the signature, from its first 26 bytes: the signature,
/// the chunk's length and type, then width, height, bit depth and colour type.
fn png_head(bytes: &[u8]) -> Option<Ihdr> {
    let head = bytes.get(..26)?;
    if head[..8] != PNG_SIGNATURE || head[8..12] != 13u32.to_be_bytes() || head[12..16] != *b"IHDR"
    {
        return None;
    }
    Some(Ihdr {
        w: u32::from_be_bytes([head[16], head[17], head[18], head[19]]),
        h: u32::from_be_bytes([head[20], head[21], head[22], head[23]]),
        depth: head[24],
        colour: head[25],
    })
}

/// `blocks.json` lists its blocks under `blocks`, and `props/catalogue.json` its props under
/// `props`; at most `max` of them.
fn count_list(name: &str, bytes: &[u8], key: &str, max: usize) -> Result<(), Error> {
    let v: Value =
        serde_json::from_slice(bytes).map_err(|e| Error(format!("{name:?} is not JSON: {e}")))?;
    let n = match v.get(key) {
        Some(Value::Array(a)) => a.len(),
        Some(Value::Object(o)) => o.len(),
        _ => return refuse(format!("{name:?} has no \"{key}\" list")),
    };
    if n > max {
        return refuse(format!("{name:?} lists {n} entries, the limit is {max}"));
    }
    Ok(())
}

fn refuse<T>(msg: String) -> Result<T, Error> {
    Err(Error(msg))
}

#[cfg(test)]
mod tests;
