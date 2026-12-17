//! The collections kept in `source/packs/` (built by `tools/assets/build_collections.py`) pass the
//! same checks the directory and the launcher run: every file pinned, every GLB within its caps,
//! every item and emote listed (ADR 0022).

use std::path::Path;

use vox_dist::pack::{PackManifest, check_dir};

#[test]
fn the_christmas_collection_passes_the_pack_checks() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../source/packs/vox-christmas");
    let bytes = std::fs::read(dir.join("pack.json")).unwrap();
    let (m, _hash) = PackManifest::parse(&bytes).unwrap();
    assert_eq!((m.schema, m.id.as_str()), (2, "vox-christmas"));
    assert!(m.has_look_parts() && !m.has_world_parts());
    check_dir(&dir, &m).unwrap();
    let items = vox_dist::look::parse_wardrobe(&std::fs::read(dir.join("look/wardrobe/items.json")).unwrap()).unwrap();
    let emotes = vox_dist::look::parse_emotes(&std::fs::read(dir.join("look/emotes/emotes.json")).unwrap()).unwrap();
    assert_eq!((items.len(), emotes.len()), (4, 3));
}
