//! The light the players' views make (`light_step`, `column_lit`; docs/design/light.md, section 2.3a): a
//! column is lit where a player can see it, on the light thread, and its chunks come back to the world;
//! a tick copies at most `LIGHT_FEED_PER_TICK` chunks; a column that leaves every view is let go with its
//! light; a chunk with no light reads as open.

use crate::world::*;
use crate::interest::{Interest, Limits};
use vox_core::wire::View;
use vox_core::world::Bounds;

/// The bounds the tests light: 10 x 3 x 10 chunks. Small, because a test runs in a debug build.
const LIT: Bounds = Bounds { lo: [-160, -32, -160], hi: [160, 64, 160] };

/// A world (one block kind, stone) and the receiver its light thread sends back on.
fn open(name: &str) -> (WorldState, mpsc::Receiver<Event>) {
    let dir = std::env::temp_dir().join(format!("vox-light-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["stone".into()]);
    c.name = "unit".into();
    c.edit_rate = 1_000_000.0;
    let mut s = WorldState::open(c).unwrap();
    s.world.bounds = LIT;
    let (tx, rx) = mpsc::channel(64);
    s.far_events = Some(tx);
    (s, rx)
}

/// A view of `centre` and `radius` (in chunks), as a client that sent one would have.
fn view(centre: [i32; 3], radius: u16, b: Bounds) -> Interest {
    Interest::new(View { centre: ChunkKey(centre), radius, rings: 0, budget_kbps: 0 }, Limits { radius: 16, rings: 0 }, b)
}

/// Ticks the light the way the event loop does, taking each column back as the loop would, until
/// `done` says the light is in. No tick may copy more than the budget.
fn pump(s: &mut WorldState, rx: &mut mpsc::Receiver<Event>, done: impl Fn(&WorldState) -> bool) {
    for _ in 0..200_000 {
        let n = s.light_step();
        assert!(n <= light::LIGHT_FEED_PER_TICK, "a tick copied {n} chunks, over the budget");
        while let Ok(ev) = rx.try_recv() {
            if let Event::ColumnLit { pass, col, chunks, ok } = ev {
                s.column_lit(pass, col, chunks, ok);
            }
        }
        if done(s) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
    panic!("the light did not land");
}

#[test]
fn a_chunk_with_no_light_yet_reads_as_open() {
    let (mut s, _rx) = open("open");
    // a pillar of stone: nothing is lit, so the air under it reads open
    for y in 0..3 {
        s.world.set([5, y, 5], 1);
    }
    assert_eq!(s.light_at([5, 1, 5]), (15, 0));
    assert!(s.light.get(ChunkKey::of([5, 1, 5])).is_none());
}

#[test]
fn a_world_over_the_old_cap_lights_the_columns_near_a_player() {
    let (mut s, mut rx) = open("over-cap");
    // 91 x 91 columns with a block in each: 8,281 stored chunks, more than the old whole-world pass allowed
    s.world.bounds = Bounds { lo: [0, 0, 0], hi: [91 * 32, 32, 91 * 32] };
    for x in 0..91 {
        for z in 0..91 {
            s.world.set([x * 32 + 1, 1, z * 32 + 1], 1);
        }
    }
    assert!(s.world.chunk_count() > 8192);
    // a watcher with a radius of 3 chunks: the 29 columns within it are lit, and no others
    s.watcher_interest.insert(1, view([10, 0, 10], 3, s.world.bounds));
    pump(&mut s, &mut rx, |s| s.light_cols.lit_count() >= 29);
    assert_eq!(s.light_cols.lit_count(), 29, "the columns inside the radius, and no more");
    assert!(s.light_cols.is_lit((10, 10)) && s.light_cols.is_lit((13, 10)) && !s.light_cols.is_lit((14, 10)));
    assert!(!s.light_cols.is_lit((80, 80)), "a column no view reaches is not lit");
    let k = ChunkKey([10, 0, 10]);
    assert!(s.light.get(k).is_some(), "the chunk near the player has its light");
    assert_eq!(s.light_versions.get(&k), s.world.chunk(k).map(|c| &c.version), "and it is the version it was lit at");
}

#[test]
fn a_column_that_leaves_every_view_is_let_go_and_one_at_the_edge_is_kept() {
    let (mut s, mut rx) = open("evict");
    // a row of stone along x, in the bounds (x runs -5 to 4 chunks, z -5 to 4)
    for x in -2..=2 {
        s.world.set([x * 32 + 1, 1, 1], 1);
    }
    s.watcher_interest.insert(1, view([0, 0, 0], 2, LIT));
    pump(&mut s, &mut rx, |s| s.light_cols.is_lit((0, 0)));
    let k = ChunkKey([0, 0, 0]);
    assert!(s.light.get(k).is_some());
    // one column over is inside the radius plus KEEP_BEYOND: nothing is let go, and no light is forgotten
    s.watcher_interest.insert(1, view([1, 0, 0], 2, LIT));
    s.light_step();
    assert!(s.light_cols.is_lit((0, 0)), "a column one step back keeps its light");
    assert!(s.light.get(k).is_some());
    // far off, the column has left every view: its light and its version go with it
    s.watcher_interest.insert(1, view([6, 0, 0], 1, LIT));
    s.light_step();
    assert!(!s.light_cols.is_lit((0, 0)));
    assert!(s.light.get(k).is_none(), "the light of a column outside every view is dropped");
    assert!(!s.light_versions.contains_key(&k));
}

#[test]
fn a_joining_player_is_sent_the_light_of_each_chunk_it_is_sent_blocks_for() {
    let (mut s, mut rx) = open("join-light");
    for y in 0..3 {
        s.world.set([5, y, 5], 1);
    }
    s.watcher_interest.insert(1, view([0, 0, 0], 3, LIT));
    pump(&mut s, &mut rx, |s| s.light_cols.is_lit((0, 0)));
    let mut joiner = view([0, 0, 0], 3, LIT);
    let got = joined_with(&mut s, &mut joiner);
    let chunks: Vec<ChunkKey> = got.iter().filter_map(|m| if let ToClient::Chunk { key, .. } = m { Some(*key) } else { None }).collect();
    assert!(!chunks.is_empty(), "the joiner was sent blocks");
    // the pillar's chunk is in shadow, so its light is sent, and it decodes to the light the thread made
    let lights: Vec<ChunkKey> = got.iter().filter_map(|m| if let ToClient::ChunkLight { key, .. } = m { Some(*key) } else { None }).collect();
    assert!(lights.contains(&ChunkKey::of([5, 1, 5])), "the pillar's chunk is sent its light: {lights:?}");
    for m in &got {
        if let ToClient::ChunkLight { key, data } = m {
            let sent = vox_core::light::ChunkLight::decode(data).unwrap();
            let v = s.world.chunk(*key).unwrap().version;
            assert_eq!(s.light_of(*key, v), Some(&sent), "chunk {key:?} is sent the light it was lit at");
        }
    }
    for k in &chunks {
        let v = s.world.chunk(*k).unwrap().version;
        let open = s.light_of(*k, v).is_none_or(|l| l.is_uniform() && l.get(0) == (15, 0));
        assert_eq!(lights.contains(k), !open, "chunk {k:?}: light sent iff it is not open");
    }
    assert!(lights.iter().all(|k| chunks.contains(k)), "light without blocks: {lights:?}");
}

/// A join sends at most `JOIN_CHUNKS` chunks before `Ready`, nearest first, and leaves the rest
/// of the view queued for the paced stream: a whole planet-tile view at once (about 9,000 chunks
/// and their light) overflowed the connection's queue and the player was dropped (vox.fail, 0.5.1).
#[test]
fn a_join_sends_the_nearest_chunks_first_and_streams_the_rest() {
    let (mut s, _rx) = open("join-burst");
    let wide = Bounds { lo: [-320, -32, -320], hi: [320, 64, 320] };
    s.world.bounds = wide;
    // one block in every chunk of 20 x 3 x 20: 1,200 chunks, more than a join sends
    for cx in -10..10 {
        for cy in -1..2 {
            for cz in -10..10 {
                s.world.set([cx * 32 + 1, cy * 32 + 1, cz * 32 + 1], 1);
            }
        }
    }
    let mut joiner = view([0, 0, 0], 16, wide);
    let got = joined_with(&mut s, &mut joiner);
    let ready = got.iter().position(|m| matches!(m, ToClient::Ready)).expect("Ready was sent");
    let before: Vec<ChunkKey> = got[..ready].iter().filter_map(|m| if let ToClient::Chunk { key, .. } = m { Some(*key) } else { None }).collect();
    assert_eq!(before.len(), JOIN_CHUNKS, "a join sends JOIN_CHUNKS chunks before Ready");
    assert!(!got[ready..].iter().any(|m| matches!(m, ToClient::Chunk { .. })), "no chunk after Ready in the join");
    // nearest first: none of the chunks sent is farther than any held back
    let d = |k: &ChunkKey| (k.0[0] as i64).pow(2) + (k.0[1] as i64).pow(2) + (k.0[2] as i64).pow(2);
    let far_sent = before.iter().map(d).max().unwrap();
    let rest = joiner.take_paced(1e9, |_| 1);
    assert!(!rest.is_empty(), "the rest of the view is still queued for the stream");
    assert!(rest.iter().all(|k| d(k) >= far_sent), "a nearer chunk was held back");
    assert!(rest.iter().all(|k| !before.contains(k)), "no chunk is sent twice");
}

/// What a player is sent when it joins with `i` as its view, decoded (`send_world`).
fn joined_with(s: &mut WorldState, i: &mut Interest) -> Vec<ToClient> {
    let (tx, mut rx) = mpsc::channel(65_536);
    assert!(s.send_world(&tx, 1, "P1", true, [0.0; 3], Some(i)), "the joiner was sent the world");
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

#[test]
fn a_chunk_lit_uniform_dark_sends_its_light_and_one_lit_open_sends_none() {
    let (mut s, _rx) = open("uniform-light");
    s.world.set([5, 0, 5], 1);
    let k = ChunkKey::of([5, 0, 5]);
    let v = s.world.chunk(k).unwrap().version;
    assert!(s.chunk_light_message(k).is_none(), "no pass has lit it: the client's open default is right");
    s.light.insert(k, vox_core::light::ChunkLight::uniform(0, 0));
    s.light_versions.insert(k, v);
    match s.chunk_light_message(k) {
        Some(ToClient::ChunkLight { key, data }) => {
            assert_eq!(key, k);
            // one run of every cell, dark: it reads back as the uniform dark chunk
            assert_eq!(vox_core::light::ChunkLight::decode(&data).unwrap(), vox_core::light::ChunkLight::uniform(0, 0));
            assert!(data.len() <= 4, "a uniform chunk is one run, {} bytes", data.len());
        }
        other => panic!("a uniform dark chunk must send its light: {other:?}"),
    }
    s.light.insert(k, vox_core::light::ChunkLight::uniform(15, 0));
    assert!(s.chunk_light_message(k).is_none(), "uniform open is the default: nothing is sent");
}

#[test]
fn the_worst_chunk_light_is_held_back_and_the_largest_sent_fits_a_message() {
    let (mut s, _rx) = open("worst-light");
    s.world.set([5, 0, 5], 1);
    let k = ChunkKey::of([5, 0, 5]);
    let v = s.world.chunk(k).unwrap().version;
    // every cell a run of its own (x alternates, the chunk being an even width): 32,768 runs of two bytes
    let mut worst = vox_core::light::ChunkLight::uniform(15, 0);
    for i in (0..(vox_core::CHUNK * vox_core::CHUNK * vox_core::CHUNK) as u16).filter(|i| i % 2 == 1) {
        worst.set(i, 0, 0);
    }
    let blob = worst.encode();
    assert_eq!(blob.len(), 2 * (vox_core::CHUNK * vox_core::CHUNK * vox_core::CHUNK) as usize);
    let too_big = wire::encode(&ToClient::ChunkLight { key: k, data: blob.clone() });
    // the tag (1), the key (1 + 1 + 1 bytes for [5, 0, 5]) and the length (3): 7 bytes over the blob
    assert_eq!(too_big.len(), blob.len() + 7, "the message's header for this key");
    assert!(too_big.len() > wire::MAX_MESSAGE, "the worst blob alone is {} bytes", too_big.len());
    s.light.insert(k, worst);
    s.light_versions.insert(k, v);
    assert!(s.chunk_light_message(k).is_none(), "a message past the frame limit is not sent");
    // the header is under 32 bytes for any key, so a blob of MAX_MESSAGE - 32 fits
    let key = ChunkKey([i32::MIN; 3]);
    let biggest = ToClient::ChunkLight { key, data: vec![0; wire::MAX_MESSAGE - 32] };
    let size = wire::encode(&biggest).len();
    // the tag (1), three i32::MIN keys (5 bytes each) and the length (3): 19 bytes over the blob
    assert_eq!(size, wire::MAX_MESSAGE - 32 + 19, "the largest sent light's header");
    assert!(size <= wire::MAX_MESSAGE, "the largest sent light is {size} bytes");
}
