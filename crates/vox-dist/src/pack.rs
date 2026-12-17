//! Packs: the resource and content packs a player can add to the game
//! (`docs/design/launcher.md`, "Packs", "pack.json (as built)").
//!
//! A pack is a folder, `packs/<blake3>/`, holding `pack.json` and the files it lists. The pack's
//! name is the BLAKE3-256 of the exact bytes of `pack.json`. `pack.json` pins every file by
//! SHA-256, so that one hash covers the whole pack.
//!
//! [`PackManifest::parse`] checks the size, then hashes the bytes, then reads the JSON and checks
//! every rule on it. [`check_dir`] checks an unpacked folder against a parsed manifest: exactly
//! the listed files, no links, and the sizes and hashes they pin. A resource pack may only name
//! the textures, ambience and fonts that [`resource_path_ok`] allows; a content pack takes any
//! path [`path::check`] allows, until its own rules exist.
//!
//! Schema 2 (ADR 0022) drops `kind`: each file's folder decides its rules ([`part_of`]). World
//! parts (`blocks.json`, `blocks/`, `props/`, `scripts/`, `triggers.json`) keep the content-pack
//! rules; look parts (`look/tiles`, `ambience`, `fonts`, `wardrobe`, `emotes`, `characters`) only
//! change how things look and are never required by a world. Schema 1 stays readable. A reader
//! that only knows schema 1 refuses schema 2 with a message saying so.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::look::{self, GlbRole};
use crate::{Error, path, sha256_hex};

/// `pack.json`, at most this many bytes.
pub const PACK_JSON_MAX: usize = 1024 * 1024;
/// Files listed in one pack.
pub const PACK_FILES_MAX: usize = 2_000;
/// One file of a pack, in bytes.
pub const PACK_FILE_MAX: u64 = 16 * 1024 * 1024;
/// All the files of one pack, in bytes.
pub const PACK_TOTAL_MAX: u64 = 256 * 1024 * 1024;
/// A resource pack's block tiles (`blocks/tiles/*.png`) are this many pixels square.
pub const TILE_SIZE: u32 = 128;

/// The file every pack folder holds, and the only one that is not listed in itself.
const PACK_JSON: &str = "pack.json";
/// The first eight bytes of every PNG file.
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// What a pack adds. A resource pack changes how the game looks or sounds; a content pack adds
/// data the rules read (blocks, props, biomes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackKind {
    Resource,
    Content,
}

/// The newest `pack.json` schema this crate reads.
pub const SCHEMA_MAX: u32 = 2;

/// A pack's `pack.json`. Unknown fields are ignored.
///
/// In a schema 1 pack `kind` is what the file says. A schema 2 pack has no `kind` (a file that
/// has one is refused); the field then holds [`PackKind::Content`] if the pack has any world part
/// and [`PackKind::Resource`] if it has only look parts, so that readers that decide by kind keep
/// working. New code asks [`PackManifest::has_world_parts`] and [`PackManifest::has_look_parts`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackManifest {
    /// 1 or 2.
    pub schema: u32,
    /// Lowercase letters, digits and `-`, 3 to 32 of them.
    pub id: String,
    pub version: String,
    pub kind: PackKind,
    /// The name a player sees.
    pub name: String,
    /// The wire protocol versions the pack works with.
    pub protocol: ProtocolRange,
    pub files: Vec<PackFile>,
    /// A season a collection belongs to (`christmas`): shown by the launcher, never acted on.
    /// Schema 2 only.
    pub season: Option<String>,
}

#[derive(Deserialize)]
struct RawManifest {
    schema: u32,
    id: String,
    version: String,
    #[serde(default)]
    kind: Option<PackKind>,
    name: String,
    protocol: ProtocolRange,
    files: Vec<PackFile>,
    #[serde(default)]
    season: Option<String>,
}

/// The protocol versions a pack works with, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ProtocolRange {
    pub min: u32,
    pub max: u32,
}

/// One file of a pack, pinned by its SHA-256 and size.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PackFile {
    /// A relative POSIX path, checked by [`path::check`].
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

/// The BLAKE3-256 of `bytes`, as 64 lowercase hex digits. A pack is named by this of its `pack.json`.
pub fn pack_hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Whether `p` is a path a resource pack may name: `blocks/tiles/<name>.png` (also
/// `<name>.height.png` and `<name>.glow.png`), `sounds/ambience/<name>.wav`, or `fonts/<name>.ttf`,
/// where `<name>` is 1 to 64 of `a-z`, `0-9` and `_` (a font's may also hold capitals and `-`, as
/// the base font's does). Anything else, shaders included, is refused.
pub fn resource_path_ok(p: &str) -> bool {
    legacy_resource_path_ok(p) || asset_path(p).is_some() && p.starts_with("look/")
}

/// The path a sideloadable resource file replaces under `assets/`: a legacy path names itself;
/// `look/tiles/x.png` is `blocks/tiles/x.png`, `look/ambience/x.wav` is `sounds/ambience/x.wav`
/// and `look/fonts/x.ttf` is `fonts/x.ttf`. `None` for anything else.
pub fn asset_path(p: &str) -> Option<String> {
    if legacy_resource_path_ok(p) {
        return Some(p.to_string());
    }
    let mapped = if let Some(r) = p.strip_prefix("look/tiles/") {
        format!("blocks/tiles/{r}")
    } else if let Some(r) = p.strip_prefix("look/ambience/") {
        format!("sounds/ambience/{r}")
    } else if let Some(r) = p.strip_prefix("look/fonts/") {
        format!("fonts/{r}")
    } else {
        return None;
    };
    legacy_resource_path_ok(&mapped).then_some(mapped)
}

/// The paths schema 1 resource packs name.
fn legacy_resource_path_ok(p: &str) -> bool {
    if let Some(rest) = p.strip_prefix("blocks/tiles/") {
        let Some(stem) = rest.strip_suffix(".png") else {
            return false;
        };
        let base = stem
            .strip_suffix(".height")
            .or_else(|| stem.strip_suffix(".glow"))
            .unwrap_or(stem);
        is_name(base)
    } else if let Some(rest) = p.strip_prefix("sounds/ambience/") {
        rest.strip_suffix(".wav").is_some_and(is_name)
    } else if let Some(rest) = p.strip_prefix("fonts/") {
        // fonts keep the names they ship with (`PressStart2P-Regular.ttf`)
        rest.strip_suffix(".ttf").is_some_and(|n| {
            (1..=64).contains(&n.len())
                && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
    } else {
        false
    }
}


/// Which kind of rules a schema 2 file falls under (ADR 0022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Changes the world's rules: the same copy everywhere, moderator approval, a world may
    /// require it.
    World,
    /// Changes only how things look: never required.
    Look(LookPart),
}

/// The folders under `look/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookPart {
    Tiles,
    Ambience,
    Fonts,
    Wardrobe,
    Emotes,
    Characters,
}

/// `look/wardrobe/items.json`, `look/characters/characters.json` and `look/emotes/emotes.json`.
pub const WARDROBE_JSON: &str = "look/wardrobe/items.json";
pub const CHARACTERS_JSON: &str = "look/characters/characters.json";
pub const EMOTES_JSON: &str = "look/emotes/emotes.json";
/// The small JSON files of look parts, at most this many bytes each.
pub const LOOK_JSON_MAX: u64 = 256 * 1024;

/// The part a schema 2 file belongs to, or `None` if no part may hold it. World parts are
/// `blocks.json`, `triggers.json`, and anything under `blocks/`, `props/` and `scripts/`
/// (`vox-format`'s unpack holds the files in them to content-packs.md); look parts are
/// `look/<folder>/<name>` with the names and extensions each folder allows.
pub fn part_of(p: &str) -> Option<Part> {
    if p == "blocks.json" || p == "triggers.json" {
        return Some(Part::World);
    }
    if ["blocks/", "props/", "scripts/"].iter().any(|d| p.starts_with(d)) {
        return Some(Part::World);
    }
    let rest = p.strip_prefix("look/")?;
    let (dir, file) = rest.split_once('/')?;
    // the file name of a look part is a plain name; no further folders
    if file.contains('/') {
        return None;
    }
    let ok = match dir {
        "tiles" => legacy_resource_path_ok(&format!("blocks/tiles/{file}")),
        "ambience" => legacy_resource_path_ok(&format!("sounds/ambience/{file}")),
        "fonts" => legacy_resource_path_ok(&format!("fonts/{file}")),
        "wardrobe" => file == "items.json" || file.strip_suffix(".glb").is_some_and(is_name),
        "characters" => file == "characters.json" || file.strip_suffix(".glb").is_some_and(is_name),
        "emotes" => file == "emotes.json" || file.strip_suffix(".glb").is_some_and(is_name),
        _ => false,
    };
    if !ok {
        return None;
    }
    let part = match dir {
        "tiles" => LookPart::Tiles,
        "ambience" => LookPart::Ambience,
        "fonts" => LookPart::Fonts,
        "wardrobe" => LookPart::Wardrobe,
        "emotes" => LookPart::Emotes,
        _ => LookPart::Characters,
    };
    Some(Part::Look(part))
}

/// The largest file a look part may be, by path (the manifest's size cap is applied as well).
pub fn look_file_max(p: &str) -> u64 {
    match part_of(p) {
        Some(Part::Look(LookPart::Tiles)) => 512 * 1024,
        Some(Part::Look(LookPart::Ambience)) => 8 * 1024 * 1024,
        Some(Part::Look(LookPart::Fonts)) => 2 * 1024 * 1024,
        Some(Part::Look(LookPart::Wardrobe)) if p.ends_with(".json") => LOOK_JSON_MAX,
        Some(Part::Look(LookPart::Emotes)) if p.ends_with(".json") => LOOK_JSON_MAX,
        Some(Part::Look(LookPart::Characters)) if p.ends_with(".json") => LOOK_JSON_MAX,
        Some(Part::Look(LookPart::Wardrobe)) => GlbRole::Wardrobe.limits().bytes as u64,
        Some(Part::Look(LookPart::Characters)) => GlbRole::Character.limits().bytes as u64,
        Some(Part::Look(LookPart::Emotes)) => GlbRole::Emote.limits().bytes as u64,
        _ => PACK_FILE_MAX,
    }
}

/// Sounds in ambience are at most this long, in seconds (read from the WAV header).
pub const AMBIENCE_SECONDS_MAX: f64 = 120.0;

/// A resource file's name: 1 to 64 of `a-z`, `0-9` and `_`. No dot, so no double extension.
fn is_name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A pack id: 3 to 32 of `a-z`, `0-9` and `-`, not starting or ending with `-`.
pub fn valid_pack_id(id: &str) -> bool {
    (3..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

/// A pack version: 1 to 32 of `A-Z`, `a-z`, `0-9`, `.`, `+` or `-`.
fn valid_version(v: &str) -> bool {
    (1..=32).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'))
}

/// A display name: 1 to 64 characters, none of them control characters.
fn valid_name(n: &str) -> bool {
    (1..=64).contains(&n.chars().count()) && !n.chars().any(char::is_control)
}

impl PackManifest {
    /// Check the size of `bytes`, hash them, then parse and check them. Returns the manifest and
    /// the pack's name (the BLAKE3 of `bytes`). The caller compares the name with the folder it
    /// was read from.
    pub fn parse(bytes: &[u8]) -> Result<(PackManifest, String), Error> {
        if bytes.len() > PACK_JSON_MAX {
            return Err(Error::Limit(format!(
                "pack.json is {} bytes, the limit is {PACK_JSON_MAX}",
                bytes.len()
            )));
        }
        let hash = pack_hash(bytes);
        let raw: RawManifest =
            serde_json::from_slice(bytes).map_err(|e| Error::Json(format!("pack.json: {e}")))?;
        let m = PackManifest::from_raw(raw)?;
        m.check()?;
        Ok((m, hash))
    }

    fn from_raw(r: RawManifest) -> Result<PackManifest, Error> {
        let kind = match (r.schema, r.kind) {
            (1, Some(k)) => k,
            (1, None) => return Err(Error::Invalid("pack.json (schema 1) needs a kind".into())),
            (2, Some(_)) => {
                return Err(Error::Invalid(
                    "pack.json (schema 2) has no kind; the folders say what a file is".into(),
                ));
            }
            (2, None) => {
                if r.files.iter().any(|f| part_of(&f.path) == Some(Part::World)) {
                    PackKind::Content
                } else {
                    PackKind::Resource
                }
            }
            (n, _) => {
                return Err(Error::Invalid(format!(
                    "this pack.json has schema {n}; this version reads 1 and {SCHEMA_MAX}. Update the game or the launcher"
                )));
            }
        };
        if r.schema == 1 && r.season.is_some() {
            return Err(Error::Invalid("season needs schema 2".into()));
        }
        Ok(PackManifest {
            schema: r.schema,
            id: r.id,
            version: r.version,
            kind,
            name: r.name,
            protocol: r.protocol,
            files: r.files,
            season: r.season,
        })
    }

    /// Whether the pack has a file of the world parts (schema 2), or is a content pack (schema 1).
    /// A world may require a pack only if this is true.
    pub fn has_world_parts(&self) -> bool {
        if self.schema == 1 {
            self.kind == PackKind::Content
        } else {
            self.files.iter().any(|f| part_of(&f.path) == Some(Part::World))
        }
    }

    /// Whether the pack has any look part (schema 2), or is a resource pack (schema 1).
    pub fn has_look_parts(&self) -> bool {
        if self.schema == 1 {
            self.kind == PackKind::Resource
        } else {
            self.files.iter().any(|f| matches!(part_of(&f.path), Some(Part::Look(_))))
        }
    }

    /// Whether a local zip of this pack may be put in place without the directory's approval
    /// (ADR 0022 decision 1): only tiles, ambience and fonts. A schema 1 resource pack always
    /// could.
    pub fn sideloadable(&self) -> bool {
        if self.schema == 1 {
            return self.kind == PackKind::Resource;
        }
        self.files.iter().all(|f| {
            matches!(
                part_of(&f.path),
                Some(Part::Look(LookPart::Tiles | LookPart::Ambience | LookPart::Fonts))
            )
        })
    }

    /// Whether the pack works with wire protocol `protocol`.
    pub fn supports(&self, protocol: u32) -> bool {
        (self.protocol.min..=self.protocol.max).contains(&protocol)
    }

    fn check(&self) -> Result<(), Error> {
        if !valid_pack_id(&self.id) {
            return Err(Error::Invalid(format!(
                "id {:?} is not 3 to 32 of a-z, 0-9 and -, not starting or ending with -",
                self.id
            )));
        }
        if !valid_version(&self.version) {
            return Err(Error::Invalid(format!(
                "version {:?} is not 1 to 32 of A-Z, a-z, 0-9, . + or -",
                self.version
            )));
        }
        if !valid_name(&self.name) {
            return Err(Error::Invalid(
                "name is not 1 to 64 characters without control characters".into(),
            ));
        }
        if self.protocol.min > self.protocol.max {
            return Err(Error::Invalid(format!(
                "protocol min {} is more than max {}",
                self.protocol.min, self.protocol.max
            )));
        }
        if self.files.len() > PACK_FILES_MAX {
            return Err(Error::Limit(format!(
                "pack lists {} files, the limit is {PACK_FILES_MAX}",
                self.files.len()
            )));
        }
        let mut total: u64 = 0;
        for f in &self.files {
            path::check(&f.path)?;
            if f.path == PACK_JSON {
                return Err(Error::Invalid(format!("{PACK_JSON} cannot list itself")));
            }
            if self.schema == 1 && self.kind == PackKind::Resource && !legacy_resource_path_ok(&f.path) {
                return Err(Error::Invalid(format!(
                    "{:?} is not a path a resource pack may name (textures, ambience and fonts only)",
                    f.path
                )));
            }
            if self.schema == 1 && f.path.starts_with("look/") {
                return Err(Error::Invalid(format!(
                    "{:?}: look parts need schema 2",
                    f.path
                )));
            }
            if self.schema == 2 && part_of(&f.path).is_none() {
                return Err(Error::Invalid(format!(
                    "{:?} is not a world part (blocks.json, blocks/, props/, scripts/, triggers.json) or a look part (look/tiles, ambience, fonts, wardrobe, emotes, characters)",
                    f.path
                )));
            }
            if !crate::is_hash(&f.sha256) {
                return Err(Error::Invalid(format!(
                    "file {:?}: sha256 is not 64 lowercase hex digits",
                    f.path
                )));
            }
            if f.size > PACK_FILE_MAX {
                return Err(Error::Limit(format!(
                    "file {:?} is {} bytes, the limit is {PACK_FILE_MAX}",
                    f.path, f.size
                )));
            }
            total = total
                .checked_add(f.size)
                .ok_or_else(|| Error::Limit("the pack's total size overflows".into()))?;
            if total > PACK_TOTAL_MAX {
                return Err(Error::Limit(format!(
                    "the pack is over {PACK_TOTAL_MAX} bytes in total"
                )));
            }
        }
        path::check_set(self.files.iter().map(|f| f.path.as_str()))?;
        Ok(())
    }
}

/// Check an unpacked pack folder against its manifest. The folder must hold `pack.json` and
/// exactly the listed files: no other file, no other folder, and no links anywhere. Each listed
/// file must have the size and SHA-256 that the manifest pins. In a resource pack, each block tile
/// must also be a PNG of [`TILE_SIZE`] by [`TILE_SIZE`] pixels; its header is read, not decoded.
///
/// `pack.json` itself is not re-read here: the caller reads it, parses it with
/// [`PackManifest::parse`] and matches the pack's name to the folder.
pub fn check_dir(dir: &Path, m: &PackManifest) -> Result<(), Error> {
    let listed: HashSet<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
    // The folders above each listed path are the only folders a pack may have.
    let mut folders = HashSet::new();
    for p in m.files.iter().map(|f| f.path.as_str()) {
        folders.extend(p.match_indices('/').map(|(i, _)| &p[..i]));
    }
    let mut found = HashSet::new();
    walk(dir, "", &folders, &mut found)?;

    if !found.contains(PACK_JSON) {
        return Err(Error::Invalid(format!("{PACK_JSON} is missing")));
    }
    if let Some(extra) = found
        .iter()
        .find(|n| n.as_str() != PACK_JSON && !listed.contains(n.as_str()))
    {
        return Err(Error::Invalid(format!(
            "{extra:?} is not listed in pack.json"
        )));
    }
    for f in &m.files {
        if !found.contains(f.path.as_str()) {
            return Err(Error::Invalid(format!(
                "{:?} is listed in pack.json but missing",
                f.path
            )));
        }
        check_file(&dir.join(&f.path), f, m)?;
    }
    if m.schema == 2 {
        check_look_json(dir, m)?;
    }
    Ok(())
}

/// Walk `dir` without following links. Every regular file goes into `found` by its path with
/// `/` between components. A link, a folder no listed path lies under, or anything that is not a
/// file or folder is refused.
fn walk(
    dir: &Path,
    rel: &str,
    folders: &HashSet<&str>,
    found: &mut HashSet<String>,
) -> Result<(), Error> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            return Err(Error::Invalid(format!("a name in {rel:?} is not UTF-8")));
        };
        let p = if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        };
        // `file_type` does not follow links, so a link shows up here as a link.
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(Error::Invalid(format!(
                "{p:?} is a link; a pack cannot contain links"
            )));
        }
        if kind.is_dir() {
            if !folders.contains(p.as_str()) {
                return Err(Error::Invalid(format!(
                    "folder {p:?} is not listed in pack.json"
                )));
            }
            walk(&entry.path(), &p, folders, found)?;
        } else if kind.is_file() {
            found.insert(p);
            // a folder stuffed with files is refused before it costs memory
            if found.len() > PACK_FILES_MAX + 1 {
                return Err(Error::Limit("the pack folder holds too many files".into()));
            }
        } else {
            return Err(Error::Invalid(format!("{p:?} is not a file or a folder")));
        }
    }
    Ok(())
}

/// One listed file: a regular file of the pinned size, with the pinned hash, and a tile's
/// PNG header for a resource pack.
fn check_file(full: &Path, f: &PackFile, m: &PackManifest) -> Result<(), Error> {
    let meta = fs::symlink_metadata(full)?;
    if !meta.is_file() {
        return Err(Error::Invalid(format!(
            "{:?} is not a regular file",
            f.path
        )));
    }
    if meta.len() != f.size {
        return Err(Error::Invalid(format!(
            "{:?} is {} bytes, pack.json says {}",
            f.path,
            meta.len(),
            f.size
        )));
    }
    let bytes = fs::read(full)?;
    if sha256_hex(&bytes) != f.sha256 {
        return Err(Error::Invalid(format!(
            "{:?} does not match its sha256 in pack.json",
            f.path
        )));
    }
    let tile = if m.schema == 1 {
        m.kind == PackKind::Resource && f.path.starts_with("blocks/tiles/")
    } else {
        f.path.starts_with("look/tiles/")
    };
    if tile {
        check_tile(&bytes, &f.path)?;
    }
    if m.schema == 2 {
        if let Some(Part::Look(lp)) = part_of(&f.path) {
            if f.size > look_file_max(&f.path) {
                return Err(Error::Limit(format!(
                    "{:?} is {} bytes, the limit for it is {}",
                    f.path,
                    f.size,
                    look_file_max(&f.path)
                )));
            }
            let role = match lp {
                LookPart::Wardrobe => Some(GlbRole::Wardrobe),
                LookPart::Characters => Some(GlbRole::Character),
                LookPart::Emotes => Some(GlbRole::Emote),
                _ => None,
            };
            if let (Some(role), true) = (role, f.path.ends_with(".glb")) {
                look::check_glb(&bytes, role).map_err(|e| Error::Invalid(format!("{:?}: {e}", f.path)))?;
            }
            if lp == LookPart::Ambience {
                check_wav_length(&bytes, &f.path)?;
            }
        }
    }
    Ok(())
}

/// A RIFF/WAVE file's length in seconds from its header (`fmt ` and `data` chunk sizes), at most
/// [`AMBIENCE_SECONDS_MAX`]. The samples are not decoded here; the game's hardened reader does
/// that when it plays the file.
fn check_wav_length(b: &[u8], path: &str) -> Result<(), Error> {
    let bad = || Error::Invalid(format!("{path:?} is not a WAV file"));
    if b.get(..4) != Some(b"RIFF") || b.get(8..12) != Some(b"WAVE") {
        return Err(bad());
    }
    let (mut rate_bytes, mut data) = (0u64, None);
    let mut at = 12usize;
    while let Some(h) = b.get(at..at + 8) {
        let len = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as u64;
        match &h[..4] {
            b"fmt " => {
                let f = b.get(at + 8..at + 8 + 16).ok_or_else(bad)?;
                rate_bytes = u64::from(u32::from_le_bytes([f[8], f[9], f[10], f[11]]));
            }
            b"data" => data = Some(len),
            _ => {}
        }
        at = at.saturating_add(8).saturating_add(len as usize).saturating_add(len as usize & 1);
    }
    let (Some(data), true) = (data, rate_bytes > 0) else {
        return Err(bad());
    };
    if data as f64 / rate_bytes as f64 > AMBIENCE_SECONDS_MAX {
        return Err(Error::Limit(format!("{path:?} is longer than {AMBIENCE_SECONDS_MAX} s")));
    }
    Ok(())
}

/// The three JSON files of look parts, read and checked, and every file they point at listed in
/// the pack. A GLB the pack carries but no JSON file names is refused: it could never be reached.
fn check_look_json(dir: &Path, m: &PackManifest) -> Result<(), Error> {
    let listed: HashSet<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
    let read = |p: &str| -> Result<Option<Vec<u8>>, Error> {
        if !listed.contains(p) {
            return Ok(None);
        }
        Ok(Some(fs::read(dir.join(p))?))
    };
    let mut named: HashSet<String> = HashSet::new();
    if let Some(b) = read(WARDROBE_JSON)? {
        for i in look::parse_wardrobe(&b)? {
            named.insert(i.file);
        }
    }
    if let Some(b) = read(CHARACTERS_JSON)? {
        for c in look::parse_characters(&b)? {
            named.insert(c.file);
        }
    }
    if let Some(b) = read(EMOTES_JSON)? {
        for e in look::parse_emotes(&b)? {
            named.insert(e.file);
        }
    }
    for n in &named {
        if !listed.contains(n.as_str()) {
            return Err(Error::Invalid(format!("{n:?} is named by a look file but is not in the pack")));
        }
    }
    for f in &m.files {
        if f.path.ends_with(".glb") && !named.contains(&f.path) {
            return Err(Error::Invalid(format!("{:?} is in the pack but no look file names it", f.path)));
        }
    }
    Ok(())
}

/// The PNG signature, then the IHDR chunk's type, then its width and height as big-endian u32s.
/// Those are the first 24 bytes; nothing past them is read, so the picture is not decoded.
fn check_tile(bytes: &[u8], path: &str) -> Result<(), Error> {
    let Some(head) = bytes.get(..24) else {
        return Err(Error::Invalid(format!(
            "{path:?} is not a PNG (shorter than a PNG header)"
        )));
    };
    if head[..8] != PNG_SIGNATURE || head[8..12] != 13u32.to_be_bytes() || head[12..16] != *b"IHDR" {
        return Err(Error::Invalid(format!("{path:?} is not a PNG")));
    }
    let w = u32::from_be_bytes([head[16], head[17], head[18], head[19]]);
    let h = u32::from_be_bytes([head[20], head[21], head[22], head[23]]);
    if w != TILE_SIZE || h != TILE_SIZE {
        return Err(Error::Invalid(format!(
            "{path:?} is {w}x{h} pixels, a tile must be {TILE_SIZE}x{TILE_SIZE}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::TempDir;

    const SHA: &str = "cd00000000000000000000000000000000000000000000000000000000000002";

    /// A resource pack's `pack.json` text, `files` given as (path, sha256, size).
    fn json<S: AsRef<str>, H: AsRef<str>>(files: &[(S, H, u64)]) -> String {
        let list: Vec<String> = files
            .iter()
            .map(|(p, sha, size)| {
                format!(
                    r#"{{ "path": "{}", "sha256": "{}", "size": {size} }}"#,
                    p.as_ref(),
                    sha.as_ref()
                )
            })
            .collect();
        format!(
            r#"{{ "schema": 1, "id": "cosy-tiles", "version": "1.0.0", "kind": "resource", "name": "Cosy tiles", "protocol": {{ "min": 14, "max": 14 }}, "files": [{}] }}"#,
            list.join(", ")
        )
    }

    /// The same pack as a content pack.
    fn content(text: &str) -> String {
        text.replace(r#""kind": "resource""#, r#""kind": "content""#)
    }

    fn parse_text(text: &str) -> Result<(PackManifest, String), Error> {
        PackManifest::parse(text.as_bytes())
    }

    /// A tiny PNG: the signature and the IHDR chunk, which is all the check reads.
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut v = PNG_SIGNATURE.to_vec();
        v.extend_from_slice(&13u32.to_be_bytes());
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&w.to_be_bytes());
        v.extend_from_slice(&h.to_be_bytes());
        v.extend_from_slice(&[8, 6, 0, 0, 0]);
        v
    }

    /// A pack folder with `files` written under a fresh temp dir, and its manifest. `kind` is
    /// "resource" or "content".
    fn make_pack(kind: &str, files: &[(&str, Vec<u8>)]) -> (TempDir, PackManifest) {
        let tmp = TempDir::new("pack");
        let list: Vec<(&str, String, u64)> = files
            .iter()
            .map(|(p, b)| (*p, sha256_hex(b), b.len() as u64))
            .collect();
        let text = json(&list).replace(r#""kind": "resource""#, &format!(r#""kind": "{kind}""#));
        let (m, _) = parse_text(&text).unwrap();
        fs::write(tmp.0.join(PACK_JSON), text.as_bytes()).unwrap();
        for (p, b) in files {
            let full = tmp.0.join(p);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, b).unwrap();
        }
        (tmp, m)
    }

    fn tiles_and_sounds() -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("blocks/tiles/grass_top.png", png(128, 128)),
            ("blocks/tiles/grass_top.height.png", png(128, 128)),
            ("sounds/ambience/rain.wav", b"RIFF....WAVEfmt ".to_vec()),
            ("fonts/ui.ttf", b"font bytes".to_vec()),
        ]
    }

    fn is_invalid(r: Result<(), Error>) -> bool {
        matches!(r, Err(Error::Invalid(_)))
    }

    #[test]
    fn good_resource_manifest_parses_and_hash_is_stable() {
        let bytes = json(&[
            ("blocks/tiles/grass_top.png", SHA, 1234),
            ("fonts/ui.ttf", SHA, 10),
        ])
        .into_bytes();
        let (m, hash) = PackManifest::parse(&bytes).unwrap();
        assert_eq!(m.id, "cosy-tiles");
        assert_eq!(m.kind, PackKind::Resource);
        assert_eq!(m.files.len(), 2);
        assert!(m.supports(14));
        assert!(!m.supports(13) && !m.supports(15));
        assert!(crate::is_hash(&hash));
        assert_eq!(hash, blake3::hash(&bytes).to_hex().to_string());
        assert_eq!(hash, pack_hash(&bytes));
        let (_, again) = PackManifest::parse(&bytes).unwrap();
        assert_eq!(hash, again);
        let mut other = bytes.clone();
        other.push(b' ');
        assert_ne!(pack_hash(&other), hash);
    }

    #[test]
    fn content_pack_takes_any_checked_path() {
        let bytes = content(&json(&[
            ("data/blocks.json", SHA, 1),
            ("shaders/block.wesl", SHA, 1),
        ]))
        .into_bytes();
        let (m, _) = PackManifest::parse(&bytes).unwrap();
        assert_eq!(m.kind, PackKind::Content);
    }

    #[test]
    fn bad_ids_refused() {
        let long = "a".repeat(33);
        for id in ["Cosy", "cosy_tiles", "-cosy", "cosy-", "ab", long.as_str()] {
            let text = json(&[("fonts/ui.ttf", SHA, 1)]).replace("cosy-tiles", id);
            assert!(
                matches!(parse_text(&text), Err(Error::Invalid(_))),
                "should refuse id {id:?}"
            );
        }
        let ok = json(&[("fonts/ui.ttf", SHA, 1)]).replace("cosy-tiles", &"a".repeat(32));
        assert!(parse_text(&ok).is_ok());
    }

    #[test]
    fn bad_versions_refused() {
        let long = "1".repeat(33);
        for v in ["", "1.0.0 beta", "1/0", "1:0", long.as_str()] {
            let text = json(&[("fonts/ui.ttf", SHA, 1)])
                .replace(r#""version": "1.0.0""#, &format!(r#""version": "{v}""#));
            assert!(
                matches!(parse_text(&text), Err(Error::Invalid(_))),
                "should refuse version {v:?}"
            );
        }
        let text = json(&[("fonts/ui.ttf", SHA, 1)])
            .replace(r#""version": "1.0.0""#, r#""version": "2.0.0-rc.1+b7""#);
        assert!(parse_text(&text).is_ok());
    }

    #[test]
    fn bad_kind_refused() {
        let text =
            json(&[("fonts/ui.ttf", SHA, 1)]).replace(r#""kind": "resource""#, r#""kind": "mod""#);
        assert!(matches!(parse_text(&text), Err(Error::Json(_))));
    }

    #[test]
    fn min_above_max_refused() {
        let text = json(&[("fonts/ui.ttf", SHA, 1)])
            .replace(r#""min": 14, "max": 14"#, r#""min": 15, "max": 14"#);
        assert!(is_invalid(parse_text(&text).map(|_| ())));
    }

    #[test]
    fn names_refused() {
        let long = "n".repeat(65);
        for name in ["", "a\\u0007b", "a\\u000ab", long.as_str()] {
            let text = json(&[("fonts/ui.ttf", SHA, 1)])
                .replace(r#""name": "Cosy tiles""#, &format!(r#""name": "{name}""#));
            assert!(parse_text(&text).is_err(), "should refuse name {name:?}");
        }
        let text = json(&[("fonts/ui.ttf", SHA, 1)]).replace(
            r#""name": "Cosy tiles""#,
            &format!(r#""name": "{}""#, "ñ".repeat(64)),
        );
        assert!(parse_text(&text).is_ok());
    }

    #[test]
    fn the_base_font_can_be_replaced() {
        assert!(resource_path_ok("fonts/PressStart2P-Regular.ttf"));
        assert!(!resource_path_ok("fonts/Press Start.ttf"));
    }

    #[test]
    fn resource_paths_outside_the_allow_list_refused() {
        for p in [
            "data/blocks.json",
            "blocks/tiles/sub/a.png",
            "blocks/tiles/Grass.png",
            "blocks/tiles/grass.jpg",
            "blocks/tiles/.png",
            "blocks/tiles/grass.height.height.png",
            "fonts/ui.otf",
            "sounds/ambience/rain.mp3",
            "sounds/rain.wav",
            "shaders/block.wesl",
            "assets/shaders/block_vertex.wesl",
            "shaders/far_march.wgsl",
            "pack.json",
        ] {
            let text = json(&[(p, SHA, 1)]);
            assert!(
                is_invalid(parse_text(&text).map(|_| ())),
                "should refuse {p:?}"
            );
        }
        for p in [
            "blocks/tiles/grass_top.png",
            "blocks/tiles/grass_top.height.png",
            "blocks/tiles/grass_top.glow.png",
            "sounds/ambience/rain_2.wav",
            "fonts/ui_2.ttf",
        ] {
            let text = json(&[(p, SHA, 1)]);
            assert!(parse_text(&text).is_ok(), "should accept {p:?}");
        }
    }

    #[test]
    fn bad_path_and_duplicate_paths_refused() {
        let text = json(&[("../x", SHA, 1)]);
        assert!(parse_text(&text).is_err());
        let text = content(&json(&[
            ("data/Blocks.json", SHA, 1),
            ("data/blocks.json", SHA, 1),
        ]));
        assert!(is_invalid(parse_text(&text).map(|_| ())));
    }

    #[test]
    fn bad_hash_and_size_refused() {
        let text = json(&[("fonts/ui.ttf", "XYZ", 1)]);
        assert!(is_invalid(parse_text(&text).map(|_| ())));
        let text = json(&[("fonts/ui.ttf", SHA, PACK_FILE_MAX + 1)]);
        assert!(matches!(parse_text(&text), Err(Error::Limit(_))));
    }

    #[test]
    fn too_many_files_refused() {
        let names: Vec<String> = (0..=PACK_FILES_MAX).map(|i| format!("f{i}")).collect();
        let files: Vec<(&str, &str, u64)> = names.iter().map(|n| (n.as_str(), SHA, 1)).collect();
        let text = content(&json(&files));
        assert!(matches!(parse_text(&text), Err(Error::Limit(_))));
        let text = content(&json(&files[..PACK_FILES_MAX]));
        assert!(parse_text(&text).is_ok());
    }

    #[test]
    fn total_over_limit_refused() {
        let names: Vec<String> = (0..17).map(|i| format!("blocks/tiles/t{i}.png")).collect();
        let files: Vec<(&str, &str, u64)> = names
            .iter()
            .map(|n| (n.as_str(), SHA, PACK_FILE_MAX))
            .collect();
        // 17 files of 16 MiB is 272 MiB; 16 of them is exactly the limit.
        assert!(matches!(parse_text(&json(&files)), Err(Error::Limit(_))));
        assert!(parse_text(&json(&files[..16])).is_ok());
    }

    #[test]
    fn oversize_pack_json_refused() {
        let bytes = vec![b' '; PACK_JSON_MAX + 1];
        assert!(matches!(PackManifest::parse(&bytes), Err(Error::Limit(_))));
        assert!(matches!(
            PackManifest::parse(b"not json"),
            Err(Error::Json(_))
        ));
    }

    #[test]
    fn check_dir_accepts_the_pack() {
        let (tmp, m) = make_pack("resource", &tiles_and_sounds());
        check_dir(&tmp.0, &m).unwrap();
    }

    #[test]
    fn check_dir_accepts_content_pack_with_any_path() {
        let (tmp, m) = make_pack(
            "content",
            &[
                ("data/blocks.json", b"[]".to_vec()),
                ("shaders/x.wesl", b"x".to_vec()),
            ],
        );
        check_dir(&tmp.0, &m).unwrap();
    }

    #[test]
    fn extra_file_and_folder_refused() {
        let (tmp, m) = make_pack("resource", &tiles_and_sounds());
        fs::write(tmp.0.join("blocks/tiles/extra.png"), png(128, 128)).unwrap();
        assert!(is_invalid(check_dir(&tmp.0, &m)));
        fs::remove_file(tmp.0.join("blocks/tiles/extra.png")).unwrap();
        check_dir(&tmp.0, &m).unwrap();

        fs::create_dir_all(tmp.0.join("data")).unwrap();
        assert!(is_invalid(check_dir(&tmp.0, &m)));
    }

    #[test]
    fn missing_file_refused() {
        let (tmp, m) = make_pack("resource", &tiles_and_sounds());
        fs::remove_file(tmp.0.join("fonts/ui.ttf")).unwrap();
        assert!(is_invalid(check_dir(&tmp.0, &m)));
        fs::remove_file(tmp.0.join(PACK_JSON)).unwrap();
        assert!(is_invalid(check_dir(&tmp.0, &m)));
    }

    #[test]
    fn changed_byte_and_size_refused() {
        let (tmp, m) = make_pack("resource", &tiles_and_sounds());
        fs::write(tmp.0.join("fonts/ui.ttf"), b"font bytez").unwrap();
        assert!(is_invalid(check_dir(&tmp.0, &m)));
        fs::write(tmp.0.join("fonts/ui.ttf"), b"font bytes, longer").unwrap();
        assert!(is_invalid(check_dir(&tmp.0, &m)));
    }

    #[test]
    fn tile_of_wrong_size_refused() {
        let mut files = tiles_and_sounds();
        files.push(("blocks/tiles/small.png", png(64, 64)));
        let (tmp, m) = make_pack("resource", &files);
        assert!(is_invalid(check_dir(&tmp.0, &m)));
    }

    #[test]
    fn non_png_tile_refused() {
        let mut files = tiles_and_sounds();
        files.push((
            "blocks/tiles/rock.png",
            b"this is text, not a picture".to_vec(),
        ));
        let (tmp, m) = make_pack("resource", &files);
        assert!(is_invalid(check_dir(&tmp.0, &m)));

        let mut files = tiles_and_sounds();
        files.push(("blocks/tiles/tiny.png", b"PNG".to_vec()));
        let (tmp, m) = make_pack("resource", &files);
        assert!(is_invalid(check_dir(&tmp.0, &m)));
    }

    #[test]
    fn tile_check_is_for_resource_packs_only_for_tiles() {
        // A content pack's files are not read as tiles, so a text file under a tile name passes.
        let (tmp, m) = make_pack(
            "content",
            &[(
                "blocks/tiles/rock.png",
                b"this is text, not a picture".to_vec(),
            )],
        );
        check_dir(&tmp.0, &m).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_refused() {
        use std::os::unix::fs::symlink;

        // A listed file that is a link to a real file of the same content.
        let (tmp, m) = make_pack("resource", &tiles_and_sounds());
        let outside = TempDir::new("outside");
        fs::write(outside.0.join("ui.ttf"), b"font bytes").unwrap();
        fs::remove_file(tmp.0.join("fonts/ui.ttf")).unwrap();
        symlink(outside.0.join("ui.ttf"), tmp.0.join("fonts/ui.ttf")).unwrap();
        assert!(is_invalid(check_dir(&tmp.0, &m)));

        // A folder that is a link to another folder.
        let (tmp, m) = make_pack("resource", &tiles_and_sounds());
        let outside = TempDir::new("outside-dir");
        fs::write(outside.0.join("ui.ttf"), b"font bytes").unwrap();
        fs::remove_dir_all(tmp.0.join("fonts")).unwrap();
        symlink(&outside.0, tmp.0.join("fonts")).unwrap();
        assert!(is_invalid(check_dir(&tmp.0, &m)));
    }

    // ---- schema 2 (ADR 0022) ----

    fn v2(files: &[(&str, String, u64)]) -> String {
        let list: Vec<String> = files
            .iter()
            .map(|(p, sha, size)| format!(r#"{{ "path": "{p}", "sha256": "{sha}", "size": {size} }}"#))
            .collect();
        format!(
            r#"{{ "schema": 2, "id": "vox-christmas", "version": "1.0.0", "name": "Christmas", "season": "christmas", "protocol": {{ "min": 18, "max": 18 }}, "files": [{}] }}"#,
            list.join(", ")
        )
    }

    #[test]
    fn schema_2_has_no_kind_and_the_folder_decides() {
        let look = v2(&[("look/wardrobe/items.json", SHA.into(), 10), ("look/wardrobe/santa.glb", SHA.into(), 10)]);
        let (m, _) = parse_text(&look).unwrap();
        assert_eq!(m.schema, 2);
        assert!(m.has_look_parts() && !m.has_world_parts());
        assert_eq!(m.kind, PackKind::Resource);
        assert_eq!(m.season.as_deref(), Some("christmas"));
        assert!(!m.sideloadable(), "worn items need the directory");

        let mixed = v2(&[("look/wardrobe/items.json", SHA.into(), 10), ("props/catalogue.json", SHA.into(), 10)]);
        let (m, _) = parse_text(&mixed).unwrap();
        assert!(m.has_look_parts() && m.has_world_parts());
        assert_eq!(m.kind, PackKind::Content);

        let tiles = v2(&[("look/tiles/grass_top.png", SHA.into(), 10), ("look/fonts/ui.ttf", SHA.into(), 10)]);
        assert!(parse_text(&tiles).unwrap().0.sideloadable());
    }

    #[test]
    fn schema_2_refuses_a_kind_unknown_folders_and_look_in_schema_1() {
        let with_kind = v2(&[("look/fonts/ui.ttf", SHA.into(), 1)]).replace(r#""id""#, r#""kind": "resource", "id""#);
        assert!(is_invalid(parse_text(&with_kind).map(|_| ())));
        for p in ["shaders/x.wesl", "look/shaders/x.wgsl", "look/tiles/sub/x.png", "look/wardrobe/x.png", "look/wardrobe/Items.json", "data/x.json", "look/emotes/x.glb.exe"] {
            assert!(is_invalid(parse_text(&v2(&[(p, SHA.into(), 1)])).map(|_| ())), "{p}");
        }
        let v1 = content(&json(&[("look/fonts/ui.ttf", SHA, 1)]));
        assert!(is_invalid(parse_text(&v1).map(|_| ())));
        // a schema 1 resource pack cannot name look paths either
        assert!(is_invalid(parse_text(&json(&[("look/fonts/ui.ttf", SHA, 1)])).map(|_| ())));
        // a schema 1 file has no season
        let s = json(&[("fonts/ui.ttf", SHA, 1)]).replace(r#""name""#, r#""season": "x", "name""#);
        assert!(is_invalid(parse_text(&s).map(|_| ())));
    }

    #[test]
    fn an_old_reader_message_names_the_schema() {
        let text = v2(&[("look/fonts/ui.ttf", SHA.into(), 1)]).replace(r#""schema": 2"#, r#""schema": 3"#);
        let e = parse_text(&text).unwrap_err().to_string();
        assert!(e.contains("schema 3") && e.contains("Update"), "{e}");
    }

    #[test]
    fn asset_paths_map_look_folders_to_assets() {
        assert_eq!(asset_path("look/tiles/grass_top.png").as_deref(), Some("blocks/tiles/grass_top.png"));
        assert_eq!(asset_path("look/ambience/rain.wav").as_deref(), Some("sounds/ambience/rain.wav"));
        assert_eq!(asset_path("look/fonts/UI-Bold.ttf").as_deref(), Some("fonts/UI-Bold.ttf"));
        assert_eq!(asset_path("fonts/ui.ttf").as_deref(), Some("fonts/ui.ttf"));
        assert_eq!(asset_path("look/wardrobe/items.json"), None);
        assert!(resource_path_ok("look/tiles/a.png") && !resource_path_ok("look/emotes/a.glb"));
    }

    /// A look pack on disk: an items file, a good hat, and what the test adds.
    fn look_pack(extra: &[(&str, Vec<u8>)], items: &str) -> Result<(), Error> {
        let hat = crate::look::tests::hat_glb();
        let mut files: Vec<(&str, Vec<u8>)> = vec![
            ("look/wardrobe/items.json", items.as_bytes().to_vec()),
            ("look/wardrobe/santa.glb", hat),
        ];
        files.extend(extra.iter().map(|(p, b)| (*p, b.clone())));
        let tmp = TempDir::new("pack2");
        let list: Vec<(&str, String, u64)> = files.iter().map(|(p, b)| (*p, sha256_hex(b), b.len() as u64)).collect();
        let text = v2(&list);
        let (m, _) = parse_text(&text)?;
        fs::write(tmp.0.join(PACK_JSON), text.as_bytes()).unwrap();
        for (p, b) in &files {
            let full = tmp.0.join(p);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, b).unwrap();
        }
        check_dir(&tmp.0, &m)
    }

    const ITEMS: &str = r#"{"items":[{"id":"santa","label":"a santa hat","slot":"hat","file":"look/wardrobe/santa.glb","parent":"Head","offset":[0,0.6,0]}]}"#;

    #[test]
    fn a_look_pack_folder_checks_its_glbs_and_files() {
        look_pack(&[], ITEMS).unwrap();
        // an item names a file the pack lacks
        assert!(look_pack(&[], &ITEMS.replace("santa.glb", "missing.glb")).is_err());
        // a GLB nobody names
        assert!(look_pack(&[("look/wardrobe/extra.glb", crate::look::tests::hat_glb())], ITEMS).is_err());
        // a broken GLB
        let tmp_items = ITEMS.replace("santa.glb", "bad.glb");
        assert!(look_pack(&[("look/wardrobe/bad.glb", b"nope".to_vec())], &tmp_items.replace(r#""id":"santa""#, r#""id":"bad""#)).is_err());
    }
}
