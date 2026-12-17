//! Capture performance (native only): a timed run that keeps every frame's time and the work done in
//! it, then writes `capture.json` (`vox_support::capture`) beside `perf.json` in the Vox folder and
//! opens the Send a report screen, where the player reads it, saves it or sends it. Nothing leaves
//! the machine unless the player presses Send there.
//!
//! A run starts from the Send a report screen's Capture performance (the menu closes while it runs,
//! so it times play rather than the menu), or from `VOX_PERF_CAPTURE=<seconds>` (or `1` for 30 s)
//! once the world has settled: on a Steam Deck that is a launch option,
//! `VOX_PERF_CAPTURE=60 %command%`. With the variable set the renderer's diagnostics are on too
//! (`lib.rs`), so the frames carry GPU times; a run from the menu has them only in measurement mode.

use std::path::Path;

use bevy::{diagnostic::DiagnosticsStore, prelude::*, render::renderer::RenderAdapterInfo, ui::UiScale, window::PrimaryWindow};
use vox_support::bundle::{CAPTURE, JOURNAL};
use vox_support::capture::{Capture, Device, Frame, Recorder, SECONDS_DEFAULT};
use vox_world::client::{self as world, FarStats, LinkTotals};
use vox_world::menu::{Menus, Screen, SupportRequest};

/// Resident memory is read once in this many frames: it reads a file, and moves slowly.
const RSS_EVERY: u32 = 15;

/// What the game knows at its start that a capture reports: the far overrides and whether auto
/// quality runs. Set in `lib.rs`.
#[derive(Clone, Debug, Default)]
pub struct Setup {
    pub overrides: Vec<String>,
    pub auto_quality: bool,
    /// the run `VOX_PERF_CAPTURE` asks for, in seconds, started once the world settles
    pub env_seconds: Option<f64>,
    /// seconds the world must have been settled before that run starts: 0 for `VOX_PERF_CAPTURE`,
    /// `AUTO_DELAY_S` for the run the launcher's automatic reports ask for
    pub delay_s: f64,
}

/// With the launcher's automatic reports on (`VOX_AUTO_REPORT=1`) and no `VOX_PERF_CAPTURE` of the
/// player's own, the game captures its performance once, this long after the world settles, so the
/// run is play and not a load, and the launcher sends the capture with the report when the game
/// stops. Nothing is shown or asked.
pub const AUTO_DELAY_S: f64 = 60.0;

/// The run to start and when: `VOX_PERF_CAPTURE`'s, else the automatic one (30 s after
/// [`AUTO_DELAY_S`]) when the launcher sends reports on its own.
pub fn plan() -> (Option<f64>, f64) {
    match env_seconds() {
        Some(s) => (Some(s), 0.0),
        None if std::env::var_os("VOX_AUTO_REPORT").is_some_and(|v| v == "1") => (Some(vox_support::capture::SECONDS_DEFAULT), AUTO_DELAY_S),
        None => (None, 0.0),
    }
}

/// The capture: the run going, if one is, and what the device part needs.
#[derive(Resource, Default)]
pub struct PerfCapture {
    setup: Setup,
    run: Option<Run>,
    /// the link's totals as the last frame saw them, so each frame's share is a difference
    seen: LinkTotals,
    /// the last whole second left shown on the report screen, so it is redrawn once a second
    shown_left: Option<u32>,
    /// the resident memory last read, MiB, and the frames since
    rss_mb: u32,
    rss_age: u32,
    /// when the world first settled, for `Setup::delay_s`
    settled_at: Option<f64>,
}

/// A run under way.
struct Run {
    started_by: &'static str,
    /// when it started and when it ends, in seconds of the app's real time
    started: f64,
    until: f64,
    recorder: Recorder,
    /// frames recorded, the number in the journal's lines
    frames: u32,
    /// the second being summed for the journal's gauges: its frames, its slowest, what came in
    second: Second,
}

/// One second of frames, summed for the journal's `sample` line (the machine's gauges come with it).
#[derive(Default)]
struct Second {
    frames: u32,
    ms_max: f32,
    ms_sum: f32,
    bytes_in: u64,
    chunks_in: u32,
    far_meshed: u32,
}

impl PerfCapture {
    pub fn new(setup: Setup) -> PerfCapture {
        PerfCapture { setup, ..PerfCapture::default() }
    }

    /// Starts a run of `seconds` at `now`, unless one is going.
    pub fn start(&mut self, now: f64, seconds: f64, started_by: &'static str) -> bool {
        if self.run.is_some() {
            return false;
        }
        self.run = Some(Run { started_by, started: now, until: now + seconds, recorder: Recorder::new(), frames: 0, second: Second::default() });
        // the journal's window is the run's: spans and frame lines from here to its end
        crate::journal::begin(started_by);
        self.shown_left = None;
        true
    }

    /// The run going, if one is: its id (its start time), the seconds since it began at `now` and its length.
    pub fn progress(&self, now: f64) -> Option<(f64, f64, f64)> {
        self.run.as_ref().map(|r| (r.started, now - r.started, r.until - r.started))
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }
}

/// Adds the capture: its resource, and the system that records and ends runs. It runs in `Last`,
/// as the frame log does (`measure`), which sees the render work of the frame before.
pub struct CapturePlugin(pub Setup);

impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PerfCapture::new(self.0.clone())).add_systems(Last, (crate::sysinfo::probe, record).chain());
    }
}

/// The Send a report screen's Capture performance, taken from the requests vox-client's report
/// work drains (`applog::support_report`): a run of the default length, from now.
pub fn start_from_menu(capture: &mut PerfCapture, w: &mut world::WorldClient, now: f64) {
    if capture.start(now, SECONDS_DEFAULT, "menu") {
        w.notice(format!("Capturing performance for {SECONDS_DEFAULT:.0} s. Play as usual."));
        vox_world::note!("[capture] started from the menu, {SECONDS_DEFAULT:.0} s");
    }
}

/// Each frame: starts the run `VOX_PERF_CAPTURE` asked for once the world settles, records the
/// frame of a run going, shows the seconds left on the report screen, and ends the run when its time
/// is up.
#[allow(clippy::too_many_arguments)]
fn record(
    time: Res<Time<Real>>,
    mut capture: ResMut<PerfCapture>,
    mut w: ResMut<world::WorldClient>,
    mut menus: ResMut<Menus>,
    far: Option<Res<FarStats>>,
    store: Option<Res<DiagnosticsStore>>,
    adapter: Option<Res<RenderAdapterInfo>>,
    detail: Option<Res<vox_world::detail::Detail>>,
    render: Option<Res<vox_world::WorldRender>>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    meshes: Option<Res<Assets<Mesh>>>,
    images: Option<Res<Assets<Image>>>,
    outdoors: Option<Res<vox_world::outdoors::Outdoors>>,
) {
    let now = time.elapsed_secs_f64();
    // read every frame, so each frame's share is one frame's increase, whether a run is going or not
    let total = w.stats.total;
    let link = (total.bytes_in.saturating_sub(capture.seen.bytes_in), total.chunks_in.saturating_sub(capture.seen.chunks_in), total.light_in.saturating_sub(capture.seen.light_in), (total.mesh_ms - capture.seen.mesh_ms).max(0.0));
    capture.seen = total;

    if let Some(seconds) = capture.setup.env_seconds
        && w.settled()
    {
        let since = *capture.settled_at.get_or_insert(now);
        if now - since >= capture.setup.delay_s {
            capture.setup.env_seconds = None;
            let by = if capture.setup.delay_s > 0.0 { "auto" } else { "env" };
            if capture.start(now, seconds, by) {
                vox_world::note!("[capture] started by {}, {seconds:.0} s, in world {}", if by == "auto" { "the launcher's automatic reports" } else { "VOX_PERF_CAPTURE" }, w.world);
            }
        }
    }
    let Some(run) = capture.run.as_ref() else {
        return;
    };
    let (started, until) = (run.started, run.until);

    capture.rss_age += 1;
    if capture.rss_age >= RSS_EVERY || capture.rss_mb == 0 {
        capture.rss_age = 0;
        capture.rss_mb = u32::try_from(crate::measure::resident_kb() / 1024).unwrap_or(u32::MAX);
    }
    let no_far = FarStats::default();
    let stats = far.as_deref().unwrap_or(&no_far);
    let frame = Frame {
        t: now - started,
        ms: time.delta_secs() * 1000.0,
        gpu_ms: crate::perf::gpu_ms(store.as_deref()),
        far_ms: stats.ms_last_frame,
        far_meshed: count(stats.meshed_last_frame),
        far_backlog: count(stats.backlog),
        far_stale: count(stats.stale),
        far_missing: count(stats.missing),
        mesh_ms: link.3 as f32,
        mesh_backlog: w.stats.mesh_backlog,
        chunks_in: u32::try_from(link.1).unwrap_or(u32::MAX),
        bytes_in: link.0,
        light_in: u32::try_from(link.2).unwrap_or(u32::MAX),
        rss_mb: capture.rss_mb,
    };
    if let Some(run) = capture.run.as_mut() {
        run.recorder.push(frame);
        // the journal's line for the frame: its numbers and each render pass's time
        crate::journal::end_frame(run.frames, &frame, &passes(store.as_deref()));
        run.frames = run.frames.saturating_add(1);
        // a second's worth of frames, and then the gauges: the game's own beside the machine's
        let sec = &mut run.second;
        sec.frames += 1;
        sec.ms_max = sec.ms_max.max(frame.ms);
        sec.ms_sum += frame.ms;
        sec.bytes_in += frame.bytes_in;
        sec.chunks_in += frame.chunks_in;
        sec.far_meshed += frame.far_meshed;
        // a slow frame says where it was: the same fields as the second's sample, as an event
        if frame.ms > SLOW_FRAME_MS {
            crate::journal::event(run.frames - 1, "slow", &where_text(&w, frame.ms));
        }
        if sec.ms_sum >= 1000.0 {
            let g = |name: &str, v: f64| (name.to_string(), v);
            let mut gauges = vec![
                g("fps", f64::from(sec.frames) * 1000.0 / f64::from(sec.ms_sum)),
                g("frame_ms_max", f64::from(sec.ms_max)),
                g("net_in_kb", sec.bytes_in as f64 / 1024.0),
                g("chunks_in", f64::from(sec.chunks_in)),
                g("far_meshed", f64::from(sec.far_meshed)),
                g("far_backlog", f64::from(frame.far_backlog)),
                g("far_missing", f64::from(frame.far_missing)),
                g("mesh_backlog", f64::from(frame.mesh_backlog)),
                g("far_rings", stats.rings as f64),
                g("far_entities", stats.entities as f64),
                g("far_planned", stats.planned as f64),
            ];
            gauges.extend(location_gauges(&w, detail.as_deref(), outdoors.as_deref()));
            if let Some(m) = meshes.as_deref() {
                gauges.push(g("mesh_assets", m.len() as f64));
            }
            if let Some(i) = images.as_deref() {
                gauges.push(g("image_assets", i.len() as f64));
            }
            crate::journal::sample(frame.t, &gauges);
            run.second = Second::default();
        }
    }

    if now < until {
        // the seconds left, on the report screen (seen if the player opens it while the run goes)
        let left = (until - now).ceil() as u32;
        if capture.shown_left != Some(left) {
            capture.shown_left = Some(left);
            menus.report.capturing = true;
            menus.report.capture = Some(format!("Capturing performance: {left} s left."));
            menus.changed();
        }
        return;
    }

    let Some(run) = capture.run.take() else { return };
    let run_started_by = run.started_by;
    let window = windows.single().ok();
    let device = device(&capture.setup, adapter.as_deref(), detail.as_deref(), render.as_deref(), window, scale.0);
    let homes = crate::perf::homes();
    let result = run.recorder.finish(run.started_by, run.started, device, &homes);
    let headline = result.headline();
    vox_world::note!("[capture] {headline}");
    let saved = crate::perf::folder().map(|dir| save(&result, dir));
    // the journal of the run, beside the capture; an older run's journal does not stay to be sent
    // with this one's numbers
    let meta = serde_json::json!({"started_by": run_started_by, "device": &result.device, "world": w.world, "spans": crate::journal::spans_on()});
    let journal = crate::journal::finish(meta);
    if let Some(dir) = crate::perf::folder() {
        match save_journal(journal.as_deref(), dir) {
            Ok(Some(bytes)) => vox_world::note!("[capture] journal: {bytes} bytes"),
            Ok(None) => {}
            Err(e) => vox_world::note!("[capture] the journal could not be written: {e}"),
        }
    }
    menus.report.capturing = false;
    menus.report.capture = Some(match saved {
        Some(Ok(())) => format!("Performance captured: {headline}. It is in the report as {CAPTURE}."),
        Some(Err(e)) => format!("Performance captured ({headline}), but it could not be written: {e}"),
        None => format!("Performance captured: {headline}."),
    });
    // the launcher sends the report when the game stops, when the player chose that (its
    // Settings); the capture is in it then, and nothing is asked here
    if std::env::var_os("VOX_AUTO_REPORT").is_some_and(|v| v == "1") {
        w.notice("Performance captured. It goes with the report the launcher sends.");
        menus.changed();
        return;
    }
    w.notice("Performance captured. The report is open: read it, save it or send it.");
    // the report again, built afresh so it carries capture.json; on top of whatever is open
    if menus.top() != Some(Screen::Report) {
        menus.open(Screen::Report);
    }
    menus.support_requests.push(SupportRequest::Refresh);
    menus.changed();
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Writes the capture to `dir/capture.json`, through a part file renamed over it, as `perf.json` is.
fn save(capture: &Capture, dir: &Path) -> Result<(), String> {
    let part = dir.join(format!("{CAPTURE}.part"));
    let path = dir.join(CAPTURE);
    std::fs::write(&part, capture.to_json().as_bytes()).and_then(|()| std::fs::rename(&part, &path)).map_err(|e| e.to_string())
}

/// A frame slower than this (about 30 fps) is a slow frame: the journal notes where it happened.
const SLOW_FRAME_MS: f32 = 33.3;

/// Where the player is and how they move, as numbers for the journal's `sample` lines: position in
/// blocks, the chunk (32 blocks) and the tile it is in comes with the world's id in `meta`/`slow`,
/// the speed and its vector, the camera's turn and tilt, flying and grounded, the view the profile
/// draws, the hour and the clouds.
fn location_gauges(w: &world::WorldClient, detail: Option<&vox_world::detail::Detail>, outdoors: Option<&vox_world::outdoors::Outdoors>) -> Vec<(String, f64)> {
    let p = w.body.pos;
    let v = w.velocity();
    let g = |name: &str, x: f64| (name.to_string(), x);
    let mut out = vec![
        g("pos_x", f64::from(p[0])),
        g("pos_y", f64::from(p[1])),
        g("pos_z", f64::from(p[2])),
        g("chunk_x", f64::from((p[0] / 32.0).floor())),
        g("chunk_z", f64::from((p[2] / 32.0).floor())),
        g("vel_x", f64::from(v[0])),
        g("vel_y", f64::from(v[1])),
        g("vel_z", f64::from(v[2])),
        g("speed", f64::from((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())),
        g("cam_yaw", f64::from(w.cam_yaw)),
        g("cam_pitch", f64::from(w.cam_pitch)),
        g("flying", f64::from(u8::from(w.fly))),
        g("grounded", f64::from(u8::from(w.grounded))),
    ];
    if let Some(d) = detail {
        out.push(g("view_m", f64::from(d.view_m)));
        out.push(g("lod_rings", f64::from(d.lod_rings)));
    }
    if let Some(o) = outdoors {
        out.push(g("hour", f64::from(o.hours)));
        out.push(g("clouds", f64::from(o.clouds)));
    }
    out
}

/// The location of a slow frame as one text, `ms world x y z chunk_x chunk_z speed grounded`, which
/// `tools/dev/journal_summary.py` groups by chunk.
fn where_text(w: &world::WorldClient, ms: f32) -> String {
    let p = w.body.pos;
    let v = w.velocity();
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    format!("{ms:.1} {} {:.1} {:.1} {:.1} {} {} {speed:.1} {}", w.world, p[0], p[1], p[2], (p[0] / 32.0).floor(), (p[2] / 32.0).floor(), u8::from(w.grounded))
}

/// Writes the journal to `dir/journal.jsonl` (its bytes), or removes the last run's when there is none.
fn save_journal(journal: Option<&str>, dir: &Path) -> Result<Option<usize>, String> {
    let path = dir.join(JOURNAL);
    let Some(text) = journal.filter(|t| t.len() <= vox_support::journal::JOURNAL_CAP) else {
        let _ = std::fs::remove_file(&path);
        return Ok(None);
    };
    let part = dir.join(format!("{JOURNAL}.part"));
    std::fs::write(&part, text.as_bytes()).and_then(|()| std::fs::rename(&part, &path)).map_err(|e| e.to_string())?;
    Ok(Some(text.len()))
}

/// The render passes' times this frame, `[path, ms]`: every `render/<pass>/elapsed_gpu` and
/// `elapsed_cpu` the renderer's diagnostics hold (none when they are off).
fn passes(store: Option<&DiagnosticsStore>) -> Vec<(String, f32)> {
    let Some(store) = store else { return Vec::new() };
    store
        .iter()
        .filter_map(|d| {
            let path = d.path().as_str();
            let timed = path.starts_with("render/") && (path.ends_with("/elapsed_gpu") || path.ends_with("/elapsed_cpu"));
            d.value().filter(|v| timed && v.is_finite() && *v > 0.0).map(|v| (path.to_string(), v as f32))
        })
        .collect()
}

/// The device part: the adapter, the machine, Steam's variables, the window and the detail chosen.
fn device(
    setup: &Setup,
    adapter: Option<&RenderAdapterInfo>,
    detail: Option<&vox_world::detail::Detail>,
    render: Option<&vox_world::WorldRender>,
    window: Option<&Window>,
    ui_scale: f32,
) -> Device {
    let env_set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0");
    Device {
        adapter: adapter.map(|a| a.name.clone()).unwrap_or_default(),
        backend: adapter.map(|a| format!("{:?}", a.backend)).unwrap_or_default(),
        driver: adapter.map(|a| format!("{} {}", a.driver, a.driver_info).trim().to_string()).unwrap_or_default(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        cpus: std::thread::available_parallelism().map_or(1, |n| u32::try_from(n.get()).unwrap_or(u32::MAX)),
        ram_mb: ram_mb(),
        steam_deck: env_set("SteamDeck"),
        steam_os: env_set("SteamOS"),
        window: window.map_or([0, 0], |w| [w.physical_width(), w.physical_height()]),
        ui_scale,
        profile: detail.map(|d| format!("{:?}", d.profile).to_lowercase()).unwrap_or_default(),
        level: render.map(|r| r.level.name().to_string()).unwrap_or_default(),
        auto_quality: setup.auto_quality,
        overrides: setup.overrides.clone(),
    }
}

/// The machine's memory in MiB, from `MemTotal:` in `/proc/meminfo`; none elsewhere.
fn ram_mb() -> Option<u32> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/meminfo").ok().and_then(|s| parse_mem_total(&s))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// The `MemTotal:` figure of `/proc/meminfo`'s text (kB), in MiB.
fn parse_mem_total(text: &str) -> Option<u32> {
    let kb: u64 = text.lines().find_map(|l| l.strip_prefix("MemTotal:"))?.split_whitespace().next()?.parse().ok()?;
    u32::try_from(kb / 1024).ok()
}

/// The `VOX_PERF_CAPTURE` run, if the environment asks for one.
pub fn env_seconds() -> Option<f64> {
    std::env::var("VOX_PERF_CAPTURE").ok().and_then(|v| vox_support::capture::run_seconds(&v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mem_total_is_read_in_mib() {
        let text = "MemTotal:       15944532 kB\nMemFree:         1234 kB\n";
        assert_eq!(parse_mem_total(text), Some(15570));
        assert_eq!(parse_mem_total("MemFree: 12 kB"), None);
        assert_eq!(parse_mem_total("MemTotal: lots kB"), None);
    }

    #[test]
    fn a_second_run_does_not_start_over_the_first() {
        let _window = crate::journal::TEST_WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = PerfCapture::new(Setup::default());
        assert!(c.start(10.0, 30.0, "menu"));
        assert!(c.running());
        assert!(!c.start(12.0, 30.0, "env"), "one run at a time");
        assert_eq!(c.run.as_ref().map(|r| (r.started, r.until, r.started_by)), Some((10.0, 40.0, "menu")));
    }

    #[test]
    fn the_capture_is_written_whole() {
        let dir = std::env::temp_dir().join(format!("vox-capture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut r = Recorder::new();
        r.push(Frame { ms: 16.0, ..Frame::default() });
        let c = r.finish("menu", 1.0, Device::default(), &vox_support::scrub::Homes::default());
        save(&c, &dir).unwrap();
        let back = Capture::from_json(&std::fs::read_to_string(dir.join(CAPTURE)).unwrap()).unwrap();
        assert_eq!(back, c);
        assert!(!dir.join(format!("{CAPTURE}.part")).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
