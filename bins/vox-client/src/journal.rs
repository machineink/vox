//! The performance journal's source in the client (native only): a `tracing` layer that listens
//! to Bevy's spans (every system, schedule and render stage, from Bevy's `trace` feature) while a
//! capture runs, and feeds them with each frame's numbers to `vox_support::journal`, which keeps
//! them as JSONL for the support bundle (`journal.jsonl`, beside `capture.json`; see capture.rs).
//!
//! Cost. Outside a capture window the layer does one atomic load per span and keeps nothing. But a
//! span that no layer wants is cheaper still, so the spans are only switched on for a run that can
//! capture: `log_filter` turns Bevy's span-heavy crates down to `warn` unless the game was started
//! with `VOX_AUTO_REPORT=1` (the launcher's automatic reports) or `VOX_PERF_CAPTURE`; a capture
//! started from the menu in a plain run still has the frame lines and the render passes' GPU times,
//! and no spans. The tokio runtimes are the servers' (`docs/dev/profiling.md`); the client's own
//! work runs on Bevy's task pools, whose systems and tasks are among the spans.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bevy::log::BoxedLayer;
use bevy::prelude::App;
use serde_json::Value;
use tracing::span::{Attributes, Id};
use tracing::{Subscriber, field::Visit};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;
use vox_support::capture::Frame;
use vox_support::journal::Collector;

/// Whether a window is open: spans are only taken while it is.
static ON: AtomicBool = AtomicBool::new(false);
/// The window's start and what it has collected so far.
static WINDOW: Mutex<Option<(Instant, Collector)>> = Mutex::new(None);
static NEXT_THREAD: AtomicU32 = AtomicU32::new(1);
/// Whether the spans are switched on at all this run (see [`log_filter`]).
static SPANS: AtomicBool = AtomicBool::new(false);

/// A span as a thread saw it, until the frame ends and the collector takes it.
struct Raw {
    thread: u32,
    label: Arc<str>,
    start: Instant,
    dur_us: u64,
}

/// Each thread's spans of the frame. A thread locks only its own buffer, so a thousand spans a frame
/// from many threads do not queue on one lock; the frame's end drains them all.
type Buffer = Arc<Mutex<Vec<Raw>>>;
static BUFFERS: Mutex<Vec<Buffer>> = Mutex::new(Vec::new());

thread_local! {
    static THREAD: (u32, Buffer) = {
        let buffer: Buffer = Arc::default();
        BUFFERS.lock().unwrap_or_else(|e| e.into_inner()).push(buffer.clone());
        (NEXT_THREAD.fetch_add(1, Ordering::Relaxed), buffer)
    };
}

/// The crates whose spans (one for each system that runs, and for the render stages) are only
/// wanted when a run can capture.
const SPAN_CRATES: [&str; 9] = ["bevy_ecs", "bevy_app", "bevy_render", "bevy_extract", "bevy_core_pipeline", "bevy_pbr", "bevy_asset", "bevy_tasks", "bevy_anti_alias"];

/// Whether this run is one a capture can come of by itself: the launcher's automatic reports, or
/// `VOX_PERF_CAPTURE`.
pub fn wanted() -> bool {
    std::env::var_os("VOX_AUTO_REPORT").is_some_and(|v| v == "1") || crate::capture::env_seconds().is_some()
}

/// The log filter for `LogPlugin`: Bevy's own default, and the span-heavy crates at `warn` unless
/// the journal is [`wanted`] (their `info` events are lost with their spans, bar the renderer's).
pub fn log_filter() -> String {
    let base = bevy::log::DEFAULT_FILTER.to_string();
    // `VOX_JOURNAL_SPANS=0` keeps the spans off in a run that could have them (to measure what they cost)
    if wanted() && std::env::var_os("VOX_JOURNAL_SPANS").is_none_or(|v| v != "0") {
        SPANS.store(true, Ordering::Relaxed);
        return base;
    }
    let down: Vec<String> = SPAN_CRATES.iter().map(|c| format!("{c}=warn")).collect();
    format!("{base},{},bevy_render::renderer=info", down.join(","))
}

/// `LogPlugin::custom_layer`.
pub fn custom_layer(_: &mut App) -> Option<BoxedLayer> {
    Some(Box::new(JournalLayer))
}

/// Whether the spans are on in this run (what [`log_filter`] chose).
pub fn spans_on() -> bool {
    SPANS.load(Ordering::Relaxed)
}

/// Opens a window: spans and frames from now on go to a fresh collector.
pub fn begin(started_by: &str) {
    let meta = serde_json::json!({"started_by": started_by, "spans": spans_on()});
    *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), Collector::new(meta)));
    ON.store(true, Ordering::Release);
    crate::gauges::start();
}

/// The gauges at `t` seconds into the window: the machine's (`gauges`) and the game's own, `extra`.
pub fn sample(t: f64, extra: &[(String, f64)]) {
    let mut all = crate::gauges::latest();
    all.extend_from_slice(extra);
    if let Some((_, c)) = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        c.sample(t, &all);
    }
}

/// Whether a window is open.
pub fn open() -> bool {
    ON.load(Ordering::Acquire)
}

/// A thing that happened, for the journal (no-op outside a window).
pub fn event(frame: u32, what: &str, detail: &str) {
    if let Some((_, c)) = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        c.event(frame, what, detail);
    }
}

/// A `system`, `memory`, `textures` or `allocator` record for the journal (no-op outside a window).
pub fn record(kind: &str, body: Value) {
    if let Some((_, c)) = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        c.record(kind, body);
    }
}

/// The end of frame `n`: its numbers and the render passes' times, `[path, ms]`.
pub fn end_frame(n: u32, frame: &Frame, passes: &[(String, f32)]) {
    let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    let Some((start, c)) = window.as_mut() else { return };
    for buffer in BUFFERS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        for raw in buffer.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            let from = raw.start.saturating_duration_since(*start).as_micros() as u64;
            c.span(raw.thread, &raw.label, from, raw.dur_us);
        }
    }
    c.end_frame(n, frame, passes);
}

/// Closes the window and gives the journal, with `meta` (the device and the world) as its first line.
pub fn finish(meta: Value) -> Option<String> {
    ON.store(false, Ordering::Release);
    crate::gauges::stop();
    for buffer in BUFFERS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        buffer.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    let (_, mut c) = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    c.set_meta(meta);
    Some(c.finish())
}

/// A span's label: its name, and its `name` field when it has one (Bevy's `system` spans carry the
/// system's name there).
struct Label(Arc<str>);
/// When the span was last entered.
struct Entered(Instant);

#[derive(Default)]
struct NameField(Option<String>);

impl Visit for NameField {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "name" {
            self.0 = Some(value.to_string());
        }
    }
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "name" && self.0.is_none() {
            self.0 = Some(format!("{value:?}").trim_matches('"').to_string());
        }
    }
}

struct JournalLayer;

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for JournalLayer {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        // not only in a window: Bevy makes each system's span once, at its start, and the label
        // (the system's name) is only to be had then
        if !SPANS.load(Ordering::Relaxed) {
            return;
        }
        let Some(span) = ctx.span(id) else { return };
        let mut name = NameField::default();
        attrs.record(&mut name);
        let label = match name.0 {
            Some(n) => format!("{}:{n}", span.name()),
            None => span.name().to_string(),
        };
        span.extensions_mut().insert(Label(label.into()));
    }

    fn on_enter(&self, id: &Id, ctx: Context<'_, S>) {
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().replace(Entered(Instant::now()));
        }
    }

    fn on_exit(&self, id: &Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(id) else { return };
        let (entered, label) = {
            let mut ext = span.extensions_mut();
            (ext.remove::<Entered>(), ext.get_mut::<Label>().map(|l| l.0.clone()))
        };
        let Some(Entered(at)) = entered else { return };
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        let dur_us = at.elapsed().as_micros() as u64;
        let label = label.unwrap_or_else(|| span.name().into());
        THREAD.with(|(thread, buffer)| buffer.lock().unwrap_or_else(|e| e.into_inner()).push(Raw { thread: *thread, label, start: at, dur_us }));
    }
}

/// The tests that open a window take this: the window is the process's, and tests run in parallel.
#[cfg(test)]
pub(crate) static TEST_WINDOW: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use tracing_subscriber::layer::SubscriberExt;

    /// One test owns the statics: the window, the buffers and the span switch are the process's.
    #[test]
    fn a_window_collects_named_spans_and_frames() {
        let _window = TEST_WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        SPANS.store(true, Ordering::Relaxed);
        let subscriber = tracing_subscriber::registry().with(JournalLayer);
        let _guard = tracing::subscriber::set_default(subscriber);
        // a span made before the window keeps its label (Bevy makes a system's span once, at its start)
        let early = tracing::info_span!("system", name = "my_game::move_player");
        {
            let _g = early.enter();
        }
        // (another test may have left a window open: close it, and then there is none)
        let _ = finish(serde_json::json!({}));

        begin("test");
        assert!(open());
        {
            let _g = early.enter();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let during = tracing::info_span!("schedule", name = "Update");
        {
            let _g = during.enter();
        }
        let from_a_thread = std::thread::spawn(|| {
            let s = tracing::info_span!("node", name = "pass");
            let _ = s;
        });
        from_a_thread.join().unwrap();
        end_frame(0, &Frame { ms: 16.0, ..Frame::default() }, &[("render/x/elapsed_gpu".into(), 1.5)]);
        let text = finish(serde_json::json!({"world": "w"})).expect("a journal");
        assert!(!open());
        assert_eq!(vox_support::journal::check(&text), Ok(()));
        let rows: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!((rows[0]["k"].as_str(), rows[0]["world"].as_str()), (Some("meta"), Some("w")));
        let names: Vec<String> = rows[1]["s"].as_array().unwrap().iter().map(|s| s[0].as_str().unwrap().to_string()).collect();
        assert!(names.contains(&"system:my_game::move_player".to_string()), "{names:?}");
        assert!(names.contains(&"schedule:Update".to_string()), "{names:?}");
        let ms = rows[1]["s"].as_array().unwrap().iter().find(|s| s[0] == "system:my_game::move_player").unwrap()[1].as_u64().unwrap();
        assert!(ms >= 1500, "the sleep was timed: {ms} us");
        // spans outside a window are not kept
        {
            let _g = early.enter();
        }
        begin("again");
        let text = finish(serde_json::json!({})).unwrap();
        assert!(!text.contains("move_player"));
        SPANS.store(false, Ordering::Relaxed);
    }
}
