//! The catalogue's body shapes and outfits, and a character wearing an outfit with its hat.

use std::path::PathBuf;

use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn serve() -> (Directory, String) {
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([6; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![WorldInfo { id: "void".into(), name: "The Void".into(), url: ":7780".into(), about: String::new() }],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Default::default(),
        world_secret: None,
        report_every: 0,
        instance_host: None,
        atlases: vec![("earth".into(), [3, 2])],
        reports: None,
        release: None,
    };
    let d = Directory::open(cfg).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (d, format!("http://{addr}"))
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().cookie_store(true).build().unwrap()
}

#[tokio::test]
async fn the_catalogue_has_body_shapes_and_fitted_outfits() {
    let (_d, base) = serve().await;
    let cat: Value = reqwest::get(format!("{base}/api/catalogue")).await.unwrap().json().await.unwrap();
    assert_eq!(cat["body_fit"]["capybara.glb"], "wide");
    let items = cat["wardrobe"].as_array().unwrap();
    assert!(items.iter().any(|i| i["slot"] == "body" && i["files"].is_object()), "no fitted body item");
}

#[tokio::test]
async fn a_character_wears_an_outfit_and_its_hat() {
    let (_d, base) = serve().await;
    let c = client();
    let r = c
        .post(format!("{base}/api/signup"))
        .json(&json!({"name": "Ann Cat", "password": "correct horse"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let r = c
        .put(format!("{base}/api/character"))
        .json(&json!({"model": "models/blue.glb", "wear": ["outfit_chef", "chef_hat"]}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
}
