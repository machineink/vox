//! Resource packs kept on this machine: `<data>/packs/<blake3>/`, one folder per pack.
//!
//! A pack is added from a zip the player picks. The zip is read to memory (at most 16 MiB) and
//! unpacked by `vox_format::pack::unpack_kind` as a resource pack: only block tiles, ambience
//! sounds and fonts, each pinned by `pack.json`, nothing that runs. The folder is the record of
//! what is installed; there is no list file to drift from it. A folder that is not a pack named
//! by its own hash is ignored.
//!
//! The game's own default packs (`data/packs/*.signed`, signed by the official key) are listed
//! too, as built-in packs: they come with the game, are always on and cannot be removed. They are
//! read from the game's folder by [`builtin`], never copied here.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use vox_core::signed_pack;
use vox_dist::pack::{PackKind, PackManifest};
use vox_format::pack::{ZIP_MAX, unpack_kind};

/// The folder that holds the installed packs.
pub fn packs_dir(root: &Path) -> PathBuf {
    root.join("packs")
}

/// What the page shows of an installed pack.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct PackInfo {
    pub hash: String,
    pub id: String,
    pub version: String,
    pub name: String,
    /// The wire protocols the pack works with. The page compares them with the game's.
    pub protocol_min: u32,
    pub protocol_max: u32,
    /// A default pack the game ships with (see [`builtin`]): always on, and not removable.
    pub builtin: bool,
}

/// 64 lowercase hex digits: a pack's folder name.
pub fn valid_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Reads the pack in `dir`, which must be named `hash`: `pack.json` must parse, be a resource
/// pack and hash to the folder's name. `None` for anything else.
fn read_info(dir: &Path, hash: &str) -> Option<PackInfo> {
    let file = fs::File::open(dir.join("pack.json")).ok()?;
    let mut bytes = Vec::new();
    // one byte past the limit, so `parse` refuses a file that is too long
    file.take(vox_dist::pack::PACK_JSON_MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let (m, found) = PackManifest::parse(&bytes).ok()?;
    if found != hash || m.kind != PackKind::Resource {
        return None;
    }
    Some(PackInfo {
        hash: hash.to_string(),
        id: m.id,
        version: m.version,
        name: m.name,
        protocol_min: m.protocol.min,
        protocol_max: m.protocol.max,
        builtin: false,
    })
}

/// How many `.signed` files the game's packs folder may hold and still be read. The game ships two.
const BUILTIN_FILES_MAX: usize = 8;

/// The largest signed file: the body cap plus the Ed25519 signature (64 bytes), as `verify` allows.
const SIGNED_FILE_MAX: u64 = signed_pack::MAX_BODY_BYTES as u64 + 64;

/// What a default pack is called on the page: the two the game ships have names of their own.
fn builtin_name(name: &str) -> String {
    match name {
        "vox" => "Vox (default)".to_string(),
        "vox-textures" => "Default textures".to_string(),
        other => other.to_string(),
    }
}

/// The default packs in `game_dir/data/packs/`, the official ones: each file is read (at most
/// [`SIGNED_FILE_MAX`] bytes), verified with the official key, and listed by its pack name. A file
/// that does not verify is skipped and logged. A missing folder is an empty list.
pub fn builtin(game_dir: &Path, log: &dyn Fn(&str)) -> Vec<PackInfo> {
    builtin_with(game_dir, |k| *k == signed_pack::official_key(), log)
}

/// [`builtin`] with the trusted keys given: the tests sign their packs with a key of their own.
fn builtin_with(game_dir: &Path, trusted: impl Fn(&[u8; 32]) -> bool, log: &dyn Fn(&str)) -> Vec<PackInfo> {
    let Ok(entries) = fs::read_dir(game_dir.join("data").join("packs")) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "signed"))
        // a link is never followed, as in `list`
        .filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
        .collect();
    files.sort();
    if files.len() > BUILTIN_FILES_MAX {
        log(&format!("only the first {BUILTIN_FILES_MAX} default packs are read"));
        files.truncate(BUILTIN_FILES_MAX);
    }
    let mut found: Vec<PackInfo> = files
        .iter()
        .filter_map(|path| {
            let read = fs::File::open(path).and_then(|f| {
                let mut bytes = Vec::new();
                f.take(SIGNED_FILE_MAX + 1).read_to_end(&mut bytes)?;
                Ok(bytes)
            });
            let bytes = match read {
                Ok(bytes) => bytes,
                Err(e) => {
                    log(&format!("skipped a default pack that could not be read: {e}"));
                    return None;
                }
            };
            match signed_pack::verify(&bytes, &trusted) {
                Ok(v) => Some(PackInfo {
                    hash: v.id.to_hex(),
                    id: v.manifest.name.clone(),
                    version: v.manifest.version.to_string(),
                    name: builtin_name(&v.manifest.name),
                    // the game's protocol is not compared with a default pack's
                    protocol_min: 0,
                    protocol_max: u32::MAX,
                    builtin: true,
                }),
                Err(e) => {
                    log(&format!("skipped a default pack that does not verify: {e}"));
                    None
                }
            }
        })
        .collect();
    found.sort_by(|a, b| (&a.id, &a.hash).cmp(&(&b.id, &b.hash)));
    found
}

/// Refuses a built-in pack's hash, as the launcher's removal does before anything else.
pub fn check_not_builtin(builtin: &[PackInfo], hash: &str) -> Result<(), String> {
    if builtin.iter().any(|p| p.hash == hash) {
        return Err("the default pack comes with the game and cannot be removed".to_string());
    }
    Ok(())
}

/// The installed packs, by name. A missing folder is an empty list.
pub fn list(root: &Path) -> Vec<PackInfo> {
    let Ok(entries) = fs::read_dir(packs_dir(root)) else {
        return Vec::new();
    };
    let mut found: Vec<PackInfo> = entries
        .flatten()
        .filter_map(|e| {
            let hash = e.file_name().into_string().ok()?;
            if !valid_hash(&hash) {
                return None;
            }
            // a link is never followed, so a pack folder cannot point outside
            if !fs::symlink_metadata(e.path()).ok()?.is_dir() {
                return None;
            }
            read_info(&e.path(), &hash)
        })
        .collect();
    found.sort_by(|a, b| (&a.name, &a.hash).cmp(&(&b.name, &b.hash)));
    found
}

/// The hashes of the installed packs (the player's, not the built-in ones).
pub fn installed(root: &Path) -> Vec<String> {
    list(root).into_iter().map(|p| p.hash).collect()
}

/// Checks and unpacks a zip's bytes as a resource pack.
pub fn add_bytes(root: &Path, zip: &[u8]) -> Result<PackInfo, String> {
    let dest = packs_dir(root);
    let (hash, dir) =
        unpack_kind(zip, &dest, PackKind::Resource).map_err(|e| format!("not a resource pack: {e}"))?;
    read_info(&dir, &hash).ok_or_else(|| "the unpacked pack could not be read".to_string())
}

/// Reads the zip at `path`, at most 16 MiB, and adds it.
pub fn add_file(root: &Path, path: &Path) -> Result<PackInfo, String> {
    let file = fs::File::open(path).map_err(|e| format!("could not open the file: {e}"))?;
    let mut bytes = Vec::new();
    file.take(ZIP_MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("could not read the file: {e}"))?;
    if bytes.len() > ZIP_MAX {
        return Err(format!("the file is over {} MiB", ZIP_MAX / (1024 * 1024)));
    }
    add_bytes(root, &bytes)
}

/// Deletes an installed pack's folder. Profiles are the caller's to fix.
pub fn remove(root: &Path, hash: &str) -> Result<(), String> {
    if !valid_hash(hash) {
        return Err("that is not a pack".to_string());
    }
    let dir = packs_dir(root).join(hash);
    match fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() => {}
        _ => return Err("that pack is not installed".to_string()),
    }
    fs::remove_dir_all(&dir).map_err(|e| format!("could not remove the pack: {e}"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use std::cell::RefCell;
    use vox_core::signed_pack::{Entry, FORMAT, Kind, Manifest};
    use zip::write::{SimpleFileOptions, ZipWriter};

    pub fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vox-launcher-packs-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// A PNG header for a 128 by 128, 8-bit RGBA picture: the checks read only this.
    fn tile() -> Vec<u8> {
        let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&128u32.to_be_bytes());
        v.extend_from_slice(&128u32.to_be_bytes());
        v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        v
    }

    /// A zip of a resource pack named `id` holding one tile, and any `extra` files.
    pub fn resource_zip(id: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
        let tile = tile();
        let mut files: Vec<(&str, &[u8])> = vec![("blocks/tiles/stone.png", tile.as_slice())];
        files.extend_from_slice(extra);
        let pinned: Vec<_> = files
            .iter()
            .map(|(p, b)| {
                serde_json::json!({ "path": p, "sha256": vox_dist::sha256_hex(b), "size": b.len() })
            })
            .collect();
        let json = serde_json::to_vec(&serde_json::json!({
            "schema": 1, "id": id, "version": "1.0.0", "kind": "resource", "name": "Cosy tiles",
            "protocol": { "min": 14, "max": 15 }, "files": pinned,
        }))
        .unwrap();
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        let opts = SimpleFileOptions::default().unix_permissions(0o644);
        w.start_file("pack.json", opts).unwrap();
        w.write_all(&json).unwrap();
        for (p, b) in files {
            w.start_file(p, opts).unwrap();
            w.write_all(b).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn a_pack_is_added_listed_and_removed() {
        let root = scratch("add");
        assert!(list(&root).is_empty());
        let info = add_bytes(&root, &resource_zip("cosy-tiles", &[])).unwrap();
        assert_eq!(info.id, "cosy-tiles");
        assert_eq!(info.name, "Cosy tiles");
        assert_eq!((info.protocol_min, info.protocol_max), (14, 15));
        assert!(valid_hash(&info.hash));
        // the folder is named by the hash of its pack.json
        let json = fs::read(packs_dir(&root).join(&info.hash).join("pack.json")).unwrap();
        assert_eq!(vox_dist::pack::pack_hash(&json), info.hash);
        assert_eq!(list(&root), vec![info.clone()]);
        assert_eq!(installed(&root), vec![info.hash.clone()]);
        // adding it again keeps one
        add_bytes(&root, &resource_zip("cosy-tiles", &[])).unwrap();
        assert_eq!(list(&root).len(), 1);
        remove(&root, &info.hash).unwrap();
        assert!(list(&root).is_empty());
        assert!(remove(&root, &info.hash).is_err());
        assert!(remove(&root, "../x").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_zip_file_is_read_with_a_cap() {
        let root = scratch("file");
        let zip = root.join("pack.zip");
        fs::write(&zip, resource_zip("cosy-tiles", &[])).unwrap();
        assert_eq!(add_file(&root, &zip).unwrap().id, "cosy-tiles");
        let big = root.join("big.zip");
        fs::write(&big, vec![0u8; ZIP_MAX + 1]).unwrap();
        assert!(add_file(&root, &big).unwrap_err().contains("over 16 MiB"));
        assert!(add_file(&root, &root.join("missing.zip")).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_pack_with_a_shader_or_junk_is_refused_and_leaves_nothing() {
        let root = scratch("refuse");
        let bad = resource_zip("cosy-tiles", &[("shaders/block.wesl", b"x")]);
        let err = add_bytes(&root, &bad).unwrap_err();
        assert!(err.contains("not a resource pack"), "{err}");
        assert!(add_bytes(&root, b"not a zip").is_err());
        assert!(list(&root).is_empty());
        // a folder that is not named by its own hash is not a pack
        let fake = packs_dir(&root).join("a".repeat(64));
        fs::create_dir_all(&fake).unwrap();
        fs::write(fake.join("pack.json"), b"{}").unwrap();
        assert!(list(&root).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    /// A default pack file named `name`, signed by `key`: one blocks file, as the game's packs hold.
    fn signed_default(name: &str, version: u32, key: &vox_core::auth::SigningKey) -> Vec<u8> {
        let body = br#"{"blocks":[]}"#;
        let m = Manifest {
            format: FORMAT,
            name: name.into(),
            version,
            publisher: key.verifying_key().to_bytes(),
            depends: Vec::new(),
            entries: vec![Entry {
                path: "blocks.json".into(),
                kind: Kind::Blocks,
                format: "json".into(),
                px: 0,
                len: body.len() as u64,
                hash: signed_pack::pack_id(body).0,
            }],
            mirrors: Vec::new(),
        };
        signed_pack::sign(&m, key)
    }

    fn game_with_packs(tag: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
        let game = scratch(tag);
        let dir = game.join("data").join("packs");
        fs::create_dir_all(&dir).unwrap();
        for (name, bytes) in files {
            fs::write(dir.join(name), bytes).unwrap();
        }
        game
    }

    #[test]
    fn a_default_pack_is_listed_when_the_key_is_trusted_and_skipped_otherwise() {
        let trusted = vox_core::auth::key_from_seed([21; 32]);
        let other = vox_core::auth::key_from_seed([22; 32]);
        let good = signed_default("vox", 3, &trusted);
        let game = game_with_packs(
            "builtin",
            &[
                ("vox.signed", good.clone()),
                ("forged.signed", signed_default("vox-textures", 1, &other)),
                ("notes.txt", b"not a pack".to_vec()),
            ],
        );
        let logged = RefCell::new(Vec::new());
        let log = |m: &str| logged.borrow_mut().push(m.to_string());
        let key = trusted.verifying_key().to_bytes();
        let found = builtin_with(&game, |k| *k == key, &log);
        assert_eq!(found.len(), 1, "{found:?}");
        let p = &found[0];
        assert_eq!(p.id, "vox");
        assert_eq!(p.name, "Vox (default)");
        assert_eq!(p.version, "3");
        assert!(p.builtin);
        assert_eq!((p.protocol_min, p.protocol_max), (0, u32::MAX));
        // the hash is the id of the exact signed file
        assert_eq!(p.hash, signed_pack::pack_id(&good).to_hex());
        assert!(valid_hash(&p.hash));
        assert_eq!(logged.borrow().len(), 1, "{:?}", logged.borrow());
        // the player's own list does not see it
        assert!(list(&game).is_empty());
        // a folder with no packs is no default packs
        let empty = scratch("builtin-none");
        assert!(builtin_with(&empty, |_| true, &log).is_empty());
        let _ = fs::remove_dir_all(&game);
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn the_repositorys_default_packs_verify_with_the_official_key() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let found = builtin(&repo, &|m: &str| panic!("a default pack was skipped: {m}"));
        let names: Vec<(&str, &str)> = found.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
        assert_eq!(names, [("vox", "Vox (default)"), ("vox-textures", "Default textures")]);
        assert!(found.iter().all(|p| p.builtin && valid_hash(&p.hash) && !p.version.is_empty()));
    }

    #[test]
    fn a_built_in_hash_is_refused_for_removal_and_a_player_pack_is_not() {
        let key = vox_core::auth::key_from_seed([23; 32]);
        let game = game_with_packs("refuse-builtin", &[("vox.signed", signed_default("vox", 1, &key))]);
        let key_bytes = key.verifying_key().to_bytes();
        let builtins = builtin_with(&game, |k| *k == key_bytes, &|_| {});
        let hash = builtins[0].hash.clone();
        let err = check_not_builtin(&builtins, &hash).unwrap_err();
        assert_eq!(err, "the default pack comes with the game and cannot be removed");
        // a player's pack is not in the built-in list, so it may be removed
        let root = scratch("refuse-player");
        let info = add_bytes(&root, &resource_zip("cosy-tiles", &[])).unwrap();
        assert!(check_not_builtin(&builtins, &info.hash).is_ok());
        let _ = fs::remove_dir_all(&game);
        let _ = fs::remove_dir_all(&root);
    }
}
