//! Tests for the pack reader and stager (split out of `pack.rs` to keep that file within its size budget).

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
