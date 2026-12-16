//! The support bundle (docs/design/support-bundles.md, sections 2 and 11, step S5): a world with
//! players in it gives a bundle with none of their names, and the command line's secret flags
//! are removed from it, every one the flags' definitions name.

use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer};
use vox_server::{Config, Server};

fn palette() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    vox_core::palette_names(&text).unwrap()
}

/// A world in `dir` (its database is `dir/world.db`), served on a local port. Returns the server and the
/// `ws://` address of its `/ws`.
async fn serve(dir: &std::path::Path) -> (Server, String) {
    let mut cfg = Config::new(dir.join("world.db"), palette());
    cfg.name = "support".into();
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

/// Joins as a guest named `name` and reads until the world says it is ready.
async fn join(url: &str, name: &str) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let (mut ws, _) = connect_async(url).await.unwrap();
    let hello = ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token: None, resume: None };
    ws.send(Message::Binary(wire::encode(&hello).into())).await.unwrap();
    loop {
        let m = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("no Ready").unwrap().unwrap();
        if let Message::Binary(b) = m {
            let m: ToClient = wire::decode(&b).unwrap();
            if matches!(m, ToClient::Ready) {
                return ws;
            }
        }
    }
}

fn temp_folder(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("vox-support-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test(flavor = "multi_thread")]
async fn support_bundle_of_a_world_with_players_holds_none_of_their_names() {
    let dir = temp_folder("players");
    let (server, url) = serve(&dir).await;
    // names no other text in the bundle could share
    let names = ["Quokka Ann", "Zebrafinch Ben"];
    let mut players = Vec::new();
    for name in names {
        players.push(join(&url, name).await);
    }
    let args: Vec<String> = ["vox-server", "--db", "world.db", "--support-bundle", "out.zip", "--name", "support"].iter().map(|s| s.to_string()).collect();
    let bytes = vox_support::server::bundle_bytes(&dir, PROTOCOL, &args).expect("bundle");
    let read = vox_support::bundle::read(&bytes).expect("reads back");
    for (entry, body) in &read.entries {
        let text = String::from_utf8_lossy(body);
        for name in names {
            assert!(!text.contains(name), "{entry} holds a player's name");
            assert!(!text.contains(name.split(' ').next().unwrap()), "{entry} holds a player's name");
        }
    }
    // the zip's bytes are deflated, so the names are checked in the entries above; they must not
    // be in the file's own bytes either (a stored name would show there)
    for name in names {
        assert!(!bytes.windows(name.len()).any(|w| w == name.as_bytes()), "the zip holds a player's name");
    }
    drop(players);
    server.shutdown().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn support_flags_drop_every_secret_flag_the_definitions_name() {
    // the flags' definitions are the list: every `"--name"` literal in flags.rs, with a value
    // that must not reach the bundle when the name is a secret one
    let source = include_str!("../src/flags.rs");
    let mut names: Vec<String> = Vec::new();
    for part in source.split('"').skip(1).step_by(2) {
        if part.starts_with("--") && part.len() > 2 && part[2..].chars().all(|c| c.is_ascii_lowercase() || c == '-') && !names.contains(&part.to_string()) {
            names.push(part.to_string());
        }
    }
    assert!(names.len() > 20, "found only {} flags in flags.rs", names.len());
    let secret: Vec<&String> = names.iter().filter(|n| vox_support::scrub::secret_name(&n[2..])).collect();
    for must in ["--directory-key", "--signed-packs-official-key"] {
        assert!(secret.iter().any(|n| n.as_str() == must), "{must} is not taken for a secret");
    }
    let homes = vox_support::scrub::Homes::default();
    const VALUE: &str = "SECRET-VALUE-9f";
    for name in &names {
        let args = vec!["vox-server".to_string(), name.clone(), VALUE.to_string()];
        let text = vox_support::server::flags_text(&args, &homes);
        let is_secret = vox_support::scrub::secret_name(&name[2..]);
        assert_eq!(text.contains(VALUE), !is_secret, "{name}: {text}");
        if is_secret {
            assert!(text.contains(&format!("{name} {}", vox_support::server::REMOVED)), "{name}: {text}");
        }
    }
}
