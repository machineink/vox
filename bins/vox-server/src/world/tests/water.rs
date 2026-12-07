//! Water's hook in the world (docs/design/water.md, sections 6 and 10): a basin floods and its
//! flow goes out as edits under `WATER_PLAYER`, not to the `edits` table; a reopened world settles
//! as it would have; an edit that opens a dam wakes the water; a flooded chunk is measured against
//! `WATER_BULK_CHUNK`.

use crate::world::*;
use vox_core::wire::WATER_PLAYER;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-water-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

/// A world with the real palette, in dry air (no rain), fire off.
fn open(db: &str) -> WorldState {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(db, palette);
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.fire = false;
    let mut s = WorldState::open(c).unwrap();
    s.sim_env_override = Some(sim::Env::dry());
    s
}

fn id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
}

/// A block put as a build would put it: the chunk is dirty, so a flush saves it.
fn put(s: &mut WorldState, c: Cell, block: u16) {
    s.world.set(c, block);
    s.mark_dirty(ChunkKey::of(c));
}

/// A stone floor under a basin of stone walls, four high, with one source of water in it. The
/// basin is x and z in 0 to 7; the source sits at (1, 1, 1).
fn basin(s: &mut WorldState) {
    let stone = id(s, "stone");
    for x in -1..=8 {
        for z in -1..=8 {
            put(s, [x, 0, z], stone);
        }
    }
    for y in 1..=4 {
        for i in -1..=8 {
            put(s, [i, y, -1], stone);
            put(s, [i, y, 8], stone);
            put(s, [-1, y, i], stone);
            put(s, [8, y, i], stone);
        }
    }
    let source = [1, 1, 1];
    put(s, source, id(s, "water"));
    s.water.wake(source);
}

/// Every cell of the basin that holds flowing water (not the source), with its block.
fn flowing(s: &WorldState) -> Vec<(Cell, u16)> {
    let mut out = Vec::new();
    for x in 0..8 {
        for y in 1..=4 {
            for z in 0..8 {
                let c = [x, y, z];
                let b = s.world.get(c);
                if s.rules.water_level(b).is_some() && !s.rules.water_source(b) {
                    out.push((c, b));
                }
            }
        }
    }
    out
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

fn edits_rows(s: &mut WorldState) -> i64 {
    s.flush().unwrap();
    s.db.query_row("SELECT COUNT(*) FROM edits", [], |r| r.get(0)).unwrap()
}

#[test]
fn a_basin_floods_and_its_flow_goes_out_as_water_player_edits() {
    let path = db("basin");
    let mut s = open(&path);
    basin(&mut s);
    let (tx, mut rx) = mpsc::channel(4096);
    s.join(1, tx, PROTOCOL, "Ann".into(), vec![], None, None, None);
    drain(&mut rx);
    let log_before = s.log.len();
    let seq_before = s.seq;

    s.sim_run(40);

    assert!(!flowing(&s).is_empty(), "the source did not spread");
    assert!(s.rules.water_level(s.world.get([2, 1, 1])).is_some(), "no water two cells from the source");
    assert_eq!(s.world.get([1, 1, 1]), id(&s, "water"), "a source gave its water away");
    assert!(s.seq > seq_before, "the flow made no changes");
    assert_eq!(s.log.len(), log_before, "the flow was logged as edits");
    assert_eq!(edits_rows(&mut s), 0, "the flow wrote rows to the edits table");
    let mut flow_edits = 0;
    for m in drain(&mut rx) {
        if let ToClient::Edits(v) = m {
            for a in v {
                assert_eq!(a.player, WATER_PLAYER, "a flow edit went out under another player");
                assert!((0..8).contains(&a.cell[0]) && (0..8).contains(&a.cell[2]), "{:?}", a.cell);
                flow_edits += 1;
            }
        }
    }
    assert!(flow_edits > 0, "no flow edit reached the player");
}

#[test]
fn a_reopened_flood_goes_on_as_it_would_have() {
    // one world run straight on, one closed and reopened after the flood has begun
    let (a, b) = (db("straight"), db("reopened"));
    let mut s = open(&a);
    basin(&mut s);
    s.sim_run(10);
    s.flush().unwrap();
    s.sim_run(40);
    let straight = flowing(&s);

    let mut t = open(&b);
    basin(&mut t);
    t.sim_run(10);
    t.flush().unwrap();
    drop(t);
    let mut t = open(&b);
    t.sim_run(40);
    assert_eq!(flowing(&t), straight, "a reopened flood settled differently");
}

#[test]
fn an_edit_that_opens_a_dam_lets_the_water_through() {
    let path = db("dam");
    let mut s = open(&path);
    basin(&mut s);
    // a dam of stone across the basin at x = 4, from the floor up to y = 4
    let stone = id(&s, "stone");
    for z in 0..8 {
        for y in 1..=4 {
            put(&mut s, [4, y, z], stone);
        }
    }
    s.water.wake([4, 1, 1]);
    s.sim_run(40);
    assert!(flowing(&s).iter().all(|(c, _)| c[0] < 4), "water got past the dam");

    // a player's edit, as `ToServer::Edit` makes it: the block, then the water woken
    let editor = Editor { name: "Ann".into(), account: None, player: 1, request: 0 };
    assert!(s.apply_block_edit([4, 1, 1], 0, editor).is_ok());
    s.sim_run(40);
    assert!(flowing(&s).iter().any(|(c, _)| c[0] >= 4), "an opened dam did not wake the water");
}

#[test]
fn a_flooded_chunk_is_measured() {
    let path = db("measure");
    let mut s = open(&path);
    // a lake slab in one chunk: a stone floor ten blocks deep, flowing water up to y = 15, and a
    // surface that slopes from level 8 at x = 0 to level 1 at x = 31. Runs of one block (the
    // worst case for the encoding) are not what a flood makes, so this is the measured case.
    let stone = id(&s, "stone");
    let levels: Vec<u16> = (1..=8).map(|n| s.rules.block_for_level(n).unwrap()).collect();
    let n = vox_core::world::CHUNK;
    for x in 0..n {
        for y in 0..n {
            for z in 0..n {
                let b = match y {
                    0..10 => stone,
                    10..16 => levels[7],
                    16 => levels[(7 - x / 4) as usize],
                    _ => 0,
                };
                if b != 0 {
                    s.world.set([x, y, z], b);
                }
            }
        }
    }
    let key = ChunkKey::of([0, 0, 0]);
    let whole = wire::encode(&s.chunk_message(key).unwrap()).len();
    // one `Applied` as it goes out, at far coordinates (about 100 000 blocks: three bytes a
    // cell coordinate), its size the message's growth from an empty `Edits`
    let one = |seq| Applied { seq, player: WATER_PLAYER, id: 0, cell: [100_000, 9, -100_000], block: levels[0] };
    let empty = wire::encode(&ToClient::Edits(Vec::new())).len();
    let per_edit = wire::encode(&ToClient::Edits(vec![one(s.seq)])).len() - empty;
    eprintln!("a lake slab's whole chunk message: {whole} bytes; an edit: {per_edit} bytes; the bulk threshold is {WATER_BULK_CHUNK}");
    // a chunk over the threshold goes whole, so its edits cost more than the whole message:
    // (threshold + 1) edits must not be cheaper than the whole, and the threshold must not be
    // far under it (a chunk well under the whole would then go whole for no saving)
    assert!(whole <= (WATER_BULK_CHUNK + 1) * per_edit, "a whole chunk ({whole} bytes) is dearer than {WATER_BULK_CHUNK} + 1 edits");
    assert!(WATER_BULK_CHUNK * per_edit <= 2 * whole, "{WATER_BULK_CHUNK} edits are over twice the whole chunk ({whole} bytes)");
}

#[test]
fn a_plot_keeps_outside_water_out() {
    let path = db("plot-wall");
    let mut s = open(&path);
    basin(&mut s);
    // the basin's east half is a plot: the source's water reaches its west edge and stops there
    s.plots = vec![Plot { x0: 4, z0: 0, x1: 8, z1: 8, builders: vec![9] }];
    s.sim_run(40);
    let f = flowing(&s);
    assert!(f.iter().any(|(c, _)| c[0] == 3), "the water did not reach the plot's edge");
    assert!(f.iter().all(|(c, _)| c[0] < 4), "water got into the plot from outside");
}

#[test]
fn water_inside_a_plot_flows_out() {
    let path = db("plot-out");
    let mut s = open(&path);
    basin(&mut s);
    // the basin's west half is the plot and the source is in it: its water flows out, east
    s.plots = vec![Plot { x0: 0, z0: 0, x1: 4, z1: 8, builders: vec![9] }];
    s.sim_run(40);
    assert!(flowing(&s).iter().any(|(c, _)| c[0] >= 4), "water inside a plot did not flow out");
}

#[test]
fn hand_placing_takes_only_water_8_from_a_builder() {
    let path = db("hand");
    let mut s = open(&path);
    s.cfg.edit_rate = 1_000_000.0;
    // editors are asked the directory; the answers are kept here, so no question is asked
    let (asks_tx, mut asks) = mpsc::channel(16);
    s.editors = Some(asks_tx);
    let (tx1, mut ann) = mpsc::channel(16_384);
    s.join(1, tx1, PROTOCOL, "Ann".into(), vec![], Some(7), Some([0.5, 3.0, 0.5]), None);
    let (tx2, mut bob) = mpsc::channel(16_384);
    s.join(2, tx2, PROTOCOL, "Bob".into(), vec![], Some(8), Some([0.5, 3.0, 0.5]), None);
    while asks.try_recv().is_ok() {}
    s.editor_answer(1, 7, Some(true));
    s.editor_answer(2, 8, Some(false));
    let (water, water3, water8) = (id(&s, "water"), id(&s, "water_3"), id(&s, "water_8"));
    // a builder: a source and a level-3 cell are refused; one cell of water_8 is placed
    s.message(2, ToServer::Edit { id: 1, cell: [1, 2, 1], block: water });
    s.message(2, ToServer::Edit { id: 2, cell: [2, 2, 1], block: water3 });
    s.message(2, ToServer::Edit { id: 3, cell: [3, 2, 1], block: water8 });
    assert_eq!(s.world.get([1, 2, 1]), 0);
    assert_eq!(s.world.get([2, 2, 1]), 0);
    assert_eq!(s.world.get([3, 2, 1]), water8);
    let got = drain(&mut bob);
    assert!(got.iter().any(|m| matches!(m, ToClient::Refused { id: 1, why: Why::NoSuchBlock })));
    assert!(got.iter().any(|m| matches!(m, ToClient::Refused { id: 2, why: Why::NoSuchBlock })));
    assert!(!got.iter().any(|m| matches!(m, ToClient::Refused { id: 3, .. })));
    // an editor places a source and a level-3 cell
    s.message(1, ToServer::Edit { id: 4, cell: [1, 2, 2], block: water });
    s.message(1, ToServer::Edit { id: 5, cell: [2, 2, 2], block: water3 });
    assert_eq!(s.world.get([1, 2, 2]), water);
    assert_eq!(s.world.get([2, 2, 2]), water3);
    assert!(!drain(&mut ann).iter().any(|m| matches!(m, ToClient::Refused { .. })));
}
