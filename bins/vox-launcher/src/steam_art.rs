//! Library art for the launcher when it is added to Steam as a non-Steam game (the usual way on a
//! Steam Deck). Steam draws such a shortcut with blank tiles unless `userdata/<user>/config/grid`
//! holds images named by the shortcut's app id. At start, on Linux, the launcher reads each Steam
//! user's `shortcuts.vdf` (binary VDF, read only), finds the shortcuts that start this launcher,
//! and copies in the art from `steam-art/` (built by `tools/assets/build_steam_art.py`) for every
//! slot that has no image yet, so art a person chose (SteamGridDB, Decky) is never replaced.
//! Removing the launcher's install takes out only files whose bytes are still ours.

use std::path::{Path, PathBuf};

/// One image Steam shows for a shortcut: the suffix after the app id, and our file.
pub struct Slot {
    /// `p` is the portrait capsule, `` the wide one, `_hero`, `_logo` and `_icon` the rest.
    pub suffix: &'static str,
    pub ext: &'static str,
    pub bytes: &'static [u8],
}

pub const SLOTS: &[Slot] = &[
    Slot {
        suffix: "p",
        ext: "jpg",
        bytes: include_bytes!("../steam-art/capsule.jpg"),
    },
    Slot {
        suffix: "",
        ext: "jpg",
        bytes: include_bytes!("../steam-art/wide.jpg"),
    },
    Slot {
        suffix: "_hero",
        ext: "jpg",
        bytes: include_bytes!("../steam-art/hero.jpg"),
    },
    Slot {
        suffix: "_logo",
        ext: "png",
        bytes: include_bytes!("../steam-art/logo.png"),
    },
    Slot {
        suffix: "_icon",
        ext: "png",
        bytes: include_bytes!("../steam-art/icon.png"),
    },
];

/// The image types Steam reads from the grid folder. Any of them in a slot means the slot is taken.
const TAKEN_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "ico"];

/// A file bigger than this is not a shortcuts list (a few hundred shortcuts are well under 1 MB).
const MAX_VDF: u64 = 16 * 1024 * 1024;
/// Nesting deeper than this is not Steam's file.
const MAX_DEPTH: usize = 16;

/// A value in binary VDF. Only what shortcuts.vdf uses is kept; other number types are skipped.
#[derive(Debug, PartialEq)]
pub enum Value {
    Map(Vec<(String, Value)>),
    Str(String),
    Int(i32),
    Other,
}

impl Value {
    /// A key's value, ignoring case: Steam has written both `exe` and `Exe` over the years.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            _ => None,
        }
    }
}

/// Parses binary VDF (the format of `shortcuts.vdf`): a list of typed, NUL-terminated keys,
/// with 0x00 a nested map, 0x01 a string, 0x02 an int32, 0x08 the end of a map.
pub fn parse_vdf(bytes: &[u8]) -> Result<Value, String> {
    let mut at = 0;
    let map = parse_map(bytes, &mut at, 0)?;
    Ok(Value::Map(map))
}

fn parse_map(b: &[u8], at: &mut usize, depth: usize) -> Result<Vec<(String, Value)>, String> {
    if depth > MAX_DEPTH {
        return Err("vdf: nested too deep".into());
    }
    let mut out = Vec::new();
    loop {
        let Some(&kind) = b.get(*at) else {
            // The top level of some files ends without its closing 0x08.
            return if depth == 0 {
                Ok(out)
            } else {
                Err("vdf: ends inside a map".into())
            };
        };
        *at += 1;
        if kind == 0x08 {
            return Ok(out);
        }
        let key = cstr(b, at)?;
        let value = match kind {
            0x00 => Value::Map(parse_map(b, at, depth + 1)?),
            0x01 => Value::Str(cstr(b, at)?),
            0x02 => Value::Int(i32::from_le_bytes(take::<4>(b, at)?)),
            // float32, pointer, colour
            0x03 | 0x04 | 0x06 => {
                take::<4>(b, at)?;
                Value::Other
            }
            // uint64, int64
            0x07 | 0x0a => {
                take::<8>(b, at)?;
                Value::Other
            }
            other => return Err(format!("vdf: unknown type {other:#04x}")),
        };
        out.push((key, value));
    }
}

fn cstr(b: &[u8], at: &mut usize) -> Result<String, String> {
    let rest = b.get(*at..).unwrap_or_default();
    let len = rest
        .iter()
        .position(|&c| c == 0)
        .ok_or("vdf: unterminated string")?;
    let s = String::from_utf8_lossy(&rest[..len]).into_owned();
    *at += len + 1;
    Ok(s)
}

fn take<const N: usize>(b: &[u8], at: &mut usize) -> Result<[u8; N], String> {
    let end = at.checked_add(N).ok_or("vdf: too long")?;
    let bytes: [u8; N] = b
        .get(*at..end)
        .ok_or("vdf: ends inside a number")?
        .try_into()
        .map_err(|_| "vdf: short number")?;
    *at = end;
    Ok(bytes)
}

/// The app ids (as Steam names grid files: the unsigned value) of the shortcuts that start this
/// launcher: their program is one of `ours`, or a file whose name begins `vox-launcher` (a
/// downloaded AppImage keeps its release name, such as `vox-launcher_0.2.3_amd64.AppImage`).
pub fn our_shortcuts(vdf: &Value, ours: &[PathBuf]) -> Vec<u32> {
    let Some(Value::Map(list)) = vdf.get("shortcuts") else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for (_, entry) in list {
        let (Some(Value::Str(exe)), Some(Value::Int(id))) = (entry.get("Exe"), entry.get("appid"))
        else {
            continue;
        };
        let exe = Path::new(exe.trim().trim_matches('"'));
        let named = exe
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| {
                let n = n.to_ascii_lowercase();
                n.starts_with("vox-launcher") || n.starts_with("vox_launcher")
            })
            .unwrap_or(false);
        if (named || ours.iter().any(|p| p == exe)) && !ids.contains(&(*id as u32)) {
            ids.push(*id as u32);
        }
    }
    ids
}

/// Steam's data folders under `home`: the native package, the `~/.steam/steam` link and the
/// Flatpak. The same folder reached two ways is listed once.
pub fn steam_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for rel in [
        ".local/share/Steam",
        ".steam/steam",
        ".steam/root",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ] {
        if let Ok(real) = home.join(rel).canonicalize()
            && real.join("userdata").is_dir()
            && !roots.contains(&real)
        {
            roots.push(real);
        }
    }
    roots
}

/// Each Steam user's `config` folder under the roots (`userdata/<account id>/config`).
fn user_configs(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in roots {
        let Ok(users) = std::fs::read_dir(root.join("userdata")) else {
            continue;
        };
        for user in users.flatten() {
            let name = user.file_name();
            // Account ids are numbers; `0` and `anonymous` are not people.
            if name
                .to_str()
                .is_some_and(|n| n != "0" && n.bytes().all(|c| c.is_ascii_digit()))
            {
                out.push(user.path().join("config"));
            }
        }
    }
    out
}

fn read_shortcuts(config: &Path) -> Option<Value> {
    let path = config.join("shortcuts.vdf");
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_VDF {
        return None;
    }
    parse_vdf(&std::fs::read(path).ok()?).ok()
}

fn slot_taken(grid: &Path, id: u32, suffix: &str) -> bool {
    TAKEN_EXTS
        .iter()
        .any(|ext| grid.join(format!("{id}{suffix}.{ext}")).exists())
}

/// Writes our art into the grid folder of every Steam user with a shortcut to this launcher, for
/// each slot that is empty. Returns how many files it wrote. A file is written beside its name
/// and renamed into place, so Steam never reads half an image.
pub fn place(home: &Path, ours: &[PathBuf]) -> Result<usize, String> {
    let mut written = 0;
    for config in user_configs(&steam_roots(home)) {
        let Some(vdf) = read_shortcuts(&config) else {
            continue;
        };
        let grid = config.join("grid");
        for id in our_shortcuts(&vdf, ours) {
            for slot in SLOTS {
                if slot_taken(&grid, id, slot.suffix) {
                    continue;
                }
                std::fs::create_dir_all(&grid).map_err(|e| format!("{}: {e}", grid.display()))?;
                let file = grid.join(format!("{id}{}.{}", slot.suffix, slot.ext));
                let part = grid.join(format!(".{id}{}.{}.part", slot.suffix, slot.ext));
                std::fs::write(&part, slot.bytes)
                    .and_then(|()| std::fs::rename(&part, &file))
                    .map_err(|e| {
                        let _ = std::fs::remove_file(&part);
                        format!("{}: {e}", file.display())
                    })?;
                written += 1;
            }
        }
    }
    Ok(written)
}

/// Takes our art back out of every Steam user's grid folder: only files named for one of our
/// slots whose bytes are still exactly ours, so art the person put there stays. Returns how many
/// it removed.
pub fn remove(home: &Path) -> Result<usize, String> {
    let mut removed = 0;
    for config in user_configs(&steam_roots(home)) {
        let Ok(files) = std::fs::read_dir(config.join("grid")) else {
            continue;
        };
        for file in files.flatten() {
            let name = file.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(slot) = SLOTS.iter().find(|s| is_slot_file(name, s)) else {
                continue;
            };
            let path = file.path();
            let same = std::fs::metadata(&path).is_ok_and(|m| m.len() == slot.bytes.len() as u64)
                && std::fs::read(&path).is_ok_and(|b| b == slot.bytes);
            if same {
                std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}

/// `name` is `<digits><suffix>.<ext>` for this slot.
fn is_slot_file(name: &str, slot: &Slot) -> bool {
    let Some(stem) = name.strip_suffix(&format!(".{}", slot.ext)) else {
        return false;
    };
    let Some(id) = stem.strip_suffix(slot.suffix) else {
        return false;
    };
    !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds binary VDF the way Steam writes shortcuts.vdf.
    fn shortcuts(entries: &[(&str, i32)]) -> Vec<u8> {
        let mut b = vec![0x00];
        b.extend(b"shortcuts\0");
        for (i, (exe, id)) in entries.iter().enumerate() {
            b.push(0x00);
            b.extend(format!("{i}\0").as_bytes());
            b.push(0x02);
            b.extend(b"appid\0");
            b.extend(id.to_le_bytes());
            b.push(0x01);
            b.extend(b"AppName\0Vox\0");
            b.push(0x01);
            b.extend(b"Exe\0");
            b.extend(exe.as_bytes());
            b.push(0);
            b.push(0x02);
            b.extend(b"LastPlayTime\0");
            b.extend(0i32.to_le_bytes());
            b.push(0x00);
            b.extend(b"tags\0");
            b.push(0x01);
            b.extend(b"0\0Games\0");
            b.push(0x08);
            b.push(0x08);
        }
        b.extend([0x08, 0x08]);
        b
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vox-steam-art-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_the_launchers_shortcut_by_its_name_or_path() {
        let vdf = parse_vdf(&shortcuts(&[
            (
                "\"/home/deck/Downloads/vox-launcher_0.2.3_amd64.AppImage\"",
                -1_234_567_890,
            ),
            ("\"/usr/bin/firefox\"", 42),
            ("\"/home/deck/Games/vox.AppImage\"", 7),
        ]))
        .unwrap();
        let ours = [PathBuf::from("/home/deck/Games/vox.AppImage")];
        // Steam names grid files by the unsigned value of the signed field.
        assert_eq!(our_shortcuts(&vdf, &ours), vec![3_060_399_406, 7]);
        assert_eq!(our_shortcuts(&vdf, &[]), vec![3_060_399_406]);
    }

    #[test]
    fn damaged_files_are_refused_not_misread() {
        let good = shortcuts(&[("/a/vox-launcher.AppImage", 1)]);
        for cut in [3, 20, good.len() - 3] {
            assert!(parse_vdf(&good[..cut]).is_err(), "cut at {cut}");
        }
        assert!(parse_vdf(&[0x00, b'a', 0, 0x09, b'b', 0]).is_err());
        assert_eq!(parse_vdf(&[]).unwrap(), Value::Map(vec![]));
        // Very deep nesting stops instead of recursing.
        let mut deep = Vec::new();
        for _ in 0..100 {
            deep.extend([0x00, b'a', 0]);
        }
        assert!(parse_vdf(&deep).is_err());
    }

    #[test]
    fn places_art_in_empty_slots_and_removes_only_its_own() {
        let home = tmp("place");
        let config = home.join(".local/share/Steam/userdata/123/config");
        std::fs::create_dir_all(config.join("grid")).unwrap();
        std::fs::create_dir_all(home.join(".local/share/Steam/userdata/0/config")).unwrap();
        std::fs::write(
            config.join("shortcuts.vdf"),
            shortcuts(&[("/x/vox-launcher.AppImage", 99)]),
        )
        .unwrap();
        // A hero the person chose, as a png: our jpg must not go beside it.
        std::fs::write(config.join("grid/99_hero.png"), b"mine").unwrap();
        // ~/.steam/steam is the same folder by a link: still written once.
        std::fs::create_dir_all(home.join(".steam")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(home.join(".local/share/Steam"), home.join(".steam/steam"))
            .unwrap();

        assert_eq!(place(&home, &[]).unwrap(), 4);
        let grid = config.join("grid");
        for f in ["99p.jpg", "99.jpg", "99_logo.png", "99_icon.png"] {
            assert!(grid.join(f).is_file(), "{f}");
        }
        assert!(!grid.join("99_hero.jpg").exists());
        // Run again: every slot is taken, nothing is written.
        assert_eq!(place(&home, &[]).unwrap(), 0);

        // The person swaps the capsule for their own; removing leaves it and their hero.
        std::fs::write(grid.join("99p.jpg"), b"theirs").unwrap();
        assert_eq!(remove(&home).unwrap(), 3);
        let left: Vec<_> = std::fs::read_dir(&grid)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 2, "{left:?}");
        assert!(grid.join("99p.jpg").is_file() && grid.join("99_hero.png").is_file());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn slot_names_match_exactly() {
        let wide = &SLOTS[1];
        assert!(is_slot_file("99.jpg", wide));
        assert!(!is_slot_file("99p.jpg", wide));
        assert!(!is_slot_file(".jpg", wide));
        assert!(is_slot_file("99p.jpg", &SLOTS[0]));
        assert!(!is_slot_file("99_hero.png", &SLOTS[2]));
    }

    #[test]
    fn the_art_is_the_size_steam_asks_for() {
        // JPEG and PNG both carry their size in the header; check without an image crate.
        fn size(b: &[u8]) -> (u32, u32) {
            if b.starts_with(b"\x89PNG") {
                let w = u32::from_be_bytes(b[16..20].try_into().unwrap());
                let h = u32::from_be_bytes(b[20..24].try_into().unwrap());
                return (w, h);
            }
            let mut i = 2;
            while i + 9 < b.len() {
                let marker = b[i + 1];
                let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
                if (0xc0..=0xc2).contains(&marker) {
                    let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
                    let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32;
                    return (w, h);
                }
                i += 2 + len;
            }
            panic!("no frame header");
        }
        let want = [
            (600, 900),
            (920, 430),
            (3840, 1240),
            (1280, 480),
            (256, 256),
        ];
        for (slot, want) in SLOTS.iter().zip(want) {
            assert_eq!(size(slot.bytes), want, "{}{}", slot.suffix, slot.ext);
        }
    }
}
