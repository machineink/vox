//! Alpha codes (B7): the gate on sign-up, issuing and its quota, spending exactly once, and that
//! signing in and the site's other paths are never gated.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
};

use reqwest::Client;
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, Social, SteamTickets, TicketError, TicketVerifier, Verdict, Verified};

const APP: u32 = 4242;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Fake(HashMap<String, Verified>);

impl TicketVerifier for Fake {
    fn verify<'a>(&'a self, _app: u32, ticket: &'a str) -> Verdict<'a> {
        let a = self.0.get(ticket).cloned().ok_or(TicketError::Refused);
        Box::pin(async move { a })
    }
}

async fn serve() -> (Directory, String) {
    let tickets: HashMap<String, Verified> = [("0a0a", "76561190000000011"), ("0b0b", "76561190000000012")]
        .into_iter()
        .map(|(t, id)| (t.to_string(), Verified { steam_id: id.into(), app_id: APP }))
        .collect();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([5; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Social {
            public_url: base.clone(),
            steam: false,
            steam_key: None,
            discord: None,
            steam_tickets: Some(SteamTickets { app_ids: vec![APP], verifier: Arc::new(Fake(tickets)) }),
            sites: Default::default(),
        },
        world_secret: None,
        report_every: 0,
        instance_host: None,
        atlases: vec![],
        reports: None,
        release: None,
    };
    let d = Directory::open(cfg).unwrap();
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (d, base)
}

fn browser() -> Client {
    Client::builder().cookie_store(true).redirect(reqwest::redirect::Policy::none()).build().unwrap()
}

async fn signup(c: &Client, base: &str, name: &str, alpha: Option<&str>) -> (u16, Value) {
    let mut body = json!({"name": name, "password": "correct horse"});
    if let Some(a) = alpha {
        body["alpha"] = json!(a);
    }
    let r = c.post(format!("{base}/api/signup")).json(&body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

async fn post(c: &Client, base: &str, path: &str, body: Value) -> (u16, Value) {
    let r = c.post(format!("{base}{path}")).json(&body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// A site admin (so staff-level issuing) who has turned the gate on.
async fn gated() -> (Directory, String, Client) {
    let (d, base) = serve().await;
    let admin = browser();
    assert_eq!(signup(&admin, &base, "Ada", None).await.0, 200);
    d.add_site_admin("Ada").unwrap();
    let r = admin.put(format!("{base}/api/admin/settings")).json(&json!({"key": "alpha_gate", "value": true})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    (d, base, admin)
}

async fn code(admin: &Client, base: &str, uses: u32) -> String {
    let (st, v) = post(admin, base, "/api/alpha/codes", json!({"uses": uses, "days": 7})).await;
    assert_eq!(st, 200, "{v}");
    v["code"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn with_the_gate_off_nothing_changes() {
    let (_d, base) = serve().await;
    assert_eq!(signup(&browser(), &base, "Sam", None).await.0, 200);
    let me: Value = Client::new().get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me["alpha_gate"], false);
}

#[tokio::test]
async fn with_the_gate_on_a_new_account_needs_a_code_that_spends_once() {
    let (_d, base, admin) = gated().await;
    let me: Value = Client::new().get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me["alpha_gate"], true);

    assert_eq!(signup(&browser(), &base, "Sam", None).await.0, 403);
    assert_eq!(signup(&browser(), &base, "Sam", Some("not-a-code")).await.0, 403);
    assert_eq!(signup(&browser(), &base, "Sam", Some("aaaaa-aaaaa-aaaaa-aaaaa")).await.0, 403, "a well-formed code nobody issued");

    let c = code(&admin, &base, 2).await;
    // typed in capitals, or with spaces: the same code
    assert_eq!(signup(&browser(), &base, "Sam", Some(&c.to_uppercase())).await.0, 200);
    assert_eq!(signup(&browser(), &base, "Kim", Some(&c.replace('-', " "))).await.0, 200);
    // two uses, both spent
    assert_eq!(signup(&browser(), &base, "Lee", Some(&c)).await.0, 403);
    // signing in was never gated
    let again = browser();
    let r = again.post(format!("{base}/api/signin")).json(&json!({"name": "Sam", "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
}

#[tokio::test]
async fn a_name_that_is_taken_does_not_spend_the_code() {
    let (_d, base, admin) = gated().await;
    let c = code(&admin, &base, 1).await;
    // "Ada" exists: the account isn't made, so the use isn't spent
    assert_eq!(signup(&browser(), &base, "Ada", Some(&c)).await.0, 409);
    assert_eq!(signup(&browser(), &base, "Sam", Some(&c)).await.0, 200);
}

#[tokio::test]
async fn codes_are_shown_once_and_listed_without_their_text() {
    let (_d, base, admin) = gated().await;
    let c = code(&admin, &base, 3).await;
    let r = admin.get(format!("{base}/api/alpha/codes")).send().await.unwrap();
    let text = r.text().await.unwrap();
    assert!(!text.contains(&c) && !text.contains(&c.replace('-', "")), "the list must not carry the code");
    let list: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(list["codes"][0]["uses"], 3);
    assert_eq!(list["codes"][0]["left"], 3);
    // limits on what can be asked for
    for body in [json!({"uses": 0}), json!({"uses": 101}), json!({"days": 0}), json!({"days": 91})] {
        assert_eq!(post(&admin, &base, "/api/alpha/codes", body).await.0, 400);
    }
    // issuing is on the audit log, by id and never by text
    let log: Value = admin.get(format!("{base}/api/admin/audit")).send().await.unwrap().json().await.unwrap();
    let issued: Vec<&Value> = log["entries"].as_array().unwrap().iter().filter(|e| e["action"] == "alpha.issue").collect();
    assert!(!issued.is_empty());
    assert!(!log.to_string().contains(&c));
}

#[tokio::test]
async fn only_staff_and_workspace_owners_issue_and_revoking_ends_a_code() {
    let (d, base, admin) = gated().await;
    let c = code(&admin, &base, 5).await;
    let nobody = browser();
    assert_eq!(signup(&nobody, &base, "Bob", Some(&c)).await.0, 200);
    assert_eq!(post(&nobody, &base, "/api/alpha/codes", json!({})).await.0, 403, "no role, no workspace of their own");
    assert_eq!(post(&Client::new(), &base, "/api/alpha/codes", json!({})).await.0, 401);
    // someone else's code can't be revoked by a non-staff
    let id = admin.get(format!("{base}/api/alpha/codes")).send().await.unwrap().json::<Value>().await.unwrap()["codes"][0]["id"].clone();
    assert_eq!(post(&nobody, &base, "/api/alpha/revoke", json!({"id": id})).await.0, 404);
    // the issuer's can
    assert_eq!(post(&admin, &base, "/api/alpha/revoke", json!({"id": id})).await.0, 200);
    assert_eq!(signup(&browser(), &base, "Cyd", Some(&c)).await.0, 403, "revoked");
    // nothing left to revoke
    assert_eq!(post(&admin, &base, "/api/alpha/revoke", json!({"id": id})).await.0, 404);
    let _ = d;
}

#[tokio::test]
async fn a_workspace_owner_issues_up_to_the_monthly_quota() {
    let (_d, base, admin) = gated().await;
    let c = code(&admin, &base, 3).await;
    let owner = browser();
    assert_eq!(signup(&owner, &base, "Olive", Some(&c)).await.0, 200);
    // their personal workspace doesn't make them an owner of one
    assert_eq!(post(&owner, &base, "/api/alpha/codes", json!({})).await.0, 403);
    assert_eq!(post(&owner, &base, "/api/workspaces", json!({"name": "The Crew"})).await.0, 200);
    assert_eq!(post(&owner, &base, "/api/alpha/codes", json!({})).await.0, 200);
    // the admin sets the quota to one: the owner has used it
    let r = admin.put(format!("{base}/api/admin/settings")).json(&json!({"key": "alpha_quota_per_month", "value": 1})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(post(&owner, &base, "/api/alpha/codes", json!({})).await.0, 403, "this month's quota is used");
    // staff are never limited
    assert_eq!(post(&admin, &base, "/api/alpha/codes", json!({})).await.0, 200);
}

#[tokio::test]
async fn a_steam_ticket_makes_an_account_only_with_a_code_and_keeps_the_ticket_otherwise() {
    let (_d, base, admin) = gated().await;
    let ticket = |t: &str, alpha: Option<&str>| {
        let mut b = json!({"ticket": t});
        if let Some(a) = alpha {
            b["alpha"] = json!(a);
        }
        let base = base.clone();
        async move {
            let r = Client::new().post(format!("{base}/api/steam/ticket")).json(&b).send().await.unwrap();
            (r.status().as_u16(), r.json::<Value>().await.unwrap_or(Value::Null))
        }
    };
    let (st, body) = ticket("0a0a", None).await;
    assert_eq!(st, 403, "{body}");
    // the refused ticket wasn't used up: with a code, the same ticket works (the account has no
    // character yet, so the answer asks for one, as it does ungated)
    let c = code(&admin, &base, 1).await;
    let (st, body) = ticket("0a0a", Some(&c)).await;
    assert_eq!(st, 400, "{body}");
    assert_eq!(body["error"], "make your character first");
    // that player's account exists now: a later ticket needs no code
    let (st, body) = ticket("0a0a", None).await;
    assert_eq!(st, 409, "{body}: the ticket is used now");
}

#[tokio::test]
async fn hold_checks_a_code_without_spending_it_and_sets_a_cookie_for_the_sign_in() {
    let (_d, base, admin) = gated().await;
    let c = code(&admin, &base, 1).await;
    let b = browser();
    assert_eq!(post(&b, &base, "/api/alpha/hold", json!({"code": "nope"})).await.0, 400);
    let r = b.post(format!("{base}/api/alpha/hold")).json(&json!({"code": c.to_uppercase()})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let cookie = r.headers()["set-cookie"].to_str().unwrap().to_string();
    assert!(cookie.starts_with("vox_alpha="), "{cookie}");
    assert!(cookie.contains("HttpOnly") && cookie.contains("Path=/auth") && cookie.contains("SameSite=Lax"), "{cookie}");
    // still spendable: checking didn't use it
    assert_eq!(signup(&browser(), &base, "Dee", Some(&c)).await.0, 200);
}
