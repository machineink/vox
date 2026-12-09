//! Verified email (B2): a code by email, one address per account, the limits on asking and guessing,
//! the webhook and Cloudflare mailers, and the setting that makes playing, inviting and publishing need an address.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use reqwest::Client;
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::email::{CloudflareMailer, Mailer, WebhookMailer};
use vox_directory::{Config, Directory};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Remembers what it was asked to send.
#[derive(Default)]
struct Capture(Mutex<Vec<(String, String)>>);

impl Mailer for Capture {
    fn send<'a>(&'a self, to: &'a str, _subject: &'a str, text: &'a str) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send + 'a>> {
        self.0.lock().unwrap().push((to.to_string(), text.to_string()));
        Box::pin(async { Ok(()) })
    }
}

impl Capture {
    /// The mail goes out in the background: wait for the `n`th to arrive.
    async fn wait(&self, n: usize) {
        for _ in 0..200 {
            if self.count() >= n {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("mail {n} never went out");
    }

    fn last_code(&self) -> String {
        let text = self.0.lock().unwrap().last().unwrap().1.clone();
        text.split("code is ").nth(1).unwrap()[..6].to_string()
    }
    fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

async fn serve(mail: Option<Arc<dyn Mailer>>) -> (Directory, String) {
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([6; 32]),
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
    if let Some(m) = mail {
        d.set_mailer(m);
    }
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (d, base)
}

async fn signup(base: &str, name: &str) -> Client {
    let c = Client::builder().cookie_store(true).build().unwrap();
    let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    c
}

async fn post(c: &Client, base: &str, path: &str, body: Value) -> (u16, Value) {
    let r = c.post(format!("{base}{path}")).json(&body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

async fn get(c: &Client, base: &str, path: &str) -> (u16, Value) {
    let r = c.get(format!("{base}{path}")).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn without_a_mailer_the_routes_say_so() {
    let (_d, base) = serve(None).await;
    let c = signup(&base, "Sam").await;
    assert_eq!(post(&c, &base, "/api/email", json!({"address": "sam@example.com"})).await.0, 503);
}

#[tokio::test]
async fn a_code_by_email_verifies_the_address() {
    let mail = Arc::new(Capture::default());
    let (_d, base) = serve(Some(mail.clone())).await;
    let c = signup(&base, "Sam").await;
    assert_eq!(get(&c, &base, "/api/email").await.1, json!({"address": null, "verified": false, "waiting_for_code": null}));
    let (st, v) = post(&c, &base, "/api/email", json!({"address": " Sam@Example.COM "})).await;
    assert_eq!((st, &v["sent"]), (200, &json!(true)), "{v}");
    mail.wait(1).await;
    assert_eq!(mail.count(), 1);
    assert_eq!(mail.0.lock().unwrap()[0].0, "sam@example.com");
    // waiting, not verified; the code isn't shown
    let (_, held) = get(&c, &base, "/api/email").await;
    assert_eq!((&held["verified"], &held["waiting_for_code"]), (&json!(false), &json!("sam@example.com")));
    assert!(!held.to_string().contains(&mail.last_code()));
    // a wrong code, then the right one (spaces don't matter)
    assert_eq!(post(&c, &base, "/api/email/verify", json!({"code": "000000"})).await.0, 400);
    let code = mail.last_code();
    let (st, v) = post(&c, &base, "/api/email/verify", json!({"code": format!(" {} {} ", &code[..3], &code[3..])})).await;
    assert_eq!((st, &v["verified"]), (200, &json!(true)), "{v}");
    assert_eq!(get(&c, &base, "/api/email").await.1["address"], "sam@example.com");
    // the code is spent
    assert_eq!(post(&c, &base, "/api/email/verify", json!({"code": code})).await.0, 400);
    // bad addresses
    for bad in ["", "nope", "a@b", "a b@example.com"] {
        assert_eq!(post(&c, &base, "/api/email", json!({"address": bad})).await.0, 400, "{bad:?}");
    }
}

#[tokio::test]
async fn one_address_one_account_and_asking_tells_nobody_whose_it_is() {
    let mail = Arc::new(Capture::default());
    let (_d, base) = serve(Some(mail.clone())).await;
    let sam = signup(&base, "Sam").await;
    let kim = signup(&base, "Kim").await;
    post(&sam, &base, "/api/email", json!({"address": "sam@example.com"})).await;
    mail.wait(1).await;
    let code = mail.last_code();
    assert_eq!(post(&sam, &base, "/api/email/verify", json!({"code": code})).await.0, 200);
    // Kim asks for Sam's address: the same answer, and nothing is sent
    let before = mail.count();
    let (st, v) = post(&kim, &base, "/api/email", json!({"address": "sam@example.com"})).await;
    assert_eq!((st, &v["sent"]), (200, &json!(true)));
    let after_taken = get(&kim, &base, "/api/email").await.1;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(mail.count(), before, "nothing went to the address's owner");
    // what Kim sees afterwards is what she'd see for a free address: a code is waiting
    let sue = signup(&base, "Sue").await;
    post(&sue, &base, "/api/email", json!({"address": "sue@example.com"})).await;
    let after_free = get(&sue, &base, "/api/email").await.1;
    assert_eq!(after_taken["verified"], after_free["verified"]);
    assert_eq!(after_taken["address"], after_free["address"]);
    assert_eq!(after_taken["waiting_for_code"], json!("sam@example.com"));
    assert_eq!(after_free["waiting_for_code"], json!("sue@example.com"));
    // and no code works (any guess is just a wrong code; five end it)
    for _ in 0..3 {
        assert_eq!(post(&kim, &base, "/api/email/verify", json!({"code": "123456"})).await.0, 400);
    }
    // Kim may verify another address
    post(&kim, &base, "/api/email", json!({"address": "kim@example.com"})).await;
    mail.wait(before + 2).await;
    let c2 = mail.last_code();
    assert_eq!(post(&kim, &base, "/api/email/verify", json!({"code": c2})).await.0, 200);
}

#[tokio::test]
async fn guessing_and_asking_are_limited() {
    let mail = Arc::new(Capture::default());
    let (_d, base) = serve(Some(mail.clone())).await;
    let c = signup(&base, "Sam").await;
    post(&c, &base, "/api/email", json!({"address": "sam@example.com"})).await;
    mail.wait(1).await;
    let right = mail.last_code();
    // five wrong codes drop the pending address: even the right one then fails, and a new request is needed
    let wrong = if right == "111111" { "222222" } else { "111111" };
    for _ in 0..5 {
        assert_eq!(post(&c, &base, "/api/email/verify", json!({"code": wrong})).await.0, 400);
    }
    assert_eq!(post(&c, &base, "/api/email/verify", json!({"code": right})).await.0, 400);
    // five asks an hour: the sixth is refused (one went above, four more here)
    for i in 0..4 {
        assert_eq!(post(&c, &base, "/api/email", json!({"address": "sam@example.com"})).await.0, 200, "{i}");
    }
    assert_eq!(post(&c, &base, "/api/email", json!({"address": "sam@example.com"})).await.0, 429);
    // and the limit follows the address across accounts
    let kim = signup(&base, "Kim").await;
    assert_eq!(post(&kim, &base, "/api/email", json!({"address": "sam@example.com"})).await.0, 429);
}

#[tokio::test]
async fn a_new_request_replaces_the_pending_code() {
    let mail = Arc::new(Capture::default());
    let (_d, base) = serve(Some(mail.clone())).await;
    let c = signup(&base, "Sam").await;
    post(&c, &base, "/api/email", json!({"address": "one@example.com"})).await;
    mail.wait(1).await;
    let first = mail.last_code();
    post(&c, &base, "/api/email", json!({"address": "two@example.com"})).await;
    mail.wait(2).await;
    let second = mail.last_code();
    if first != second {
        assert_eq!(post(&c, &base, "/api/email/verify", json!({"code": first})).await.0, 400, "the old code is dead");
    }
    assert_eq!(post(&c, &base, "/api/email/verify", json!({"code": second})).await.1["address"], "two@example.com");
}

#[tokio::test]
async fn playing_inviting_and_publishing_need_an_address_when_the_setting_says_so() {
    let mail = Arc::new(Capture::default());
    let (d, base) = serve(Some(mail.clone())).await;
    let admin = signup(&base, "Ada").await;
    d.add_site_admin("Ada").unwrap();
    let sam = signup(&base, "Sam").await;
    let model = {
        let cat: Value = serde_json::from_str(&std::fs::read_to_string(root().join("data/characters.json")).unwrap()).unwrap();
        cat["characters"][3]["model"].as_str().unwrap().to_string()
    };
    sam.put(format!("{base}/api/character")).json(&json!({"model": model, "wear": []})).send().await.unwrap();
    // off: all of it works
    assert_eq!(post(&sam, &base, "/api/token", json!({})).await.0, 200);
    let r = admin.put(format!("{base}/api/admin/settings")).json(&json!({"key": "require_verified_email", "value": true})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    // on, unverified: refused, in each place
    assert_eq!(post(&sam, &base, "/api/token", json!({})).await.0, 403);
    assert_eq!(post(&sam, &base, "/api/friends", json!({"name": "Ada"})).await.0, 403);
    assert_eq!(post(&sam, &base, "/api/structures", json!({"name": "Hut", "version": "0123456789abcdef0123456789abcdef"})).await.0, 403);
    // signing in and the email routes themselves are never behind it
    assert_eq!(get(&sam, &base, "/api/me").await.0, 200);
    post(&sam, &base, "/api/email", json!({"address": "sam@example.com"})).await;
    mail.wait(1).await;
    assert_eq!(post(&sam, &base, "/api/email/verify", json!({"code": mail.last_code()})).await.0, 200);
    // verified: through
    assert_eq!(post(&sam, &base, "/api/token", json!({})).await.0, 200);
    assert_eq!(post(&sam, &base, "/api/friends", json!({"name": "Ada"})).await.0, 200);
    assert_eq!(post(&sam, &base, "/api/structures", json!({"name": "Hut", "version": "0123456789abcdef0123456789abcdef"})).await.0, 200);
}

#[tokio::test]
async fn the_webhook_mailer_posts_json_with_the_bearer_and_hides_its_errors() {
    type Seen = Vec<(Option<String>, Value)>;
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let sink = seen.clone();
    let app = axum::Router::new().route(
        "/send",
        axum::routing::post(move |headers: axum::http::HeaderMap, axum::Json(b): axum::Json<Value>| {
            let sink = sink.clone();
            async move {
                sink.lock().unwrap().push((headers.get("authorization").map(|v| v.to_str().unwrap().to_string()), b));
                axum::http::StatusCode::OK
            }
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/send", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let m = WebhookMailer::new(&url, Some("s3cret".into())).unwrap();
    m.send("a@example.com", "Hi", "Your code is 123456").await.unwrap();
    let got = seen.lock().unwrap()[0].clone();
    assert_eq!(got.0.as_deref(), Some("Bearer s3cret"));
    assert_eq!(got.1, json!({"to": "a@example.com", "subject": "Hi", "text": "Your code is 123456"}));
    // a dead service: the error names neither the address nor the token
    let dead = WebhookMailer::new("http://127.0.0.1:1/send", Some("s3cret".into())).unwrap();
    let e = dead.send("a@example.com", "Hi", "x").await.unwrap_err();
    assert!(!e.contains("127.0.0.1") && !e.contains("s3cret"), "{e}");
}

#[tokio::test]
async fn the_cloudflare_mailer_sends_from_the_account_and_needs_success() {
    type Seen = Vec<(String, Option<String>, Value)>;
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let sink = seen.clone();
    let account = "0123456789abcdef0123456789abcdef";
    // the API answers success: false for the address "refused@example.com", as Cloudflare does for a send it won't make
    let app = axum::Router::new().route(
        "/client/v4/accounts/{account}/email/sending/send",
        axum::routing::post(move |axum::extract::Path(acct): axum::extract::Path<String>, headers: axum::http::HeaderMap, axum::Json(b): axum::Json<Value>| {
            let sink = sink.clone();
            async move {
                let ok = b["to"] != json!("refused@example.com");
                sink.lock().unwrap().push((acct, headers.get("authorization").map(|v| v.to_str().unwrap().to_string()), b));
                axum::Json(json!({"success": ok, "errors": [], "messages": [], "result": {}}))
            }
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let m = CloudflareMailer::at(&base, account, "noreply@vox.example", Some("cf-t0ken".into())).unwrap();
    m.send("a@example.com", "Hi", "Your code is 123456").await.unwrap();
    let got = seen.lock().unwrap()[0].clone();
    assert_eq!(got.0, account);
    assert_eq!(got.1.as_deref(), Some("Bearer cf-t0ken"));
    assert_eq!(got.2, json!({"from": "noreply@vox.example", "to": "a@example.com", "subject": "Hi", "text": "Your code is 123456"}));
    // a 200 that says success: false is a failure, and the error names neither token nor address
    let e = m.send("refused@example.com", "Hi", "x").await.unwrap_err();
    assert!(!e.contains("cf-t0ken") && !e.contains("refused@") && !e.contains("127.0.0.1"), "{e}");
    // a bad account, a display-name sender or no token: refused before anything is sent
    assert!(CloudflareMailer::at(&base, "not-an-account", "noreply@vox.example", Some("t".into())).is_err());
    assert!(CloudflareMailer::at(&base, account, "Vox <noreply@vox.example>", Some("t".into())).is_err());
    assert!(CloudflareMailer::at(&base, account, "noreply@vox.example", None).is_err());
}
