//! The support bundle tools: a person's own AI lists the bundles they sent while signed in, reads
//! one analysed (or one of its files), and deletes one.
//!
//! The bytes are not here and not in the directory but in the Worker's private bucket, so each
//! read or delete goes in two steps: the directory (with the token, which it checks, and its
//! scope) hands this server a one-use grant for one bundle and one action
//! (`/api/oauth/reads/support_get`, `support_delete`), and this server trades the grant for the
//! bytes, or the delete, at the Worker (`GET` or `DELETE /api/support/<id>` with `x-support-grant`).
//! The token itself never goes to the Worker. A bundle is read back with `vox_support::bundle::read`
//! (its caps, names and unpacked limit), so an odd zip is refused, not unpacked.

use serde_json::{Map, Value, json};
use vox_support::bundle;

use crate::Mcp;
use crate::tools::{Fail, read};

/// The most one bundle's answer reads from the Worker: the bundle's own cap and a little more.
const BYTES_MOST: usize = bundle::MAX_FILE + 1024;
/// How many log lines of each log the analysis shows.
const LOG_LINES: usize = 120;
/// The most of one file `file` returns, bytes (from its end).
const FILE_MOST: usize = 64 * 1024;
/// The most the capture is shown whole.
const CAPTURE_MOST: usize = 16 * 1024;

/// Whether `s` is an id the directory makes: `S-` and eight Crockford base32 characters.
pub(crate) fn id_ok(s: &str) -> bool {
    const ALPHABET: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    s.len() == 10 && s.starts_with("S-") && s[2..].chars().all(|c| ALPHABET.contains(c))
}

/// The tool's `id`, checked.
fn id_of(args: &Map<String, Value>) -> Result<String, Fail> {
    match args.get("id").and_then(Value::as_str) {
        Some(id) if id_ok(id) => Ok(id.to_string()),
        _ => Err(Fail::Arguments("id is a support bundle id, like S-ABCD1234 (my_support_bundles lists them)".into())),
    }
}

/// The directory's one-use grant for `what` (`support_get` or `support_delete`) on bundle `id`.
async fn grant(m: &Mcp, what: &str, token: &str, id: &str) -> Result<String, Fail> {
    let said = read(m, what, token, vec![("id", id.to_string())]).await?;
    said["grant"].as_str().map(String::from).ok_or_else(|| Fail::Said("vox.directory gave no grant".into()))
}

/// `my_support_bundles`: the person's bundles, newest first.
pub(crate) async fn list(m: &Mcp, token: &str) -> Result<Value, Fail> {
    read(m, "support_list", token, vec![]).await
}

/// `delete_support_bundle`: removes one of the person's bundles and its bytes.
pub(crate) async fn delete(m: &Mcp, token: &str, args: &Map<String, Value>) -> Result<Value, Fail> {
    let id = id_of(args)?;
    let g = grant(m, "support_delete", token, &id).await?;
    let r = m.0.http.delete(format!("{}/api/support/{id}", m.bundles())).header("x-support-grant", g).send().await.map_err(unreachable)?;
    match r.status().as_u16() {
        200 => Ok(json!({ "deleted": id })),
        404 => Err(Fail::Said("that bundle is already gone".into())),
        s => Err(Fail::Said(format!("the bundle store answered {s}; try again shortly"))),
    }
}

fn unreachable(e: reqwest::Error) -> Fail {
    tracing::warn!("can't reach the bundle store: {}", e.without_url());
    Fail::Said("the bundle store can't be reached just now; try again shortly".into())
}

/// `support_bundle`: one bundle of the person's, analysed; or with `file`, one of its files' text.
pub(crate) async fn get(m: &Mcp, token: &str, args: &Map<String, Value>) -> Result<Value, Fail> {
    let id = id_of(args)?;
    let file = match args.get("file") {
        None => None,
        Some(f) => match f.as_str().filter(|f| bundle::allowed_name(f)) {
            Some(f) => Some(f.to_string()),
            None => return Err(Fail::Arguments("file is one of the bundle's files: manifest.json, summary.txt, log.txt, log.prev.txt, perf.json, capture.json, journal.jsonl, crash/<n>.json".into())),
        },
    };
    let g = grant(m, "support_get", token, &id).await?;
    let r = m.0.http.get(format!("{}/api/support/{id}", m.bundles())).header("x-support-grant", g).send().await.map_err(unreachable)?;
    match r.status().as_u16() {
        200 => {}
        404 => return Err(Fail::Said("that bundle is gone (bundles are kept 30 days, and only so many)".into())),
        s => return Err(Fail::Said(format!("the bundle store answered {s}; try again shortly"))),
    }
    if r.content_length().is_some_and(|n| n as usize > BYTES_MOST) {
        return Err(Fail::Said("that bundle is larger than a bundle can be".into()));
    }
    let bytes = r.bytes().await.map_err(|_| Fail::Said("the bundle's bytes were cut off; try again".into()))?;
    if bytes.len() > BYTES_MOST {
        return Err(Fail::Said("that bundle is larger than a bundle can be".into()));
    }
    let b = bundle::read(&bytes).map_err(|e| Fail::Said(format!("that bundle does not read back: {e}")))?;
    match file {
        Some(name) => match b.get(&name) {
            Some(data) => {
                let text = String::from_utf8_lossy(data);
                Ok(json!({ "id": id, "file": name, "text": bundle::tail_text(&text, FILE_MOST) }))
            }
            None => Err(Fail::Said(format!("this bundle has no {name}"))),
        },
        None => Ok(analyse(&id, &b)),
    }
}

/// What a person debugging wants first: the build and machine, how it ended, the crash, the
/// slowest and typical frames, the end of the logs, and the list of the files to ask for.
pub(crate) fn analyse(id: &str, b: &bundle::Bundle) -> Value {
    let json_of = |name: &str| b.get(name).and_then(|d| serde_json::from_slice::<Value>(d).ok());
    let text_of = |name: &str| b.get(name).map(|d| String::from_utf8_lossy(d).into_owned());
    let mut crashes: Vec<(&String, Value)> = b.entries.iter().filter(|(n, _)| n.starts_with("crash/")).filter_map(|(n, d)| Some((n, serde_json::from_slice(d).ok()?))).collect();
    crashes.sort_by(|a, b| a.0.cmp(b.0));
    let tail = |name: &str| text_of(name).map(|t| bundle::last_lines(&t, LOG_LINES).join("\n"));
    let capture = b.get(bundle::CAPTURE).map(|d| {
        if d.len() <= CAPTURE_MOST { serde_json::from_slice::<Value>(d).unwrap_or(Value::Null) } else { json!({ "note": "large: ask for file capture.json", "bytes": d.len() }) }
    });
    json!({
        "id": id,
        "manifest": json_of(bundle::MANIFEST),
        "summary": text_of(bundle::SUMMARY),
        "crashes": crashes.into_iter().map(|(n, v)| json!({ "file": n, "record": v })).collect::<Vec<_>>(),
        "frames": json_of(bundle::PERF).map(|p| frames(&p)),
        "capture": capture,
        "journal": b.get(bundle::JOURNAL).map(journal),
        "log_tail": tail(bundle::LOG),
        "log_prev_tail": tail(bundle::LOG_PREV),
        "files": b.entries.iter().map(|(n, d)| json!({ "name": n, "bytes": d.len() })).collect::<Vec<_>>(),
    })
}

/// Frame times from the session record: seconds kept, the typical and the worst frame, and the
/// worst seconds with when they were and what the world was doing (its events).
fn frames(perf: &Value) -> Value {
    let seconds = perf["seconds"].as_array().cloned().unwrap_or_default();
    let mut meds: Vec<f64> = seconds.iter().filter(|s| s["frames"].as_u64().unwrap_or(0) > 0).filter_map(|s| s["frame_ms_med"].as_f64()).collect();
    meds.sort_by(|a, b| a.total_cmp(b));
    let mut worst: Vec<(usize, f64)> = seconds.iter().enumerate().filter_map(|(i, s)| Some((i, s["frame_ms_max"].as_f64()?))).collect();
    worst.sort_by(|a, b| b.1.total_cmp(&a.1));
    let pick = |q: f64| meds.get(((meds.len() as f64 - 1.0) * q).round() as usize).copied();
    json!({
        "seconds": seconds.len(),
        "machine": perf["machine"],
        "median_frame_ms": pick(0.5),
        "p95_of_median_frame_ms": pick(0.95),
        "worst_frames": worst.iter().take(5).map(|(i, ms)| json!({ "second": i, "max_ms": ms, "detail": seconds[*i] })).collect::<Vec<_>>(),
        "events": perf["events"].as_array().map(|e| e.iter().take(40).cloned().collect::<Vec<_>>()),
    })
}

/// The journal in one line: how many records, and its first (the header with the run's meta).
fn journal(data: &[u8]) -> Value {
    let text = String::from_utf8_lossy(data);
    let mut lines = text.lines();
    let first = lines.next().and_then(|l| serde_json::from_str::<Value>(l).ok());
    json!({ "records": 1 + lines.count(), "bytes": data.len(), "first": first, "note": "ask for file journal.jsonl for the frames, passes and spans" })
}
