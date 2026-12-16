//! The generator preview route (`/w/<id>/preview.png`): a generated world answers with a PNG, a
//! world with no generator answers 404, and an unknown one answers 404.

use vox_host::{Host, Options, Spec};
use vox_server::Config;

fn spec(id: &str, cfg: Config) -> Spec {
    let mut cfg = cfg;
    cfg.name = id.into();
    Spec {
        id: id.into(),
        aliases: Vec::new(),
        cfg,
        keep: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_generated_world_has_a_picture_and_a_plain_one_has_none() {
    let game = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let blocks = std::fs::read_to_string(game.join("blocks.json")).unwrap();
    let town = vox_host::read_seed(&game.join("worlds/town")).unwrap();
    let vox_host::Seed::Folder(level) = &town else {
        panic!("a folder")
    };
    let mut cfg = Config::new(":memory:", level.file.palette.clone());
    cfg.blocks_json = Some(blocks);
    town.into_config(&mut cfg);
    cfg.pools = vox_format::template::load_pools(&game.join("templates"));
    let mut plain = Config::new(":memory:", vec!["grass".to_string()]);
    plain.seed = Some(r#"{ "world": { "sky": "void" }, "boxes": [] }"#.into());
    let host = Host::start(
        vec![spec("town", cfg), spec("plain", plain)],
        Options::default(),
    )
    .await
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let router = host.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let client = reqwest::Client::new();
    let ok = client
        .get(format!("http://{addr}/w/town/preview.png?step=8"))
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), 200);
    assert_eq!(ok.headers()["content-type"], "image/png");
    let bytes = ok.bytes().await.unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert!(bytes.len() > 1000, "a picture with something in it");
    assert_eq!(
        client
            .get(format!("http://{addr}/w/plain/preview.png"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        client
            .get(format!("http://{addr}/w/nowhere/preview.png"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    host.shutdown().await;
}
