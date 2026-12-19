//! Agents on the wire, end to end (ai-navigation.md section 6): a world with a stone floor and one
//! placed villager. A guest near it is sent the villager's `Appear`, then its `Move`s as it walks,
//! and every `Move` stands on the floor (its feet are in the air above the stone, never inside it).
//! A villager whose brain greets players says its line and plays its clip to the players within
//! 16 m only. The harness is the one `crypt_altar.rs` uses.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::agent::Agent;
use vox_core::entity::Component;
use vox_core::wire::{self, AGENT_UNITS, Act, AgentAct, AgentChange, PROTOCOL, ToClient, ToServer};
use vox_core::world::{Chunk, ChunkKey};
use vox_format::level::{AgentFiles, Level, WorldFile};
use vox_format::zone::{Zone, ZoneKey};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// The walker's nav profile (the same one the server's unit tests use).
const WALKER: &str = r#"{ "profile": "walker", "version": 1,
  "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
  "swims": false, "opens_doors": true,
  "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
  "tags": { "burnable": 1.2 },
  "blocks": { "cobblestone": 0.6, "mud": 4.0, "acme-castle:carpet": 0.8 },
  "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
  "smooth": true }"#;
/// A brain that wanders about its home.
const WANDER: &str = r#"{"brain":"wander","version":1,"root":{"wander":4}}"#;
/// One agent def: a villager with the walker profile and the wander brain.
const DEFS: &str = r#"{"version":1,"agents":[{"id":"villager","name":"Villager","look":"none",
  "profile":"walker","brain":"wander","speed":1.5}]}"#;

/// The floor's cells: stone at y = 0 over x and z in 0..96 (three chunks square).
const FLOOR: i32 = 96;
/// The villager's home: the middle of the floor, on it.
const HOME: [f32; 3] = [48.5, 1.0, 48.5];

/// A brain that greets a player within 3 m: turns to them, says its line, waves, then waits.
const GREET: &str = r#"{"brain":"wander","version":1,"root":{"guard":{"player_near":3},"do":{"sequence":[
  {"face":"nearest_player"},{"say":"greet"},{"emote":"wave"},{"wait":1}]}}}"#;
/// The villager's lines.
const LINES: &str = r#"{"version":1,"lines":{"greet":"Oh, hello! Mind the seedlings."}}"#;

/// A world folder in memory: the stone floor, one placed villager (leash 2 m) and its agent files.
fn level() -> Arc<Level> {
    level_with(WANDER, None)
}

/// As [`level`], with the villager's brain `brain` and its lines file, if any.
fn level_with(brain: &str, lines: Option<&str>) -> Arc<Level> {
    let extra: Vec<(&str, &str)> = lines.map(|l| ("agents/lines.json", l)).into_iter().collect();
    level_files(DEFS, brain, &extra)
}

/// As [`level`], with these defs and brain, and more agent files (path, text).
fn level_files(defs: &str, brain: &str, extra: &[(&str, &str)]) -> Arc<Level> {
    let mut chunks = Vec::new();
    for cx in 0..3 {
        for cz in 0..3 {
            let mut chunk = Chunk::default();
            for x in 0..32 {
                for z in 0..32 {
                    chunk.set([x, 0, z], 1);
                }
            }
            chunks.push((ChunkKey([cx, 0, cz]), chunk));
        }
    }
    let zone = Zone::from_chunks(ZoneKey { x: 0, z: 0 }, 0, chunks.iter().map(|(k, c)| (*k, c)));
    let villager = Component::Agent(Agent { def: "villager".into(), home: HOME, leash_m: 2.0, params: "{}".into() });
    let sources = BTreeMap::from([
        ("agents/defs.json".to_string(), defs.to_string()),
        ("agents/brains/wander.json".to_string(), brain.to_string()),
        ("agents/profiles/walker.json".to_string(), WALKER.to_string()),
    ]);
    let mut sources = sources;
    for (path, text) in extra {
        sources.insert(path.to_string(), text.to_string());
    }
    let agents = AgentFiles::from_sources(sources).expect("the agent files parse");
    Arc::new(Level {
        file: WorldFile {
            name: "agents-wire".into(),
            about: String::new(),
            bounds: None,
            palette: vec!["stone".into()],
            settings: serde_json::Value::Null,
            entities: vec![villager],
            generator: None,
            places: Vec::new(),
            block_m: None,
            rules: None,
        },
        zones: vec![zone],
        params: None,
        scripts: BTreeMap::new(),
        agents,
    })
}

/// Starts a world seeded from `level`, with positions taken on trust (the test walks by `Pose`).
async fn start(level: Arc<Level>) -> (Server, String) {
    let mut cfg = Config::new(":memory:", level.file.palette.clone());
    cfg.name = "agents-wire".into();
    cfg.seed_world = Some(level);
    cfg.trust_moves = true;
    cfg.rules_every = Duration::from_secs(3600);
    cfg.report_every = Duration::from_secs(3600);
    let server = Server::start(cfg).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", l.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (server, url)
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

/// A guest who has joined and is ready.
async fn join(url: &str, name: &str) -> Ws {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token: None, resume: None }).await;
    until(&mut ws, 5.0, |got| got.iter().any(|m| matches!(m, ToClient::Ready))).await;
    ws
}

/// Reads what the world sends until `done` says enough has come, or `secs` pass. Returns what came.
async fn until(ws: &mut Ws, secs: f32, done: impl Fn(&[ToClient]) -> bool) -> Vec<ToClient> {
    let mut got = Vec::new();
    let end = tokio::time::Instant::now() + Duration::from_secs_f32(secs);
    while !done(&got) {
        let m = match tokio::time::timeout_at(end, ws.next()).await {
            Ok(Some(Ok(m))) => m,
            _ => break,
        };
        if let Message::Binary(b) = m {
            got.push(wire::decode(&b).unwrap());
        }
    }
    got
}

/// The agent changes that came, in the order they came.
fn changes(got: &[ToClient]) -> Vec<AgentChange> {
    got.iter()
        .filter_map(|m| match m {
            ToClient::Agents(v) => Some(v.iter().cloned()),
            _ => None,
        })
        .flatten()
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_guest_near_a_villager_is_shown_it_appear_then_walk() {
    let (_server, url) = start(level()).await;
    let mut ann = join(&url, "Ann").await;
    // within 16 m of the villager, so it wakes and walks
    send(&mut ann, &ToServer::Pose { at: [40.5, 1.0, 48.5], blob: vec![] }).await;

    let got = until(&mut ann, 3.0, |g| {
        let c = changes(g);
        c.iter().any(|x| matches!(x, AgentChange::Appear { .. })) && c.iter().any(|x| matches!(x, AgentChange::Move { .. }))
    })
    .await;
    let all = changes(&got);

    let appear = all
        .iter()
        .position(|c| matches!(c, AgentChange::Appear { name, .. } if name == "Villager"))
        .expect("the villager was never shown (no Appear)");
    let first_move = all.iter().position(|c| matches!(c, AgentChange::Move { .. })).expect("the villager never moved on the wire");
    assert!(appear < first_move, "a Move came before the Appear");

    // every Move stands on the floor: its cell (1/16 blocks, floored) is above the stone at y = 0
    for c in &all {
        if let AgentChange::Move { id, at, .. } = c {
            let cell = [at[0].div_euclid(AGENT_UNITS), at[1].div_euclid(AGENT_UNITS), at[2].div_euclid(AGENT_UNITS)];
            assert!(cell[1] >= 1, "agent {id} moved into the floor: at {at:?} is cell {cell:?}");
            assert!((0..FLOOR).contains(&cell[0]) && (0..FLOOR).contains(&cell[2]), "agent {id} left the floor: {cell:?}");
        }
    }
}

/// The agent acts that came, in the order they came.
fn acts(got: &[ToClient]) -> Vec<AgentAct> {
    got.iter()
        .filter_map(|m| match m {
            ToClient::AgentActs(v) => Some(v.iter().cloned()),
            _ => None,
        })
        .flatten()
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_villager_greets_the_player_beside_it_and_not_the_one_across_the_yard() {
    let (_server, url) = start(level_with(GREET, Some(LINES))).await;
    let mut ann = join(&url, "Ann").await;
    let mut bob = join(&url, "Bob").await;
    // Ann 1 m from the villager, Bob 20 m off (in view, awake, but past the 16 m the acts reach)
    send(&mut ann, &ToServer::Pose { at: [HOME[0] + 4.0, 1.0, HOME[2]], blob: vec![] }).await;
    send(&mut bob, &ToServer::Pose { at: [HOME[0] - 80.0, 1.0, HOME[2]], blob: vec![] }).await;

    let got = until(&mut ann, 4.0, |g| {
        let a = acts(g);
        a.iter().any(|x| matches!(&x.act, Act::Say(_))) && a.iter().any(|x| matches!(&x.act, Act::Clip(_)))
    })
    .await;
    let said = acts(&got);
    assert!(
        said.iter().any(|a| a.act == Act::Say("Oh, hello! Mind the seedlings.".into())),
        "Ann was not greeted with the line's text: {said:?}"
    );
    assert!(said.iter().any(|a| a.act == Act::Clip("wave".into())), "the villager did not wave: {said:?}");
    // the line is said at most once in 2 s, however often the tree runs
    let says = said.iter().filter(|a| matches!(a.act, Act::Say(_))).count();
    assert_eq!(says, 1, "said more than once: {said:?}");

    // it turned to face Ann (+x of it is a heading of 64) and stood still
    let last_move = changes(&got).into_iter().rev().find_map(|c| match c {
        AgentChange::Move { yaw, anim, .. } => Some((yaw, anim)),
        _ => None,
    });
    if let Some((yaw, anim)) = last_move {
        assert_eq!(anim, wire::Anim::Idle, "it walked while greeting");
        assert!((60..=68).contains(&yaw), "it faces {yaw}, not Ann at 64");
    }

    let far = until(&mut bob, 2.0, |_| false).await;
    assert!(changes(&far).iter().any(|c| matches!(c, AgentChange::Appear { .. })), "Bob was not shown the villager");
    assert!(acts(&far).is_empty(), "Bob, 20 m off, heard the villager: {:?}", acts(&far));
}

/// The villager with a dialogue: it remembers whom it has met.
const TALK_DEFS: &str = r#"{"version":1,"agents":[{"id":"villager","name":"Villager","look":"none",
  "profile":"walker","brain":"wander","dialogue":"gardener","speed":1.5}]}"#;
const GARDENER: &str = r#"{ "dialogue": "gardener", "version": 1, "start": ["again", "hello"],
  "nodes": {
    "hello": { "line": "Oh! A new face.", "do": [{ "remember": "met" }],
               "choices": [{ "text": "What grows here?", "next": "beds" }, { "text": "Bye." }] },
    "again": { "if": { "flag": "met" }, "line": "Back again?", "choices": [{ "text": "Bye." }] },
    "beds": { "line": "Beans, mostly.", "choices": [{ "text": "Thanks.", "next": "again" }] } } }"#;

/// The dialogue messages that came: (line, choices), or None for an end.
fn dialogue(got: &[ToClient]) -> Vec<Option<(String, Vec<String>)>> {
    got.iter()
        .filter_map(|m| match m {
            ToClient::Dialogue { line, choices, .. } => Some(Some((line.clone(), choices.clone()))),
            ToClient::DialogueEnd { .. } => Some(None),
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_player_talks_to_a_villager_which_remembers_them_for_the_visit() {
    let (_server, url) = start(level_files(TALK_DEFS, WANDER, &[("agents/dialogue/gardener.json", GARDENER)])).await;
    let mut ann = join(&url, "Ann").await;
    send(&mut ann, &ToServer::Pose { at: [HOME[0] + 4.0, 1.0, HOME[2]], blob: vec![] }).await;
    // told the villager can be talked to, after its Appear
    let got = until(&mut ann, 3.0, |g| g.iter().any(|m| matches!(m, ToClient::Talkable(_)))).await;
    let id = got
        .iter()
        .find_map(|m| match m {
            ToClient::Talkable(v) => v.first().copied(),
            _ => None,
        })
        .expect("the villager was never said to be talkable");

    send(&mut ann, &ToServer::Talk { agent: id }).await;
    let got = until(&mut ann, 3.0, |g| !dialogue(g).is_empty()).await;
    assert_eq!(dialogue(&got), vec![Some(("Oh! A new face.".into(), vec!["What grows here?".into(), "Bye.".into()]))]);

    // a choice that was not offered is ignored; the first leads on, the second there loops back
    send(&mut ann, &ToServer::Choose { agent: id, choice: 7 }).await;
    send(&mut ann, &ToServer::Choose { agent: id, choice: 0 }).await;
    let got = until(&mut ann, 3.0, |g| !dialogue(g).is_empty()).await;
    assert_eq!(dialogue(&got), vec![Some(("Beans, mostly.".into(), vec!["Thanks.".into()]))]);
    // (the use rate allows four a second: wait out the burst)
    tokio::time::sleep(Duration::from_millis(600)).await;
    send(&mut ann, &ToServer::Choose { agent: id, choice: 0 }).await;
    let got = until(&mut ann, 3.0, |g| !dialogue(g).is_empty()).await;
    assert_eq!(dialogue(&got), vec![Some(("Back again?".into(), vec!["Bye.".into()]))], "it remembers having met Ann");
    send(&mut ann, &ToServer::Choose { agent: id, choice: 0 }).await;
    let got = until(&mut ann, 3.0, |g| !dialogue(g).is_empty()).await;
    assert_eq!(dialogue(&got), vec![None], "Bye ends the talk");

    // walking off ends a talk
    tokio::time::sleep(Duration::from_millis(600)).await;
    send(&mut ann, &ToServer::Talk { agent: id }).await;
    let got = until(&mut ann, 3.0, |g| !dialogue(g).is_empty()).await;
    assert_eq!(dialogue(&got)[0].as_ref().map(|d| d.0.as_str()), Some("Back again?"));
    send(&mut ann, &ToServer::Pose { at: [HOME[0] + 40.0, 1.0, HOME[2]], blob: vec![] }).await;
    let got = until(&mut ann, 3.0, |g| !dialogue(g).is_empty()).await;
    assert_eq!(dialogue(&got), vec![None], "10 m off, the talk ends");

    // too far to start one
    send(&mut ann, &ToServer::Talk { agent: id }).await;
    let got = until(&mut ann, 1.0, |g| !dialogue(g).is_empty()).await;
    assert!(dialogue(&got).is_empty(), "a talk started from 10 m away");
}

/// A shopkeeper whose dialogue opens its shop: a guest has no bag, so the shop says to sign in and
/// offers only the way out.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_at_a_shop_is_told_to_sign_in() {
    const DEFS: &str = r#"{"version":1,"agents":[{"id":"villager","name":"Shopkeeper","look":"none",
      "profile":"walker","brain":"wander","dialogue":"shop","speed":1.5}]}"#;
    const SHOP: &str = r#"{ "dialogue": "shop", "version": 1, "start": ["hello"],
      "nodes": { "hello": { "line": "Welcome!", "choices": [{ "text": "Let's trade.", "do": [{ "shop": "open" }] }, { "text": "Bye." }] } } }"#;
    let (_server, url) = start(level_files(DEFS, WANDER, &[("agents/dialogue/shop.json", SHOP)])).await;
    let mut ann = join(&url, "Ann").await;
    send(&mut ann, &ToServer::Pose { at: [HOME[0] + 4.0, 1.0, HOME[2]], blob: vec![] }).await;
    let got = until(&mut ann, 3.0, |g| g.iter().any(|m| matches!(m, ToClient::Talkable(_)))).await;
    let id = got.iter().find_map(|m| if let ToClient::Talkable(v) = m { v.first().copied() } else { None }).expect("talkable");
    send(&mut ann, &ToServer::Talk { agent: id }).await;
    let got = until(&mut ann, 3.0, |g| !dialogue(g).is_empty()).await;
    assert_eq!(dialogue(&got)[0].as_ref().map(|d| d.0.as_str()), Some("Welcome!"));
    send(&mut ann, &ToServer::Choose { agent: id, choice: 0 }).await;
    let got = until(&mut ann, 3.0, |g| !dialogue(g).is_empty()).await;
    assert_eq!(dialogue(&got), vec![Some(("Sign in to buy and sell.".into(), vec!["Goodbye".into()]))]);
}
