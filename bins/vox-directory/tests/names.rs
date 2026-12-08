//! Tags on names (ADR 0011, B4): every account has one, `/api/me` shows it, and a rename keeps it.

use std::path::PathBuf;

use reqwest::Client;
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn serve() -> String {
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([8; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Default::default(),
        world_secret: None,
        report_every: 0,
        instance_host: None,
        atlases: vec![],
        reports: None,
        release: None,
    };
    let d = Directory::open(cfg).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    base
}

#[tokio::test]
async fn an_account_has_a_tag_and_a_rename_keeps_it() {
    let base = serve().await;
    let c = Client::builder().cookie_store(true).build().unwrap();
    let r = c.post(format!("{base}/api/signup")).json(&json!({"name": "Sam Hill", "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let me = |c: &Client| {
        let c = c.clone();
        let base = base.clone();
        async move { c.get(format!("{base}/api/me")).send().await.unwrap().json::<Value>().await.unwrap() }
    };
    let tag = me(&c).await["tag"].as_str().unwrap().to_string();
    assert!(tag.len() == 4 && tag.bytes().all(|b| b.is_ascii_digit()), "{tag}");
    // a change of capitals and then a whole new name: nobody else has the tag under either name
    for name in ["sam hill", "Robin Hood"] {
        let r = c.post(format!("{base}/api/name")).json(&json!({ "name": name })).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200, "{name}");
        let now = me(&c).await;
        assert_eq!(now["name"], name);
        assert_eq!(now["tag"], tag.as_str(), "{name}");
    }
    // a second account gets its own, and the tag is never in the way of the first
    let d = Client::builder().cookie_store(true).build().unwrap();
    let r = d.post(format!("{base}/api/signup")).json(&json!({"name": "Kim Lee", "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(me(&d).await["tag"].as_str().unwrap().len(), 4);
}
