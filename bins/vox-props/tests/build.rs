//! The tool's output is what a world accepts, and the committed `data/props` is its output.

use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

use vox_art::Palette;
use vox_format::prop::{Catalogue, PropBlob};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The number of props in the sources: every `.json` recipe in `source/props` except the palette.
fn source_props() -> usize {
    fs::read_dir(root().join("source/props"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json") && p.file_name().is_some_and(|n| n != "palette.json"))
        .count()
}

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vox-props-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn every_entry_decodes_and_data_props_is_in_step() {
    let out = temp("build");
    let n = source_props();
    let report = vox_props::build(&root().join("source/props"), &out).expect("build");
    assert_eq!(report.props, n);

    let bytes = fs::read(out.join("catalogue.json")).unwrap();
    let catalogue = Catalogue::decode(&bytes).expect("catalogue decodes");
    assert_eq!(catalogue.props.len(), n);
    for entry in catalogue.props.values() {
        let name = entry.hash.hex().to_ascii_lowercase();
        let blob = fs::read(out.join(format!("{name}.voxp"))).unwrap();
        let prop = PropBlob::decode_named(&blob, &entry.hash).expect("blob decodes under its name");
        assert_eq!(prop.def.name, entry.name);
        assert!(out.join(format!("{name}.png")).is_file());
    }

    // the committed folder holds exactly these files, byte for byte
    let committed = root().join("data/props");
    let mut made: Vec<String> = fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    made.sort();
    // a blob and a thumbnail per prop, the catalogue and the palette file
    assert_eq!(made.len(), n * 2 + 2);
    for name in &made {
        let want = fs::read(out.join(name)).unwrap();
        let have = fs::read(committed.join(name)).unwrap_or_else(|_| panic!("data/props/{name} is missing: run vox-props"));
        assert!(want == have, "data/props/{name} is out of date: run vox-props");
    }
    let committed_files = fs::read_dir(&committed)
        .unwrap()
        .filter(|e| {
            let n = e.as_ref().unwrap().file_name();
            !n.to_string_lossy().ends_with(".md")
        })
        .count();
    assert_eq!(committed_files, made.len(), "data/props holds files the tool did not make");
    let _ = fs::remove_dir_all(&out);
}

#[test]
fn palette_file_holds_the_palette_each_version_used_and_is_stable() {
    let out = temp("palette");
    vox_props::build(&root().join("source/props"), &out).expect("build");
    let bytes = fs::read(out.join("palette.json")).unwrap();

    // keyed by version; the props all use version 1, the source palette
    let palettes: BTreeMap<u16, Palette> = serde_json::from_slice(&bytes).expect("palette.json decodes");
    let source = fs::read_to_string(root().join("source/props/palette.json")).unwrap();
    assert_eq!(palettes.len(), 1);
    assert_eq!(palettes[&1], Palette::from_json(&source).unwrap());

    // the same sources give the same bytes
    let again = temp("palette-again");
    vox_props::build(&root().join("source/props"), &again).expect("build again");
    assert!(fs::read(again.join("palette.json")).unwrap() == bytes);
    let _ = fs::remove_dir_all(&out);
    let _ = fs::remove_dir_all(&again);
}

#[test]
fn a_prop_naming_another_palette_version_writes_nothing() {
    let src = temp("version-src");
    let out = temp("version");
    fs::create_dir_all(&src).unwrap();
    fs::copy(root().join("source/props/palette.json"), src.join("palette.json")).unwrap();
    let other = fs::read_to_string(root().join("source/props/crate.json")).unwrap().replace("\"palette_version\": 1", "\"palette_version\": 2");
    fs::write(src.join("crate.json"), other).unwrap();
    let err = vox_props::build(&src, &out).unwrap_err();
    assert!(err.contains("palette_version 2"), "{err}");
    assert!(!out.exists());
    let _ = fs::remove_dir_all(&src);
}

#[test]
fn a_bad_recipe_writes_nothing() {
    let src = temp("src");
    let out = temp("bad");
    fs::create_dir_all(&src).unwrap();
    fs::copy(root().join("source/props/palette.json"), src.join("palette.json")).unwrap();
    let bad = fs::read_to_string(root().join("source/props/crate.json")).unwrap().replace("\"wood\"", "\"nothing\"");
    fs::write(src.join("crate.json"), bad).unwrap();
    assert!(vox_props::build(&src, &out).is_err());
    assert!(!out.exists());
    let _ = fs::remove_dir_all(&src);
}

/// The 80 items: every id in `data/items.json` has a model in the built catalogue and the other way
/// round, and `data/items` is what the tool makes from `source/items`, byte for byte.
#[test]
fn the_items_have_their_models_and_data_items_is_in_step() {
    let items = vox_core::item::Items::from_json(&fs::read_to_string(root().join("data/items.json")).unwrap()).expect("items.json checks");
    let out = temp("items");
    let report = vox_props::build(&root().join("source/items"), &out).expect("the item models build");
    assert_eq!(report.props, items.len());
    let catalogue = Catalogue::decode(&fs::read(out.join("catalogue.json")).unwrap()).expect("catalogue decodes");
    let ids: Vec<&str> = catalogue.props.keys().map(String::as_str).collect();
    let listed: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, listed, "a model for every item and an item for every model");
    let committed = root().join("data/items");
    let mut made: Vec<String> = fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    made.sort();
    for name in &made {
        assert_eq!(fs::read(out.join(name)).unwrap(), fs::read(committed.join(name)).unwrap_or_default(), "data/items/{name} is out of step: run tools/assets/build_items.py and vox-props");
    }
    assert_eq!(fs::read_dir(&committed).unwrap().count(), made.len(), "data/items holds no other files");
    let _ = fs::remove_dir_all(&out);
}
