//! Passkeys (B3): adding one while signed in, signing in with it and no name, and what is refused:
//! a credential registered twice, a replayed ceremony, a bad signature, another site's origin, a
//! handle that isn't the credential's account, a counter that went back (a cloned key), and passkeys
//! while they are off. The authenticator is a software one: ES256, "none" attestation.

use std::path::PathBuf;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use reqwest::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vox_core::auth;
use vox_directory::passkeys::Passkeys;
use vox_directory::{Config, Directory};

const RP: &str = "localhost";
const ORIGIN: &str = "http://localhost:8080";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn serve(passkeys: bool) -> String {
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([7; 32]),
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
    if passkeys {
        d.set_passkeys(Passkeys::new(RP, ORIGIN).unwrap());
    }
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    base
}

fn browser() -> Client {
    Client::builder().cookie_store(true).build().unwrap()
}

async fn signup(base: &str, name: &str) -> Client {
    let c = browser();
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

/// Just enough CBOR for an attestation object and a COSE key.
enum Cbor {
    Int(i64),
    Bytes(Vec<u8>),
    Text(&'static str),
    Map(Vec<(Cbor, Cbor)>),
}

fn head(out: &mut Vec<u8>, major: u8, n: u64) {
    let m = major << 5;
    match n {
        0..=23 => out.push(m | n as u8),
        24..=0xff => out.extend([m | 24, n as u8]),
        0x100..=0xffff => {
            out.push(m | 25);
            out.extend((n as u16).to_be_bytes());
        }
        _ => {
            out.push(m | 26);
            out.extend((n as u32).to_be_bytes());
        }
    }
}

fn cbor(v: &Cbor, out: &mut Vec<u8>) {
    match v {
        Cbor::Int(i) if *i >= 0 => head(out, 0, *i as u64),
        Cbor::Int(i) => head(out, 1, (-1 - *i) as u64),
        Cbor::Bytes(b) => {
            head(out, 2, b.len() as u64);
            out.extend(b);
        }
        Cbor::Text(t) => {
            head(out, 3, t.len() as u64);
            out.extend(t.as_bytes());
        }
        Cbor::Map(kv) => {
            head(out, 5, kv.len() as u64);
            for (k, v) in kv {
                cbor(k, out);
                cbor(v, out);
            }
        }
    }
}

/// A software authenticator holding one discoverable ES256 credential.
struct Soft {
    key: SigningKey,
    cred: Vec<u8>,
    handle: Vec<u8>,
    counter: u32,
}

impl Soft {
    fn new(seed: u8) -> Soft {
        Soft { key: SigningKey::from_slice(&[seed; 32]).unwrap(), cred: vec![seed; 32], handle: vec![], counter: 0 }
    }

    fn client_data(kind: &str, challenge: &Value, origin: &str) -> Vec<u8> {
        json!({ "type": kind, "challenge": challenge, "origin": origin, "crossOrigin": false }).to_string().into_bytes()
    }

    /// Answers `navigator.credentials.create()` for these options.
    fn create(&mut self, options: &Value, origin: &str) -> Value {
        let pk = &options["publicKey"];
        self.handle = B64.decode(pk["user"]["id"].as_str().unwrap()).unwrap();
        let point = self.key.verifying_key().to_sec1_point(false);
        let xy = &point.as_bytes()[1..];
        let mut cose = Vec::new();
        cbor(
            &Cbor::Map(vec![
                (Cbor::Int(1), Cbor::Int(2)),
                (Cbor::Int(3), Cbor::Int(-7)),
                (Cbor::Int(-1), Cbor::Int(1)),
                (Cbor::Int(-2), Cbor::Bytes(xy[..32].to_vec())),
                (Cbor::Int(-3), Cbor::Bytes(xy[32..].to_vec())),
            ]),
            &mut cose,
        );
        let mut auth = Sha256::digest(RP.as_bytes()).to_vec();
        auth.push(0x45); // user present, user verified, credential data follows
        auth.extend(0u32.to_be_bytes());
        auth.extend([0u8; 16]);
        auth.extend((self.cred.len() as u16).to_be_bytes());
        auth.extend(&self.cred);
        auth.extend(cose);
        let mut att = Vec::new();
        cbor(&Cbor::Map(vec![(Cbor::Text("fmt"), Cbor::Text("none")), (Cbor::Text("attStmt"), Cbor::Map(vec![])), (Cbor::Text("authData"), Cbor::Bytes(auth))]), &mut att);
        let cd = Self::client_data("webauthn.create", &pk["challenge"], origin);
        json!({
            "id": B64.encode(&self.cred), "rawId": B64.encode(&self.cred), "type": "public-key",
            "response": { "attestationObject": B64.encode(att), "clientDataJSON": B64.encode(cd) },
            "extensions": {},
        })
    }

    /// Answers `navigator.credentials.get()` for these options, as user `handle`, counting up by `step`.
    fn get_as(&mut self, options: &Value, origin: &str, handle: &[u8], step: u32) -> Value {
        self.counter += step;
        let mut auth = Sha256::digest(RP.as_bytes()).to_vec();
        auth.push(0x05); // user present, user verified
        auth.extend(self.counter.to_be_bytes());
        let cd = Self::client_data("webauthn.get", &options["publicKey"]["challenge"], origin);
        let mut signed = auth.clone();
        signed.extend(Sha256::digest(&cd));
        let sig: Signature = self.key.sign(&signed);
        json!({
            "id": B64.encode(&self.cred), "rawId": B64.encode(&self.cred), "type": "public-key",
            "response": {
                "authenticatorData": B64.encode(auth), "clientDataJSON": B64.encode(cd),
                "signature": B64.encode(sig.to_der().as_bytes()), "userHandle": B64.encode(handle),
            },
            "extensions": {},
        })
    }

    fn get(&mut self, options: &Value) -> Value {
        let h = self.handle.clone();
        self.get_as(options, ORIGIN, &h, 1)
    }
}

/// Adds `soft`'s credential to the signed-in account: the status and answer of the finish.
async fn add(c: &Client, base: &str, soft: &mut Soft, name: &str) -> (u16, Value) {
    let (s, start) = post(c, base, "/api/passkeys/register/start", json!({ "name": name })).await;
    assert_eq!(s, 200, "{start}");
    let credential = soft.create(&start["options"], ORIGIN);
    post(c, base, "/api/passkeys/register/finish", json!({ "ceremony": start["ceremony"], "credential": credential })).await
}

/// A sign-in from a fresh browser: the browser, the finish's status and answer.
async fn sign_in(base: &str, answer: impl FnOnce(&Value) -> Value) -> (Client, u16, Value) {
    let c = browser();
    let (s, start) = post(&c, base, "/api/passkeys/signin/start", json!({})).await;
    assert_eq!(s, 200, "{start}");
    assert!(start["options"].get("mediation").is_none(), "asked from a button, not autofill");
    let credential = answer(&start["options"]);
    let (s, v) = post(&c, base, "/api/passkeys/signin/finish", json!({ "ceremony": start["ceremony"], "credential": credential })).await;
    (c, s, v)
}

#[tokio::test]
async fn off_unless_set_up() {
    let base = serve(false).await;
    let c = signup(&base, "Sam").await;
    assert_eq!(get(&c, &base, "/api/passkeys").await.0, 404);
    assert_eq!(post(&c, &base, "/api/passkeys/register/start", json!({})).await.0, 404);
    assert_eq!(post(&browser(), &base, "/api/passkeys/signin/start", json!({})).await.0, 404);
    let (_, me) = get(&c, &base, "/api/me").await;
    assert!(!me["sign_in_with"].as_array().unwrap().iter().any(|s| s == "passkey"));
}

#[tokio::test]
async fn add_sign_in_and_remove() {
    let base = serve(true).await;
    let sam = signup(&base, "Sam").await;
    let (_, me) = get(&sam, &base, "/api/me").await;
    assert!(me["sign_in_with"].as_array().unwrap().iter().any(|s| s == "passkey"));
    // signed out, nothing can be added
    assert_eq!(post(&browser(), &base, "/api/passkeys/register/start", json!({})).await.0, 401);

    let mut phone = Soft::new(1);
    let (s, v) = add(&sam, &base, &mut phone, "  my\u{7} phone  ").await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["name"], "my phone");
    // the handle the passkey carries says nothing about the account
    assert_eq!(phone.handle.len(), 16);
    let (_, list) = get(&sam, &base, "/api/passkeys").await;
    assert_eq!(list["passkeys"].as_array().unwrap().len(), 1);
    assert!(list["passkeys"][0]["used"].is_null());
    assert_eq!(list["may_remove"], true);

    // signs a fresh browser in, with no name
    let (c, s, v) = sign_in(&base, |o| phone.get(o)).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["name"], "Sam");
    assert_eq!(get(&c, &base, "/api/me").await.1["name"], "Sam");
    let (_, list) = get(&sam, &base, "/api/passkeys").await;
    assert!(list["passkeys"][0]["used"].is_i64());

    // removed, it signs no one in
    let id = list["passkeys"][0]["id"].clone();
    assert_eq!(post(&sam, &base, "/api/passkeys/remove", json!({ "id": id })).await.0, 200);
    assert_eq!(post(&sam, &base, "/api/passkeys/remove", json!({ "id": id })).await.0, 404);
    let (_, s, _) = sign_in(&base, |o| phone.get(o)).await;
    assert_eq!(s, 401);
}

#[tokio::test]
async fn refusals() {
    let base = serve(true).await;
    let sam = signup(&base, "Sam").await;
    let kim = signup(&base, "Kim").await;
    let mut key = Soft::new(2);
    assert_eq!(add(&sam, &base, &mut key, "key").await.0, 200);
    let sam_handle = key.handle.clone();

    // the same credential again: to Sam, the library refuses one of the account's own; to Kim,
    // the directory refuses one that is anyone's (never two accounts on one key)
    let mut again = Soft::new(2);
    assert_eq!(add(&sam, &base, &mut again, "again").await.0, 400);
    assert_eq!(add(&kim, &base, &mut again, "again").await.0, 409);
    // Kim's own key
    let mut kims = Soft::new(3);
    assert_eq!(add(&kim, &base, &mut kims, "kim").await.0, 200);

    // registration answered for another site's origin
    let (_, start) = post(&kim, &base, "/api/passkeys/register/start", json!({})).await;
    let credential = Soft::new(4).create(&start["options"], "https://evil.example");
    assert_eq!(post(&kim, &base, "/api/passkeys/register/finish", json!({ "ceremony": start["ceremony"], "credential": credential })).await.0, 400);
    // a ceremony someone else started
    let (_, start) = post(&kim, &base, "/api/passkeys/register/start", json!({})).await;
    let credential = Soft::new(5).create(&start["options"], ORIGIN);
    assert_eq!(post(&sam, &base, "/api/passkeys/register/finish", json!({ "ceremony": start["ceremony"], "credential": credential })).await.0, 400);

    // signs in once
    let (_, s, _) = sign_in(&base, |o| key.get(o)).await;
    assert_eq!(s, 200);
    // a ceremony is used once
    let c = browser();
    let (_, start) = post(&c, &base, "/api/passkeys/signin/start", json!({})).await;
    let credential = key.get(&start["options"]);
    let finish = json!({ "ceremony": start["ceremony"], "credential": credential });
    assert_eq!(post(&c, &base, "/api/passkeys/signin/finish", finish.clone()).await.0, 200);
    assert_eq!(post(&c, &base, "/api/passkeys/signin/finish", finish).await.0, 400);

    // another site's origin
    let (_, s, _) = sign_in(&base, |o| key.get_as(o, "https://evil.example", &sam_handle, 1)).await;
    assert_eq!(s, 401);
    // Sam's credential claiming Kim's handle
    let kim_handle = kims.handle.clone();
    let (_, s, _) = sign_in(&base, |o| key.get_as(o, ORIGIN, &kim_handle, 1)).await;
    assert_eq!(s, 401);
    // signed by another key
    let mut forged = Soft::new(9);
    forged.cred = key.cred.clone();
    let (_, s, _) = sign_in(&base, |o| forged.get_as(o, ORIGIN, &sam_handle, 100)).await;
    assert_eq!(s, 401);
    // a counter that didn't go up (the server holds 2): a cloned key
    let mut clone = Soft::new(2);
    clone.counter = 2;
    let (_, s, _) = sign_in(&base, |o| clone.get_as(o, ORIGIN, &sam_handle, 0)).await;
    assert_eq!(s, 401);
    // and the key itself still works, from the public address or from https://<the id>
    let (_, s, v) = sign_in(&base, |o| key.get(o)).await;
    assert_eq!((s, v["name"].as_str()), (200, Some("Sam")));
    let (_, s, _) = sign_in(&base, |o| key.get_as(o, "https://localhost", &sam_handle, 1)).await;
    assert_eq!(s, 200);
}

#[test]
fn the_relying_party_is_a_host() {
    assert!(Passkeys::new("localhost", ORIGIN).is_ok());
    // a public address elsewhere is fine: passkeys are then used from https://<the id> only
    assert!(Passkeys::new("vox.directory", "https://vox.fail").is_ok());
    for bad in ["", "vox directory", "https://vox.directory", "vox.directory/x"] {
        assert!(Passkeys::new(bad, ORIGIN).is_err(), "{bad}");
    }
}
