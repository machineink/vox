//! A script's actions reach the world (scripting.md, Apply; B10b4): a box trigger's script sets a
//! block and sends a notice, and the players see both; a channel send raises a signal that a
//! second trigger hears and answers with a block.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer};
use vox_format::level::Level;
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// The palette the worlds here use: `stone` is block 2.
fn palette() -> Vec<String> {
    ["grass", "stone"].map(String::from).to_vec()
}

/// Writes the scripts into a fresh folder and reads the level that names them.
fn level(name: &str, level_json: &str, scripts: &[(&str, &str)]) -> std::sync::Arc<Level> {
    let dir = std::env::temp_dir().join(format!("vox-script-actions-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (file, src) in scripts {
        std::fs::write(dir.join(file), src).unwrap();
    }
    std::sync::Arc::new(Level::from_json_in(level_json, &palette(), &dir).unwrap())
}

/// Starts a world seeded from `level`, with positions taken on trust (the test walks by `Pose`).
async fn start(level: std::sync::Arc<Level>) -> (Server, String) {
    let mut cfg = Config::new(":memory:", palette());
    cfg.name = "script-actions".into();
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

/// Whether an edit set `block` at `cell`.
fn edit_at(got: &[ToClient], cell: [i32; 3], block: u16) -> bool {
    got.iter().any(|m| matches!(m, ToClient::Edits(v) if v.iter().any(|a| a.cell == cell && a.block == block)))
}

/// Whether the notice `text` came.
fn notice_of(got: &[ToClient], text: &str) -> bool {
    got.iter().any(|m| matches!(m, ToClient::Notice { text: t } if t.as_str() == text))
}

/// A box trigger on enter: the script sets stone above the spawn and tells the player who came in.
#[tokio::test(flavor = "multi_thread")]
async fn a_box_script_sets_a_block_and_sends_a_notice() {
    let lvl = level(
        "box",
        r#"{"name": "rise", "world": {"triggers": [{"name": "rise", "script": "rise", "fn": "on_enter",
            "watch": {"box": {"from": [-2, 0, -2], "to": [2, 3, 2]}}, "on": ["enter"]}]}, "boxes": []}"#,
        &[("rise.luau", "function on_enter(ev, ctx)\n  vox.blocks.set(0, 2, 0, \"stone\")\n  vox.notice(\"The stone rises.\", ev.player.id)\nend\n")],
    );
    let (_server, url) = start(lvl).await;
    let mut ann = join(&url, "Ann").await;
    // outside the box: nothing happens
    send(&mut ann, &ToServer::Pose { at: [9.5, 0.0, 9.5], blob: vec![] }).await;
    let got = until(&mut ann, 0.6, |g| edit_at(g, [0, 2, 0], 2)).await;
    assert!(!edit_at(&got, [0, 2, 0], 2), "the script ran outside its box");
    // inside: the edit and the notice reach the player
    send(&mut ann, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;
    let got = until(&mut ann, 5.0, |g| edit_at(g, [0, 2, 0], 2) && notice_of(g, "The stone rises.")).await;
    assert!(edit_at(&got, [0, 2, 0], 2), "the block set by the script was not sent");
    assert!(notice_of(&got, "The stone rises."), "the notice to the player was not sent");
}

/// A channel send raises a signal, and the trigger listening on that channel sets a block.
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_send_raises_a_signal_for_a_second_trigger() {
    let lvl = level(
        "signal",
        r#"{"name": "relay", "world": {"triggers": [
            {"name": "send", "script": "send", "fn": "on_enter",
             "watch": {"box": {"from": [-2, 0, -2], "to": [2, 3, 2]}}, "on": ["enter"]},
            {"name": "relay", "script": "relay", "fn": "on_signal", "watch": {"channel": 3}, "on": ["signal"]}
        ]}, "boxes": []}"#,
        &[
            ("send.luau", "function on_enter(ev, ctx)\n  vox.channel.send(3, 1)\nend\n"),
            ("relay.luau", "function on_signal(ev, ctx)\n  vox.blocks.set(4, 2, 4, \"stone\")\nend\n"),
        ],
    );
    let (_server, url) = start(lvl).await;
    let mut ann = join(&url, "Ann").await;
    // nothing is sent until someone walks in
    let got = until(&mut ann, 0.6, |g| edit_at(g, [4, 2, 4], 2)).await;
    assert!(!edit_at(&got, [4, 2, 4], 2), "the signal was raised before anything sent it");
    send(&mut ann, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;
    let got = until(&mut ann, 5.0, |g| edit_at(g, [4, 2, 4], 2)).await;
    assert!(edit_at(&got, [4, 2, 4], 2), "the signal did not reach the second trigger");
}

/// The place a `Correct` puts the player at, if one came.
fn correct_of(got: &[ToClient]) -> Option<[f32; 3]> {
    got.iter().find_map(|m| match m {
        ToClient::Correct { at } => Some(*at),
        _ => None,
    })
}

/// A box trigger on enter: the script moves the player 5 blocks up, onto the stone laid under there.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_moves_the_player_up() {
    let lvl = level(
        "lift",
        r#"{"name": "lift", "world": {"triggers": [{"name": "lift", "script": "lift", "fn": "on_enter",
            "watch": {"box": {"from": [-2, 0, -2], "to": [2, 3, 2]}}, "on": ["enter"]}]}, "boxes": [{"block": "stone", "from": [-2, 4, -2], "to": [2, 4, 2]}]}"#,
        &[("lift.luau", "function on_enter(ev, ctx)\n  vox.players.move(ev.player.id, 0.5, 5.0, 0.5)\nend\n")],
    );
    let (_server, url) = start(lvl).await;
    let mut ann = join(&url, "Ann").await;
    send(&mut ann, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;
    let got = until(&mut ann, 5.0, |g| correct_of(g).is_some()).await;
    assert_eq!(correct_of(&got), Some([0.5, 5.0, 0.5]), "the script's move did not reach the player as a correction");
}

/// A box trigger on enter: the script completes the objective under its own name, which wins over
/// the entity's ("the altar"). Everyone here hears it, and a second complete says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_completes_the_objective_with_its_name() {
    let lvl = level(
        "complete",
        r#"{"name": "gate", "world": {"objective": {"name": "the altar", "at": [20.0, 0, 20.0], "radius": 1},
            "triggers": [{"name": "gate", "script": "gate", "fn": "on_enter",
            "watch": {"box": {"from": [-2, 0, -2], "to": [2, 3, 2]}}, "on": ["enter"]}]}, "boxes": []}"#,
        &[("gate.luau", "function on_enter(ev, ctx)\n  vox.objective.complete(\"the gate\")\n  vox.notice(\"entered\", ev.player.id)\nend\n")],
    );
    let (_server, url) = start(lvl).await;
    let mut ann = join(&url, "Ann").await;
    send(&mut ann, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;
    let got = until(&mut ann, 5.0, |g| notice_of(g, "The gate: reached") && notice_of(g, "entered")).await;
    assert!(notice_of(&got, "The gate: reached"), "the script's completion was not told to the player");
    assert!(!notice_of(&got, "The altar: reached"), "the entity's name won over the script's");
    // back out and in again: the script runs again ("entered" comes), and the complete is no change
    send(&mut ann, &ToServer::Pose { at: [9.5, 0.0, 9.5], blob: vec![] }).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    send(&mut ann, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;
    let got = until(&mut ann, 5.0, |g| notice_of(g, "entered")).await;
    assert!(notice_of(&got, "entered"), "the trigger did not run on the second enter");
    assert!(!notice_of(&got, "The gate: reached"), "an objective already reached was reported again");
}

/// The doorway a trip is sent on, if one came: its url and the arrival point.
fn travel_of(got: &[ToClient]) -> Option<(String, [f32; 3])> {
    got.iter().find_map(|m| match m {
        ToClient::Travel { url, arrive, .. } => Some((url.clone(), *arrive)),
        _ => None,
    })
}

/// A doorway at z 2 to another world on this host (as the doorway tests have it), and one trigger
/// box around it (`from`..`to`) whose script sends the player through it.
fn doorway_level(name: &str, from: &str, to: &str, script: &str) -> std::sync::Arc<Level> {
    let level_json = format!(
        r#"{{"name": "{name}", "world": {{"portals": [
            {{"name": "sea", "at": [0.5, 0, 2.0], "axis": "z", "size": [4, 6], "level": "sea", "url": "/w/sea/ws", "arrive": [0, 0, 11.5], "yaw": 0}}],
          "triggers": [{{"name": "trip", "script": "trip", "fn": "on_enter",
            "watch": {{"box": {{"from": {from}, "to": {to}}}}}, "on": ["enter"]}}]}}, "boxes": []}}"#
    );
    level(name, &level_json, &[("trip.luau", script)])
}

/// A box trigger's script sends the player through a doorway they stand in: the trip goes on to
/// that doorway's world, arriving at its arrival point.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_sends_a_player_through_the_doorway_they_stand_in() {
    let lvl = doorway_level(
        "trip",
        "[-2, 0, 0]",
        "[2, 3, 4]",
        "function on_enter(ev, ctx)\n  vox.players.send_through(ev.player.id, \"sea\")\nend\n",
    );
    let (_server, url) = start(lvl).await;
    let mut ann = join(&url, "Ann").await;
    send(&mut ann, &ToServer::Pose { at: [9.5, 0.0, 9.5], blob: vec![] }).await;
    send(&mut ann, &ToServer::Pose { at: [0.5, 0.0, 2.0], blob: vec![] }).await;
    let got = until(&mut ann, 5.0, |g| travel_of(g).is_some()).await;
    assert_eq!(travel_of(&got), Some(("/w/sea/ws".to_string(), [0.0, 0.0, 11.5])), "the script's trip was not sent on");
}

/// A script's trip from a player who is not in the doorway (here, well off it) is skipped: they
/// are not sent anywhere, and the script itself still ran.
#[tokio::test(flavor = "multi_thread")]
async fn a_script_does_not_send_a_player_through_from_far_off() {
    let lvl = doorway_level(
        "far",
        "[20, 0, 20]",
        "[22, 3, 22]",
        "function on_enter(ev, ctx)\n  vox.notice(\"ran\", ev.player.id)\n  vox.players.send_through(ev.player.id, \"sea\")\nend\n",
    );
    let (_server, url) = start(lvl).await;
    let mut ann = join(&url, "Ann").await;
    send(&mut ann, &ToServer::Pose { at: [9.5, 0.0, 9.5], blob: vec![] }).await;
    send(&mut ann, &ToServer::Pose { at: [21.0, 0.0, 21.0], blob: vec![] }).await;
    let got = until(&mut ann, 5.0, |g| notice_of(g, "ran")).await;
    assert!(notice_of(&got, "ran"), "the script did not run");
    let got = until(&mut ann, 1.5, |g| travel_of(g).is_some()).await;
    assert_eq!(travel_of(&got), None, "a player far from the doorway was sent through it");
}
