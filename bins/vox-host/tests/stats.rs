//! The operator's stats route (`/api/host/stats`): the world secret guards it, as it guards the
//! support bundle, and it lists the running worlds' stats, which name nobody. `/healthz` answers
//! `ok` with no secret, with or without the stats route.

use std::time::Duration;

use serde_json::Value;
use vox_host::{Host, Options, Spec, Support};
use vox_server::Config;

const LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [ { "block": "grass", "from": [-4, -1, -4], "to": [4, -1, 4] } ] }"#;

fn spec(id: &str, keep: bool) -> Spec {
    let mut cfg = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    cfg.name = id.into();
    cfg.seed = Some(LEVEL.into());
    Spec { id: id.into(), aliases: Vec::new(), cfg, keep }
}

/// Serve `host`'s router on a free port; returns the address.
async fn serve(host: &Host) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let router = host.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

#[tokio::test(flavor = "multi_thread")]
async fn stats_route_needs_the_world_secret_and_lists_running_worlds() {
    let data = std::env::temp_dir().join(format!("vox-host-stats-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let support = Support { data: data.clone(), secret: "s3cret-stats".into(), args: vec!["vox-host".into()] };
    // kept, so the world is running before anyone asks
    let host = Host::start(vec![spec("void", true)], Options::default()).await.unwrap().with_support(Some(support));
    let addr = serve(&host).await;
    let url = format!("http://{addr}/api/host/stats");

    let client = reqwest::Client::new();
    assert_eq!(client.get(&url).send().await.unwrap().status(), 401);
    assert_eq!(client.get(&url).bearer_auth("not-the-secret").send().await.unwrap().status(), 401);

    // the first stats come at the world's first tick, a tenth of a second or so after it starts
    let mut body = Value::Null;
    for _ in 0..50 {
        let ok = client.get(&url).bearer_auth("s3cret-stats").send().await.unwrap();
        assert_eq!(ok.status(), 200);
        body = ok.json().await.unwrap();
        if body["worlds"].as_array().is_some_and(|w| !w.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let worlds = body["worlds"].as_array().expect("a worlds list");
    assert_eq!(worlds.len(), 1, "{body}");
    assert_eq!(worlds[0]["world"], "void");
    assert_eq!(worlds[0]["players"], 0);
    assert_eq!(worlds[0]["per_player"].as_array().map(Vec::len), Some(0));
    assert!(worlds[0]["light"]["edits_waiting"].is_number(), "{body}");
    assert!(!body.to_string().contains("name"), "{body}");

    host.shutdown().await;
    let _ = std::fs::remove_dir_all(&data);
}

#[tokio::test(flavor = "multi_thread")]
async fn healthz_answers_ok_with_or_without_the_stats_route() {
    let host = Host::start(Vec::new(), Options::default()).await.unwrap();
    let addr = serve(&host).await;
    let client = reqwest::Client::new();
    let ok = client.get(format!("http://{addr}/healthz")).send().await.unwrap();
    assert_eq!(ok.status(), 200);
    assert_eq!(ok.text().await.unwrap(), "ok");
    // without a support secret there is no stats route at all
    assert_eq!(client.get(format!("http://{addr}/api/host/stats")).send().await.unwrap().status(), 404);
    host.shutdown().await;

    let data = std::env::temp_dir().join(format!("vox-host-healthz-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    let support = Support { data: data.clone(), secret: "s3cret-health".into(), args: vec!["vox-host".into()] };
    let host = Host::start(Vec::new(), Options::default()).await.unwrap().with_support(Some(support));
    let addr = serve(&host).await;
    let ok = client.get(format!("http://{addr}/healthz")).send().await.unwrap();
    assert_eq!(ok.status(), 200);
    assert_eq!(ok.text().await.unwrap(), "ok");
    host.shutdown().await;
    let _ = std::fs::remove_dir_all(&data);
}
