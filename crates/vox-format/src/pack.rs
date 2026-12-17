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
mod tests {
    use super::*;
    use std::ffi::OsString;
    use zip::write::{SimpleFileOptions, ZipWriter};

    const HEX: &str = "0123456789abcdef0123456789abcdef";

    fn opts() -> SimpleFileOptions {
        SimpleFileOptions::default().unix_permissions(0o644)
    }

    /// A PNG of the given size, bit depth and colour type, then `pad` bytes of zeros. Only the
    /// header is read.
    fn png_fmt(w: u32, h: u32, pad: usize, depth: u8, colour: u8) -> Vec<u8> {
        let mut v = PNG_SIGNATURE.to_vec();
        v.extend_from_slice(&13u32.to_be_bytes());
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&w.to_be_bytes());
        v.extend_from_slice(&h.to_be_bytes());
        v.extend_from_slice(&[depth, colour, 0, 0, 0]);
        v.extend_from_slice(&[0; 4]);
        v.resize(v.len() + pad, 0);
        v
    }

    /// An 8-bit RGBA PNG of the given size, then `pad` bytes of zeros.
    fn png(w: u32, h: u32, pad: usize) -> Vec<u8> {
        png_fmt(w, h, pad, 8, 6)
    }

    /// A zip of plain files, in order.
    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            w.start_file(*name, opts()).unwrap();
            w.write_all(bytes).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    /// A zip holding `pack.json` (pinning `listed` by SHA-256 and size, of `kind`) and `zipped`.
    fn zip_pack(kind: &str, listed: &[(&str, &[u8])], zipped: &[(&str, &[u8])]) -> Vec<u8> {
        zip_pack_proto(kind, (14, 15), listed, zipped)
    }

    /// [`zip_pack`] with the wire protocol range `proto` (min, max) in its `pack.json`.
    fn zip_pack_proto(
        kind: &str,
        proto: (u32, u32),
        listed: &[(&str, &[u8])],
        zipped: &[(&str, &[u8])],
    ) -> Vec<u8> {
        let pinned: Vec<serde_json::Value> = listed
            .iter()
            .map(|(p, b)| {
                serde_json::json!({
                    "path": p,
                    "sha256": vox_dist::sha256_hex(b),
                    "size": b.len(),
                })
            })
            .collect();
        let json = serde_json::to_vec(&serde_json::json!({
            "schema": 1,
            "id": "cave-stone",
            "version": "1",
            "kind": kind,
            "name": "Cave stone",
            "protocol": { "min": proto.0, "max": proto.1 },
            "files": pinned,
        }))
        .unwrap();
        let mut all = vec![(PACK_JSON, json.as_slice())];
        all.extend_from_slice(zipped);
        zip_of(&all)
    }

    /// The files of a good pack: a block list and one tile.
    fn good_files() -> Vec<(&'static str, Vec<u8>)> {
        vec![
            (
                BLOCKS_JSON,
                br#"{"blocks":[{"name":"stone","top":"stone"}]}"#.to_vec(),
            ),
            ("blocks/tiles/stone.png", png(128, 128, 64)),
        ]
    }

    fn refs<'a>(files: &'a [(&'static str, Vec<u8>)]) -> Vec<(&'static str, &'a [u8])> {
        files.iter().map(|(n, b)| (*n, b.as_slice())).collect()
    }

    fn good_zip() -> Vec<u8> {
        let f = good_files();
        zip_pack("content", &refs(&f), &refs(&f))
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vox-pack-test-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Unpacking `zip` is refused with a message containing `needle`, and leaves nothing in the
    /// destination.
    fn refused(tag: &str, zip: &[u8], needle: &str) {
        let d = scratch(tag);
        let dest = d.join("packs");
        let err = unpack(zip, &dest).expect_err(tag);
        assert!(err.0.contains(needle), "{tag}: got {err}");
        if dest.exists() {
            let left: Vec<_> = fs::read_dir(&dest).unwrap().collect();
            assert!(left.is_empty(), "{tag}: left {left:?}");
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn pack_good_unpacks_under_its_blake3() {
        let d = scratch("good");
        let z = good_zip();
        let (hash, path) = unpack(&z, &d).unwrap();
        let json = fs::read(path.join(PACK_JSON)).unwrap();
        assert_eq!(hash, vox_dist::pack::pack_hash(&json));
        assert_eq!(path, d.join(&hash));
        assert!(path.join("blocks/tiles/stone.png").is_file());
        // only the pack's folder is left: no staging folder
        let names: Vec<OsString> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![OsString::from(hash.clone())]);
        // the same zip again keeps the folder it made
        let (again, p2) = unpack(&z, &d).unwrap();
        assert_eq!(
            (again.as_str(), p2.as_path()),
            (hash.as_str(), path.as_path())
        );
        fs::remove_dir_all(&d).unwrap();
    }

    /// A small Luau script, valid source.
    const COUNT_LUA: &[u8] = b"function on_use(n)\n\treturn n + 1\nend\n";

    /// A `triggers.json` with one trigger calling `on_use` in the script stem `script`.
    fn triggers_for(script: &str) -> Vec<u8> {
        format!(
            r#"{{"triggers":[{{"name":"count-uses","script":"{script}","fn":"on_use","watch":{{"prop":"{HEX}"}},"on":["use"]}}]}}"#
        )
        .into_bytes()
    }

    /// A catalogue holding the one prop `triggers_for` watches: its hash is the bytes of [`HEX`].
    fn watched_catalogue() -> Vec<u8> {
        let mut cat = crate::prop::Catalogue::default();
        let hash = crate::Hash([
            0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
            0xcd, 0xef,
        ]);
        let entry = crate::prop::CatalogueEntry {
            hash,
            name: "Crate".into(),
            tags: vec![],
        };
        cat.props.insert("crate".into(), entry);
        cat.encode().unwrap()
    }

    /// The good pack plus one script, a catalogue and a `triggers.json`, with `protocol.min` `min`.
    fn scripted(script_name: &str, script: &[u8], triggers: &[u8], min: u32) -> Vec<u8> {
        let f = good_files();
        let cat = watched_catalogue();
        let mut all: Vec<(&str, &[u8])> = refs(&f);
        all.push((CATALOGUE, cat.as_slice()));
        all.push((script_name, script));
        all.push(("triggers.json", triggers));
        zip_pack_proto("content", (min, min + 1), &all, &all)
    }

    #[test]
    fn pack_scripts_and_triggers_unpack_at_protocol_17() {
        let z = scripted("scripts/count.luau", COUNT_LUA, &triggers_for("count"), 17);
        let d = scratch("scripts-ok");
        let (_, path) = unpack(&z, &d).unwrap();
        assert_eq!(
            fs::read(path.join("scripts/count.luau")).unwrap(),
            COUNT_LUA
        );
        assert!(path.join("triggers.json").is_file());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn pack_trigger_script_must_be_listed_refused() {
        // the trigger names `count`, but the pack holds `scripts/other.luau`
        let z = scripted("scripts/other.luau", COUNT_LUA, &triggers_for("count"), 17);
        refused("missing-stem", &z, "names script \"count\"");
    }

    #[test]
    fn pack_trigger_prop_must_be_in_catalogue_refused() {
        // the trigger watches a prop the catalogue does not list
        let t = format!(
            r#"{{"triggers":[{{"name":"count-uses","script":"count","fn":"on_use","watch":{{"prop":"{}"}},"on":["use"]}}]}}"#,
            "f".repeat(32)
        );
        let z = scripted("scripts/count.luau", COUNT_LUA, t.as_bytes(), 17);
        refused("prop-not-in-catalogue", &z, "catalogue does not list");
    }

    #[test]
    fn pack_script_over_its_cap_refused() {
        let big = vec![b'-'; script::MAX_SCRIPT + 1];
        let z = scripted("scripts/count.luau", &big, &triggers_for("count"), 17);
        refused("big-script", &z, "the limit is 65536");
    }

    #[test]
    fn pack_at_most_32_scripts() {
        let names: Vec<String> = (0..33).map(|i| format!("scripts/s{i}.luau")).collect();
        let f = good_files();
        let mut all: Vec<(&str, &[u8])> = refs(&f);
        for n in &names[..SCRIPTS_MAX] {
            all.push((n.as_str(), COUNT_LUA));
        }
        let d = scratch("32-scripts");
        unpack(&zip_pack_proto("content", (17, 18), &all, &all), &d).unwrap();
        fs::remove_dir_all(&d).unwrap();
        all.push((names[SCRIPTS_MAX].as_str(), COUNT_LUA));
        refused(
            "33-scripts",
            &zip_pack_proto("content", (17, 18), &all, &all),
            "at most 32 scripts",
        );
    }

    #[test]
    fn pack_scripts_need_protocol_17_refused() {
        let z = scripted("scripts/count.luau", COUNT_LUA, &triggers_for("count"), 16);
        refused("protocol-16", &z, "protocol.min 17");
    }

    #[test]
    fn pack_bad_triggers_json_refused() {
        let z = scripted(
            "scripts/count.luau",
            COUNT_LUA,
            br#"{"triggers":[{"name":"x"}]}"#,
            17,
        );
        refused("bad-triggers", &z, "trigger 1");
        let z = scripted("scripts/count.luau", COUNT_LUA, b"not json", 17);
        refused("triggers-not-json", &z, "not JSON");
    }

    #[test]
    fn pack_script_name_must_be_a_stem_refused() {
        let z = scripted("scripts/Count.luau", COUNT_LUA, &triggers_for("count"), 17);
        refused("script-name", &z, "is not a file a content pack may hold");
    }

    #[test]
    fn pack_traversal_refused() {
        let f = good_files();
        let mut z = refs(&f);
        z.push(("blocks/../../escape.png", b"x"));
        refused(
            "traversal",
            &zip_pack("content", &refs(&f), &z),
            "or .. component",
        );
    }

    #[test]
    fn pack_absolute_refused() {
        let f = good_files();
        let mut z = refs(&f);
        z.push(("/escape.png", b"x"));
        refused("absolute", &zip_pack("content", &refs(&f), &z), "absolute");
    }

    #[test]
    fn pack_backslash_refused() {
        let f = good_files();
        let mut z = refs(&f);
        z.push(("blocks\\escape.png", b"x"));
        refused(
            "backslash",
            &zip_pack("content", &refs(&f), &z),
            "backslash",
        );
    }

    #[test]
    fn pack_symlink_refused() {
        let json = serde_json::to_vec(&serde_json::json!({
            "schema": 1, "id": "cave-stone", "version": "1", "kind": "content",
            "name": "Cave stone", "protocol": { "min": 14, "max": 15 },
            "files": [],
        }))
        .unwrap();
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        w.start_file(PACK_JSON, opts()).unwrap();
        w.write_all(&json).unwrap();
        w.add_symlink("blocks/tiles/link.png", "/etc/passwd", opts())
            .unwrap();
        let z = w.finish().unwrap().into_inner();
        refused("symlink", &z, "is a link");
    }

    #[test]
    fn pack_duplicate_refused() {
        // the zip writer refuses a second name, so write `blocks.jsoo` and rename it in the bytes
        let f = good_files();
        let mut z = refs(&f);
        z.push(("blocks.jsoo", b"{}"));
        let mut bytes = zip_pack("content", &refs(&f), &z);
        let from = b"blocks.jsoo";
        let hits: Vec<usize> = bytes
            .windows(from.len())
            .enumerate()
            .filter(|(_, w)| w == from)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(
            hits.len(),
            2,
            "the name is in the local header and the central directory"
        );
        for i in hits {
            bytes[i..i + from.len()].copy_from_slice(b"blocks.json");
        }
        refused("duplicate", &bytes, "a name is repeated");
    }

    #[test]
    fn pack_case_duplicate_refused() {
        let f = good_files();
        let mut z = refs(&f);
        z.push(("blocks/tiles/Stone.png", b"x"));
        refused(
            "case-duplicate",
            &zip_pack("content", &refs(&f), &z),
            "in case",
        );
    }

    #[test]
    fn pack_unknown_file_refused() {
        let f = good_files();
        let mut z = refs(&f);
        z.push(("readme.txt", b"hello"));
        refused("unknown", &zip_pack("content", &refs(&f), &z), "may hold");
    }

    #[test]
    fn pack_missing_listed_file_refused() {
        let f = good_files();
        let mut listed = refs(&f);
        let voxp = format!("props/{HEX}.voxp");
        listed.push((&voxp, b"voxels"));
        refused(
            "missing",
            &zip_pack("content", &listed, &refs(&f)),
            "missing",
        );
    }

    #[test]
    fn pack_oversize_refused() {
        // a tile over its 96 KiB, valid in every other way
        let big = png(128, 128, 100 * 1024);
        let f = good_files();
        let mut z = refs(&f);
        z[1] = ("blocks/tiles/stone.png", big.as_slice());
        refused("oversize", &zip_pack("content", &z, &z), "the limit is");
    }

    #[test]
    fn pack_ratio_bomb_refused() {
        // one megabyte of zeros is a legal size and compresses far past 100 to 1
        let bomb = vec![0u8; 1024 * 1024];
        let name = format!("props/{HEX}.voxp");
        let f = good_files();
        let mut z = refs(&f);
        z.push((&name, &bomb));
        refused(
            "ratio",
            &zip_pack("content", &refs(&f), &z),
            "compression ratio",
        );
    }

    #[test]
    fn pack_too_many_entries_refused() {
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        for i in 0..=ENTRIES_MAX {
            w.start_file(format!("f{i}.txt"), opts()).unwrap();
        }
        let z = w.finish().unwrap().into_inner();
        refused("entries", &z, "entries");
    }

    #[test]
    fn pack_resource_kind_refused() {
        let tile = png(128, 128, 0);
        let listed = [("blocks/tiles/stone.png", tile.as_slice())];
        refused(
            "resource",
            &zip_pack("resource", &listed, &listed),
            "resource pack",
        );
    }

    #[test]
    fn pack_good_resource_unpacks_with_unpack_kind() {
        let tile = png(128, 128, 32);
        // the base game's height maps are 8-bit grayscale (colour type 0)
        let height = png_fmt(128, 128, 32, 8, 0);
        let files: Vec<(&str, &[u8])> = vec![
            ("blocks/tiles/stone.png", tile.as_slice()),
            ("blocks/tiles/stone.height.png", height.as_slice()),
            ("sounds/ambience/wind.wav", b"RIFF....WAVE"),
            ("fonts/My-Font.ttf", b"font bytes"),
        ];
        let z = zip_pack("resource", &files, &files);
        let d = scratch("resource-good");
        let (hash, path) = unpack_kind(&z, &d, PackKind::Resource).unwrap();
        assert_eq!(path, d.join(&hash));
        assert!(path.join("fonts/My-Font.ttf").is_file());
        assert!(path.join("pack.json").is_file());
        // the content reader refuses the same zip
        let err = unpack(&z, &d).unwrap_err();
        assert!(err.0.contains("content pack may hold"), "{err}");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn pack_resource_with_a_shader_refused() {
        let tile = png(128, 128, 0);
        let files: Vec<(&str, &[u8])> = vec![
            ("blocks/tiles/stone.png", tile.as_slice()),
            ("shaders/block.wesl", b"fn main() {}"),
        ];
        let d = scratch("resource-shader");
        let z = zip_pack("resource", &files, &files);
        let err = unpack_kind(&z, &d.join("packs"), PackKind::Resource).unwrap_err();
        assert!(err.0.contains("resource pack may hold"), "{err}");
        assert!(!d.join("packs").exists() || fs::read_dir(d.join("packs")).unwrap().next().is_none());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn pack_content_pack_refused_as_resource() {
        let d = scratch("content-as-resource");
        let err = unpack_kind(&good_zip(), &d.join("packs"), PackKind::Resource).unwrap_err();
        // blocks.json is not a resource file
        assert!(err.0.contains("resource pack may hold"), "{err}");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn pack_bad_tile_size_refused() {
        let small = png(64, 64, 0);
        let listed = [("blocks/tiles/stone.png", small.as_slice())];
        refused(
            "tile-size",
            &zip_pack("content", &listed, &listed),
            "is 64x64 pixels",
        );
    }

    #[test]
    fn pack_no_pack_json_refused() {
        let z = zip_of(&[("blocks.json", b"{}")]);
        refused("no-pack-json", &z, "pack.json is missing");
    }

    /// Set the compressed size the central directory declares for entry `name`.
    fn set_cd_compressed(bytes: &mut [u8], name: &str, to: u32) {
        const CD: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
        let at = (0..bytes.len().saturating_sub(46))
            .find(|&i| {
                bytes[i..i + 4] == CD
                    && usize::from(u16::from_le_bytes([bytes[i + 28], bytes[i + 29]])) == name.len()
                    && bytes.get(i + 46..i + 46 + name.len()) == Some(name.as_bytes())
            })
            .expect("a central directory entry with that name");
        bytes[at + 20..at + 24].copy_from_slice(&to.to_le_bytes());
    }

    #[test]
    fn pack_inflated_size_refused() {
        // a tiny deflate stream whose central directory claims 16 MiB: that data would run past
        // the end of the zip, so it is refused before any byte is read
        let mut z = good_zip();
        set_cd_compressed(&mut z, BLOCKS_JSON, 16 * 1024 * 1024);
        refused("inflated", &z, "runs past the end");
    }

    #[test]
    fn pack_overlapping_data_refused() {
        // pack.json's data claims to run one byte into blocks.json's data (entries 0 and 1)
        let mut z = good_zip();
        let (start, next) = {
            let mut a = ZipArchive::new(Cursor::new(z.as_slice())).unwrap();
            let first = a.by_index_raw(0).unwrap().data_start().unwrap();
            let second = a.by_index_raw(1).unwrap().data_start().unwrap();
            (first, second)
        };
        let claim = u32::try_from(next - start + 1).unwrap();
        set_cd_compressed(&mut z, PACK_JSON, claim);
        refused("overlap", &z, "overlap");
    }

    #[test]
    fn pack_content_maps_may_be_grayscale() {
        // a content pack's height and glow maps take the colour types a resource pack's do
        let mut files = good_files();
        files.push(("blocks/tiles/stone.height.png", png_fmt(128, 128, 32, 8, 0)));
        files.push(("blocks/tiles/stone.glow.png", png_fmt(128, 128, 32, 8, 4)));
        let z = zip_pack("content", &refs(&files), &refs(&files));
        let d = scratch("content-maps");
        let (hash, path) = unpack(&z, &d).unwrap();
        assert_eq!(path, d.join(&hash));
        assert!(path.join("blocks/tiles/stone.height.png").is_file());
        assert!(path.join("blocks/tiles/stone.glow.png").is_file());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn pack_grayscale_plain_tile_refused_in_content() {
        // only the maps may be grayscale; a plain tile is still 8-bit RGBA
        let gray = png_fmt(128, 128, 64, 8, 0);
        let listed = [("blocks/tiles/stone.png", gray.as_slice())];
        refused(
            "gray-tile",
            &zip_pack("content", &listed, &listed),
            "8-bit RGBA",
        );
    }

    #[test]
    fn pack_rgb_tile_refused() {
        // 128 by 128, but colour type 2 (RGB): the loader takes only 8-bit RGBA tiles
        let rgb = png_fmt(128, 128, 64, 8, 2);
        let listed = [("blocks/tiles/stone.png", rgb.as_slice())];
        refused(
            "rgb-tile",
            &zip_pack("content", &listed, &listed),
            "8-bit RGBA",
        );
    }

    #[test]
    fn pack_stale_staging_swept() {
        let d = scratch("sweep");
        let old = d.join(".0011223344556677.tmp");
        let fresh = d.join(".8899aabbccddeeff.tmp");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("partial.bin"), b"x").unwrap();
        fs::create_dir_all(&fresh).unwrap();
        let two_hours = SystemTime::now() - Duration::from_secs(2 * 60 * 60);
        fs::File::open(&old)
            .unwrap()
            .set_modified(two_hours)
            .unwrap();
        let (hash, path) = unpack(&good_zip(), &d).unwrap();
        assert!(!old.exists(), "the old staging folder is swept");
        assert!(fresh.is_dir(), "a recent staging folder is left alone");
        assert_eq!(path, d.join(&hash));
        assert!(path.join(PACK_JSON).is_file());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn pack_not_a_zip_refused() {
        refused("not-zip", b"plain bytes, not a zip", "not a zip");
    }
}
