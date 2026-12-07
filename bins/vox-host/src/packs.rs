//! Content packs for hosted worlds (docs/design/content-packs.md, section e, step 5). Before a
//! world starts, each pack it requires that is not yet in its `--packs` folder is fetched from
//! the directory over localhost, by BLAKE3 (`GET <directory>/api/world/pack/<blake3>` with the
//! world secret), and unpacked there. A pack that fails a check stops that world from starting;
//! the other worlds carry on.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use vox_format::pack::ZIP_MAX;
use vox_server::Config;
use vox_server::required::{RequiredPack, required_of};

/// One unpack at a time into the `--packs` folder: two unpacks in one folder can remove each
/// other's staging folders (vox-format's `unpack_kind`).
static UNPACKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Make sure every pack `cfg`'s world requires is in its `--packs` folder, fetching the missing
/// ones. Ok when they all are; otherwise the reason the world can't start. It runs before each
/// start of a world (`Host::start` for a kept world, then `ensure`), so a failure here stops that
/// world only.
pub async fn ready(cfg: &Config) -> Result<(), String> {
    let for_db = cfg.clone();
    // reading the world's database is blocking work
    let required = tokio::task::spawn_blocking(move || required_of(&for_db)).await.map_err(|e| e.to_string())??;
    if required.is_empty() {
        return Ok(());
    }
    let Some(dir) = cfg.packs.clone() else {
        return Err(format!("it requires {} pack(s) but there is no --packs folder", required.len()));
    };
    for r in &required {
        // a folder with its pack.json is a pack already here; the world checks the rest at start
        if dir.join(&r.blake3).join("pack.json").is_file() {
            continue;
        }
        let (Some(url), Some(secret)) = (cfg.directory_url.as_deref(), cfg.world_secret.as_deref()) else {
            return Err(format!("pack `{}` ({}) is not in {}, and there is no --directory-url and VOX_WORLD_SECRET to fetch it", r.id, r.blake3, dir.display()));
        };
        let zip = fetch(url, secret, r).await?;
        unpack(zip, dir.clone(), r.clone()).await?;
    }
    Ok(())
}

/// The zip of pack `r` from the directory. Its answer is a zip of a pack the directory has
/// registered; anything else (no secret, not registered, too big, a redirect) is an error with its
/// reason. `url` is the address `--directory-url` gives; a trailing `/` is dropped so the request
/// path has no double slash (as the world's own reports do, vox-server lib.rs).
async fn fetch(url: &str, secret: &str, r: &RequiredPack) -> Result<Vec<u8>, String> {
    let fail = |why: String| format!("pack `{}` ({}): {why}", r.id, r.blake3);
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        // a redirect would send the secret to an address the operator did not name
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| fail(e.to_string()))?;
    let url = url.trim_end_matches('/');
    let mut got = http
        .get(format!("{url}/api/world/pack/{}", r.blake3))
        .bearer_auth(secret)
        .send()
        .await
        .map_err(|e| fail(format!("can't reach the directory: {e}")))?;
    let status = got.status();
    if !status.is_success() {
        return Err(fail(format!("the directory answered {status}")));
    }
    if got.content_length().is_some_and(|n| n > ZIP_MAX as u64) {
        return Err(fail(format!("the zip is over the {ZIP_MAX}-byte limit")));
    }
    // A chunked answer has no length to check up front, so the body is read as it arrives and
    // the read stops at the limit instead of buffering the rest.
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = got.chunk().await.map_err(|e| fail(format!("the download broke: {e}")))? {
        // bytes.len() never passes ZIP_MAX, so the subtraction cannot wrap
        if chunk.len() > ZIP_MAX - bytes.len() {
            return Err(fail(format!("the zip is over the {ZIP_MAX}-byte limit")));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Unpack `zip` into the `--packs` folder `dir`. The folder it makes must be named by the hash
/// asked for, or the directory sent another pack. That folder is then removed, so a wrong answer
/// leaves nothing behind; a folder that was already there is another pack's and is kept.
async fn unpack(zip: Vec<u8>, dir: PathBuf, r: RequiredPack) -> Result<(), String> {
    let _turn = UNPACKING.lock().await;
    let fail = |why: String| format!("pack `{}` ({}): {why}", r.id, r.blake3);
    let want = r.blake3.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let before = folder_names(&dir);
        let (name, folder) = vox_format::pack::unpack(&zip, &dir).map_err(|e| e.to_string())?;
        if name != want {
            if !before.contains(&name) {
                let _ = std::fs::remove_dir_all(&folder);
            }
            return Err(format!("the directory sent a pack that hashes to {name}"));
        }
        Ok(())
    })
    .await
    .map_err(|e| fail(e.to_string()))?
    .map_err(fail)?;
    tracing::info!("vox-host: unpacked pack `{}` ({})", r.id, r.blake3);
    Ok(())
}

/// The names of the entries in `dir`, so an unpack can tell a folder it made from one already there.
fn folder_names(dir: &Path) -> HashSet<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::{
        Router,
        extract::{Path as Param, State},
        http::{HeaderMap, StatusCode, header},
        response::{IntoResponse, Response},
        routing::get,
    };
    use zip::write::{SimpleFileOptions, ZipWriter};

    use super::*;
    use crate::{Host, Options, Spec, hosted_config};

    const BLOCKS: &str = include_str!("../../../data/blocks.json");
    const SECRET: &str = "s3cret";
    const MISSING: &str = "0000000000000000000000000000000000000000000000000000000000000000";

    /// A content pack of one block named `id`'s, as a zip, and the BLAKE3 of its `pack.json`.
    fn pack(id: &str) -> (Vec<u8>, String) {
        let blocks = serde_json::json!({ "blocks": [{ "name": "slate", "top": "slate" }] }).to_string();
        let manifest = serde_json::json!({
            "schema": 1, "id": id, "version": "1.0.0", "kind": "content", "name": "Test pack",
            "protocol": { "min": 1, "max": 99 },
            "files": [{ "path": "blocks.json", "sha256": vox_dist::sha256_hex(blocks.as_bytes()), "size": blocks.len() }],
        })
        .to_string();
        let hash = vox_dist::pack::pack_hash(manifest.as_bytes());
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in [("pack.json", manifest.as_bytes()), ("blocks.json", blocks.as_bytes())] {
            w.start_file(name, SimpleFileOptions::default()).unwrap();
            w.write_all(bytes).unwrap();
        }
        (w.finish().unwrap().into_inner(), hash)
    }

    /// A fresh folder for one test's packs.
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vox-host-packs-{}", std::process::id())).join(name);
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[derive(Clone)]
    struct Stub {
        zip: Arc<Vec<u8>>,
        hash: String,
        hits: Arc<AtomicUsize>,
    }

    /// `GET /api/world/pack/<blake3>` as the directory answers it: the secret is checked, and only
    /// the one pack is there.
    async fn serve(State(s): State<Stub>, h: HeaderMap, Param(hash): Param<String>) -> Response {
        s.hits.fetch_add(1, Ordering::SeqCst);
        if h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) != Some(format!("Bearer {SECRET}").as_str()) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        if hash != s.hash {
            return StatusCode::NOT_FOUND.into_response();
        }
        ([(header::CONTENT_TYPE, "application/zip")], s.zip.to_vec()).into_response()
    }

    /// A directory on localhost holding `zip` under `hash`: its URL, and how many requests it got.
    async fn directory(zip: Vec<u8>, hash: String) -> (String, Arc<AtomicUsize>) {
        let hits = Arc::new(AtomicUsize::new(0));
        let stub = Stub { zip: Arc::new(zip), hash, hits: hits.clone() };
        let app = Router::new().route("/api/world/pack/{blake3}", get(serve)).with_state(stub);
        (serve_app(app).await, hits)
    }

    /// Serve `app` on a free localhost port; its URL.
    async fn serve_app(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    /// A directory whose pack answer never ends and has no length: a chunked body of 1 MiB pieces.
    /// The fetch must stop at the limit, not read on.
    async fn endless_directory() -> String {
        let app = Router::new().route(
            "/api/world/pack/{blake3}",
            get(|| async {
                let body = futures_util::stream::repeat_with(|| Ok::<_, std::convert::Infallible>(vec![0u8; 1 << 20]));
                ([(header::CONTENT_TYPE, "application/zip")], axum::body::Body::from_stream(body)).into_response()
            }),
        );
        serve_app(app).await
    }

    /// A directory that answers every pack request with a redirect to `/elsewhere/<blake3>`, where
    /// the pack is. The hits are those on the redirect's target.
    async fn redirecting(zip: Vec<u8>, hash: String) -> (String, Arc<AtomicUsize>) {
        let hits = Arc::new(AtomicUsize::new(0));
        let stub = Stub { zip: Arc::new(zip), hash, hits: hits.clone() };
        let app = Router::new()
            .route(
                "/api/world/pack/{blake3}",
                get(|Param(h): Param<String>| async move {
                    ([(header::LOCATION, format!("/elsewhere/{h}"))], StatusCode::FOUND).into_response()
                }),
            )
            .route("/elsewhere/{blake3}", get(serve))
            .with_state(stub);
        (serve_app(app).await, hits)
    }

    fn base(name: &str) -> Config {
        let mut cfg = hosted_config(":memory:", vox_core::palette_names(BLOCKS).unwrap(), BLOCKS, &["vox-host".to_string()], "127.0.0.1:7790").unwrap();
        cfg.name = name.into();
        cfg
    }

    /// A world that requires pack `hash` of `id`, with the packs folder `dir` and a directory at
    /// `url` that it asks with `secret`.
    fn packed(dir: &Path, url: &str, secret: &str, id: &str, hash: &str) -> Config {
        let mut cfg = base("packed");
        let level = serde_json::json!({
            "world": { "packs": [{ "id": id, "blake3": hash }] },
            "boxes": [{ "block": "stone", "from": [-2, -1, -2], "to": [2, -1, 2]}],
        });
        cfg.seed = Some(level.to_string());
        cfg.packs = Some(dir.to_path_buf());
        cfg.directory_url = Some(url.into());
        cfg.world_secret = Some(secret.into());
        cfg
    }

    fn keep(id: &str, cfg: Config) -> Spec {
        Spec { id: id.into(), aliases: vec![], cfg, keep: true }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_missing_pack_is_fetched_and_the_world_starts() {
        let (zip, hash) = pack("cave-stone");
        let (url, hits) = directory(zip, hash.clone()).await;
        let dir = scratch("fetched");
        let host = Host::start(vec![keep("packed", packed(&dir, &url, SECRET, "cave-stone", &hash))], Options::default()).await.unwrap();
        assert_eq!(host.running().await, vec!["packed".to_string()]);
        assert_eq!(hits.load(Ordering::SeqCst), 1, "one fetch");
        assert!(dir.join(&hash).join("pack.json").is_file(), "unpacked by its hash");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pack_already_in_the_folder_is_not_fetched() {
        let (zip, hash) = pack("cave-stone");
        let dir = scratch("present");
        vox_format::pack::unpack(&zip, &dir).unwrap();
        let (url, hits) = directory(zip, hash.clone()).await;
        let host = Host::start(vec![keep("packed", packed(&dir, &url, SECRET, "cave-stone", &hash))], Options::default()).await.unwrap();
        assert_eq!(host.running().await, vec!["packed".to_string()]);
        assert_eq!(hits.load(Ordering::SeqCst), 0, "no fetch");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pack_the_directory_refuses_leaves_its_world_stopped_and_the_others_running() {
        let (zip, hash) = pack("cave-stone");
        let (url, _hits) = directory(zip, hash.clone()).await;
        let dir = scratch("refused");
        let plain = keep("plain", base("plain"));
        let wrong_secret = keep("packed", packed(&dir, &url, "wrong", "cave-stone", &hash));
        let host = Host::start(vec![plain, wrong_secret], Options::default()).await.unwrap();
        assert_eq!(host.running().await, vec!["plain".to_string()], "the other world runs");
        let why = match host.world("packed").unwrap().ensure().await {
            Ok(_) => panic!("a refused pack must not start its world"),
            Err(why) => why,
        };
        assert!(why.contains("401") && why.contains("cave-stone"), "{why}");
        assert!(!dir.join(&hash).exists(), "nothing unpacked");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pack_the_directory_does_not_have_is_a_404() {
        let (zip, hash) = pack("cave-stone");
        let (url, _hits) = directory(zip, hash).await;
        let dir = scratch("missing");
        let host = Host::start(vec![keep("packed", packed(&dir, &url, SECRET, "cave-stone", MISSING))], Options::default()).await.unwrap();
        assert!(host.running().await.is_empty());
        let why = match host.world("packed").unwrap().ensure().await {
            Ok(_) => panic!("a missing pack must not start its world"),
            Err(why) => why,
        };
        assert!(why.contains("404"), "{why}");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_directory_url_with_a_trailing_slash_is_asked_at_the_same_path() {
        let (zip, hash) = pack("cave-stone");
        let (url, hits) = directory(zip, hash.clone()).await;
        let dir = scratch("slash");
        let host = Host::start(vec![keep("packed", packed(&dir, &format!("{url}/"), SECRET, "cave-stone", &hash))], Options::default()).await.unwrap();
        assert_eq!(host.running().await, vec!["packed".to_string()]);
        assert_eq!(hits.load(Ordering::SeqCst), 1, "one fetch, at the path without a double slash");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_redirect_from_the_directory_is_refused_and_not_followed() {
        let (zip, hash) = pack("cave-stone");
        let (url, elsewhere) = redirecting(zip, hash.clone()).await;
        let dir = scratch("redirect");
        let host = Host::start(vec![keep("packed", packed(&dir, &url, SECRET, "cave-stone", &hash))], Options::default()).await.unwrap();
        assert!(host.running().await.is_empty());
        let why = match host.world("packed").unwrap().ensure().await {
            Ok(_) => panic!("a redirected pack must not start its world"),
            Err(why) => why,
        };
        assert!(why.contains("302"), "{why}");
        assert_eq!(elsewhere.load(Ordering::SeqCst), 0, "the redirect was not followed");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_chunked_answer_over_the_limit_is_stopped_while_it_streams() {
        let url = endless_directory().await;
        let dir = scratch("endless");
        let host = Host::start(vec![keep("packed", packed(&dir, &url, SECRET, "cave-stone", MISSING))], Options::default()).await.unwrap();
        assert!(host.running().await.is_empty());
        let why = match host.world("packed").unwrap().ensure().await {
            Ok(_) => panic!("an oversized pack must not start its world"),
            Err(why) => why,
        };
        // the limit's message, not a timeout: the read stopped once it passed the limit
        assert!(why.contains("limit"), "{why}");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pack_of_another_hash_is_refused_and_its_folder_removed() {
        let (_, hash_a) = pack("cave-stone");
        let (zip_b, hash_b) = pack("other-stone");
        assert_ne!(hash_a, hash_b);
        // the directory answers the request for A with B
        let (url, _hits) = directory(zip_b, hash_a.clone()).await;
        let dir = scratch("wrong");
        let host = Host::start(vec![keep("packed", packed(&dir, &url, SECRET, "cave-stone", &hash_a))], Options::default()).await.unwrap();
        assert!(host.running().await.is_empty());
        let why = match host.world("packed").unwrap().ensure().await {
            Ok(_) => panic!("a wrong pack must not start its world"),
            Err(why) => why,
        };
        assert!(why.contains(&hash_b), "{why}");
        assert!(!dir.join(&hash_b).exists(), "the wrong pack's folder is removed");
        assert!(!dir.join(&hash_a).exists(), "nothing under the asked-for hash");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_wrong_pack_already_in_the_folder_is_kept() {
        let (_, hash_a) = pack("cave-stone");
        let (zip_b, hash_b) = pack("other-stone");
        let dir = scratch("wrong-kept");
        vox_format::pack::unpack(&zip_b, &dir).unwrap();
        let (url, _hits) = directory(zip_b, hash_a.clone()).await;
        let host = Host::start(vec![keep("packed", packed(&dir, &url, SECRET, "cave-stone", &hash_a))], Options::default()).await.unwrap();
        assert!(host.running().await.is_empty());
        let why = match host.world("packed").unwrap().ensure().await {
            Ok(_) => panic!("a wrong pack must not start its world"),
            Err(why) => why,
        };
        assert!(why.contains(&hash_b), "{why}");
        assert!(dir.join(&hash_b).join("pack.json").is_file(), "another pack's folder is not removed");
        host.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
