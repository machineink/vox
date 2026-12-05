//! Measurements for the planet edges design (docs/design/planet-edges.md, bead E0a): the bytes of a
//! voice packet and of a chunk, the time a border takes over a link, and the memory an idle planet
//! tile takes. Each test is `#[ignore]` and prints `measure_edge:` lines; run them with
//! `cargo test -p vox-server measure_edge -- --ignored --nocapture`. Nothing here asserts a number.

use std::{sync::Arc, time::Instant};

use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use vox_core::{
    Chunk,
    neighbour::Border,
    planet::{Params, Planet},
    terrain::Tile,
    wire::{self, ToClient, VOICE_BYTES, VOICE_NEARBY, VOICE_SAMPLES, VoicePacket},
    world::{CHUNK, Cell, ChunkKey},
};
#[cfg(target_os = "linux")]
use vox_core::terrain::tile_id;
use vox_server::{Config, Server};

fn palette() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    vox_core::palette_names(&text).unwrap()
}

/// A block's id in `palette()`.
fn id(name: &str) -> u16 {
    palette().iter().position(|n| n == name).map(|i| i as u16 + 1).unwrap()
}

/// The planet every planet test here uses: the same seed and size as tests/edge.rs.
fn planet() -> Arc<Planet> {
    Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap())
}

/// The highest chunk of tile [1, 1]'s ground that is mixed (air and ground), so a chunk with a
/// surface in it, not one that is all air or all stone.
fn ground_chunk(planet: &Planet) -> Chunk {
    let palette = palette();
    for ky in (-8..=32).rev() {
        let c = planet.chunk([1, 1], ChunkKey([16, ky, 16]), &palette);
        if !c.is_empty() && c.palette().count() > 1 {
            return c;
        }
    }
    panic!("no mixed chunk in column [16, _, 16] of tile [1, 1]");
}

#[test]
#[ignore]
fn measure_edge_voice() {
    let packet = VoicePacket { channel: VOICE_NEARBY, seq: 1, samples: VOICE_SAMPLES, pred: 0, index: 0, data: vec![0; VOICE_BYTES] };
    assert!(packet.valid());
    let n = wire::encode(&ToClient::Voice { player: 1, packet }).len();
    println!("measure_edge: voice packet = {n} B");
}

#[test]
#[ignore]
fn measure_edge_chunk() {
    let planet = planet();
    let ground = ground_chunk(&planet);
    // Ten blocks that really change. `Chunk::set` does nothing when the block is already the one
    // given (no write, no version bump). The first cells in z order (x 0, y 0) are mostly stone, so
    // each cell takes stone, or sand where it is stone already: a change either way.
    let (stone, sand) = (id("stone"), id("sand"));
    let mut ten = ground.clone();
    let mut changed: Vec<(Cell, u16)> = Vec::new();
    'fill: for x in 0..CHUNK {
        for y in 0..CHUNK {
            for z in 0..CHUNK {
                if changed.len() == 10 {
                    break 'fill;
                }
                let cell = [x, y, z];
                let to = if ten.get(cell) == stone { sand } else { stone };
                ten.set(cell, to);
                changed.push((cell, to));
            }
        }
    }
    assert_eq!(changed.len(), 10);
    assert_eq!(ten.version, ground.version + 10, "each of the ten sets must change the chunk");
    let stones = changed.iter().filter(|(_, b)| *b == stone).count();
    let first = changed[0].0;
    let last = changed[9].0;
    // the same shape as neighbour.rs's busy chunk: every 7th block set
    let mut busy = Chunk::filled(0);
    for i in (0..CHUNK * CHUNK * CHUNK).step_by(7) {
        busy.set([i % CHUNK, (i / CHUNK) % CHUNK, i / (CHUNK * CHUNK)], 3);
    }
    println!("measure_edge: planet ground chunk = {} B", ground.encode().len());
    println!(
        "measure_edge: planet ground chunk with 10 blocks set = {} B (cells {first:?} to {last:?} in x, y, z order; {stones} set to stone, {} to sand)",
        ten.encode().len(),
        10 - stones
    );
    println!("measure_edge: busy chunk (every 7th block set) = {} B", busy.encode().len());
}

/// Tile `i` of a map two tiles wide, with `secret`, dialling its neighbours at `base`, served on
/// `listener` (as tests/neighbours.rs).
async fn world(i: i32, secret: &str, base: String, listener: TcpListener) -> (Server, JoinHandle<()>) {
    let palette: Vec<String> = ["grass", "dirt", "stone", "sand", "water"].map(String::from).to_vec();
    let tile = Tile { atlas: "earth".into(), seed: 7, size: [2, 1], at: [i, 0], planet: None };
    let mut cfg = Config::new(":memory:", palette);
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.world_secret = Some(secret.into());
    cfg.link_base = Some(base);
    let server = Server::start(cfg).unwrap();
    let router = server.router();
    let serving = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, serving)
}

/// Is `server` linked with `other`?
fn linked(server: &Server, other: &str) -> bool {
    server.neighbours().iter().any(|n| n.world == other && n.linked)
}

/// How many borders `server` has had from `other` over their link.
fn borders_in(server: &Server, other: &str) -> u64 {
    server.neighbours().iter().find(|n| n.world == other).map_or(0, |n| n.borders_in)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn measure_edge_hop() {
    let tile = |i: i32| Tile { atlas: "earth".into(), seed: 7, size: [2, 1], at: [i, 0], planet: None };
    let (a_id, b_id) = (tile(0).id(), tile(1).id());
    let la = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lb = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (a_addr, b_addr) = (la.local_addr().unwrap(), lb.local_addr().unwrap());
    // 0-0 dials 1-0, so borders from 0-0 arrive at 1-0
    let (a, _sa) = world(0, "s3cret", format!("ws://{b_addr}"), la).await;
    let (b, _sb) = world(1, "s3cret", format!("ws://{a_addr}"), lb).await;
    let linked_at = Instant::now();
    while !(linked(&a, &b_id) && linked(&b, &a_id)) {
        assert!(linked_at.elapsed().as_secs() < 10, "never linked");
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }

    let mut ms = Vec::new();
    for _ in 0..20 {
        let before = borders_in(&b, &a_id);
        let border = Border { from: [0, 0], chunks: Vec::new() };
        let sent = Instant::now();
        assert!(a.send_border(&b_id, border));
        while borders_in(&b, &a_id) <= before {
            assert!(sent.elapsed().as_secs() < 10, "no border arrived over the link");
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        ms.push(sent.elapsed().as_secs_f64() * 1000.0);
    }
    ms.sort_by(f64::total_cmp);
    println!("measure_edge: hop min = {:.3} ms", ms[0]);
    println!("measure_edge: hop median = {:.3} ms", ms[ms.len() / 2]);
    println!("measure_edge: hop max = {:.3} ms", ms[ms.len() - 1]);
}

/// Tile `at` of `planet` as a world on its own, with no clients and no link (as tests/edge.rs).
#[cfg(target_os = "linux")]
async fn idle_tile(planet: Arc<Planet>, at: [i32; 2]) -> Server {
    let tile = Tile::of_planet(&tile_id("earth", at), "earth", planet).unwrap();
    let mut cfg = Config::new(":memory:", palette());
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.view_radius_m = 64.0;
    cfg.trust_moves = true;
    cfg.snow = false;
    cfg.wet = false;
    cfg.fire = false;
    let server = Server::start(cfg).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let router = server.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    server
}

/// The process's resident set in KiB, from `/proc/self/status`.
#[cfg(target_os = "linux")]
fn rss_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .unwrap()
}

/// Four idle planet tiles in one test process, so the figure is rough: it includes the allocator and
/// the test harness, and it is the difference over the four tiles' start, divided by four. The
/// planet is built before the first read and the four tiles share it through one `Arc`, so its map
/// is not counted per tile. A host shares it among its tiles the same way, so a tile of a planet
/// alone on its host may cost more than this.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn measure_edge_memory() {
    let planet = planet();
    let before = rss_kib();
    let mut servers = Vec::new();
    for at in [[0, 0], [1, 0], [0, 1], [1, 1]] {
        servers.push(idle_tile(planet.clone(), at).await);
    }
    let after = rss_kib();
    let per_tile_mib = (after as f64 - before as f64) / 1024.0 / 4.0;
    println!("measure_edge: idle planet tile memory = {per_tile_mib:.1} MiB per tile (RSS {before} KiB before, {after} KiB after four)");
    for s in &servers {
        s.shutdown().await;
    }
}
