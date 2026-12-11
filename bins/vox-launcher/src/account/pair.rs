//! Signing in with a code shown here and allowed on another device (the directory's `pairing`):
//! for SteamOS's Game Mode, where no browser opens on this screen. The launcher makes a PKCE
//! verifier, asks `POST /api/launcher/pair` for a pairing, shows its code and a QR code of the
//! `/pair?code=...` page, and polls `POST /api/launcher/pair/poll` with the verifier until the
//! player allows it on their phone. The credential is then kept as the browser's sign-in keeps one.
//!
//! The pairing secret and the verifier never leave this process except to the directory; the code
//! is what the player reads, and on its own it signs nobody in.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use super::{Account, Api, Keychain, challenge, device_name, directory_message, keep, new_state, new_verifier, session_answer};

/// What the page shows while the pairing waits.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// The code, as the player types it: `ABCD-EFGH`.
    pub code: String,
    /// The page that takes the code, with the code in it (for the QR code).
    pub url: String,
    /// The QR code of `url`, as an SVG document.
    pub qr_svg: String,
}

#[derive(Deserialize)]
struct Started {
    pair: String,
    user_code: String,
    path: String,
    interval: u64,
}

/// How a poll came out.
#[derive(Debug, PartialEq, Eq)]
enum Poll {
    Waiting,
    Done(String, String),
}

/// The code a pairing answer must hold: 8 capital letters.
fn code_ok(code: &str) -> bool {
    code.len() == 8 && code.bytes().all(|b| b.is_ascii_uppercase())
}

/// The page's path must be the directory's own `/pair?code=<code>`: nothing else is shown or
/// drawn, so an answer can't make the launcher show another address.
fn page_url(base: &str, path: &str, code: &str) -> Option<String> {
    (path == format!("/pair?code={code}")).then(|| format!("{}{path}", base.trim_end_matches('/')))
}

/// `url` as a QR code, an SVG document.
fn qr(url: &str) -> Result<String, String> {
    let code = qrcode::QrCode::with_error_correction_level(url.as_bytes(), qrcode::EcLevel::M)
        .map_err(|e| format!("the QR code: {e}"))?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(200, 200)
        .dark_color(qrcode::render::svg::Color("#000000"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

impl Api {
    /// `POST /api/launcher/pair`.
    fn pair_start(&self, challenge: &str, device: &str) -> Result<Started, String> {
        let body = serde_json::json!({ "challenge": challenge, "device": device });
        let (status, bytes) = self.post("/api/launcher/pair", Some(&body), None)?;
        if !status.is_success() {
            return Err(match directory_message(status, &bytes) {
                Some(m) => format!("could not start the sign-in: {m}"),
                None => format!("could not start the sign-in (the server answered {status})"),
            });
        }
        let started: Started = serde_json::from_slice(&bytes)
            .map_err(|_| "the server's sign-in answer was not understood".to_string())?;
        let pair_ok = (16..=128).contains(&started.pair.len()) && started.pair.bytes().all(|b| b.is_ascii_hexdigit());
        if !pair_ok || !code_ok(&started.user_code) {
            return Err("the server's sign-in answer was not understood".to_string());
        }
        Ok(started)
    }

    /// `POST /api/launcher/pair/poll`.
    fn pair_poll(&self, pair: &str, verifier: &str) -> Result<Poll, String> {
        let body = serde_json::json!({ "pair": pair, "verifier": verifier });
        let (status, bytes) = self.post("/api/launcher/pair/poll", Some(&body), None)?;
        if status == StatusCode::ACCEPTED {
            return Ok(Poll::Waiting);
        }
        let (credential, name) = session_answer(status, &bytes)?;
        Ok(Poll::Done(credential, name))
    }
}

/// Signs in with a code: `show` gets the code to put on screen, then this waits for the player
/// to allow it elsewhere, up to `wait` or the pairing's own end, and keeps the credential. Gives
/// the account's name. It is the one pending sign-in, so Cancel ends it and a browser sign-in can't
/// start beside it.
pub fn sign_in_with_code(
    account: &Account,
    keychain: &dyn Keychain,
    api: &Api,
    root: &Path,
    show: &dyn Fn(Shown),
    wait: Duration,
) -> Result<String, String> {
    let verifier = new_verifier()?;
    // A state no link can carry: a `vox://` link can't finish this sign-in.
    let waiting = account.begin(&new_state()?)?;
    let started = api.pair_start(&challenge(&verifier), &device_name())?;
    let url = page_url(&api.base, &started.path, &started.user_code)
        .ok_or_else(|| "the server's sign-in answer was not understood".to_string())?;
    let code = format!("{}-{}", &started.user_code[..4], &started.user_code[4..]);
    show(Shown { code, qr_svg: qr(&url)?, url });
    let every = Duration::from_secs(started.interval.clamp(2, 30));
    let end = Instant::now() + wait;
    loop {
        // sleep in small steps, so Cancel is felt at once
        let next = Instant::now() + every;
        while Instant::now() < next {
            if waiting.cancel.load(Ordering::Relaxed) {
                return Err("sign-in cancelled".to_string());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if Instant::now() >= end {
            return Err("the sign-in timed out; start it again".to_string());
        }
        match api.pair_poll(&started.pair, &verifier) {
            Ok(Poll::Waiting) => {}
            Ok(Poll::Done(credential, name)) => {
                drop(waiting);
                return keep(keychain, root, api, &credential, &name);
            }
            // a network blip is waited out; the directory's own refusal (run out, refused) ends it
            Err(e) if e.starts_with("could not reach") || e.starts_with("could not read") => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_directorys_own_page_is_shown() {
        assert_eq!(
            page_url("https://vox.fail/", "/pair?code=BCDFGHJK", "BCDFGHJK").as_deref(),
            Some("https://vox.fail/pair?code=BCDFGHJK")
        );
        assert_eq!(page_url("https://vox.fail", "/pair?code=XXXXXXXX", "BCDFGHJK"), None);
        assert_eq!(page_url("https://vox.fail", "//evil.example/pair?code=BCDFGHJK", "BCDFGHJK"), None);
        assert_eq!(page_url("https://vox.fail", "https://evil.example/", "BCDFGHJK"), None);
    }

    #[test]
    fn codes_are_eight_capitals() {
        assert!(code_ok("BCDFGHJK"));
        assert!(!code_ok("bcdfghjk"));
        assert!(!code_ok("BCDFGHJ"));
        assert!(!code_ok("BCDF-GHJ"));
    }

    #[test]
    fn the_qr_code_is_an_svg() {
        let svg = qr("https://vox.fail/pair?code=BCDFGHJK").unwrap();
        assert!(svg.starts_with("<?xml") || svg.starts_with("<svg"), "{}", &svg[..40]);
        assert!(svg.contains("</svg>"));
    }
}
