//! `network_set`'s tests: the world's texture pack read from a pack folder (materials.rs).

use super::*;

/// A network pack holding the fixture's raw 128 set and its `materials.json`, as the fetch would
/// have it: the manifest, and the file bytes keyed by `dir` and the entry's path.
fn network_pack(dir: &str) -> (Manifest, std::collections::HashMap<String, Vec<u8>>) {
    let list = PackList::parse(PACKS).expect("fixture list");
    let [c, n, d] = list.pack_names(128, PackFormat::Raw).expect("raw 128");
    let mut files = std::collections::HashMap::new();
    let mut entries = Vec::new();
    let mut add = |path: String, kind: PackKind, format: &str, px: u16, bytes: Vec<u8>| {
        entries.push(vox_core::signed_pack::Entry {
            path: path.clone(),
            kind,
            format: format.into(),
            px,
            len: bytes.len() as u64,
            hash: *blake3::hash(&bytes).as_bytes(),
        });
        files.insert(format!("{dir}{path}"), bytes);
    };
    for (name, e) in [("colour", c), ("normal", n), ("data", d)] {
        let bytes = std::fs::read(packs_dir().join(format!("{}.ktx2", e.blake3))).expect("fixture pack");
        add(format!("textures/{name}.128.raw.ktx2"), PackKind::Texture, "ktx2-raw", 128, bytes);
    }
    add("materials.json".into(), PackKind::Materials, "json", 0, FIXTURE.as_bytes().to_vec());
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    let m = Manifest {
        format: vox_core::signed_pack::FORMAT,
        name: NETWORK_PACK.into(),
        version: 1,
        publisher: [7; 32],
        depends: Vec::new(),
        entries,
        mirrors: Vec::new(),
    };
    (m, files)
}

#[test]
fn network_set_takes_the_three_entries_for_this_size_and_format() {
    let dir = "signed-packs/0a0a0a/";
    let (m, files) = network_pack(dir);
    let local = MaterialIndex::parse(FIXTURE).expect("fixture index");
    let asked = std::cell::RefCell::new(Vec::new());
    let read = |p: &str| {
        asked.borrow_mut().push(p.to_string());
        files.get(p).cloned()
    };
    let [c, n, d] = network_set(&m, dir, 128, PackFormat::Raw, &local, CompressedImageFormats::NONE, read)
        .expect("the network set");
    let mut got = asked.into_inner();
    got.sort();
    let mut want: Vec<String> = ["colour", "normal", "data"].iter().map(|map| format!("{dir}textures/{map}.128.raw.ktx2")).collect();
    want.push(format!("{dir}materials.json"));
    want.sort();
    assert_eq!(got, want, "the three maps at 128 raw, and the index");
    for (img, format) in [
        (&c, TextureFormat::Rgba8UnormSrgb),
        (&n, TextureFormat::Rg8Unorm),
        (&d, TextureFormat::Rgba8Unorm),
    ] {
        let s = img.texture_descriptor.size;
        assert_eq!((s.width, s.height, s.depth_or_array_layers), (128, 128, 3));
        assert_eq!(img.texture_descriptor.format, format);
    }
}

#[test]
fn network_set_keeps_the_fallback_on_a_corrupt_file() {
    let dir = "signed-packs/0b0b0b/";
    let (m, mut files) = network_pack(dir);
    let local = MaterialIndex::parse(FIXTURE).expect("fixture index");
    let key = format!("{dir}textures/colour.128.raw.ktx2");
    let mid = files[&key].len() / 2;
    files.get_mut(&key).expect("colour file")[mid] ^= 0x01;
    let Err(err) = network_set(&m, dir, 128, PackFormat::Raw, &local, CompressedImageFormats::NONE, |p: &str| files.get(p).cloned()) else {
        panic!("a corrupt file is refused");
    };
    assert!(err.contains("hashes to"), "{err}");
}

#[test]
fn network_set_refuses_a_materials_json_whose_layers_differ() {
    let dir = "signed-packs/0c0c0c/";
    let (m, files) = network_pack(dir);
    // the local index names another base for layer 1, so the pack's layer 1 is not its photos
    let local = MaterialIndex::parse(&FIXTURE.replace("fix_wood", "fix_oak")).expect("index");
    let Err(err) = network_set(&m, dir, 128, PackFormat::Raw, &local, CompressedImageFormats::NONE, |p: &str| files.get(p).cloned()) else {
        panic!("a different index is refused");
    };
    assert!(err.contains("differs"), "{err}");
}

#[test]
fn network_set_takes_a_pack_signed_before_a_variant_or_a_value_changed() {
    let dir = "signed-packs/0c0c0d/";
    let (m, files) = network_pack(dir);
    // a variant added since (as the crops were), and a base's metallic changed: the table the
    // blocks read is the local one, and the layers are the same photos
    let added = r#"{"average": [0.1, 0.1, 0.1], "layer": 1, "name": "fix_wood_dark", "of": "fix_wood", "slot": 4, "tint": [0.5, 0.5, 0.5]}"#;
    let text = FIXTURE.replacen("\"metallic\": 0.1", "\"metallic\": 0.2", 1).replacen("\n  ],", &format!(",\n    {added}\n  ],"), 1);
    let local = MaterialIndex::parse(&text).expect("index");
    assert_eq!(local.rows().len(), 5);
    let [c, ..] = network_set(&m, dir, 128, PackFormat::Raw, &local, CompressedImageFormats::NONE, |p: &str| files.get(p).cloned())
        .expect("the same layers");
    assert_eq!(c.texture_descriptor.size.depth_or_array_layers, 3);
}

#[test]
fn network_set_has_no_set_at_a_size_it_does_not_hold() {
    let dir = "signed-packs/0d0d0d/";
    let (m, files) = network_pack(dir);
    let local = MaterialIndex::parse(FIXTURE).expect("fixture index");
    let Err(err) = network_set(&m, dir, 256, PackFormat::Bc, &local, CompressedImageFormats::NONE, |p: &str| files.get(p).cloned()) else {
        panic!("there is no 256 bc set");
    };
    assert!(err.contains("has no textures/colour.256.bc.ktx2"), "{err}");
}

#[test]
fn network_set_reads_the_pack_folder() {
    // the fetch keeps a ready pack's files under packs/<id>/ in crate::files
    let dir = format!("signed-packs/{}/", "7e".repeat(32));
    let (m, files) = network_pack(&dir);
    for (path, bytes) in &files {
        crate::files::put(path, bytes.clone());
    }
    let local = MaterialIndex::parse(FIXTURE).expect("fixture index");
    let read = |p: &str| crate::files::read(&crate::files::base().join(p));
    let out = network_set(&m, &dir, 128, PackFormat::Raw, &local, CompressedImageFormats::NONE, read);
    crate::files::forget(&dir);
    let [c, ..] = out.expect("the set from the folder");
    assert_eq!(c.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
}
