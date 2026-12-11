//! Checks the access tokens vox.directory issues (ADR 0015), for the APIs ("resource servers")
//! they are for. A token is an RFC 9068 JWT signed with Ed25519; this accepts it only when:
//!
//! - its header says `alg` EdDSA and `typ` at+jwt, names a `kid` in the JWKS, and has no other
//!   member (`crit`, or `jku`, `jwk`, `x5u` and the like, which name a key of the sender's choosing);
//! - its signature verifies (strictly) with that key;
//! - `iss` is the directory, `aud` is this API, `sub` is present;
//! - `exp` has not passed and `iat` is not in the future, each with a minute's leeway;
//! - it carries the scope asked for, if one is.
//!
//! Nothing here fetches or reads the clock: the caller gets the JWKS (from
//! `<issuer>/api/oauth/jwks`, cached, fetched again when a token names a `kid` it lacks) and
//! passes the time, so the crate runs anywhere, WebAssembly included.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;

/// How far a clock may be off, in seconds, when reading `exp` and `iat`.
pub const LEEWAY: u64 = 60;
/// The longest token read. The directory's are about 500 bytes.
pub const TOKEN_MOST: usize = 8 * 1024;
/// The most keys a JWKS may hold (the current and the next are two).
pub const KEYS_MOST: usize = 16;
/// The longest JWKS document read. The directory's is about 200 bytes a key.
pub const JWKS_MOST: usize = 64 * 1024;
/// The longest `kid` taken, in a token's header or a JWKS. The directory's are 16 characters.
pub const KID_MOST: usize = 64;

/// Why a token was refused. A resource server answers 401 for every one of these but
/// [`Refused::Scope`], which is 403 (RFC 6750 section 3.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Not three base64url parts of JSON, or too long.
    Malformed,
    /// The header's `alg` or `typ` aren't ours, its `kid` is too long, or it has a member
    /// (`crit`, `jku`, `jwk`, …) the directory's tokens don't.
    Header,
    /// The JWKS has no key with the token's `kid` (fetch the JWKS again, once, then refuse).
    UnknownKey,
    /// The signature doesn't verify.
    Signature,
    /// `iss` isn't the directory.
    Issuer,
    /// `aud` isn't this API.
    Audience,
    /// `exp` has passed.
    Expired,
    /// `iat` is in the future.
    NotYet,
    /// The token lacks the scope asked for.
    Scope,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refused::Malformed => "the token is malformed",
            Refused::Header => "the token's header isn't an access token's",
            Refused::UnknownKey => "the token's key isn't known",
            Refused::Signature => "the token's signature doesn't verify",
            Refused::Issuer => "the token is from another issuer",
            Refused::Audience => "the token is for another API",
            Refused::Expired => "the token has expired",
            Refused::NotYet => "the token was issued in the future",
            Refused::Scope => "the token lacks the scope needed",
        })
    }
}

impl std::error::Error for Refused {}

/// The signing keys from the directory's JWKS: Ed25519 keys only, each with its `kid`.
#[derive(Debug, Clone, Default)]
pub struct Jwks {
    keys: Vec<(String, VerifyingKey)>,
}

#[derive(Deserialize)]
struct JwksDoc {
    keys: Vec<Jwk>,
}

#[derive(Deserialize)]
struct Jwk {
    kty: Option<String>,
    crv: Option<String>,
    alg: Option<String>,
    #[serde(rename = "use")]
    usage: Option<String>,
    kid: Option<String>,
    x: Option<String>,
}

impl Jwks {
    /// Reads a JWKS document. Keys that aren't Ed25519 signing keys are left out; a document
    /// that isn't JSON, is too long, has too many keys, names one `kid` twice, or has a `kid`
    /// longer than [`KID_MOST`] is refused.
    /// It is read into fixed types only: nothing in it chooses what is built.
    pub fn parse(json: &str) -> Result<Jwks, String> {
        if json.len() > JWKS_MOST {
            return Err(format!("the JWKS is longer than {JWKS_MOST} bytes"));
        }
        let doc: JwksDoc = serde_json::from_str(json).map_err(|e| format!("the JWKS isn't JSON of keys: {e}"))?;
        if doc.keys.len() > KEYS_MOST {
            return Err(format!("the JWKS has more than {KEYS_MOST} keys"));
        }
        let mut keys: Vec<(String, VerifyingKey)> = Vec::new();
        for k in doc.keys {
            let ours = k.kty.as_deref() == Some("OKP")
                && k.crv.as_deref() == Some("Ed25519")
                && k.alg.as_deref().is_none_or(|a| a == "EdDSA")
                && k.usage.as_deref().is_none_or(|u| u == "sig");
            // checked on every key, ours or not, and before a `kid` is put in an error's text
            if k.kid.as_deref().is_some_and(|kid| kid.len() > KID_MOST) {
                return Err(format!("the JWKS has a kid longer than {KID_MOST} bytes"));
            }
            let (Some(kid), Some(x)) = (k.kid, k.x) else { continue };
            if !ours {
                continue;
            }
            let bytes: [u8; 32] = B64
                .decode(x.as_bytes())
                .ok()
                .and_then(|b| b.try_into().ok())
                .ok_or_else(|| format!("key {kid}: x isn't 32 bytes of base64url"))?;
            let key = VerifyingKey::from_bytes(&bytes).map_err(|_| format!("key {kid}: x isn't an Ed25519 key"))?;
            if key.is_weak() {
                return Err(format!("key {kid} is weak"));
            }
            if keys.iter().any(|(id, _)| *id == kid) {
                return Err(format!("the JWKS names key {kid} twice"));
            }
            keys.push((kid, key));
        }
        Ok(Jwks { keys })
    }

    /// The key with this `kid`.
    pub fn key(&self, kid: &str) -> Option<&VerifyingKey> {
        self.keys.iter().find(|(id, _)| id == kid).map(|(_, k)| k)
    }

    /// How many keys it holds.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

/// What a checked token says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claims {
    /// Who: the account's URN (`urn:vox:user:…`).
    pub sub: String,
    /// The app the token was issued to.
    pub client_id: Option<String>,
    /// The scopes granted.
    pub scopes: Vec<String>,
    /// When it expires, in seconds since 1970.
    pub exp: u64,
    /// When it was issued.
    pub iat: Option<u64>,
    /// The token's id.
    pub jti: Option<String>,
}

impl Claims {
    /// Whether the token grants `scope`.
    pub fn has_scope(&self, scope: &str) -> bool {
        self.scopes.iter().any(|s| s == scope)
    }
}

/// A token's header: the three members the directory writes, and nothing else. A header with
/// any other member is refused as it is read, before a key is looked up or a signature checked:
/// `jku`, `jwk`, `x5u` and `x5c` would name the key to check with, and `crit` extensions to obey.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    alg: String,
    typ: Option<String>,
    kid: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
struct Body {
    iss: String,
    sub: String,
    aud: Audience,
    exp: u64,
    iat: Option<u64>,
    client_id: Option<String>,
    scope: Option<String>,
    jti: Option<String>,
}

/// Checks tokens for one API: the directory that issues them and the API's own resource URL
/// (the `resource` the app asked for, exactly as registered with the directory).
#[derive(Debug, Clone)]
pub struct Checker {
    issuer: String,
    audience: String,
}

impl Checker {
    /// A checker for tokens from `issuer` (e.g. `https://vox.fail`) for `audience`.
    pub fn new(issuer: impl Into<String>, audience: impl Into<String>) -> Checker {
        Checker { issuer: issuer.into(), audience: audience.into() }
    }

    /// Checks `token` at `now` (seconds since 1970), and that it grants `scope` when one is
    /// given. `token` is the bare JWT, without `Bearer `.
    pub fn check(&self, jwks: &Jwks, token: &str, now: u64, scope: Option<&str>) -> Result<Claims, Refused> {
        if token.len() > TOKEN_MOST {
            return Err(Refused::Malformed);
        }
        let mut parts = token.split('.');
        let (Some(h), Some(b), Some(s), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
            return Err(Refused::Malformed);
        };
        let header = decode_header(h)?;
        let typ_ok = header.typ.as_deref().is_some_and(|t| t.eq_ignore_ascii_case("at+jwt") || t.eq_ignore_ascii_case("application/at+jwt"));
        // a `kid` too long to be one of ours is not looked up (nor a reason to fetch the JWKS again)
        if header.alg != "EdDSA" || !typ_ok || header.kid.as_deref().is_some_and(|k| k.len() > KID_MOST) {
            return Err(Refused::Header);
        }
        let key = header.kid.as_deref().and_then(|k| jwks.key(k)).ok_or(Refused::UnknownKey)?;
        let sig: [u8; 64] = B64.decode(s.as_bytes()).ok().and_then(|v| v.try_into().ok()).ok_or(Refused::Malformed)?;
        // the signature is checked before the claims are read, so nothing unsigned is trusted
        let signed = &token[..h.len() + 1 + b.len()];
        key.verify_strict(signed.as_bytes(), &Signature::from_bytes(&sig)).map_err(|_| Refused::Signature)?;
        let body: Body = decode_json(b)?;
        if body.iss != self.issuer {
            return Err(Refused::Issuer);
        }
        let for_us = match &body.aud {
            Audience::One(a) => *a == self.audience,
            Audience::Many(all) => all.contains(&self.audience),
        };
        if !for_us {
            return Err(Refused::Audience);
        }
        if body.sub.is_empty() {
            return Err(Refused::Malformed);
        }
        if now > body.exp.saturating_add(LEEWAY) {
            return Err(Refused::Expired);
        }
        if body.iat.is_some_and(|iat| iat > now.saturating_add(LEEWAY)) {
            return Err(Refused::NotYet);
        }
        let scopes: Vec<String> = body.scope.as_deref().unwrap_or("").split(' ').filter(|s| !s.is_empty()).map(str::to_string).collect();
        let claims = Claims { sub: body.sub, client_id: body.client_id, scopes, exp: body.exp, iat: body.iat, jti: body.jti };
        if let Some(want) = scope
            && !claims.has_scope(want)
        {
            return Err(Refused::Scope);
        }
        Ok(claims)
    }
}

/// The token from an `Authorization` header's value: `Bearer <token>` (the scheme in any case).
pub fn bearer(authorization: &str) -> Option<&str> {
    let (scheme, token) = authorization.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty() && !token.contains(' ')).then_some(token)
}

fn decode_json<T: serde::de::DeserializeOwned>(part: &str) -> Result<T, Refused> {
    let bytes = B64.decode(part.as_bytes()).map_err(|_| Refused::Malformed)?;
    serde_json::from_slice(&bytes).map_err(|_| Refused::Malformed)
}

/// A token's header: JSON of another shape than ours (a member we don't take, one named twice,
/// one of the wrong type) is `Refused::Header`; what isn't JSON is `Refused::Malformed`.
fn decode_header(part: &str) -> Result<Header, Refused> {
    let bytes = B64.decode(part.as_bytes()).map_err(|_| Refused::Malformed)?;
    serde_json::from_slice(&bytes).map_err(|e| match e.classify() {
        serde_json::error::Category::Data => Refused::Header,
        _ => Refused::Malformed,
    })
}

#[cfg(test)]
mod tests;
