//! Collections: packs of worn items, characters and emotes from the directory (ADR 0022).
//!
//! The directory lists the approved packs that have look parts (`GET /api/collections`) and serves
//! each approved pack's files by hash (`GET /api/packs/<hash>/files/<path>`, public). The launcher
//! installs one by fetching `pack.json`, then each file it lists, through [`crate::packs::install_from`]
//! (every file is checked against the size and SHA-256 `pack.json` pins before it is written, and
//! the folder is checked whole before it is put in place). The page's content policy lets it load
//! nothing from the network, so the fetching is here.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use reqwest::blocking::Client;

use crate::packs::{self, PackInfo};

/// The most the list may be.
const LIST_MAX: u64 = 1024 * 1024;

fn client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| format!("could not start the network: {e}"))
}

/// One body, at most `cap` bytes (one more is read to see it is over).
fn read_body(mut r: reqwest::blocking::Response, cap: u64) -> Result<Vec<u8>, String> {
    if !r.status().is_success() {
        return Err(format!("the directory answered {}", r.status()));
    }
    let mut out = Vec::new();
    (&mut r).take(cap + 1).read_to_end(&mut out).map_err(|e| format!("the download broke off: {e}"))?;
    if out.len() as u64 > cap {
        return Err("a file is bigger than the collection says".into());
    }
    Ok(out)
}

/// The directory's collections, as the page shows them.
pub fn offered(base: &str) -> Result<serde_json::Value, String> {
    let r = client()?.get(format!("{}/api/collections", base.trim_end_matches('/'))).send().map_err(|e| format!("could not reach the directory: {e}"))?;
    serde_json::from_slice(&read_body(r, LIST_MAX)?).map_err(|_| "the directory's list could not be read".to_string())
}

/// Install the collection `hash` from the directory at `base`.
pub fn install(root: &Path, base: &str, hash: &str) -> Result<PackInfo, String> {
    if !packs::valid_hash(hash) {
        return Err("that is not a collection".into());
    }
    let c = client()?;
    let base = base.trim_end_matches('/').to_string();
    let get = |path: &str, cap: u64| -> Result<Vec<u8>, String> {
        let r = c.get(format!("{base}/api/packs/{hash}/files/{path}")).send().map_err(|e| format!("could not reach the directory: {e}"))?;
        read_body(r, cap)
    };
    packs::install_from(root, hash, &get)
}
