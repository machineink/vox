//! The light queue on the world thread (docs/design/light.md, sections 2.4 and 2.9): what feeds it,
//! that a fill queues its chunks and not its cells, that a tick's drain is resumable, that a placed
//! lamp lights its room within a few ticks, and that an edit is confirmed before its light is drawn.
//! No socket: edits go through `message`, batches through `build_step`, the light through `light_drain`.

use crate::world::*;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

/// Where the test player stands (feet, in blocks): every cell these tests edit is in reach.
const AT: [f32; 3] = [0.5, 3.0, 0.5];

/// A world with the real palette, so that `lamp` glows, and with everyone allowed to edit.
fn open(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-light-queue-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vox_core::palette_names(BLOCKS).unwrap());
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.edit_rate = 1_000_000.0;
    let mut s = WorldState::open(c).unwrap();
    s.cfg.editors_all = true;
    s
}

fn id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
}

/// A player on `conn` standing at `AT`. The receiver must live as long as the test.
fn join(s: &mut WorldState, conn: u64) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], Some(7), Some(AT), None);
    rx
}

/// Everything waiting in a player's channel, decoded.
fn drain(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

/// Runs `build_step` until no job is queued (the ticks, without the clock).
fn finish(s: &mut WorldState) {
    for _ in 0..10_000 {
        if s.builds.is_empty() {
            return;
        }
        s.build_step();
    }
    panic!("the queue did not empty");
}

/// A sealed stone room: a 5 x 5 x 5 box of stone at x and z 0 to 4 and y 1 to 5, hollow inside
/// (x and z 1 to 3, y 2 to 4). It has no opening and no roof open to the sky.
fn sealed_room(s: &mut WorldState) {
    let stone = id(s, "stone");
    for x in 0..=4 {
        for y in 1..=5 {
            for z in 0..=4 {
                let shell = x == 0 || x == 4 || z == 0 || z == 4 || y == 1 || y == 5;
                if shell {
                    s.world.set([x, y, z], stone);
                }
            }
        }
    }
}

#[test]
fn a_fill_queues_its_chunks_once_per_batch_and_no_cells() {
    let mut s = open("fill-entries");
    let _rx = join(&mut s, 1);
    // 64 cubed from y 1 to 64: 262,144 cells in 64 batches of BUILD_PER_TICK, over 3 x 2 x 2 chunks
    s.message(1, ToServer::Fill { id: 70, min: [0, 1, 0], max: [63, 64, 63], block: 1, mode: edit::FillMode::Solid });
    finish(&mut s);
    assert_eq!(s.world.get([63, 64, 63]), 1, "the fill is in");
    assert_eq!(s.relights.edit_entries, 0, "a fill queues no cell");
    let batches = (64 * 64 * 64) / BUILD_PER_TICK;
    let touched = 3 * 2 * 2;
    assert!(s.relights.chunk_entries >= touched as u64, "every chunk it touched is queued: {}", s.relights.chunk_entries);
    assert!(s.relights.chunk_entries <= (batches * touched) as u64, "at most one entry per chunk per batch: {}", s.relights.chunk_entries);
}

#[test]
fn a_fill_relight_drains_over_several_ticks() {
    let mut s = open("fill-drain");
    let _rx = join(&mut s, 1);
    s.message(1, ToServer::Fill { id: 71, min: [0, 1, 0], max: [63, 64, 63], block: 1, mode: edit::FillMode::Solid });
    finish(&mut s);
    // a tick spends at most LIGHT_CELLS_PER_TICK, so one drain cannot finish twelve whole chunks
    s.light_drain();
    assert!(!s.relights.is_empty(), "one tick does not finish the fill's light");
    let mut ticks = 1;
    while !s.relights.is_empty() && ticks < 100_000 {
        s.light_drain();
        ticks += 1;
    }
    assert!(s.relights.is_empty(), "the light converges");
    assert!(ticks > 1, "the drain took {ticks} ticks");
}

#[test]
fn an_edit_is_confirmed_before_its_light_is_drawn() {
    let mut s = open("confirm-first");
    let mut rx = join(&mut s, 1);
    sealed_room(&mut s);
    let lamp = id(&s, "lamp");
    s.message(1, ToServer::Edit { id: 5, cell: [2, 3, 2], block: lamp });
    // the block is in and the player has its confirmation, while the light is still owed
    assert_eq!(s.world.get([2, 3, 2]), lamp);
    let got = drain(&mut rx);
    assert!(
        got.iter().any(|m| matches!(m, ToClient::Edits(v) if v.iter().any(|a| a.cell == [2, 3, 2] && a.block == lamp))),
        "the edit is confirmed before any drain"
    );
    assert!(!s.relights.is_empty(), "its light waits for the tick");
}

#[test]
fn a_placed_lamp_lights_its_room_within_a_few_ticks() {
    let mut s = open("lamp-room");
    let _rx = join(&mut s, 1);
    sealed_room(&mut s);
    let lamp = id(&s, "lamp");
    s.message(1, ToServer::Edit { id: 6, cell: [2, 3, 2], block: lamp });
    let mut ticks = 0;
    while !s.relights.is_empty() && ticks < 4 {
        s.light_drain();
        ticks += 1;
    }
    assert!(ticks <= 4, "the lamp's light took more than four ticks");
    assert!(s.relights.is_empty(), "the lamp's light is done");
    // a cell in the room, a few cells from the lamp, is lit by it
    let (_, block) = s.light_at([1, 2, 1]);
    assert!(block > 0, "the room's block light is {block}");
}

/// A player's view that holds the chunks in `held` as if they had been sent (`Interest::holds`), and
/// nothing else. Its centre is far from every test edit, so its streaming sends nothing here.
fn view_holding(s: &WorldState, held: &[ChunkKey]) -> crate::interest::Interest {
    let view = vox_core::wire::View { centre: ChunkKey([1000, 0, 1000]), radius: 1, rings: 0, budget_kbps: 0 };
    let mut i = crate::interest::Interest::new(view, crate::interest::Limits::new(16.0, 0), s.world.bounds);
    for k in held {
        i.mark_sent(*k);
    }
    i
}

/// Gives every loaded chunk its sky light, as the light thread would (`sky_pass` lights the listed
/// chunks from the sky). An edit only moves light that is already there: an unlit chunk reads dark
/// to a fill, so a fill in one would not raise the cells above it.
fn sky_light_all(s: &mut WorldState) {
    let keys: Vec<ChunkKey> = s.world.chunk_keys().collect();
    let _ = vox_core::light::sky_pass(&s.world, &|id: u16| id != 0, &keys, &mut s.light);
    for k in keys {
        let v = s.world.chunk(k).unwrap().version;
        s.light_versions.insert(k, v);
    }
}

/// The chunk keys of the `ChunkLight` messages in `msgs`, in order.
fn light_keys(msgs: &[ToClient]) -> Vec<ChunkKey> {
    msgs.iter().filter_map(|m| if let ToClient::ChunkLight { key, .. } = m { Some(*key) } else { None }).collect()
}

/// Asserts that a client holding `light` for chunk `k` shows the server's light in every cell of it.
fn same_as_server(s: &WorldState, k: ChunkKey, light: &vox_core::light::ChunkLight) {
    let n = vox_core::world::CHUNK;
    let o = k.0.map(|v| v * n);
    for y in 0..n {
        for z in 0..n {
            for x in 0..n {
                let c = [o[0] + x, o[1] + y, o[2] + z];
                assert_eq!(light.get(vox_core::light::cell_index(c)), s.light_at(c), "cell {c:?} of {k:?}");
            }
        }
    }
}

#[test]
fn a_lamp_in_a_dark_room_sends_its_chunks_light_to_a_holder_and_not_to_others() {
    let mut s = open("lamp-send");
    let mut rx_a = join(&mut s, 1);
    let mut rx_b = join(&mut s, 2);
    sealed_room(&mut s);
    let room = ChunkKey::of([2, 3, 2]);
    s.players.get_mut(&1).unwrap().interest = Some(view_holding(&s, &[room]));
    s.players.get_mut(&2).unwrap().interest = Some(view_holding(&s, &[]));
    drain(&mut rx_a);
    drain(&mut rx_b);
    let lamp = id(&s, "lamp");
    s.message(1, ToServer::Edit { id: 7, cell: [2, 3, 2], block: lamp });
    let mut a = Vec::new();
    let mut b = Vec::new();
    for _ in 0..100 {
        s.light_drain();
        // the sends are paced (`LIGHT_SENDS_PER_TICK`), so a tick's step may not send them all
        s.light_send_step();
        a.extend(drain(&mut rx_a));
        b.extend(drain(&mut rx_b));
        if s.relights.is_empty() && s.light_sends.is_empty() {
            break;
        }
    }
    assert!(s.relights.is_empty(), "the lamp's light settled");
    assert_eq!(light_keys(&a), vec![room], "the holder is sent the room's light, once");
    assert!(light_keys(&b).is_empty(), "a player who does not hold the room is sent no light");
    let sent = a.iter().find_map(|m| if let ToClient::ChunkLight { key, data } = m { (*key == room).then(|| vox_core::light::ChunkLight::decode(data).unwrap()) } else { None });
    same_as_server(&s, room, &sent.expect("the room's light was sent"));
}

/// The bound the reviewer of bead `vox-lo1.18` asked for: a settled fill can move hundreds of
/// chunks, and each send encodes about 32k cells once and the message again per holder. Sending
/// them all on the tick they settle is unbounded work on the world thread, which is exactly what
/// the two outages of 2026-12-04 were. At most `LIGHT_SENDS_PER_TICK` go out a tick.
#[test]
fn a_settled_fill_sends_at_most_its_tick_of_chunks() {
    let mut s = open("send-bound");
    let mut rx = join(&mut s, 1);
    sky_light_all(&mut s);
    drain(&mut rx);
    s.message(1, ToServer::Fill { id: 73, min: [0, 1, 0], max: [63, 1, 63], block: 1, mode: edit::FillMode::Solid });
    finish(&mut s);
    while !s.relights.is_empty() {
        s.light_drain();
    }
    assert!(!s.light_sends.is_empty(), "a real fill queues its chunks rather than sending them at once");
    // this little world's fill moves only a few chunks; the bound is what matters, so the queue
    // is filled to well past a tick's worth with the chunks the world holds
    let owed = light::LIGHT_SENDS_PER_TICK * 3 + 1;
    let held: Vec<ChunkKey> = s.world.chunk_keys().collect();
    s.light_sends.clear();
    // the keys repeat where the world is small: what is bounded is the sends a tick, not the
    // chunks a world has
    s.light_sends.extend((0..owed).map(|i| held[i % held.len()]));
    let mut ticks = 0;
    while !s.light_sends.is_empty() {
        let before = s.light_sends.len();
        s.light_send_step();
        let sent = before - s.light_sends.len();
        assert!(sent <= light::LIGHT_SENDS_PER_TICK, "a tick sent {sent} chunks");
        ticks += 1;
        assert!(ticks < 10_000, "the queue drains");
    }
    assert!(ticks >= owed.div_ceil(light::LIGHT_SENDS_PER_TICK), "{owed} chunks took {ticks} ticks");
    let light = drain(&mut rx).into_iter().filter(|m| matches!(m, ToClient::ChunkLight { .. })).count();
    assert!(light > 0 && light <= owed, "the owed chunks went out over those ticks: {light} of {owed}");
}

#[test]
fn a_fill_that_moves_several_chunks_sends_each_once_and_only_to_its_holders() {
    let mut s = open("fill-send");
    let mut rx_a = join(&mut s, 1);
    let mut rx_b = join(&mut s, 2);
    // stone at each corner column makes its chunks exist; the chunks then get their sky light, as
    // the light thread gives them, because a fill only moves light that is already there
    for (x, z) in [(1, 1), (33, 1), (1, 33), (33, 33)] {
        s.world.set([x, 5, z], 1);
    }
    sky_light_all(&mut s);
    // player 1 has no view here, so it is a holder of every chunk and the fill is checked by reach;
    // player 2 holds none of them
    s.players.get_mut(&2).unwrap().interest = Some(view_holding(&s, &[]));
    drain(&mut rx_a);
    drain(&mut rx_b);
    // a floor 64 by 64 at y 1: the sky below it goes dark, and the chunks round the floor change
    s.message(1, ToServer::Fill { id: 72, min: [0, 1, 0], max: [63, 1, 63], block: 1, mode: edit::FillMode::Solid });
    finish(&mut s);
    let mut a = Vec::new();
    let mut b = Vec::new();
    for _ in 0..100_000 {
        s.light_drain();
        s.light_send_step();
        a.extend(drain(&mut rx_a));
        b.extend(drain(&mut rx_b));
        if s.relights.is_empty() && s.light_sends.is_empty() {
            break;
        }
    }
    assert!(s.relights.is_empty(), "the fill's light settled");
    let keys = light_keys(&a);
    let mut once = keys.clone();
    once.sort();
    once.dedup();
    assert!(keys.len() >= 2, "a fill that moves several chunks sends several: {keys:?}");
    assert_eq!(once.len(), keys.len(), "each chunk is sent once: {keys:?}");
    assert!(light_keys(&b).is_empty(), "a player holding no chunk is sent no light");
    for k in &keys {
        let light = a.iter().find_map(|m| if let ToClient::ChunkLight { key, data } = m { (key == k).then(|| vox_core::light::ChunkLight::decode(data).unwrap()) } else { None });
        same_as_server(&s, *k, &light.expect("the chunk's light"));
    }
}

/// A player's edit is sent ahead of a fill's backlog (bead vox-0br.3). A fill's relights queue 100
/// chunks, which are not yet lit. A player's block edit near a lamp is relit ahead of them, and its chunk
/// is the first light sent to its holder, while the backlog still waits. A chunk that the backlog still
/// owes waits for the queue to empty before its light goes out, and is sent then, once.
#[test]
fn an_edit_is_sent_ahead_of_a_fills_backlog() {
    let mut s = open("edit-ahead");
    let mut rx = join(&mut s, 1);
    sealed_room(&mut s);
    let stone = id(&s, "stone");
    let lamp = id(&s, "lamp");
    let room = ChunkKey::of([2, 3, 2]);
    // 100 stone chunks in a patch 12 wide and 9 deep, four or more chunks from the room (the world's
    // bounds are 1,024 blocks across, so the patch must fit inside them): the fill's backlog
    let far = vox_core::world::CHUNK;
    let cell_of = |i: i32| [(4 + i % 12) * far + 2, 1, (i / 12) * far + 2];
    let backlog: Vec<ChunkKey> = (0..100)
        .map(|i: i32| {
            s.world.set(cell_of(i), stone);
            ChunkKey::of(cell_of(i))
        })
        .collect();
    let held: Vec<ChunkKey> = std::iter::once(room).chain(backlog.iter().copied()).collect();
    s.players.get_mut(&1).unwrap().interest = Some(view_holding(&s, &held));
    drain(&mut rx);
    for k in &backlog {
        s.light_queue_chunk(*k);
    }
    // the edit near the lamp, and a second edit inside the backlog's last chunk, which the queue has
    // not reached yet
    s.message(1, ToServer::Edit { id: 9, cell: [2, 3, 2], block: lamp });
    let last = [cell_of(99)[0], 3, cell_of(99)[2]];
    assert_eq!(ChunkKey::of(last), backlog[99], "the last edit is in the backlog's last chunk");
    s.world.set(last, lamp);
    s.light_queue_edit(last);
    assert!(!s.relights.is_empty(), "the backlog and the edits are queued");
    let mut a = Vec::new();
    s.light_drain();
    s.light_send_step();
    let first = drain(&mut rx);
    let first_keys = light_keys(&first);
    a.extend(first);
    assert_eq!(first_keys.first(), Some(&room), "the edit's chunk is the first light sent: {first_keys:?}");
    assert!(!s.relights.is_empty(), "the backlog is still queued when the edit's light goes out");
    assert!(!first_keys.contains(&ChunkKey::of(last)), "a chunk the backlog still owes waits");
    // the rest of the queue, and the sends, until nothing is left
    for _ in 0..100_000 {
        s.light_drain();
        s.light_send_step();
        a.extend(drain(&mut rx));
        if s.relights.is_empty() && s.light_sends.is_empty() && s.relights.edit_sends.is_empty() {
            break;
        }
    }
    assert!(s.relights.is_empty(), "the backlog's light settled");
    let all = light_keys(&a);
    assert_eq!(all.iter().filter(|k| **k == room).count(), 1, "the edit's chunk is sent once: {all:?}");
    assert_eq!(all.iter().filter(|k| **k == ChunkKey::of(last)).count(), 1, "the chunk the backlog owed is sent once: {all:?}");
    // what each chunk was last sent is the server's light, so nothing went out before it was final
    let sent = |key: ChunkKey| {
        a.iter().rev().find_map(|m| if let ToClient::ChunkLight { key: k, data } = m { (*k == key).then(|| vox_core::light::ChunkLight::decode(data).unwrap()) } else { None })
    };
    same_as_server(&s, room, &sent(room).expect("the room's light was sent"));
    same_as_server(&s, ChunkKey::of(last), &sent(ChunkKey::of(last)).expect("the chunk's light was sent"));
}

/// Bead vox-1eg.16.122: a chunk lit uniform open is not sent at a join (a fresh client reads a missing
/// chunk as open), but a holder that has the chunk dark under a roof must be sent the open light once the
/// roof is gone, or it keeps drawing the chunk dark.
#[test]
fn a_roof_removed_sends_the_open_light_to_a_holder() {
    let mut s = open("roof-off");
    let mut rx = join(&mut s, 1);
    let under = ChunkKey([1, 0, 1]);
    // The chunk under is all glass, which light passes (a chunk of air is not kept), shut in by stone: a
    // roof at y 32 and walls one block out from its sides, so that it is dark to the cell. The chunk
    // over it is glass above the roof, so that it is kept and the sky reaches down through it.
    let glass = id(&s, "glass");
    // the test world's rules take every block as solid; the real ones let glass through
    s.light_rules.clear = vox_core::octree::Classes::from_palette(&s.cfg.palette, BLOCKS).unwrap();
    for x in 31..=64 {
        for z in 31..=64 {
            let edge = x == 31 || x == 64 || z == 31 || z == 64;
            for y in 0..=63 {
                if y == 32 || edge {
                    s.world.set([x, y, z], 1);
                } else {
                    s.world.set([x, y, z], glass);
                }
            }
        }
    }
    let keys: Vec<ChunkKey> = s.world.chunk_keys().collect();
    let _ = vox_core::light::sky_pass(&s.world, &|i: u16| i != glass, &keys, &mut s.light);
    for k in keys {
        let v = s.world.chunk(k).unwrap().version;
        s.light_versions.insert(k, v);
    }
    let dark = s.light_of(under, s.world.chunk(under).unwrap().version).expect("the chunk is lit");
    assert!(dark.is_uniform() && dark.get(0) == (0, 0), "shut in, the chunk is uniform dark");
    s.players.get_mut(&1).unwrap().interest = Some(view_holding(&s, &[under]));
    drain(&mut rx);
    // the roof comes off, cell by cell as edits do
    for x in 32..64 {
        for z in 32..64 {
            s.world.set([x, 32, z], 0);
            s.light_queue_edit([x, 32, z]);
        }
    }
    let mut got = Vec::new();
    for _ in 0..100_000 {
        s.light_drain();
        s.light_send_step();
        got.extend(drain(&mut rx));
        if s.relights.is_empty() && s.light_sends.is_empty() {
            break;
        }
    }
    assert!(s.relights.is_empty(), "the light settled");
    let open = s.light_of(under, s.world.chunk(under).unwrap().version).expect("the chunk is lit again");
    assert!(open.is_uniform() && open.get(0) == (15, 0), "with the roof gone the chunk is uniform open");
    let sent: Vec<vox_core::light::ChunkLight> = got
        .into_iter()
        .filter_map(|m| if let ToClient::ChunkLight { key, data } = m { (key == under).then(|| vox_core::light::ChunkLight::decode(&data).unwrap()) } else { None })
        .collect();
    assert_eq!(sent.len(), 1, "the holder is sent the chunk's open light once");
    assert_eq!(sent[0], vox_core::light::ChunkLight::uniform(15, 0));
    // a joiner is still sent nothing for it: a missing chunk reads open
    assert!(s.chunk_light_message(under).is_none());
}
