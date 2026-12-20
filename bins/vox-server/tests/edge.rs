//! A planet tile's edge (ADR 0008 decision 6, docs/design/planet.md "Layer A"): a player near the
//! edge of a tile is sent the next tile's ground, made by the same rules as that tile's own, with
//! the places on that tile laid over it. An edit past the tile's edge is still refused.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    Chunk, Why, World,
    planet::{Params, PlaceShape, Planet},
    terrain::{Tile, tile_id},
    wire::{self, PROTOCOL, ToClient, ToServer, View},
    world::{Bounds, CHUNK, ChunkKey},
};
use vox_format::level::Level;
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Two stone boxes and a block of planks at a place's origin (a single cell in both readings of
/// the box corners, so the test does not depend on whether `to` is included).
const LEVEL: &str = r#"{ "world": {}, "boxes": [
    { "block": "stone", "from": [-2, -2, -2], "to": [2, 0, 2] },
    { "block": "planks", "from": [0, 0, 0], "to": [1, 1, 1] } ] }"#;

fn palette() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    vox_core::palette_names(&text).unwrap()
}

/// A block's id in `palette()`.
fn id(name: &str) -> u16 {
    palette().iter().position(|n| n == name).map(|i| i as u16 + 1).unwrap()
}

/// A place on tile `[2, 1]`, 500 blocks in from its west edge: its footprint lies across the edge,
/// into tile `[1, 1]`, in chunk column 16.
fn place() -> PlaceShape {
    PlaceShape {
        name: "edge".into(),
        tile: [2, 1],
        at: [-500, 0, 0],
        lo: [-8, -8],
        hi: [8, 8],
        floor: -1,
        blend: 16,
        biome: "meadow".into(),
    }
}

/// The planet, with `shape` laid on it (as tests/planet.rs does), and the place's level.
fn planet(shape: &PlaceShape) -> (Arc<Planet>, Arc<Level>) {
    let mut laid = Planet::new(7, [4, 3], Params::default()).unwrap();
    laid.set_places(vec![shape.clone()]).unwrap();
    let level = Arc::new(Level::from_json(LEVEL, &palette()).unwrap());
    (Arc::new(laid), level)
}

/// A server for tile `[1, 1]` of `planet`, with 32 m (4 chunks) of full detail and the place.
async fn serve(planet: Arc<Planet>, shape: PlaceShape, level: Arc<Level>) -> (Server, String) {
    let tile = Tile::of_planet(&tile_id("earth", [1, 1]), "earth", planet).unwrap();
    let mut cfg = Config::new(":memory:", palette());
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.places = vec![(shape, level)];
    cfg.view_radius_m = 32.0;
    // guests may edit, as in local play; nothing changes a chunk on its own
    cfg.editors_all = true;
    cfg.snow = false;
    cfg.wet = false;
    cfg.fire = false;
    let server = Server::start(cfg).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", listener.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, url)
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

/// Every message until `Ready` (the world as joining sends it).
async fn until_ready(ws: &mut Ws) -> Vec<ToClient> {
    let mut out = Vec::new();
    loop {
        let m = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("no Ready").unwrap().unwrap();
        if let Message::Binary(b) = m {
            let m: ToClient = wire::decode(&b).unwrap();
            let ready = matches!(m, ToClient::Ready);
            out.push(m);
            if ready {
                return out;
            }
        }
    }
}

/// Messages for `secs` seconds.
async fn gather(ws: &mut Ws, secs: f32) -> Vec<ToClient> {
    let until = tokio::time::Instant::now() + Duration::from_secs_f32(secs);
    let mut out = Vec::new();
    while let Ok(Some(Ok(m))) = tokio::time::timeout_at(until, ws.next()).await {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

/// Joins with `view` sent before the hello, as a client that streams does.
async fn join(url: &str, view: View) -> (Ws, Vec<ToClient>) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::View(view)).await;
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Ann".into(), avatar: vec![], token: None, resume: None }).await;
    let got = until_ready(&mut ws).await;
    (ws, got)
}

/// The chunk the view should be sent at `key`, past the edge of tile `[1, 1]`: tile `[2, 1]` makes
/// it at `key - [32, 0, 0]` (its own frame, one tile east), with the place laid over it, as its own
/// chunk has it. None when that is empty (the server sends no empty chunk).
fn expected(planet: &Planet, shape: &PlaceShape, level: &Level, key: ChunkKey) -> Option<Vec<u8>> {
    let palette = palette();
    let own = ChunkKey([key.0[0] - 32, key.0[1], key.0[2]]);
    let lo = own.0.map(|v| v * CHUNK);
    let hi = own.0.map(|v| (v + 1) * CHUNK);
    let mut w = World::new(Bounds { lo, hi }, palette.len() as u16);
    w.put_chunk(own, planet.chunk([2, 1], own, &palette));
    level.overlay(&mut w, &palette, shape.at).unwrap();
    let c = w.chunk(own)?;
    (!c.is_empty()).then(|| c.encode())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_view_past_the_tile_edge_gets_the_next_tiles_ground_with_its_place() {
    let shape = place();
    let (planet, level) = planet(&shape);
    let (_server, url) = serve(planet.clone(), shape.clone(), level.clone()).await;

    // a client starts at the spawn (the origin), and its view is centred there when it joins: a
    // join ignores the view's centre, which is where the player starts (`join` in world.rs)
    let spawn = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };

    // what the view past the edge should be sent, made once here, before the socket is read, so
    // the slow in-process generation does not hold up reading while the server streams
    let mut want: HashMap<ChunkKey, Option<Vec<u8>>> = HashMap::new();
    let mut made = Duration::ZERO;
    for x in 16..=19 {
        for y in -4..=4 {
            for z in -4..=4 {
                // inside the view's sphere: 4 chunks of the centre (15, 0, 0)
                if (x - 15) * (x - 15) + y * y + z * z > 16 {
                    continue;
                }
                let k = ChunkKey([x, y, z]);
                let began = Instant::now();
                let bytes = expected(&planet, &shape, &level, k);
                made += began.elapsed();
                want.insert(k, bytes);
            }
        }
    }
    let (mut ws, mut got) = join(&url, spawn).await;
    // then it walks to the east edge: the centre is 15 chunks east of the tile's middle, so the
    // tile's own chunks end at 15 and the view reaches 4 chunks, 16 to 19 past the edge
    let east = View { centre: ChunkKey([15, 0, 0]), ..spawn };
    send(&mut ws, &ToServer::View(east)).await;
    // The borrowed chunks are made on the world thread, nearest first, about 4 ms of work per
    // 100 ms tick (at least one chunk), so on a slow runner they can take many seconds. Wait until
    // every chunk the view wants has come, or 30 s pass.
    let mut missing: Vec<ChunkKey> = want.iter().filter(|(_, b)| b.is_some()).map(|(k, _)| *k).collect();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        got.extend(gather(&mut ws, 0.5).await);
        missing.retain(|k| !got.iter().any(|m| matches!(m, ToClient::Chunk { key, .. } if key == k)));
        if missing.is_empty() || Instant::now() >= deadline {
            break;
        }
    }
    assert!(missing.is_empty(), "chunks past the edge not sent within 30 s: {missing:?}");
    // Anything the view does not want comes after what it wants (nearest first), so keep listening
    // until 2 s pass with no new chunk past the edge, under the same deadline.
    let past_edge = |got: &[ToClient]| got.iter().filter(|m| matches!(m, ToClient::Chunk { key, .. } if key.0[0] >= 16)).count();
    let mut quiet_since = Instant::now();
    let mut seen = past_edge(&got);
    while quiet_since.elapsed() < Duration::from_secs(2) && Instant::now() < deadline {
        got.extend(gather(&mut ws, 0.5).await);
        let now = past_edge(&got);
        if now != seen {
            seen = now;
            quiet_since = Instant::now();
        }
    }

    let bounds = got
        .iter()
        .find_map(|m| match m {
            ToClient::Welcome { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .expect("no welcome");

    // (a) the chunks past the edge that are sent
    let sent: HashMap<ChunkKey, Vec<u8>> = got
        .iter()
        .filter_map(|m| match m {
            ToClient::Chunk { key, data, .. } if key.0[0] >= 16 => Some((*key, data.clone())),
            _ => None,
        })
        .collect();
    assert!(!sent.is_empty(), "no chunk past the edge was sent");

    // (b) each of them is what tile [2, 1] makes there, and each chunk in the view with blocks is
    // sent (the view wants the same set the server queues)
    let mut wanted = 0;
    for (k, bytes) in &want {
        match bytes {
            Some(bytes) => {
                wanted += 1;
                assert_eq!(sent.get(k), Some(bytes), "chunk {:?} is not the neighbour's", k.0);
            }
            None => assert!(!sent.contains_key(k), "an empty chunk {:?} was sent", k.0),
        }
    }
    assert!(wanted > 0, "the view past the edge has no ground in it");
    assert_eq!(sent.len(), wanted, "a chunk past the edge was sent that the view does not want, or one is missing");
    eprintln!(
        "{wanted} chunks past the edge: {:?} each to make in-process (Planet::chunk and the place's overlay)",
        made / wanted as u32
    );

    // (c) the place lies on the ground past the edge: its planks at the origin, in tile [1, 1]'s
    // frame (-500 + 1024), and the stone under them
    assert!(sent.contains_key(&ChunkKey([16, 0, 0])), "the place's chunk was not sent");
    let mut world = World::new(bounds, palette().len() as u16);
    for m in &got {
        if let ToClient::Chunk { key, version, data } = m {
            world.put_chunk(*key, Chunk::decode(data, *version).unwrap());
        }
    }
    assert_eq!(world.get([524, 0, 0]), id("planks"), "the place's planks");
    assert_eq!(world.get([524, -1, 0]), id("stone"), "the place's stone");

    // (d) an edit past the tile's edge is still refused, as it was before the view streamed it
    send(&mut ws, &ToServer::Edit { id: 9, cell: [600, 0, 0], block: id("stone") }).await;
    let why = loop {
        let m = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("no answer").unwrap().unwrap();
        if let Message::Binary(b) = m
            && let ToClient::Refused { id: 9, why } = wire::decode(&b).unwrap()
        {
            break why;
        }
    };
    assert!(matches!(why, Why::Outside), "an edit past the edge: {why:?}");
}

/// The far field past a planet tile's edge (ADR 0008 decision 6, docs/design/far-field-octree.md): a
/// far tile past the tile's bounds is made on a thread from the planet's ground, and sent as the
/// others are. Its bytes are what `Tile::build` makes of that ground over its box.
#[tokio::test(flavor = "multi_thread")]
async fn a_far_tile_past_the_edge_is_the_planets_ground() {
    let shape = place();
    let (planet, level) = planet(&shape);
    let (_server, url) = serve(planet.clone(), shape.clone(), level.clone()).await;

    // rings 3 reach 1024 blocks past the centre (the rings double from 128 blocks of full detail),
    // so from the east edge (centre at 480 blocks) the far tile at x 1024 to 2048 is wanted
    let spawn = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 3, budget_kbps: 0 };
    let (mut ws, mut got) = join(&url, spawn).await;
    let east = View { centre: ChunkKey([15, 0, 0]), ..spawn };
    send(&mut ws, &ToServer::View(east)).await;

    // the tile [1, 0, 0] (x 1024 to 2048: the place's tile [2, 1] in the planet's frame) is the nearest
    // past the edge. It is made on a background thread, and a build can take a while on a slow machine,
    // so the wait is long; the test waits for that one key rather than any tile past the edge
    let until = Instant::now() + Duration::from_secs(90);
    let (key, depth, bytes) = loop {
        let found = got.iter().find_map(|m| match m {
            ToClient::FarTile { key, depth, bytes } if *key == [1, 0, 0] => Some((*key, *depth, bytes.clone())),
            _ => None,
        });
        if let Some(f) = found {
            break f;
        }
        assert!(Instant::now() < until, "no far tile [1, 0, 0] within 90 s");
        got.extend(gather(&mut ws, 1.0).await);
    };

    let bounds = got
        .iter()
        .find_map(|m| match m {
            ToClient::Welcome { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .expect("no welcome");

    // the ground the planet makes over the far tile's box, in the tile's own frame (the frame the
    // far tile is in), cut to the world's height as the server cuts it
    let began = Instant::now();
    let lo = vox_core::octree::tile_origin(key);
    let hi = lo.map(|v| v + vox_core::octree::TILE_BLOCKS);
    // and cut to the map's rows in this frame, as the server cuts it (`planet_rows`): north at
    // -512 - 1024, south at the map's end, size[1] * 1024 - 512 - 1024
    let (north, south) = (-512 - 1024, planet.size[1] * 1024 - 512 - 1024);
    let scratch = Bounds {
        lo: [lo[0], lo[1].max(bounds.lo[1]), lo[2].max(north)],
        hi: [hi[0], hi[1].min(bounds.hi[1]), hi[2].min(south)],
    };
    let mut w = World::new(scratch, palette().len() as u16);
    // the server's far tiles skip the deep caves (`Detail::Far`, `build_far_column`), so the ground
    // to compare with is the same detail; the caves are on by default now (pgn.24)
    planet.fill_with(&mut w, [1, 1], &palette(), vox_core::planet::Detail::Far);
    let chunk_y = bounds.lo[1].div_euclid(CHUNK)..=(bounds.hi[1] - 1).div_euclid(CHUNK);
    let tile = vox_core::octree::Tile::build(key, |k| w.chunk(k), chunk_y, &vox_core::octree::Classes::all_solid());
    let want = tile.encode(depth);
    eprintln!("far tile {key:?} at depth {depth}: {:?} to make in-process (the planet's ground over its box)", began.elapsed());
    assert!(!bytes.is_empty());
    assert_eq!(bytes, want, "far tile {key:?} at depth {depth} is not the planet's ground over its box");
}

/// Tile `at` of `planet` as a world on its own, its database at `db` and, when given, the folder its
/// neighbours' databases are read from. With `secret` (and the base its neighbours dial), it links
/// with them. Guests may edit, and positions are trusted, so a test can stand where it edits.
async fn tile_at(planet: Arc<Planet>, at: [i32; 2], listener: tokio::net::TcpListener, db: impl Into<std::path::PathBuf>, tile_dir: Option<std::path::PathBuf>, secret: Option<(&str, String)>) -> (Server, String) {
    let (server, url, _) = tile_served(planet, at, listener, db, tile_dir, secret).await;
    (server, url)
}

/// `tile_at`, and the task that serves its router. A test that stops a tile aborts that task too:
/// otherwise its listener still answers, and a neighbour keeps linking to a world that is gone.
async fn tile_served(planet: Arc<Planet>, at: [i32; 2], listener: tokio::net::TcpListener, db: impl Into<std::path::PathBuf>, tile_dir: Option<std::path::PathBuf>, secret: Option<(&str, String)>) -> (Server, String, tokio::task::JoinHandle<()>) {
    let tile = Tile::of_planet(&tile_id("earth", at), "earth", planet).unwrap();
    let mut cfg = Config::new(db, palette());
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.tile_dir = tile_dir;
    cfg.view_radius_m = 64.0;
    cfg.editors_all = true;
    cfg.trust_moves = true;
    cfg.snow = false;
    cfg.wet = false;
    cfg.fire = false;
    if let Some((secret, base)) = secret {
        cfg.world_secret = Some(secret.into());
        cfg.link_base = Some(base);
    }
    let server = Server::start(cfg).unwrap();
    let url = format!("ws://{}/ws", listener.local_addr().unwrap());
    let router = server.router();
    let serve = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, url, serve)
}

/// Is `server` linked with the world `other`?
fn linked_with(server: &Server, other: &str) -> bool {
    server.neighbours().iter().any(|n| n.world == other && n.linked)
}

/// Borders heard from the world `other` over its link.
fn borders_from(server: &Server, other: &str) -> u64 {
    server.neighbours().iter().find(|n| n.world == other).map_or(0, |n| n.borders_in)
}

/// Whether `msgs` has the block `block` in chunk `key`.
fn holds(msgs: &[ToClient], key: ChunkKey, block: u16) -> bool {
    msgs.iter().any(|m| match m {
        ToClient::Chunk { key: k, version, data } if *k == key => {
            Chunk::decode(data, *version).is_ok_and(|c| (0..CHUNK).any(|x| (0..CHUNK).any(|y| (0..CHUNK).any(|z| c.get([x, y, z]) == block))))
        }
        _ => false,
    })
}

/// Whether `msgs` echoes an applied edit at `cell`.
fn edited(msgs: &[ToClient], cell: [i32; 3]) -> bool {
    msgs.iter().any(|m| matches!(m, ToClient::Edits(v) if v.iter().any(|a| a.cell == cell)))
}

/// Messages from `ws` until `done` holds over them, or 10 s.
async fn until_msgs(ws: &mut Ws, done: impl Fn(&[ToClient]) -> bool) -> Vec<ToClient> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut msgs = Vec::new();
    while !done(&msgs) && Instant::now() < deadline {
        msgs.extend(gather(ws, 0.5).await);
    }
    msgs
}

/// The view of a player on the east edge of a tile: the chunks past it (x 16 and on) are wanted.
fn east_view() -> View {
    View { centre: ChunkKey([14, 1, 0]), radius: 8, rings: 0, budget_kbps: 0 }
}

/// Joins at the spawn, then looks east as a streaming client does (the join's view is the spawn's).
async fn join_east(url: &str) -> Ws {
    let spawn = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
    let (mut ws, _) = join(url, spawn).await;
    send(&mut ws, &ToServer::View(east_view())).await;
    ws
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_in_the_margin_reaches_the_neighbours_ground() {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let (a_id, b_id) = (tile_id("earth", [1, 1]), tile_id("earth", [2, 1]));
    let la = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (a_addr, b_addr) = (la.local_addr().unwrap(), lb.local_addr().unwrap());
    // [1, 1] dials [2, 1] (the lower id dials); each listens for the other on its own listener
    let (a, a_url) = tile_at(planet.clone(), [1, 1], la, ":memory:", None, Some(("s3cret", format!("ws://{b_addr}")))).await;
    let (b, b_url) = tile_at(planet.clone(), [2, 1], lb, ":memory:", None, Some(("s3cret", format!("ws://{a_addr}")))).await;
    let t = Instant::now() + Duration::from_secs(10);
    while !(linked_with(&a, &b_id) && linked_with(&b, &a_id)) && Instant::now() < t {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(linked_with(&a, &b_id) && linked_with(&b, &a_id), "the two tiles never linked");
    let planks = id("planks");
    // [1, 1] stays at its spawn view until (b) is checked: a view that reaches chunk -10 asks for it
    // (planet-edges E4d), and then the edit is sent
    let spawn = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
    let (mut ws_a, _) = join(&a_url, spawn).await;
    let (mut ws_b, _) = join(&b_url, View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 }).await;
    send(&mut ws_b, &ToServer::Pose { at: [-300.5, 41.0, 0.5], blob: vec![] }).await;
    // (b) an edit 300 blocks in (chunk -10): outside the margin, and nothing asks for it, so it is not sent to [1, 1]
    send(&mut ws_b, &ToServer::Edit { id: 2, cell: [-300, 40, 0], block: planks }).await;
    let own = until_msgs(&mut ws_b, |m| edited(m, [-300, 40, 0])).await;
    assert!(edited(&own, [-300, 40, 0]), "the edit at -300 was not applied");
    let quiet = gather(&mut ws_a, 2.0).await;
    assert!(!holds(&quiet, ChunkKey([22, 1, 0]), planks), "an edit outside the margin was sent");
    assert_eq!(borders_from(&a, &b_id), 0, "a border came for an edit outside the margin");
    send(&mut ws_a, &ToServer::View(east_view())).await;
    // (a) an edit 500 blocks in (chunk -16, in the margin): [1, 1] gets it as its chunk 16
    send(&mut ws_b, &ToServer::Pose { at: [-500.5, 41.0, 0.5], blob: vec![] }).await;
    send(&mut ws_b, &ToServer::Edit { id: 3, cell: [-500, 40, 0], block: planks }).await;
    let got = until_msgs(&mut ws_a, |m| holds(m, ChunkKey([16, 1, 0]), planks)).await;
    assert!(holds(&got, ChunkKey([16, 1, 0]), planks), "the edit in the margin did not reach [1, 1]'s ground");
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_in_a_stopped_neighbours_margin_is_read_from_its_database() {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let dir = std::env::temp_dir().join(format!("vox-edge-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("2-1.db");
    let planks = id("planks");
    // tile [2, 1] makes the edit, saves it and stops
    {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (b, b_url) = tile_at(planet.clone(), [2, 1], l, db.clone(), None, None).await;
        let (mut ws_b, _) = join(&b_url, View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 }).await;
        send(&mut ws_b, &ToServer::Pose { at: [-500.5, 41.0, 0.5], blob: vec![] }).await;
        send(&mut ws_b, &ToServer::Edit { id: 1, cell: [-500, 40, 0], block: planks }).await;
        let own = until_msgs(&mut ws_b, |m| edited(m, [-500, 40, 0])).await;
        assert!(edited(&own, [-500, 40, 0]), "the edit was not applied");
        b.shutdown().await;
    }
    // [1, 1] runs with no link up: it reads [2, 1]'s margin from the database
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (a, a_url) = tile_at(planet.clone(), [1, 1], l, ":memory:", Some(dir.clone()), None).await;
    let mut ws_a = join_east(&a_url).await;
    let got = until_msgs(&mut ws_a, |m| holds(m, ChunkKey([16, 1, 0]), planks)).await;
    a.shutdown().await;
    let _ = std::fs::remove_dir_all(&dir);
    assert!(holds(&got, ChunkKey([16, 1, 0]), planks), "the stopped tile's edit was not read from its database");
}

/// A view that reaches chunk 28 of tile `[1, 1]` (its own -4, 100 m in from tile `[2, 1]`'s west
/// edge, outside the 32 m margin): x 14 to 30 in `[1, 1]`'s keys.
fn reach_view() -> View {
    View { centre: ChunkKey([22, 1, 0]), radius: 8, rings: 0, budget_kbps: 0 }
}

#[tokio::test(flavor = "multi_thread")]
async fn read_offline_takes_the_rectangle() {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let (a_id, b_id) = (tile_id("earth", [1, 1]), tile_id("earth", [2, 1]));
    let dir = std::env::temp_dir().join(format!("vox-edge-rect-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("2-1.db");
    let planks = id("planks");
    let la = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (a_addr, b_addr) = (la.local_addr().unwrap(), lb.local_addr().unwrap());
    // the two tiles link; [1, 1] reads [2, 1]'s database when the link is down (its margin and what
    // it asked for)
    let (a, a_url) = tile_at(planet.clone(), [1, 1], la, ":memory:", Some(dir.clone()), Some(("s3cret", format!("ws://{b_addr}")))).await;
    let (b, _, b_serve) = tile_served(planet.clone(), [2, 1], lb, db.clone(), None, Some(("s3cret", format!("ws://{a_addr}")))).await;
    let t = Instant::now() + Duration::from_secs(10);
    while !(linked_with(&a, &b_id) && linked_with(&b, &a_id)) && Instant::now() < t {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(linked_with(&a, &b_id) && linked_with(&b, &a_id), "the two tiles never linked");
    // [1, 1]'s view looks across the edge: it asks [2, 1] for the rectangle (`want_step`), and the
    // rectangle stays asked for after the link goes down
    let spawn = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
    let (mut ws_a, _) = join(&a_url, spawn).await;
    send(&mut ws_a, &ToServer::View(reach_view())).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    b.shutdown().await;
    b_serve.abort();
    let t = Instant::now() + Duration::from_secs(10);
    while linked_with(&a, &b_id) && Instant::now() < t {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!linked_with(&a, &b_id), "the link did not go down");
    // [2, 1] is stopped; its edit is made by a second server on the same database, with no link, so
    // nothing goes to [1, 1] over the link: 100 m in, at block -112 (chunk -4), outside the margin
    {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (b2, b2_url) = tile_at(planet.clone(), [2, 1], l, db.clone(), None, None).await;
        let (mut ws_b, _) = join(&b2_url, View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 }).await;
        send(&mut ws_b, &ToServer::Pose { at: [-112.5, 41.0, 0.5], blob: vec![] }).await;
        send(&mut ws_b, &ToServer::Edit { id: 4, cell: [-112, 40, 0], block: planks }).await;
        let own = until_msgs(&mut ws_b, |m| edited(m, [-112, 40, 0])).await;
        assert!(edited(&own, [-112, 40, 0]), "the edit at -112 was not applied");
        b2.shutdown().await;
    }
    // [1, 1] reads the database once a minute (`OFFLINE_EVERY`), so the edit shows within about a
    // minute; the chunk is in the rectangle [1, 1] asked for, and the margin does not cover it
    let until = Instant::now() + Duration::from_secs(90);
    let mut got = Vec::new();
    while !holds(&got, ChunkKey([28, 1, 0]), planks) && Instant::now() < until {
        got.extend(gather(&mut ws_a, 1.0).await);
    }
    a.shutdown().await;
    let _ = std::fs::remove_dir_all(&dir);
    assert!(holds(&got, ChunkKey([28, 1, 0]), planks), "the stopped tile's edit in the rectangle was not read from its database");
}

/// A stopped world keeps no links. Its listener still answers after `shutdown` (the test does not
/// abort it), and the neighbour dials again once its refusal pause is over: the link must not come
/// up, or it would clear what the neighbour asked for (`link_up`) while the world is gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_world_keeps_no_links() {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let (a_id, b_id) = (tile_id("earth", [1, 1]), tile_id("earth", [2, 1]));
    let la = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (a_addr, b_addr) = (la.local_addr().unwrap(), lb.local_addr().unwrap());
    let (a, _) = tile_at(planet.clone(), [1, 1], la, ":memory:", None, Some(("s3cret", format!("ws://{b_addr}")))).await;
    let (b, _, _b_serve) = tile_served(planet.clone(), [2, 1], lb, ":memory:", None, Some(("s3cret", format!("ws://{a_addr}")))).await;
    let t = Instant::now() + Duration::from_secs(10);
    while !(linked_with(&a, &b_id) && linked_with(&b, &a_id)) && Instant::now() < t {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(linked_with(&a, &b_id) && linked_with(&b, &a_id), "the two tiles never linked");
    b.shutdown().await;
    let t = Instant::now() + Duration::from_secs(10);
    while linked_with(&a, &b_id) && Instant::now() < t {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!linked_with(&a, &b_id), "the neighbour still sees the stopped world linked");
    // longer than the dialler's pause after a refusal (`AFTER_REFUSAL`, 5 s): it dials again meanwhile
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        assert!(!linked_with(&a, &b_id), "the stopped world's link came back up");
        assert!(b.neighbours().iter().all(|n| !n.linked), "the stopped world reports a link up");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    a.shutdown().await;
}
