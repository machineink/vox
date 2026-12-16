//! A world's resume token: what a player sends back to the same world after a dropped connection
//! to start where it left off (docs/design/crossings-and-shards.md, section 5).
//!
//! The world signs it, not the directory: `r1.<body>.<mac>`, the body postcard and base64url (no
//! padding), the mac a keyed BLAKE3 hash of the body under a key derived from the world secret.
//! It names one world and one account, a position and a motion, and runs out after [`LIFE`]. It
//! is no sign-in: a world takes it only with a valid sign-in token of the same account, and
//! remembers the newest nonce it gave each account (that is the world's to do, not this
//! module's), so an old token cannot take a player back to an earlier place.
//!
//! The token comes from the network, so [`verify`] caps its length and checks the mac before it
//! decodes anything.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde::{Deserialize, Serialize};

/// How long a resume token is good for, s.
pub const LIFE: u64 = 300;

/// The longest token taken, in characters (a real one is about 150).
pub const MAX_TOKEN: usize = 1024;

/// How far in the future `issued` may be, s (clocks of one world's own threads differ by none;
/// this is for a restart on another machine with a slightly different clock).
const SKEW: u64 = 5;

/// What a resume token says.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ResumeBody {
    /// the world it is for (its id, `vox-server --name`)
    pub world: String,
    /// whose it is
    pub account: u64,
    /// the name they went by
    pub name: String,
    /// where they were, blocks (feet)
    pub at: [f32; 3],
    /// how they were moving
    pub motion: crate::travel::Motion,
    /// when it was made, unix seconds
    pub issued: u64,
    /// a number the world gives out afresh each time; it admits only the newest of an account
    pub nonce: u64,
}

/// The keyed hash of a body's bytes under a key derived from the world's secret.
fn mac(secret: &str, body: &[u8]) -> [u8; 32] {
    let key = blake3::derive_key("vox.fail resume token v1", secret.as_bytes());
    *blake3::keyed_hash(&key, body).as_bytes()
}

/// Is `given` the mac expected? Compared in time that doesn't depend on where they differ.
fn same(given: &[u8], expected: &[u8; 32]) -> bool {
    given.len() == expected.len() && given.iter().zip(expected).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// Make a resume token.
pub fn sign(body: &ResumeBody, secret: &str) -> String {
    let bytes = postcard::to_stdvec(body).expect("resume body");
    format!("r1.{}.{}", B64.encode(&bytes), B64.encode(mac(secret, &bytes)))
}

/// What a token says, if `secret` signed it, it's for `world`, and it is neither run out nor from
/// the future at `now` (unix seconds). Whether the world still admits its nonce is for the world.
pub fn verify(token: &str, secret: &str, world: &str, now: u64) -> Result<ResumeBody, String> {
    let token = token.trim();
    if token.len() > MAX_TOKEN {
        return Err("bad resume token".into());
    }
    let mut parts = token.split('.');
    let (Some("r1"), Some(body), Some(given), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return Err("not a resume token".into());
    };
    let body = B64.decode(body).map_err(|_| "bad resume token")?;
    let given = B64.decode(given).map_err(|_| "bad resume token")?;
    if !same(&given, &mac(secret, &body)) {
        return Err("this resume token wasn't made by this world".into());
    }
    let b: ResumeBody = postcard::from_bytes(&body).map_err(|_| "bad resume token")?;
    if b.world != world {
        return Err("that resume token is for another world".into());
    }
    if now >= b.issued.saturating_add(LIFE) {
        return Err("that resume token has run out".into());
    }
    if b.issued > now.saturating_add(SKEW) {
        return Err("this resume token is from the future".into());
    }
    if !b.at.iter().all(|v| v.is_finite()) {
        return Err("bad resume token".into());
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn body() -> ResumeBody {
        ResumeBody {
            world: "yard".into(),
            account: 7,
            name: "Sam".into(),
            at: [1.5, 20.0, -3.0],
            motion: crate::travel::Motion { velocity: [0.0, -4.0, 2.0], yaw: 0.0 },
            issued: NOW,
            nonce: 42,
        }
    }

    #[test]
    fn a_good_token_reads_back() {
        let t = sign(&body(), "secret");
        assert!(t.starts_with("r1."));
        assert_eq!(verify(&t, "secret", "yard", NOW + 10), Ok(body()));
    }

    #[test]
    fn a_changed_body_is_refused() {
        let t = sign(&body(), "secret");
        let mut parts: Vec<&str> = t.split('.').collect();
        let other = B64.encode(postcard::to_stdvec(&ResumeBody { account: 8, ..body() }).unwrap());
        parts[1] = &other;
        assert!(verify(&parts.join("."), "secret", "yard", NOW).is_err());
    }

    #[test]
    fn another_secret_is_refused() {
        let t = sign(&body(), "secret");
        assert!(verify(&t, "other", "yard", NOW).is_err());
    }

    #[test]
    fn another_world_is_refused() {
        let t = sign(&body(), "secret");
        assert!(verify(&t, "secret", "sea", NOW).unwrap_err().contains("another world"));
    }

    #[test]
    fn an_old_token_is_refused() {
        let t = sign(&body(), "secret");
        assert!(verify(&t, "secret", "yard", NOW + LIFE - 1).is_ok());
        assert!(verify(&t, "secret", "yard", NOW + LIFE).unwrap_err().contains("run out"));
    }

    #[test]
    fn a_token_from_the_future_is_refused() {
        let t = sign(&body(), "secret");
        assert!(verify(&t, "secret", "yard", NOW - SKEW).is_ok());
        assert!(verify(&t, "secret", "yard", NOW - SKEW - 1).unwrap_err().contains("future"));
    }

    #[test]
    fn a_position_that_is_not_a_number_is_refused() {
        let t = sign(&ResumeBody { at: [f32::NAN, 0.0, 0.0], ..body() }, "secret");
        assert!(verify(&t, "secret", "yard", NOW).is_err());
    }

    #[test]
    fn a_long_token_is_refused() {
        let t = sign(&ResumeBody { name: "x".repeat(2000), ..body() }, "secret");
        assert!(t.len() > MAX_TOKEN);
        assert!(verify(&t, "secret", "yard", NOW).is_err());
    }

    #[test]
    fn garbage_is_refused() {
        for s in ["", "r1", "r1..", "r1.a.b", "r1.!!.!!", "v1.a.b", "r1.a.b.c", "not a token", &"r1.".repeat(10)] {
            assert!(verify(s, "secret", "yard", NOW).is_err(), "{s:?}");
        }
    }
}
