//! Site roles, settings and the audit log (B8): who may read and change what, what a bad value
//! does, and that every change is on the record.

use std::path::PathBuf;

use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn config() -> Config {
    Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([7; 32]),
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
        atlases: vec![],
        reports: None,
        release: None,
    }
}

async fn serve() -> (Directory, String) {
    let d = Directory::open(config()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (d, base)
}

async fn signed_in(base: &str, name: &str) -> reqwest::Client {
    let c = reqwest::Client::builder().cookie_store(true).build().unwrap();
    let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    c
}

async fn get(c: &reqwest::Client, base: &str, path: &str) -> (u16, Value) {
    let r = c.get(format!("{base}{path}")).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

async fn put(c: &reqwest::Client, base: &str, path: &str, body: Value) -> (u16, Value) {
    let r = c.put(format!("{base}{path}")).json(&body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

async fn post(c: &reqwest::Client, base: &str, path: &str, body: Value) -> (u16, Value) {
    let r = c.post(format!("{base}{path}")).json(&body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

fn setting<'a>(list: &'a Value, key: &str) -> &'a Value {
    list["settings"].as_array().unwrap().iter().find(|s| s["key"] == key).unwrap()
}

#[tokio::test]
async fn settings_start_at_their_defaults_and_only_an_admin_changes_them() {
    let (d, base) = serve().await;
    let admin = signed_in(&base, "Ada").await;
    let nobody = signed_in(&base, "Bob").await;
    d.add_site_admin("Ada").unwrap();

    // nobody with a role sees nothing; signed out, 401
    assert_eq!(get(&nobody, &base, "/api/admin/settings").await.0, 403);
    assert_eq!(get(&reqwest::Client::new(), &base, "/api/admin/settings").await.0, 401);

    let (st, list) = get(&admin, &base, "/api/admin/settings").await;
    assert_eq!(st, 200);
    assert_eq!(setting(&list, "alpha_gate")["value"], false);
    assert_eq!(setting(&list, "alpha_quota_per_month")["value"], 5);
    assert!(!d.setting_bool("alpha_gate"));
    assert_eq!(d.setting_num("alpha_quota_per_month"), 5);

    let (st, v) = put(&admin, &base, "/api/admin/settings", json!({"key": "alpha_gate", "value": true})).await;
    assert_eq!(st, 200, "{v}");
    assert!(d.setting_bool("alpha_gate"));
    let (st, _) = put(&admin, &base, "/api/admin/settings", json!({"key": "alpha_quota_per_month", "value": 12})).await;
    assert_eq!(st, 200);
    assert_eq!(d.setting_num("alpha_quota_per_month"), 12);

    // a non-admin can't, and nothing changed
    assert_eq!(put(&nobody, &base, "/api/admin/settings", json!({"key": "alpha_gate", "value": false})).await.0, 403);
    assert!(d.setting_bool("alpha_gate"));
}

#[tokio::test]
async fn bad_settings_are_refused() {
    let (d, base) = serve().await;
    let admin = signed_in(&base, "Ada").await;
    d.add_site_admin("Ada").unwrap();
    for body in [
        json!({"key": "no_such", "value": true}),
        json!({"key": "alpha_gate", "value": 1}),
        json!({"key": "alpha_gate", "value": "true"}),
        json!({"key": "alpha_quota_per_month", "value": true}),
        json!({"key": "alpha_quota_per_month", "value": -1}),
        json!({"key": "alpha_quota_per_month", "value": 1001}),
        json!({"key": "alpha_quota_per_month", "value": 1.5}),
        json!({"key": "alpha_quota_per_month", "value": null}),
    ] {
        let (st, _) = put(&admin, &base, "/api/admin/settings", body.clone()).await;
        assert_eq!(st, 400, "{body}");
    }
    assert_eq!(d.setting_num("alpha_quota_per_month"), 5);
    // and none of them is on the record
    let (_, log) = get(&admin, &base, "/api/admin/audit").await;
    assert!(log["entries"].as_array().unwrap().iter().all(|e| e["action"] != "setting.set"));
}

#[tokio::test]
async fn every_change_is_audited_newest_first() {
    let (d, base) = serve().await;
    let admin = signed_in(&base, "Ada").await;
    d.add_site_admin("Ada").unwrap();
    put(&admin, &base, "/api/admin/settings", json!({"key": "alpha_gate", "value": true})).await;
    put(&admin, &base, "/api/admin/settings", json!({"key": "invites_per_day", "value": 3})).await;
    let (st, log) = get(&admin, &base, "/api/admin/audit").await;
    assert_eq!(st, 200);
    let entries = log["entries"].as_array().unwrap();
    // the operator's grant, then the two changes (newest first)
    assert_eq!(entries.len(), 3, "{log}");
    assert_eq!(entries[0]["action"], "setting.set");
    assert_eq!(entries[0]["target"], "invites_per_day");
    assert_eq!(entries[0]["detail"], "20 -> 3");
    assert_eq!(entries[1]["target"], "alpha_gate");
    assert_eq!(entries[1]["detail"], "false -> true");
    assert_eq!(entries[2]["action"], "role.grant");
    assert_eq!(entries[2]["actor"], "operator");
    // the actor is a URN, never a name
    let me: Value = admin.get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert!(entries[0]["actor"].as_str().unwrap().starts_with("urn:vox:user:"));
    assert!(!entries[0]["actor"].as_str().unwrap().contains(me["name"].as_str().unwrap()));
    // paging
    let (_, page) = get(&admin, &base, &format!("/api/admin/audit?limit=1&before={}", entries[0]["id"])).await;
    assert_eq!(page["entries"][0]["id"], entries[1]["id"]);
    assert_eq!(page["entries"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn staff_read_but_do_not_change() {
    let (d, base) = serve().await;
    let admin = signed_in(&base, "Ada").await;
    let staff = signed_in(&base, "Sam").await;
    d.add_site_admin("Ada").unwrap();
    let (st, v) = post(&admin, &base, "/api/admin/roles", json!({"name": "Sam", "role": "staff", "grant": true})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(get(&staff, &base, "/api/admin/settings").await.0, 200);
    assert_eq!(get(&staff, &base, "/api/admin/audit").await.0, 200);
    assert_eq!(put(&staff, &base, "/api/admin/settings", json!({"key": "alpha_gate", "value": true})).await.0, 403);
    assert_eq!(post(&staff, &base, "/api/admin/roles", json!({"name": "Sam", "role": "site_admin", "grant": true})).await.0, 403);
    // /api/me says which roles you hold
    let me: Value = staff.get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me["site_roles"], json!(["staff"]));
}

#[tokio::test]
async fn roles_are_granted_revoked_and_the_last_admin_stays() {
    let (d, base) = serve().await;
    let admin = signed_in(&base, "Ada").await;
    let other = signed_in(&base, "Moe").await;
    d.add_site_admin("Ada").unwrap();
    d.add_site_admin("Ada").unwrap(); // again: nothing new on the record

    assert_eq!(post(&admin, &base, "/api/admin/roles", json!({"name": "Moe", "role": "moderator", "grant": true})).await.0, 200);
    assert_eq!(post(&admin, &base, "/api/admin/roles", json!({"name": "Moe", "role": "wizard", "grant": true})).await.0, 400);
    assert_eq!(post(&admin, &base, "/api/admin/roles", json!({"name": "Nobody", "role": "staff", "grant": true})).await.0, 404);
    let (_, roles) = get(&admin, &base, "/api/admin/roles").await;
    assert!(roles["roles"].as_array().unwrap().iter().any(|r| r["name"] == "Moe" && r["role"] == "moderator"));
    assert!(roles["roles"][0]["account"].as_str().unwrap().starts_with("urn:vox:user:"));

    // the only admin can't be removed, even by themselves
    let (st, v) = post(&admin, &base, "/api/admin/roles", json!({"name": "Ada", "role": "site_admin", "grant": false})).await;
    assert_eq!(st, 409, "{v}");
    // with a second admin, one may go
    assert_eq!(post(&admin, &base, "/api/admin/roles", json!({"name": "Moe", "role": "site_admin", "grant": true})).await.0, 200);
    assert_eq!(post(&other, &base, "/api/admin/roles", json!({"name": "Ada", "role": "site_admin", "grant": false})).await.0, 200);
    assert_eq!(get(&admin, &base, "/api/admin/settings").await.0, 403, "Ada lost the role");

    // revoking a role not held isn't recorded
    let (_, log) = get(&other, &base, "/api/admin/audit?limit=100").await;
    let n = log["entries"].as_array().unwrap().len();
    assert_eq!(post(&other, &base, "/api/admin/roles", json!({"name": "Ada", "role": "staff", "grant": false})).await.0, 200);
    let (_, log) = get(&other, &base, "/api/admin/audit?limit=100").await;
    assert_eq!(log["entries"].as_array().unwrap().len(), n);
}
