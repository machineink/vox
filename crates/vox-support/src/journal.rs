//! The performance journal: the work of a capture window, a line of JSON each (JSONL), for a
//! support bundle (`journal.jsonl`). `capture.json` ([`crate::capture`]) says how slow a run was;
//! the journal says where the time went: the spans of Bevy's systems, schedules and render stages
//! (from `tracing`), the GPU time of each render pass, and what the far rings and the mesher were
//! doing, a frame at a time.
//!
//! The client feeds a [`Collector`] from its tracing layer and its frame system; this module has no
//! clock and no engine, so it builds for wasm32 and is tested alone. The size is bounded however
//! many spans arrive: every frame keeps one line holding its [`TOP_SPANS`] costliest span names
//! (the sum of each name's time, its count and its longest), the [`SLOW_KEEP`] slowest frames also
//! keep a tree of their longer spans in start order, and the file stops taking frame lines at
//! [`FRAME_BUDGET`] bytes (an `end` line says so). `tools/dev/journal_summary.py` reads it.
//!
//! Records (`k` is the kind):
//! - `meta`: the run (`schema`, the device, the profile and level, the world).
//! - `frame`: `n` frame number, `t` seconds, `ms`, `gpu`, the far and mesh counters, `p` the render
//!   passes' times `[[path, ms], ..]`, `s` the costliest spans `[[name, us, count, max_us], ..]`.
//! - `sample`: once a second, `t` seconds and `g` an object of gauges (CPU, memory, GPU busy and
//!   clocks and temperatures, power, counts; a gauge the machine cannot read is left out).
//! - `event`: something that happened (`n` frame, `what`, `detail`).
//! - `slow`: a slow frame's `tree` `[[thread, name, start_us, dur_us], ..]`, `n` and `ms`.
//! - `system`: once, near the start: the machine and its software (`os`, `cpu`, `memory`, `gpu`,
//!   `display`, `power`, `versions`, `env`, `locale`), scrubbed of names and addresses.
//! - `memory`: at the start, the middle and the end of the window, `at` (`start`, `mid`, `end`) and
//!   `t`: the process (`rss_mb`, `hwm_mb`), the game's heap (`heap_mb`, `heap_peak_mb`, `allocs`,
//!   `frees`), the assets (`meshes`, `images`, with counts and bytes, `by_format`) and the GPU's
//!   allocator (`gpu_allocated_mb`, `gpu_reserved_mb`) where the backend reports it.
//! - `textures`: at the end, the largest images and meshes, `[[name, w, h, layers, format, mips, bytes], ..]`.
//! - `allocator`: at the end, the GPU allocator's blocks and its largest allocations by name.
//! - `end`: `frames`, `spans`, `truncated`.

use crate::capture::Frame;
use crate::scrub::{Homes, scrub};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The entry's schema number, in the `meta` line.
pub const SCHEMA: u32 = 1;
/// The most bytes a journal may be when read back, unpacked: 4 MiB.
pub const JOURNAL_CAP: usize = 4 * 1024 * 1024;
/// The most bytes of frame lines: the rest of the cap is for the slow frames' trees and the events.
pub const FRAME_BUDGET: usize = 3_000_000;
/// The costliest span names a frame's line keeps.
pub const TOP_SPANS: usize = 16;
/// The slowest frames that keep a tree of their spans.
pub const SLOW_KEEP: usize = 24;
/// The most spans of one slow frame's tree.
pub const TREE_CAP: usize = 300;
/// A span shorter than this (microseconds) is in its frame's sums but not in a slow frame's tree.
pub const TREE_MIN_US: u64 = 100;
/// The most spans one frame remembers for a tree; later ones are only summed.
const FRAME_SPANS_CAP: usize = 6_000;
/// The most distinct span names one frame sums.
const NAMES_CAP: usize = 3_000;
/// The most sample lines: a ten-minute run at one a second, and a little over.
pub const SAMPLES_CAP: usize = 700;
/// The most event lines, and the longest text of a name, a detail and a span name.
pub const EVENTS_CAP: usize = 200;
const TEXT_CAP: usize = 160;
/// The most render passes a frame line keeps.
pub const PASSES_CAP: usize = 16;
/// The most one `system`, `memory`, `textures` or `allocator` line may be (bytes), and how many of
/// them a journal keeps.
pub const RECORD_CAP: usize = 48 * 1024;
pub const RECORDS_MAX: usize = 12;
/// The kinds [`Collector::record`] writes.
pub const RECORD_KINDS: [&str; 4] = ["system", "memory", "textures", "allocator"];

/// One span: where it ran, what it was, when it began (microseconds from the window's start) and
/// how long its running took.
#[derive(Clone, Debug, PartialEq)]
struct Span {
    thread: u32,
    name: String,
    start_us: u64,
    dur_us: u64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Sum {
    us: u64,
    n: u32,
    max: u64,
}

struct Slow {
    n: u32,
    ms: f32,
    tree: Vec<Span>,
}

/// Collects a window's spans and frames into the journal's lines.
pub struct Collector {
    lines: Vec<String>,
    bytes: usize,
    sums: HashMap<String, Sum>,
    spans: Vec<Span>,
    slow: Vec<Slow>,
    events: usize,
    samples: usize,
    records: usize,
    frames: u32,
    span_count: u64,
    truncated: bool,
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// A number of milliseconds to three places, as the number JSON prints it with the fewest digits.
fn r3(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
}

fn line(v: &Value) -> String {
    v.to_string()
}

impl Collector {
    /// A collector whose first line is `meta` (an object; its `k` and `schema` are set here).
    pub fn new(mut meta: Value) -> Collector {
        if let Some(o) = meta.as_object_mut() {
            o.insert("k".into(), "meta".into());
            o.insert("schema".into(), SCHEMA.into());
        }
        let first = line(&meta);
        Collector { bytes: first.len() + 1, lines: vec![first], sums: HashMap::new(), spans: Vec::new(), slow: Vec::new(), events: 0, samples: 0, records: 0, frames: 0, span_count: 0, truncated: false }
    }

    /// Replaces the `meta` line (the device is known when a run ends, not when it starts).
    pub fn set_meta(&mut self, mut meta: Value) {
        if let Some(o) = meta.as_object_mut() {
            o.insert("k".into(), "meta".into());
            o.insert("schema".into(), SCHEMA.into());
        }
        let text = line(&meta);
        self.bytes = self.bytes - self.lines[0].len() + text.len();
        self.lines[0] = text;
    }

    /// A span that ran on `thread` (a small number the caller gives each thread) from `start_us` for
    /// `dur_us`. It is summed into the frame being collected and, within the caps, kept for a tree.
    pub fn span(&mut self, thread: u32, name: &str, start_us: u64, dur_us: u64) {
        self.span_count += 1;
        if let Some(s) = self.sums.get_mut(name) {
            s.us += dur_us;
            s.n += 1;
            s.max = s.max.max(dur_us);
        } else if self.sums.len() < NAMES_CAP {
            self.sums.insert(cut(name, TEXT_CAP), Sum { us: dur_us, n: 1, max: dur_us });
        }
        if dur_us >= TREE_MIN_US && self.spans.len() < FRAME_SPANS_CAP {
            self.spans.push(Span { thread, name: cut(name, TEXT_CAP), start_us, dur_us });
        }
    }

    /// The gauges at `t` seconds into the window: `(name, value)`. Not-finite values are left out.
    pub fn sample(&mut self, t: f64, gauges: &[(String, f64)]) {
        if self.samples >= SAMPLES_CAP {
            return;
        }
        let g: serde_json::Map<String, Value> = gauges.iter().filter(|(_, v)| v.is_finite()).take(80).map(|(k, v)| (cut(k, 40), json!((v * 1000.0).round() / 1000.0))).collect();
        if g.is_empty() {
            return;
        }
        self.samples += 1;
        let text = line(&json!({"k": "sample", "t": r3(t as f32), "g": g}));
        self.bytes += text.len() + 1;
        self.lines.push(text);
    }

    /// A record of `kind` (one of [`RECORD_KINDS`]): `body`'s fields on a line of their own. Dropped
    /// when the kind is unknown, the body is not an object, too many are kept or it is over
    /// [`RECORD_CAP`] bytes (the caller cuts its lists first; this is the last guard).
    pub fn record(&mut self, kind: &str, body: Value) {
        let Value::Object(mut o) = body else { return };
        if !RECORD_KINDS.contains(&kind) || self.records >= RECORDS_MAX {
            return;
        }
        o.insert("k".into(), kind.into());
        let text = line(&Value::Object(o));
        if text.len() > RECORD_CAP {
            return;
        }
        self.records += 1;
        self.bytes += text.len() + 1;
        self.lines.push(text);
    }

    /// Something that happened this frame (the far rings replanned, auto quality stepped down).
    pub fn event(&mut self, frame: u32, what: &str, detail: &str) {
        if self.events >= EVENTS_CAP {
            return;
        }
        self.events += 1;
        let text = line(&json!({"k": "event", "n": frame, "what": cut(what, 40), "detail": cut(detail, TEXT_CAP)}));
        self.bytes += text.len() + 1;
        self.lines.push(text);
    }

    /// The end of frame `n`: writes its line from what the spans summed to, and keeps its tree when
    /// it is one of the slowest. `passes` are the render passes' times, `[path, ms]`.
    pub fn end_frame(&mut self, n: u32, f: &Frame, passes: &[(String, f32)]) {
        self.frames += 1;
        let mut top: Vec<(&String, &Sum)> = self.sums.iter().collect();
        top.sort_by(|a, b| b.1.us.cmp(&a.1.us).then_with(|| a.0.cmp(b.0)));
        let s: Vec<Value> = top.iter().take(TOP_SPANS).map(|(name, s)| json!([name, s.us, s.n, s.max])).collect();
        let mut p: Vec<&(String, f32)> = passes.iter().filter(|(_, ms)| ms.is_finite()).collect();
        p.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let p: Vec<Value> = p.iter().take(PASSES_CAP).map(|(path, ms)| json!([cut(path, TEXT_CAP), r3(*ms)])).collect();
        let mut o = serde_json::Map::new();
        o.insert("k".into(), "frame".into());
        o.insert("n".into(), n.into());
        o.insert("t".into(), r3(f.t as f32).into());
        o.insert("ms".into(), r3(f.ms).into());
        if let Some(g) = f.gpu_ms {
            o.insert("gpu".into(), r3(g).into());
        }
        // the counters are left out when they are zero: most frames have no far or mesh work
        for (key, v) in [("far_ms", f.far_ms), ("mesh_ms", f.mesh_ms)] {
            if v > 0.0 {
                o.insert(key.into(), r3(v).into());
            }
        }
        for (key, v) in [("far_meshed", f.far_meshed), ("far_backlog", f.far_backlog), ("far_stale", f.far_stale), ("far_missing", f.far_missing), ("mesh_backlog", f.mesh_backlog), ("chunks_in", f.chunks_in), ("rss_mb", f.rss_mb)] {
            if v > 0 {
                o.insert(key.into(), v.into());
            }
        }
        if f.bytes_in > 0 {
            o.insert("bytes_in".into(), f.bytes_in.into());
        }
        o.insert("p".into(), p.into());
        o.insert("s".into(), s.into());
        let text = line(&Value::Object(o));
        if self.bytes + text.len() < FRAME_BUDGET {
            self.bytes += text.len() + 1;
            self.lines.push(text);
        } else {
            self.truncated = true;
        }
        // the slowest frames keep their trees (a frame slower than the least of them replaces it)
        let slower = self.slow.len() < SLOW_KEEP || self.slow.iter().any(|s| s.ms < f.ms);
        if slower && f.ms.is_finite() {
            let mut tree = std::mem::take(&mut self.spans);
            tree.sort_by_key(|s| (s.start_us, s.thread));
            tree.truncate(TREE_CAP);
            self.slow.push(Slow { n, ms: f.ms, tree });
            self.slow.sort_by(|a, b| b.ms.total_cmp(&a.ms));
            self.slow.truncate(SLOW_KEEP);
        }
        self.sums.clear();
        self.spans.clear();
    }

    /// The journal: the lines so far, the slow frames' trees (slowest first) and the `end` line.
    pub fn finish(self) -> String {
        let mut out = String::with_capacity(self.bytes + 64 * 1024);
        for l in &self.lines {
            out.push_str(l);
            out.push('\n');
        }
        for s in &self.slow {
            let tree: Vec<Value> = s.tree.iter().map(|t| json!([t.thread, t.name, t.start_us, t.dur_us])).collect();
            out.push_str(&line(&json!({"k": "slow", "n": s.n, "ms": s.ms, "tree": tree})));
            out.push('\n');
        }
        out.push_str(&line(&json!({"k": "end", "frames": self.frames, "spans": self.span_count, "truncated": self.truncated})));
        out.push('\n');
        out
    }
}

/// Why a journal is not taken into a bundle.
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    TooBig(usize),
    /// the line (from 1) that is not a JSON object with a `k`
    BadLine(usize),
    NoMeta,
}

/// Checks a journal and scrubs it: within [`JOURNAL_CAP`], every line a JSON object with a `k`
/// naming one of the kinds, and the first line `meta` with this schema. The text is scrubbed whole
/// (folders and tokens), which keeps each line valid JSON because the scrubber only replaces runs of
/// text that have no quote in them; the result is checked again.
pub fn clean(text: &str, homes: &Homes) -> Result<String, Problem> {
    if text.len() > JOURNAL_CAP {
        return Err(Problem::TooBig(text.len()));
    }
    let out = scrub(text, homes);
    check(&out)?;
    Ok(out)
}

/// The checks of [`clean`] on text that is already scrubbed.
pub fn check(text: &str) -> Result<(), Problem> {
    if text.len() > JOURNAL_CAP {
        return Err(Problem::TooBig(text.len()));
    }
    for (i, l) in text.lines().enumerate() {
        let Ok(Value::Object(o)) = serde_json::from_str::<Value>(l) else { return Err(Problem::BadLine(i + 1)) };
        let kind = o.get("k").and_then(Value::as_str).unwrap_or("");
        if !matches!(kind, "meta" | "frame" | "sample" | "event" | "slow" | "end" | "system" | "memory" | "textures" | "allocator") {
            return Err(Problem::BadLine(i + 1));
        }
        if i == 0 && (kind != "meta" || o.get("schema").and_then(Value::as_u64) != Some(SCHEMA as u64)) {
            return Err(Problem::NoMeta);
        }
    }
    if text.is_empty() { Err(Problem::NoMeta) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ms: f32) -> Frame {
        Frame { t: 1.0, ms, gpu_ms: Some(3.0), ..Frame::default() }
    }

    fn parse(text: &str) -> Vec<Value> {
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn a_frame_keeps_its_costliest_names_summed() {
        let mut c = Collector::new(json!({"profile": "deck"}));
        c.span(1, "a", 0, 400);
        c.span(2, "a", 100, 600);
        c.span(1, "b", 50, 300);
        c.end_frame(7, &frame(20.0), &[("render/main_pass/elapsed_gpu".into(), 2.5), ("render/shadow/elapsed_gpu".into(), 0.5)]);
        let rows = parse(&c.finish());
        assert_eq!(rows[0]["k"], "meta");
        assert_eq!(rows[0]["schema"], SCHEMA);
        let f = &rows[1];
        assert_eq!((f["k"].as_str(), f["n"].as_u64()), (Some("frame"), Some(7)));
        assert_eq!(f["s"][0], json!(["a", 1000, 2, 600]), "{f}");
        assert_eq!(f["s"][1][0], "b");
        assert_eq!(f["p"][0][0], "render/main_pass/elapsed_gpu", "the costliest pass first");
        assert_eq!(rows.last().unwrap()["k"], "end");
    }

    #[test]
    fn samples_keep_finite_gauges_and_are_capped() {
        let mut c = Collector::new(json!({}));
        c.sample(1.0, &[("cpu".into(), 12.34567), ("gpu_temp_c".into(), f64::NAN), ("ram_mb".into(), 800.0)]);
        c.sample(2.0, &[("x".into(), f64::INFINITY)]);
        for i in 0..SAMPLES_CAP + 20 {
            c.sample(i as f64, &[("cpu".into(), 1.0)]);
        }
        let rows = parse(&c.finish());
        let samples: Vec<&Value> = rows.iter().filter(|r| r["k"] == "sample").collect();
        assert_eq!(samples.len(), SAMPLES_CAP, "a sample with no finite gauge is not kept, and the rest are capped");
        assert_eq!(samples[0]["g"], json!({"cpu": 12.346, "ram_mb": 800.0}));
    }

    #[test]
    fn records_are_kept_by_kind_and_capped() {
        let mut c = Collector::new(json!({}));
        c.record("system", json!({"os": "SteamOS"}));
        c.record("nonsense", json!({"a": 1}));
        c.record("memory", json!([1, 2]));
        c.record("textures", json!({"big": "x".repeat(RECORD_CAP)}));
        for _ in 0..RECORDS_MAX + 3 {
            c.record("memory", json!({"at": "mid"}));
        }
        let text = c.finish();
        assert_eq!(check(&text), Ok(()));
        let rows = parse(&text);
        assert_eq!(rows[1]["k"], "system");
        assert_eq!(rows.iter().filter(|r| r["k"] == "memory").count(), RECORDS_MAX - 1);
        assert!(rows.iter().all(|r| r["k"] != "textures" && r["k"] != "nonsense"));
    }

    #[test]
    fn the_meta_line_can_be_replaced_when_the_run_ends() {
        let mut c = Collector::new(json!({"started_by": "auto"}));
        c.set_meta(json!({"started_by": "auto", "device": {"profile": "deck"}}));
        let rows = parse(&c.finish());
        assert_eq!(rows[0]["device"]["profile"], "deck");
        assert_eq!((rows[0]["k"].as_str(), rows[0]["schema"].as_u64()), (Some("meta"), Some(1)));
    }

    #[test]
    fn only_the_slowest_frames_keep_a_tree() {
        let mut c = Collector::new(json!({}));
        for n in 0..(SLOW_KEEP as u32 + 10) {
            c.span(0, "sys", 10, 500);
            // frame n takes n + 1 ms, so the slowest are the last ones
            c.end_frame(n, &frame(n as f32 + 1.0), &[]);
        }
        let rows = parse(&c.finish());
        let slow: Vec<&Value> = rows.iter().filter(|r| r["k"] == "slow").collect();
        assert_eq!(slow.len(), SLOW_KEEP);
        assert_eq!(slow[0]["n"], SLOW_KEEP as u64 + 9, "slowest first");
        assert_eq!(slow[0]["tree"][0], json!([0, "sys", 10, 500]));
        assert!(slow.iter().all(|s| s["ms"].as_f64().unwrap() >= 11.0));
    }

    #[test]
    fn a_long_run_stops_at_its_budget_and_says_so() {
        let mut c = Collector::new(json!({}));
        for n in 0..60_000u32 {
            for i in 0..TOP_SPANS as u64 + 4 {
                c.span(0, &format!("some_system_with_a_long_name_{i}"), i, 120 + i);
            }
            c.end_frame(n, &frame(16.0), &[("render/a/elapsed_gpu".into(), 1.0)]);
        }
        let text = c.finish();
        assert!(text.len() <= JOURNAL_CAP, "{}", text.len());
        let rows = parse(&text);
        assert_eq!(rows.last().unwrap()["truncated"], true);
        assert_eq!(rows.last().unwrap()["frames"], 60_000);
        assert_eq!(check(&text), Ok(()));
    }

    #[test]
    fn events_are_capped_and_a_name_is_cut() {
        let mut c = Collector::new(json!({}));
        for i in 0..EVENTS_CAP + 50 {
            c.event(i as u32, "replan", &"x".repeat(1000));
        }
        c.span(0, &"n".repeat(1000), 0, 500);
        c.end_frame(0, &frame(1.0), &[]);
        let rows = parse(&c.finish());
        assert_eq!(rows.iter().filter(|r| r["k"] == "event").count(), EVENTS_CAP);
        assert!(rows.iter().filter(|r| r["k"] == "event").all(|r| r["detail"].as_str().unwrap().len() == TEXT_CAP));
        let frame_line = rows.iter().find(|r| r["k"] == "frame").unwrap();
        assert_eq!(frame_line["s"][0][0].as_str().unwrap().len(), TEXT_CAP);
    }

    #[test]
    fn a_journal_is_checked_before_it_goes_in_a_bundle() {
        let mut c = Collector::new(json!({}));
        c.end_frame(0, &frame(1.0), &[]);
        let good = c.finish();
        assert_eq!(clean(&good, &Homes::default()).as_deref(), Ok(good.as_str()));
        assert_eq!(check(""), Err(Problem::NoMeta));
        assert_eq!(check("{\"k\":\"frame\"}\n"), Err(Problem::NoMeta));
        assert_eq!(check(&format!("{}\nnot json\n", good.lines().next().unwrap())), Err(Problem::BadLine(2)));
        assert_eq!(check(&format!("{}\n{{\"k\":\"other\"}}\n", good.lines().next().unwrap())), Err(Problem::BadLine(2)));
        assert_eq!(clean(&"x".repeat(JOURNAL_CAP + 1), &Homes::default()), Err(Problem::TooBig(JOURNAL_CAP + 1)));
    }
}
