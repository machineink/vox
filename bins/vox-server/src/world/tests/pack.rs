//! A world with content packs on the world thread, without a socket: the pack's blocks take ids
//! from 2048, an edit or fill may name only a defined id, Build gets the defined blocks, and a
//! pack left out of the Settings keeps its range in the `packs` row (docs/design/content-packs.md,
//! d and e).

use crate::world::*;
use std::path::Path;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

/// A fresh folder for one test's database and packs.
fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("vox-packs-unit-{}", std::process::id())).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Unpacks a content pack of `blocks` into `packs/<blake3>/` and returns that name.
fn make_pack(packs: &Path, id: &str, blocks: &[&str]) -> String {
    let entries: Vec<_> = blocks.iter().map(|n| serde_json::json!({ "name": n, "top": n })).collect();
    let blocks_json = serde_json::json!({ "blocks": entries }).to_string();
    let manifest = serde_json::json!({
        "schema": 1, "id": id, "version": "1.0.0", "kind": "content", "name": "Test pack",
        "protocol": { "min": 1, "max": 99 },
        "files": [{ "path": "blocks.json", "sha256": vox_dist::sha256_hex(blocks_json.as_bytes()), "size": blocks_json.len() }],
    })
    .to_string();
    let hash = vox_dist::pack::pack_hash(manifest.as_bytes());
    let folder = packs.join(&hash);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("pack.json"), manifest).unwrap();
    std::fs::write(folder.join("blocks.json"), blocks_json).unwrap();
    hash
}

/// A new world whose level requires `required` (pack id, blake3), with a floor of stone.
fn config(d: &Path, required: &[(&str, &str)]) -> Config {
    let list: Vec<_> = required.iter().map(|(id, h)| serde_json::json!({ "id": id, "blake3": h })).collect();
    let level = serde_json::json!({
        "world": { "packs": list },
        "boxes": [{ "block": "stone", "from": [-8, -1, -8], "to": [8, -1, 8] }],
    });
    let mut c = Config::new(d.join("w.db").to_str().unwrap(), vox_core::palette_names(BLOCKS).unwrap());
    c.name = "unit".into();
    c.seed = Some(level.to_string());
    c.blocks_json = Some(BLOCKS.into());
    c.packs = Some(d.join("packs"));
    c.editors_all = true;
    c
}

fn join(s: &mut WorldState) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(1, tx, PROTOCOL, "Ann".into(), vec![], Some(7), Some([0.5, 3.0, 0.5]), None);
    rx
}

fn drain(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

fn finish(s: &mut WorldState) {
    for _ in 0..10_000 {
        if s.builds.is_empty() {
            return;
        }
        s.build_step();
    }
    panic!("the queue did not empty");
}

#[test]
fn a_world_without_packs_is_the_base_alone() {
    let d = dir("none");
    let mut c = config(&d, &[]);
    c.packs = None;
    let s = WorldState::open(c).unwrap();
    assert!(s.packs.is_none());
    assert_eq!(s.world.kinds as usize, s.cfg.palette.len());
    assert!(s.build_palette.is_some());
}

#[test]
fn a_packs_blocks_take_ids_from_256() {
    let d = dir("ids");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate", "chalk"]);
    let s = WorldState::open(config(&d, &[("cave-stone", &hash)])).unwrap();
    let p = s.packs.as_ref().expect("packs");
    assert_eq!(p.merged.names[2047], "cave-stone:slate");
    assert_eq!(p.merged.names[2048], "cave-stone:chalk");
    // `kinds` is the highest reserved id (the range's last), not the last defined one
    assert_eq!(s.world.kinds, 2302);
    // the base alone goes to clients in Welcome
    assert_eq!(s.cfg.palette, vox_core::palette_names(BLOCKS).unwrap());
    // the burn rules are sized to the merged ids
    assert!(s.rules.burn(2048).is_none());
    let (_, ids) = s.build_palette.as_ref().expect("a merged palette builds");
    assert_eq!((ids["cave-stone:slate"], ids["cave-stone:chalk"]), (2048, 2049));
    assert!(!ids.contains_key(""));
    assert_eq!(ids.len(), s.cfg.palette.len() + 2);
}

#[test]
fn an_edit_may_name_a_defined_pack_id_and_not_a_hole() {
    let d = dir("edit");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate", "chalk"]);
    let mut s = WorldState::open(config(&d, &[("cave-stone", &hash)])).unwrap();
    let mut rx = join(&mut s);
    s.message(1, ToServer::Edit { id: 1, cell: [1, 2, 1], block: 2048 });
    assert_eq!(s.world.get([1, 2, 1]), 2048, "a defined pack id is accepted");
    // 258 is in the pack's range but past its two blocks: a hole
    s.message(1, ToServer::Edit { id: 2, cell: [2, 2, 1], block: 258 });
    assert_eq!(s.world.get([2, 2, 1]), 0);
    // so is a base id that no block has
    s.message(1, ToServer::Edit { id: 3, cell: [3, 2, 1], block: 200 });
    assert_eq!(s.world.get([3, 2, 1]), 0);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::Refused { id: 2, why: Why::NoSuchBlock })));
    assert!(got.iter().any(|m| matches!(m, ToClient::Refused { id: 3, why: Why::NoSuchBlock })));
    assert!(!got.iter().any(|m| matches!(m, ToClient::Refused { id: 1, .. })));

    // fills are held to the same ids
    s.message(1, ToServer::Fill { id: 10, min: [0, 1, 0], max: [1, 1, 1], block: 2049, mode: edit::FillMode::Solid });
    s.message(1, ToServer::Fill { id: 11, min: [0, 3, 0], max: [1, 3, 1], block: 258, mode: edit::FillMode::Solid });
    finish(&mut s);
    assert_eq!(s.world.get([0, 1, 0]), 2049);
    assert_eq!(s.world.get([0, 3, 0]), 0);
    let got = drain(&mut rx);
    assert!(got.iter().any(|m| matches!(m, ToClient::FillDone { id: 10, changed: 4, .. })));
    assert!(got.iter().any(|m| matches!(m, ToClient::EntityRefused { id: 11, why: EntityWhy::Invalid })));
}

#[test]
fn a_pack_missing_from_the_folder_stops_the_world() {
    let d = dir("missing");
    std::fs::create_dir_all(d.join("packs")).unwrap();
    let err = WorldState::open(config(&d, &[("cave-stone", &"0".repeat(64))])).err().expect("refused");
    assert!(err.contains("cave-stone") && err.contains("not found"), "{err}");
    // and so does a required list with no --packs folder at all
    let mut c = config(&d, &[("cave-stone", &"0".repeat(64))]);
    c.packs = None;
    let err = WorldState::open(c).err().expect("refused");
    assert!(err.contains("--packs"), "{err}");
}

#[test]
fn a_pack_whose_files_do_not_match_its_pin_stops_the_world() {
    let d = dir("tampered");
    let packs = d.join("packs");
    let hash = make_pack(&packs, "cave-stone", &["slate"]);
    std::fs::write(packs.join(&hash).join("blocks.json"), r#"{"blocks":[{"name":"evil"}]}"#).unwrap();
    let err = WorldState::open(config(&d, &[("cave-stone", &hash)])).err().expect("refused");
    assert!(err.contains("cave-stone"), "{err}");
}

#[test]
fn a_pack_left_out_of_the_settings_keeps_its_range() {
    let d = dir("removed");
    let packs = d.join("packs");
    let a = make_pack(&packs, "cave-stone", &["slate"]);
    let b = make_pack(&packs, "lunar-dust", &["dust"]);
    let mut s = WorldState::open(config(&d, &[("cave-stone", &a)])).unwrap();
    s.flush().unwrap();
    let row = saved_row(&s);
    assert_eq!(row.iter().map(|e| (e.id.as_str(), e.offset, e.state)).collect::<Vec<_>>(), [("cave-stone", 2048, packs::State::Required)]);
    assert_eq!(row[0].names, ["slate"]);
    assert_eq!((row[0].version.as_str(), row[0].blake3.as_str()), ("1.0.0", a.as_str()));
    drop(s);

    // the owner takes cave-stone out and adds lunar-dust; the world starts with it
    let settings = Component::Settings(Settings { json: serde_json::json!({ "packs": [{ "id": "lunar-dust", "blake3": b }] }).to_string() });
    let db = rusqlite::Connection::open(d.join("w.db")).unwrap();
    db.execute("UPDATE entities SET data = ?1 WHERE name = 'vox::Settings'", [wire::encode(&settings)]).unwrap();
    drop(db);
    let mut s = WorldState::open(config(&d, &[])).unwrap();
    let p = s.packs.as_ref().expect("packs");
    assert_eq!(p.merged.names[2047], "", "cave-stone's range is a hole");
    assert_eq!(p.merged.names[2302], "lunar-dust:dust", "lunar-dust took the next range, 2303");
    assert!(!p.merged.is_defined(2048));
    assert!(p.merged.is_defined(2303));
    assert_eq!(s.world.kinds, 2557);
    s.flush().unwrap();
    let row = saved_row(&s);
    assert_eq!(
        row.iter().map(|e| (e.id.as_str(), e.offset, e.state)).collect::<Vec<_>>(),
        [("cave-stone", 2048, packs::State::Removed), ("lunar-dust", 2303, packs::State::Required)]
    );
    assert_eq!(row[0].names, ["slate"], "a removed pack's names are kept");
    // the removed pack's id is no longer placeable
    let mut rx = join(&mut s);
    s.message(1, ToServer::Edit { id: 1, cell: [1, 2, 1], block: 2048 });
    assert_eq!(s.world.get([1, 2, 1]), 0);
    assert!(drain(&mut rx).iter().any(|m| matches!(m, ToClient::Refused { why: Why::NoSuchBlock, .. })));
    // and a Build palette has no placeholder in it
    assert_eq!(s.build_palette.as_ref().unwrap().1.len(), s.cfg.palette.len() + 1);
}

/// The `packs` row as the database holds it.
fn saved_row(s: &WorldState) -> Vec<packs::Entry> {
    let row: String = s.db.query_row("SELECT value FROM meta WHERE key = 'packs'", [], |r| r.get(0)).unwrap();
    packs::read_row(Some(&row)).unwrap()
}

/// Changes the closed world's Settings entity to require `required`, as the editor would.
fn set_required(d: &Path, required: &[(&str, &str)]) {
    let list: Vec<_> = required.iter().map(|(id, h)| serde_json::json!({ "id": id, "blake3": h })).collect();
    let settings = Component::Settings(Settings { json: serde_json::json!({ "packs": list }).to_string() });
    let db = rusqlite::Connection::open(d.join("w.db")).unwrap();
    db.execute("UPDATE entities SET data = ?1 WHERE name = 'vox::Settings'", [wire::encode(&settings)]).unwrap();
}

/// Opens a world requiring `required`, saves it and closes it.
fn made(d: &Path, required: &[(&str, &str)]) {
    let mut s = WorldState::open(config(d, required)).unwrap();
    s.flush().unwrap();
}

fn set_meta(d: &Path, key: &str, value: &str) {
    let db = rusqlite::Connection::open(d.join("w.db")).unwrap();
    db.execute("UPDATE meta SET value = ?1 WHERE key = ?2", [value, key]).unwrap();
}

#[test]
fn a_saved_palette_that_is_not_a_prefix_of_the_merge_stops_the_world() {
    let d = dir("stale-palette");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate"]);
    made(&d, &[("cave-stone", &hash)]);
    let mut names = vox_core::palette_names(BLOCKS).unwrap();
    names.reverse();
    set_meta(&d, "palette", &serde_json::to_string(&names).unwrap());
    let err = WorldState::open(config(&d, &[])).err().expect("refused");
    assert!(err.contains("saved palette"), "{err}");
}

#[test]
fn a_packs_row_that_does_not_read_stops_the_world() {
    let d = dir("corrupt-row");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate"]);
    made(&d, &[("cave-stone", &hash)]);
    for bad in ["{}", "not json", r#"[{"id":"cave-stone","offset":2048}]"#] {
        set_meta(&d, "packs", bad);
        let err = WorldState::open(config(&d, &[])).err().expect("refused");
        assert!(err.contains("packs row"), "{bad}: {err}");
    }
}

#[test]
fn a_pack_added_again_after_its_removal_gets_its_old_range() {
    let d = dir("readded");
    let packs = d.join("packs");
    let a = make_pack(&packs, "cave-stone", &["slate"]);
    let b = make_pack(&packs, "lunar-dust", &["dust"]);
    made(&d, &[("cave-stone", &a)]);
    // removed (lunar-dust takes the next range) ...
    set_required(&d, &[("lunar-dust", &b)]);
    made(&d, &[]);
    // ... and required again, with both
    set_required(&d, &[("lunar-dust", &b), ("cave-stone", &a)]);
    let s = WorldState::open(config(&d, &[])).unwrap();
    let row = saved_row(&s);
    assert_eq!(
        row.iter().map(|e| (e.id.as_str(), e.offset, e.state)).collect::<Vec<_>>(),
        [("cave-stone", 2048, packs::State::Required), ("lunar-dust", 2303, packs::State::Required)]
    );
    let p = s.packs.as_ref().unwrap();
    assert_eq!(p.merged.names[2047], "cave-stone:slate");
    assert!(p.merged.is_defined(2048));
}

#[test]
fn a_new_version_may_append_blocks_and_not_rename_them() {
    let d = dir("upgrade");
    let packs = d.join("packs");
    let v1 = make_pack(&packs, "cave-stone", &["slate"]);
    made(&d, &[("cave-stone", &v1)]);
    // appending: accepted, and the row follows the new pack
    let v2 = make_pack(&packs, "cave-stone", &["slate", "chalk"]);
    set_required(&d, &[("cave-stone", &v2)]);
    let s = WorldState::open(config(&d, &[])).unwrap();
    let row = saved_row(&s);
    assert_eq!(row[0].names, ["slate", "chalk"]);
    assert_eq!(row[0].blake3, v2);
    assert_eq!(s.packs.as_ref().unwrap().merged.names[2048], "cave-stone:chalk");
    drop(s);
    // renaming a block the world has saved, removing one or reordering: refused, naming the pack
    for blocks in [&["stone2", "chalk"][..], &["slate"][..], &["chalk", "slate"][..]] {
        let bad = make_pack(&packs, "cave-stone", blocks);
        set_required(&d, &[("cave-stone", &bad)]);
        let err = WorldState::open(config(&d, &[])).err().expect("refused");
        assert!(err.contains("cave-stone") && err.contains("append"), "{blocks:?}: {err}");
    }
    // the refusals changed nothing: the row still holds the accepted version
    set_required(&d, &[("cave-stone", &v2)]);
    assert_eq!(saved_row(&WorldState::open(config(&d, &[])).unwrap())[0].blake3, v2);
}

#[test]
fn a_start_saves_the_row_it_changed() {
    let d = dir("row-at-start");
    let packs = d.join("packs");
    let v1 = make_pack(&packs, "cave-stone", &["slate"]);
    made(&d, &[("cave-stone", &v1)]);
    set_required(&d, &[]);
    // the editor changed the settings while the world ran, so the settings row already says so
    // and the start has nothing else to flush: only the open-time write can save the packs row
    set_meta(&d, "settings", &serde_json::json!({ "packs": [] }).to_string());
    // opened and closed with no flush in between
    drop(WorldState::open(config(&d, &[])).unwrap());
    let s = WorldState::open(config(&d, &[])).unwrap();
    assert_eq!(saved_row(&s)[0].state, packs::State::Removed);
}

#[test]
fn packs_come_after_welcome_and_before_the_first_chunk() {
    let d = dir("wire");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate", "chalk"]);
    let mut s = WorldState::open(config(&d, &[("cave-stone", &hash)])).unwrap();
    let mut rx = join(&mut s);
    let got = drain(&mut rx);
    let at = |f: &dyn Fn(&ToClient) -> bool| got.iter().position(f);
    let welcome = at(&|m| matches!(m, ToClient::Welcome { .. })).expect("welcome");
    let packs = at(&|m| matches!(m, ToClient::Packs { .. })).expect("packs");
    let chunk = at(&|m| matches!(m, ToClient::Chunk { .. })).expect("a chunk");
    assert!(welcome < packs && packs < chunk, "{welcome} {packs} {chunk}");
    let ToClient::Packs { required } = &got[packs] else { unreachable!() };
    assert_eq!(
        required,
        &[wire::PackRef { id: "cave-stone".into(), version: "1.0.0".into(), blake3: hash, offset: 2048, count: 2 }]
    );
    assert!(wire::sane_packs(required));
    assert_eq!(got.iter().filter(|m| matches!(m, ToClient::Packs { .. })).count(), 1);
}

#[test]
fn a_world_without_packs_sends_none() {
    let d = dir("wire-none");
    let mut c = config(&d, &[]);
    c.packs = None;
    let mut s = WorldState::open(c).unwrap();
    let got = drain(&mut join(&mut s));
    assert!(got.iter().any(|m| matches!(m, ToClient::Welcome { .. })));
    assert!(!got.iter().any(|m| matches!(m, ToClient::Packs { .. })));
    drop(s);
    // nor does a world whose packs were all removed: no list to send
    let d = dir("wire-removed");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate"]);
    made(&d, &[("cave-stone", &hash)]);
    set_required(&d, &[]);
    let mut s = WorldState::open(config(&d, &[])).unwrap();
    assert!(!drain(&mut join(&mut s)).iter().any(|m| matches!(m, ToClient::Packs { .. })));
}

/// A world holding `cave-stone` (ids 2048, 2049) with snapshots, a stone floor, pack blocks at
/// two cells and a char state on one of them; saved and closed. Returns the pack's hash.
fn with_pack_cells(d: &Path) -> String {
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate", "chalk"]);
    let mut c = config(d, &[("cave-stone", &hash)]);
    c.snapshots = Some(d.join("snaps"));
    let mut s = WorldState::open(c).unwrap();
    let _rx = join(&mut s);
    s.message(1, ToServer::Edit { id: 1, cell: [1, 2, 1], block: 2048 });
    s.message(1, ToServer::Edit { id: 2, cell: [2, 2, 1], block: 2049 });
    s.world.set_state([1, 2, 1], vox_core::state::Kind::Char, 3).unwrap();
    s.state_dirty.insert(ChunkKey::of([1, 2, 1]));
    s.flush().unwrap();
    hash
}

fn with_snaps(d: &Path, required: &[(&str, &str)]) -> Config {
    let mut c = config(d, required);
    c.snapshots = Some(d.join("snaps"));
    c
}

#[test]
fn dropping_a_pack_is_refused_without_snapshots_or_while_required() {
    let d = dir("drop-refused");
    let hash = with_pack_cells(&d);
    // still required
    let err = drop_pack(with_snaps(&d, &[("cave-stone", &hash)]), "cave-stone").unwrap_err();
    assert!(err.contains("still required"), "{err}");
    set_required(&d, &[]);
    // no snapshot store
    let mut c = config(&d, &[]);
    c.snapshots = None;
    let err = drop_pack(c, "cave-stone").unwrap_err();
    assert!(err.contains("snapshots"), "{err}");
    // a pack the world never held
    let err = drop_pack(with_snaps(&d, &[]), "lunar-dust").unwrap_err();
    assert!(err.contains("never held"), "{err}");
    // nothing changed
    let s = WorldState::open(with_snaps(&d, &[])).unwrap();
    assert_eq!(s.world.get([1, 2, 1]), 2048);
    assert_eq!(saved_row(&s)[0].state, packs::State::Removed);
}

#[test]
fn a_dropped_pack_is_air_with_its_range_kept() {
    let d = dir("drop");
    let hash = with_pack_cells(&d);
    set_required(&d, &[]);
    let what = drop_pack(with_snaps(&d, &[]), "cave-stone").unwrap();
    assert!(what.contains("2 cells in 1 chunks"), "{what}");

    let s = WorldState::open(with_snaps(&d, &[])).unwrap();
    // the pack's cells are air, the base's floor is not, and the state went with the block
    assert_eq!(s.world.get([1, 2, 1]), 0);
    assert_eq!(s.world.get([2, 2, 1]), 0);
    assert_ne!(s.world.get([0, -1, 0]), 0);
    assert_eq!(s.world.state([1, 2, 1], vox_core::state::Kind::Char), 0);
    let rows: i64 = s.db.query_row("SELECT COUNT(*) FROM chunk_state", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 0);
    // the row says dropped and keeps the range and the names
    let row = saved_row(&s);
    assert_eq!((row[0].id.as_str(), row[0].offset, row[0].state), ("cave-stone", 2048, packs::State::Dropped));
    assert_eq!(row[0].names, ["slate", "chalk"]);
    // dropping again changes nothing
    drop(s);
    let again = drop_pack(with_snaps(&d, &[]), "cave-stone").unwrap();
    assert!(again.contains("already dropped"), "{again}");

    // a snapshot was taken before the drop: the oldest still holds the pack's block
    let snaps = vox_format::Snapshots::new(SnapStore::open(&d.join("snaps"), None).unwrap());
    let list = snaps.list().unwrap();
    assert!(list.len() >= 2, "{} snapshots", list.len());
    let ids_in = |m: &vox_format::Manifest| -> Vec<u16> {
        let mut ids = Vec::new();
        for z in snaps.zones(m).unwrap() {
            for (_, c) in z.decode_chunks().unwrap() {
                ids.push(c.get([1, 2, 1]));
            }
        }
        ids
    };
    assert!(ids_in(&list[0]).contains(&2048));
    assert!(!ids_in(list.last().unwrap()).contains(&2048));

    // the pack required again takes its old range back
    set_required(&d, &[("cave-stone", &hash)]);
    let s = WorldState::open(with_snaps(&d, &[("cave-stone", &hash)])).unwrap();
    let row = saved_row(&s);
    assert_eq!((row[0].offset, row[0].state), (2048, packs::State::Required));
    assert_eq!(s.world.get([1, 2, 1]), 0);
}

#[test]
fn a_shape_variant_takes_its_bases_far_class_in_a_pack_world() {
    const SHAPES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/shapes.json"));
    let d = dir("far-variant");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate"]);
    let mut c = config(&d, &[("cave-stone", &hash)]);
    // the expanded palette, as main and the host give it: the bases, then the shape variants
    c.palette = vox_core::palette_names_with(BLOCKS, SHAPES).unwrap();
    let s = WorldState::open(c).unwrap();
    let at = |name: &str| s.cfg.palette.iter().position(|n| n == name).map(|i| i as u16 + 1).unwrap();
    let stair = at("planks_stairs_n_bottom");
    assert_eq!(s.cfg.far_classes.base(stair), at("planks"), "a variant counts as its base");
    assert_eq!(s.cfg.far_classes.base(2048), 2048, "a pack block is its own base");
}

#[test]
fn a_snapshot_of_a_pack_world_restores_pack_ids() {
    let d = dir("snapshot");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate", "chalk"]);
    let mut c = config(&d, &[("cave-stone", &hash)]);
    c.snapshots = Some(d.join("snaps"));
    let mut s = WorldState::open(c).unwrap();
    let _rx = join(&mut s);
    s.message(1, ToServer::Edit { id: 1, cell: [1, 2, 1], block: 2048 });
    s.flush().unwrap();
    s.snapshot().unwrap();
    let taken = s.snap_prev.clone().expect("a snapshot");
    assert!(taken.packs.is_some(), "the manifest records the pack identity");
    assert_eq!(taken.packs, s.packs.as_ref().unwrap().identity());
    // a later edit, then back to the snapshot
    s.message(1, ToServer::Edit { id: 2, cell: [2, 2, 1], block: 2049 });
    assert_eq!(s.world.get([2, 2, 1]), 2049);
    s.restore(&Restore::Snapshot(taken.id.clone())).unwrap();
    assert_eq!(s.world.get([1, 2, 1]), 2048, "the pack's id came back");
    assert_eq!(s.world.get([2, 2, 1]), 0);
    // the world holds the merged ids after a restore, so a pack id can still be placed
    assert_eq!(s.world.kinds, 2302);
    s.message(1, ToServer::Edit { id: 3, cell: [3, 2, 1], block: 2049 });
    assert_eq!(s.world.get([3, 2, 1]), 2049);
}

/// The official test key, and a folder of signed packs: `vox` and `vox-textures` (the defaults,
/// so a world needs no settings for them), the second with a block `tower` that joins the palette
/// as `vox-textures:tower`.
fn signed_folder(d: &Path) -> std::path::PathBuf {
    let folder = d.join("signed");
    let key = vox_core::auth::key_from_seed([7; 32]);
    signed_blocks(&folder, &key, "vox", br#"{"blocks":[{"name":"grass"}]}"#);
    signed_blocks(&folder, &key, "vox-textures", br#"{"blocks":[{"name":"tower"}]}"#);
    folder
}

/// Writes a signed pack of one `blocks.json` file into `folder`: the file by its hash, the signed
/// manifest by its id, and the head by publisher and name (the layout `PackStore` reads).
fn signed_blocks(folder: &Path, key: &vox_core::auth::SigningKey, name: &str, body: &[u8]) {
    use vox_core::signed_pack::{Entry, FORMAT, Kind, Manifest, key_hex, pack_id, sign};
    let entry = Entry {
        path: "blocks.json".into(),
        kind: Kind::Blocks,
        format: "json".into(),
        px: 0,
        len: body.len() as u64,
        hash: pack_id(body).0,
    };
    let m = Manifest {
        format: FORMAT,
        name: name.into(),
        version: 1,
        publisher: key.verifying_key().to_bytes(),
        depends: Vec::new(),
        entries: vec![entry],
        mirrors: Vec::new(),
    };
    let signed = sign(&m, key);
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join(pack_id(body).to_hex()), body).unwrap();
    std::fs::write(folder.join(pack_id(&signed).to_hex()), &signed).unwrap();
    let head = folder.join("heads").join(key_hex(&key.verifying_key().to_bytes()));
    std::fs::create_dir_all(&head).unwrap();
    std::fs::write(head.join(name), &signed).unwrap();
}

/// `c` with the signed folder, and the test key as its official key.
fn with_signed(mut c: Config, folder: &Path) -> Config {
    c.signed_packs = Some(folder.to_path_buf());
    c.official_key = Some(vox_core::auth::key_from_seed([7; 32]).verifying_key().to_bytes());
    c
}

#[test]
fn a_content_pack_and_a_signed_block_refuse_a_fresh_world() {
    let d = dir("signed-and-content");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate"]);
    let folder = signed_folder(&d);
    let c = with_signed(config(&d, &[("cave-stone", &hash)]), &folder);
    let err = WorldState::open(c).err().expect("refused");
    assert!(err.contains("a world can't use content packs and signed packs that add blocks together"), "{err}");
}

#[test]
fn a_saved_signed_block_refuses_a_content_pack_on_reopen() {
    let d = dir("signed-then-content");
    let hash = make_pack(&d.join("packs"), "cave-stone", &["slate"]);
    let folder = signed_folder(&d);
    // the world opens with the signed packs alone: `vox-textures:tower` is in its saved palette
    let mut c = config(&d, &[]);
    c.packs = None;
    let mut s = WorldState::open(with_signed(c, &folder)).unwrap();
    assert_eq!(s.cfg.palette.last().map(String::as_str), Some("vox-textures:tower"));
    s.flush().unwrap();
    drop(s);
    // then the owner requires a content pack: the same refusal, not a palette mismatch
    set_required(&d, &[("cave-stone", &hash)]);
    let c = with_signed(config(&d, &[("cave-stone", &hash)]), &folder);
    let err = WorldState::open(c).err().expect("refused");
    assert!(err.contains("a world can't use content packs and signed packs that add blocks together"), "{err}");
}
