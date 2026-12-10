//! Invite links (C5): to a workspace and a crew, who may make them, what a link shows signed out,
//! uses spent once per person, revoking, an alpha code carried in a link. Links to sessions are in
//! tests/sessions.rs, with the stand-in host.

use std::path::PathBuf;

use reqwest::Client;
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn serve() -> (Directory, String) {
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([9; 32]),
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
    (d, base)
}

struct P {
    c: Client,
    base: String,
}

impl P {
    async fn new(base: &str, name: &str) -> P {
        let p = P::signed_out(base);
        let (st, v) = p.post("/api/signup", json!({"name": name, "password": "long enough"})).await;
        assert_eq!(st, 200, "{v}");
        p
    }
    fn signed_out(base: &str) -> P {
        P { c: Client::builder().cookie_store(true).build().unwrap(), base: base.into() }
    }
    async fn get(&self, path: &str) -> (u16, Value) {
        let r = self.c.get(format!("{}{path}", self.base)).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self.c.post(format!("{}{path}", self.base)).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    /// Makes a link: its token (from `/i/<token>`) and the whole answer.
    async fn invite(&self, body: Value) -> (String, Value) {
        let (st, v) = self.post("/api/invites", body).await;
        assert_eq!(st, 200, "{v}");
        let link = v["link"].as_str().unwrap();
        let token = link.strip_prefix("/i/").unwrap().split('?').next().unwrap().to_string();
        (token, v)
    }
    async fn accept(&self, token: &str) -> (u16, Value) {
        self.post(&format!("/api/invites/{token}/accept"), json!({})).await
    }
    async fn workspaces(&self) -> Vec<String> {
        let (_, v) = self.get("/api/workspaces").await;
        v["workspaces"].as_array().unwrap().iter().map(|w| w["name"].as_str().unwrap().to_string()).collect()
    }
}

#[tokio::test]
async fn a_workspace_link_lets_people_in_once_each() {
    let (_d, base) = serve().await;
    let (ann, bob, cyd, dot) = (P::new(&base, "Ann").await, P::new(&base, "Bob").await, P::new(&base, "Cyd").await, P::new(&base, "Dot").await);
    let (_, ws) = ann.post("/api/workspaces", json!({"name": "Ann Games"})).await;
    let ws = ws["urn"].as_str().unwrap().to_string();
    let personal = ann.get("/api/workspaces").await.1["workspaces"].as_array().unwrap().iter().find(|w| w["personal"] == true).unwrap()["urn"].clone();

    // made by a member who may invite, to a workspace that isn't personal, within sane limits
    assert_eq!(ann.post("/api/invites", json!({"kind": "workspace", "target": personal})).await.0, 403);
    assert_eq!(bob.post("/api/invites", json!({"kind": "workspace", "target": ws})).await.0, 403);
    assert_eq!(ann.post("/api/invites", json!({"kind": "planet", "target": ws})).await.0, 400);
    assert_eq!(ann.post("/api/invites", json!({"kind": "workspace", "target": ws, "uses": 0})).await.0, 400);
    assert_eq!(ann.post("/api/invites", json!({"kind": "workspace", "target": ws, "days": 31})).await.0, 400);
    assert_eq!(ann.post("/api/invites", json!({"kind": "crew", "target": ws})).await.0, 400);
    let (token, made) = ann.invite(json!({"kind": "workspace", "target": ws, "uses": 2})).await;
    assert_eq!(token.len(), 32);
    assert_eq!(made["alpha"], false);

    // what it is for, signed out: the workspace's name and who sent it
    let anyone = P::signed_out(&base);
    let (st, look) = anyone.get(&format!("/api/invites/{token}")).await;
    assert_eq!(st, 200, "{look}");
    assert_eq!((look["kind"].as_str(), look["name"].as_str(), look["inviter"].as_str()), (Some("workspace"), Some("Ann Games"), Some("Ann")));
    assert_eq!(anyone.get(&format!("/api/invites/{}", "0".repeat(32))).await.0, 404);
    assert_eq!(anyone.get("/api/invites/not-a-token").await.0, 404);
    // accepting needs an account, and isn't for the inviter
    assert_eq!(anyone.accept(&token).await.0, 401);
    assert_eq!(ann.accept(&token).await.0, 400);

    // Bob joins with no role; again spends nothing
    let (st, v) = bob.accept(&token).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!((v["kind"].as_str(), v["target"].as_str()), (Some("workspace"), Some(ws.as_str())));
    assert!(bob.workspaces().await.contains(&"Ann Games".to_string()));
    let members = ann.get(&format!("/api/workspaces/{ws}")).await.1;
    let bob_roles = members["members"].as_array().unwrap().iter().find(|m| m["name"] == "Bob").unwrap()["roles"].clone();
    assert_eq!(bob_roles, json!([]));
    assert_eq!(bob.accept(&token).await.0, 200);
    // a member with no role can't invite
    assert_eq!(bob.post("/api/invites", json!({"kind": "workspace", "target": ws})).await.0, 403);
    // Cyd takes the last use; Dot finds it run out, but Bob may still open it
    assert_eq!(cyd.accept(&token).await.0, 200);
    assert_eq!(dot.accept(&token).await.0, 410);
    assert_eq!(anyone.get(&format!("/api/invites/{token}")).await.0, 410);
    assert_eq!(bob.accept(&token).await.0, 200);

    // the inviter's list: no links in it, the uses counted
    let (_, list) = ann.get("/api/invites").await;
    let first = &list["invites"][0];
    assert!(first.get("link").is_none() && first.get("hash").is_none(), "{first}");
    assert_eq!((first["uses"].as_i64(), first["uses_left"].as_i64(), first["accepted"].as_i64(), first["open"].as_bool()), (Some(2), Some(0), Some(2), Some(false)));

    // revoked: closed for whoever hasn't used it, and only by its inviter
    let (token2, made2) = ann.invite(json!({"kind": "workspace", "target": ws})).await;
    assert_eq!(bob.post("/api/invites/revoke", json!({"id": made2["id"]})).await.0, 404);
    assert_eq!(ann.post("/api/invites/revoke", json!({"id": made2["id"]})).await.0, 200);
    assert_eq!(ann.post("/api/invites/revoke", json!({"id": made2["id"]})).await.0, 404);
    assert_eq!(dot.accept(&token2).await.0, 410);
    assert!(!dot.workspaces().await.contains(&"Ann Games".to_string()));
}

#[tokio::test]
async fn a_link_stops_working_when_its_inviter_may_no_longer_invite() {
    let (_d, base) = serve().await;
    let (ann, bob, cyd) = (P::new(&base, "Ann").await, P::new(&base, "Bob").await, P::new(&base, "Cyd").await);
    let (_, ws) = ann.post("/api/workspaces", json!({"name": "Ann Games"})).await;
    let ws = ws["urn"].as_str().unwrap().to_string();
    let (token, _) = ann.invite(json!({"kind": "workspace", "target": ws})).await;
    assert_eq!(bob.accept(&token).await.0, 200);
    // Bob made an admin makes a link, then loses the role
    assert_eq!(ann.post(&format!("/api/workspaces/{ws}/members"), json!({"name": "Bob", "roles": ["admin"]})).await.0, 200);
    let (bobs, _) = bob.invite(json!({"kind": "workspace", "target": ws, "uses": 5})).await;
    assert_eq!(ann.post(&format!("/api/workspaces/{ws}/members"), json!({"name": "Bob", "roles": []})).await.0, 200);
    assert_eq!(cyd.accept(&bobs).await.0, 410);
}

#[tokio::test]
async fn a_crew_link_from_the_partys_leader() {
    let (_d, base) = serve().await;
    let (ann, bob, cyd) = (P::new(&base, "Ann").await, P::new(&base, "Bob").await, P::new(&base, "Cyd").await);
    let (st, party) = ann.post("/api/crews", json!({"kind": "party", "name": "Night Owls"})).await;
    assert_eq!(st, 200, "{party}");
    let crew = party["urn"].as_str().unwrap().to_string();
    // only a member, and for a party its leader
    assert_eq!(bob.post("/api/invites", json!({"kind": "crew", "target": crew})).await.0, 400, "not a member");
    let (token, _) = ann.invite(json!({"kind": "crew", "target": crew, "uses": 5})).await;
    let (_, look) = P::signed_out(&base).get(&format!("/api/invites/{token}")).await;
    assert_eq!((look["kind"].as_str(), look["name"].as_str()), (Some("crew"), Some("Night Owls")));
    assert_eq!(bob.accept(&token).await.0, 200);
    let (_, crews) = bob.get("/api/people").await;
    assert!(crews.to_string().contains("Night Owls"), "{crews}");
    // Bob is in it but doesn't lead it
    assert_eq!(bob.post("/api/invites", json!({"kind": "crew", "target": crew})).await.0, 403);
    assert_eq!(cyd.accept(&token).await.0, 200);
}

#[tokio::test]
async fn a_link_may_carry_an_alpha_code_and_revoking_spends_it() {
    let (d, base) = serve().await;
    let ann = P::new(&base, "Ann").await;
    d.add_site_admin("Ann").unwrap();
    let (_, ws) = ann.post("/api/workspaces", json!({"name": "Ann Games"})).await;
    let ws = ws["urn"].as_str().unwrap().to_string();
    let r = ann.c.put(format!("{base}/api/admin/settings")).json(&json!({"key": "alpha_gate", "value": true})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let (token, made) = ann.invite(json!({"kind": "workspace", "target": ws, "uses": 3, "alpha": true})).await;
    assert_eq!(made["alpha"], true);
    let code = made["link"].as_str().unwrap().split("?alpha=").nth(1).unwrap().to_string();
    // the code makes an account (once of three), which then takes the link
    let eve = P::signed_out(&base);
    let (st, v) = eve.post("/api/signup", json!({"name": "Eve", "password": "long enough", "alpha": code})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(eve.accept(&token).await.0, 200);
    assert!(eve.workspaces().await.contains(&"Ann Games".to_string()));
    // revoked, the code goes with it
    assert_eq!(ann.post("/api/invites/revoke", json!({"id": made["id"]})).await.0, 200);
    let fay = P::signed_out(&base);
    assert_eq!(fay.post("/api/signup", json!({"name": "Fay", "password": "long enough", "alpha": code})).await.0, 403);
}
