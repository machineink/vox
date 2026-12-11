//! Tokens made here the way the directory makes them (`bins/vox-directory/src/oauth.rs`), and
//! copies changed in every way the checker must notice.

use super::*;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{Value, json};

const ISS: &str = "https://vox.example";
const AUD: &str = "https://api.example/v1";
const NOW: u64 = 1_800_000_000;

fn key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

fn jwks(keys: &[(&str, &SigningKey)]) -> String {
    let keys: Vec<Value> = keys
        .iter()
        .map(|(kid, k)| json!({"kty": "OKP", "crv": "Ed25519", "alg": "EdDSA", "use": "sig", "kid": kid, "x": B64.encode(k.verifying_key().as_bytes())}))
        .collect();
    json!({ "keys": keys }).to_string()
}

fn claims() -> Value {
    json!({"iss": ISS, "sub": "urn:vox:user:abcdefghijklmnopqrstuvwxyz", "aud": AUD, "client_id": "app",
           "scope": "play pet", "iat": NOW, "exp": NOW + 600, "jti": "00ff"})
}

fn sign(k: &SigningKey, header: &Value, claims: &Value) -> String {
    let input = format!("{}.{}", B64.encode(header.to_string()), B64.encode(claims.to_string()));
    format!("{input}.{}", B64.encode(k.sign(input.as_bytes()).to_bytes()))
}

fn header() -> Value {
    json!({"alg": "EdDSA", "typ": "at+jwt", "kid": "k1"})
}

fn setup() -> (SigningKey, Jwks, Checker) {
    let k = key(7);
    let set = Jwks::parse(&jwks(&[("k1", &k)])).unwrap();
    (k, set, Checker::new(ISS, AUD))
}

#[test]
fn a_good_token_passes() {
    let (k, set, c) = setup();
    let got = c.check(&set, &sign(&k, &header(), &claims()), NOW, Some("pet")).unwrap();
    assert_eq!(got.sub, "urn:vox:user:abcdefghijklmnopqrstuvwxyz");
    assert_eq!(got.client_id.as_deref(), Some("app"));
    assert_eq!(got.scopes, ["play", "pet"]);
    assert!(got.has_scope("play") && !got.has_scope("pe"));
    assert_eq!(got.exp, NOW + 600);
    // no scope asked: any token for us passes
    assert!(c.check(&set, &sign(&k, &header(), &claims()), NOW, None).is_ok());
}

#[test]
fn the_header_must_be_an_access_tokens() {
    let (k, set, c) = setup();
    let with = |change: Value| {
        let mut h = header();
        for (name, v) in change.as_object().unwrap() {
            if v.is_null() {
                h.as_object_mut().unwrap().remove(name);
            } else {
                h[name] = v.clone();
            }
        }
        c.check(&set, &sign(&k, &h, &claims()), NOW, None)
    };
    assert!(with(json!({"typ": "application/at+jwt"})).is_ok());
    assert!(with(json!({"typ": "AT+JWT"})).is_ok());
    assert_eq!(with(json!({"alg": "none"})), Err(Refused::Header));
    assert_eq!(with(json!({"alg": "HS256"})), Err(Refused::Header));
    assert_eq!(with(json!({"alg": "RS256"})), Err(Refused::Header));
    assert_eq!(with(json!({"typ": "JWT"})), Err(Refused::Header));
    assert_eq!(with(json!({"typ": null})), Err(Refused::Header));
    assert_eq!(with(json!({"crit": ["exp"]})), Err(Refused::Header));
    assert_eq!(with(json!({"kid": "k2"})), Err(Refused::UnknownKey));
    assert_eq!(with(json!({"kid": null})), Err(Refused::UnknownKey));
    // no alg, or one that isn't a string
    assert_eq!(with(json!({"alg": null})), Err(Refused::Header));
    assert_eq!(with(json!({"alg": ["EdDSA"]})), Err(Refused::Header));
}

#[test]
fn header_members_that_are_not_ours_are_refused() {
    let (k, set, c) = setup();
    // each of these is signed by our own key, so only the header's shape refuses it: a key or a
    // certificate of the sender's choosing, extensions, and anything else
    let jwk = json!({"kty": "OKP", "crv": "Ed25519", "x": B64.encode(k.verifying_key().as_bytes())});
    for (name, v) in [
        ("jku", json!("https://evil.example/jwks.json")),
        ("jwk", jwk),
        ("x5u", json!("https://evil.example/cert.pem")),
        ("x5c", json!(["MIIB"])),
        ("x5t", json!("abc")),
        ("x5t#S256", json!("abc")),
        ("crit", json!(["exp"])),
        ("cty", json!("JWT")),
        ("zip", json!("DEF")),
        ("b64", json!(false)),
        ("Kid", json!("k1")),
        ("anything", json!(null)),
    ] {
        let mut h = header();
        h[name] = v;
        assert_eq!(c.check(&set, &sign(&k, &h, &claims()), NOW, None), Err(Refused::Header), "{name}");
        // and before the signature is looked at: the same header under another key's signature
        assert_eq!(c.check(&set, &sign(&key(8), &h, &claims()), NOW, None), Err(Refused::Header), "{name}");
    }
    // a member named twice is refused, not read as whichever comes last
    let twice = |header: &str| {
        let input = format!("{}.{}", B64.encode(header), B64.encode(claims().to_string()));
        c.check(&set, &format!("{input}.{}", B64.encode(k.sign(input.as_bytes()).to_bytes())), NOW, None)
    };
    assert_eq!(twice(r#"{"alg":"EdDSA","typ":"at+jwt","kid":"k2","kid":"k1"}"#), Err(Refused::Header));
    assert_eq!(twice(r#"{"alg":"none","alg":"EdDSA","typ":"at+jwt","kid":"k1"}"#), Err(Refused::Header));
    // a header that is JSON but not an object's members
    assert_eq!(twice("7"), Err(Refused::Header));
}

#[test]
fn kids_have_a_longest_length() {
    let k = key(7);
    let c = Checker::new(ISS, AUD);
    let most = "k".repeat(KID_MOST);
    let over = "k".repeat(KID_MOST + 1);
    let set = Jwks::parse(&jwks(&[(&most, &k)])).unwrap();
    let tok = |kid: &str| sign(&k, &json!({"alg": "EdDSA", "typ": "at+jwt", "kid": kid}), &claims());
    assert!(c.check(&set, &tok(&most), NOW, None).is_ok());
    // too long to be a key's name: the header's fault, not a key to go and fetch
    assert_eq!(c.check(&set, &tok(&over), NOW, None), Err(Refused::Header));
    // a JWKS naming a key that long is refused, whatever kind of key it is, without repeating it
    let e = Jwks::parse(&jwks(&[("a", &k), (&over, &key(8))])).unwrap_err();
    assert!(e.contains("longer than 64") && !e.contains(&over), "{e}");
    let rsa = json!({"keys": [{"kty": "RSA", "kid": over, "n": "x", "e": "AQAB"}]});
    assert!(Jwks::parse(&rsa.to_string()).is_err());
}

#[test]
fn tampered_copies_fail() {
    let (k, set, c) = setup();
    let good = sign(&k, &header(), &claims());
    let parts: Vec<&str> = good.split('.').collect();
    // claims swapped for others under the same signature
    let mut more = claims();
    more["scope"] = json!("play pet admin");
    let forged = format!("{}.{}.{}", parts[0], B64.encode(more.to_string()), parts[2]);
    assert_eq!(c.check(&set, &forged, NOW, None), Err(Refused::Signature));
    // one bit of the signature flipped
    let mut sig = B64.decode(parts[2]).unwrap();
    sig[10] ^= 1;
    let flipped = format!("{}.{}.{}", parts[0], parts[1], B64.encode(&sig));
    assert_eq!(c.check(&set, &flipped, NOW, None), Err(Refused::Signature));
    // signed by another key under our kid
    assert_eq!(c.check(&set, &sign(&key(8), &header(), &claims()), NOW, None), Err(Refused::Signature));
    // the signature taken off ("alg none" style)
    assert_eq!(c.check(&set, &format!("{}.{}.", parts[0], parts[1]), NOW, None), Err(Refused::Malformed));
}

#[test]
fn malformed_tokens_fail() {
    let (k, set, c) = setup();
    let good = sign(&k, &header(), &claims());
    for bad in ["", "a", "a.b", "a.b.c.d", &format!("{good}."), &format!("{good}=="), &good.replace('.', ".x")] {
        assert_eq!(c.check(&set, bad, NOW, None), Err(Refused::Malformed), "{bad:?}");
    }
    // padded base64 is not base64url as JWTs write it
    let parts: Vec<&str> = good.split('.').collect();
    let padded = format!("{}=.{}.{}", parts[0], parts[1], parts[2]);
    assert_eq!(c.check(&set, &padded, NOW, None), Err(Refused::Malformed));
    let long = format!("{good}{}", "A".repeat(TOKEN_MOST));
    assert_eq!(c.check(&set, &long, NOW, None), Err(Refused::Malformed));
    // a header that isn't JSON
    let input = format!("{}.{}", B64.encode("not json"), B64.encode(claims().to_string()));
    let tok = format!("{input}.{}", B64.encode(k.sign(input.as_bytes()).to_bytes()));
    assert_eq!(c.check(&set, &tok, NOW, None), Err(Refused::Malformed));
}

#[test]
fn the_claims_are_checked() {
    let (k, set, c) = setup();
    let with = |name: &str, v: Value, now: u64| {
        let mut cl = claims();
        if v.is_null() {
            cl.as_object_mut().unwrap().remove(name);
        } else {
            cl[name] = v;
        }
        c.check(&set, &sign(&k, &header(), &cl), now, None)
    };
    assert_eq!(with("iss", json!("https://evil.example"), NOW), Err(Refused::Issuer));
    assert_eq!(with("iss", json!("https://vox.example/"), NOW), Err(Refused::Issuer));
    assert_eq!(with("aud", json!("https://api.example/v2"), NOW), Err(Refused::Audience));
    assert_eq!(with("aud", json!(["https://other.example"]), NOW), Err(Refused::Audience));
    assert!(with("aud", json!(["https://other.example", AUD]), NOW).is_ok());
    assert_eq!(with("sub", json!(""), NOW), Err(Refused::Malformed));
    assert_eq!(with("sub", Value::Null, NOW), Err(Refused::Malformed));
    assert_eq!(with("exp", Value::Null, NOW), Err(Refused::Malformed));
    assert_eq!(with("exp", json!("soon"), NOW), Err(Refused::Malformed));
    assert_eq!(with("exp", json!(-1), NOW), Err(Refused::Malformed));
    // a minute's leeway each way
    assert!(with("exp", json!(NOW), NOW + LEEWAY).is_ok());
    assert_eq!(with("exp", json!(NOW), NOW + LEEWAY + 1), Err(Refused::Expired));
    assert!(with("iat", json!(NOW + LEEWAY), NOW).is_ok());
    assert_eq!(with("iat", json!(NOW + LEEWAY + 1), NOW), Err(Refused::NotYet));
    assert!(with("exp", json!(u64::MAX), NOW).is_ok());
    // a claim named twice is refused, not read as whichever comes last
    let input = format!(
        "{}.{}",
        B64.encode(header().to_string()),
        B64.encode(format!(r#"{{"iss":"{ISS}","sub":"s","aud":"{AUD}","exp":{},"aud":"x"}}"#, NOW + 600))
    );
    let tok = format!("{input}.{}", B64.encode(k.sign(input.as_bytes()).to_bytes()));
    assert_eq!(c.check(&set, &tok, NOW, None), Err(Refused::Malformed));
}

#[test]
fn scopes() {
    let (k, set, c) = setup();
    let tok = sign(&k, &header(), &claims());
    assert_eq!(c.check(&set, &tok, NOW, Some("admin")), Err(Refused::Scope));
    let mut none = claims();
    none.as_object_mut().unwrap().remove("scope");
    let tok = sign(&k, &header(), &none);
    assert_eq!(c.check(&set, &tok, NOW, None).unwrap().scopes, Vec::<String>::new());
    assert_eq!(c.check(&set, &tok, NOW, Some("play")), Err(Refused::Scope));
    assert_eq!(c.check(&set, &tok, NOW, Some("")), Err(Refused::Scope));
}

#[test]
fn rotation_keeps_old_tokens_while_their_key_is_listed() {
    let (old, new) = (key(1), key(2));
    let c = Checker::new(ISS, AUD);
    let by_old = sign(&old, &json!({"alg": "EdDSA", "typ": "at+jwt", "kid": "old"}), &claims());
    let by_new = sign(&new, &json!({"alg": "EdDSA", "typ": "at+jwt", "kid": "new"}), &claims());
    let both = Jwks::parse(&jwks(&[("old", &old), ("new", &new)])).unwrap();
    assert!(c.check(&both, &by_old, NOW, None).is_ok());
    assert!(c.check(&both, &by_new, NOW, None).is_ok());
    let after = Jwks::parse(&jwks(&[("new", &new)])).unwrap();
    assert_eq!(c.check(&after, &by_old, NOW, None), Err(Refused::UnknownKey));
    assert!(c.check(&after, &by_new, NOW, None).is_ok());
}

#[test]
fn jwks_parsing() {
    let k = key(3);
    let set = Jwks::parse(&jwks(&[("a", &k)])).unwrap();
    assert_eq!(set.len(), 1);
    assert!(set.key("a").is_some() && set.key("b").is_none());
    // other kinds of key are left out
    let mixed = json!({"keys": [
        {"kty": "RSA", "kid": "r", "n": "x", "e": "AQAB"},
        {"kty": "OKP", "crv": "X25519", "kid": "x", "x": B64.encode([9u8; 32])},
        {"kty": "OKP", "crv": "Ed25519", "use": "enc", "kid": "e", "x": B64.encode(k.verifying_key().as_bytes())},
        {"kty": "OKP", "crv": "Ed25519", "kid": "ok", "x": B64.encode(k.verifying_key().as_bytes())},
    ]});
    let set = Jwks::parse(&mixed.to_string()).unwrap();
    assert_eq!(set.len(), 1);
    assert!(set.key("ok").is_some());
    assert!(Jwks::parse("not json").is_err());
    let padded = format!("{}{}", jwks(&[("a", &k)]), " ".repeat(JWKS_MOST));
    assert!(Jwks::parse(&padded).is_err());
    assert!(Jwks::parse(r#"{"keys": {}}"#).is_err());
    assert!(Jwks::parse(&jwks(&[("a", &k), ("a", &key(4))])).is_err());
    let short = json!({"keys": [{"kty": "OKP", "crv": "Ed25519", "kid": "s", "x": B64.encode([1u8; 31])}]});
    assert!(Jwks::parse(&short.to_string()).is_err());
    let many: Vec<(String, SigningKey)> = (0..=KEYS_MOST as u8).map(|i| (format!("k{i}"), key(i + 10))).collect();
    let refs: Vec<(&str, &SigningKey)> = many.iter().map(|(id, k)| (id.as_str(), k)).collect();
    assert!(Jwks::parse(&jwks(&refs)).is_err());
    // a weak (small-order) point is refused
    let weak = json!({"keys": [{"kty": "OKP", "crv": "Ed25519", "kid": "w", "x": B64.encode([0u8; 32])}]});
    assert!(Jwks::parse(&weak.to_string()).is_err());
}

#[test]
fn bearer_headers() {
    assert_eq!(bearer("Bearer abc.def.ghi"), Some("abc.def.ghi"));
    assert_eq!(bearer("bearer abc"), Some("abc"));
    assert_eq!(bearer("Basic abc"), None);
    assert_eq!(bearer("Bearer "), None);
    assert_eq!(bearer("Bearer a b"), None);
    assert_eq!(bearer("Bearerabc"), None);
}
