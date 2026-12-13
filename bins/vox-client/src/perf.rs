//! The session's performance record (vox-hdn.8): each second's frame times, mesh work and what came
//! in from the world, and the session's events (connects, travel, corrections), kept in a
//! `vox_support::perf::Record` for the support bundle's `perf.json`. The desktop and browser client
//! both run it. GPU times come from the render diagnostics only when they are on (measurement mode,
//! `VOX_FRAME_LOG`); otherwise they are left out.

use bevy::{
    diagnostic::{DiagnosticPath, DiagnosticsStore},
    prelude::*,
    render::renderer::RenderAdapterInfo,
};
#[cfg(not(target_arch = "wasm32"))]
use bevy::app::AppExit;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;
use vox_support::perf::{EventKind, Extra, Frames, Machine, Record, Second};
use vox_support::scrub::Homes;
use vox_world::client::{LinkStats, WorldClient};
#[cfg(not(target_arch = "wasm32"))]
use vox_support::bundle::PERF;

/// How often a second of the record is folded: the record's unit.
const SECOND: f64 = 1.0;
/// How often the record is written to `perf.json`: a minute, so a crash leaves a record at most a
/// minute old. The record is also written on exit.
#[cfg(not(target_arch = "wasm32"))]
const SAVE_EVERY: f64 = 60.0;

/// The render passes whose GPU times the frame log reads (`measure` in lib.rs). Their sum is the
/// GPU time the record keeps: an approximation, since the passes are not all the frame.
const RENDER_SPANS: [&str; 3] = ["main_opaque_pass_3d", "far_march_pass", "main_transparent_pass_3d"];

/// Adds the session record to the app. It is a resource ([`PerfRecord`]) that the sampler fills each
/// frame. Native, once [`set_folder`] has named the Vox folder, the record is also written to
/// `perf.json` once a minute and on exit; a support bundle reads that file (`bundle::read_perf`).
pub struct PerfPlugin;

impl Plugin for PerfPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PerfRecord::new(homes())).add_systems(Update, (sample, machine));
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, save_every_minute).add_systems(Last, save_on_exit);
    }
}

/// The Vox folder the record is written to. The binary's log sets it (`applog::init`) to the folder
/// the log is in, which knows `--data-dir`. Unset, no `perf.json` is written.
#[cfg(not(target_arch = "wasm32"))]
static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// Names the Vox folder the record is written to. Set once, before the app runs.
#[cfg(not(target_arch = "wasm32"))]
pub fn set_folder(dir: PathBuf) {
    let _ = FOLDER.set(dir);
}

/// The Vox folder [`set_folder`] named, if it has been. The performance capture (`capture.rs`) writes
/// `capture.json` there too.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn folder() -> Option<&'static Path> {
    FOLDER.get().map(PathBuf::as_path)
}

/// The record and the state the sampler keeps between frames.
#[derive(Resource)]
pub struct PerfRecord {
    pub record: Record,
    frames: Frames,
    /// when the last second was folded, in seconds since the app started
    last_second: f64,
    /// what the record scrubs its text with: the home and Vox folders, and the temp folder
    homes: Homes,
    /// whether a write of `perf.json` has failed; the failure is logged once
    #[cfg(not(target_arch = "wasm32"))]
    save_failed: bool,
}

impl PerfRecord {
    fn new(homes: Homes) -> PerfRecord {
        PerfRecord {
            record: Record::new(),
            frames: Frames::default(),
            last_second: 0.0,
            homes,
            #[cfg(not(target_arch = "wasm32"))]
            save_failed: false,
        }
    }

    /// The last whole second folded, if any has been. The F3 overlay (`overlay.rs`) shows it, so
    /// the numbers on screen are the ones the record keeps.
    pub fn last(&self) -> Option<&Second> {
        self.record.seconds.back()
    }

    /// Writes the record to `dir/perf.json`. The text goes to `perf.json.part` first and is then
    /// renamed over `perf.json`, so a write cut short leaves the last whole record, never half of one.
    /// A failure is logged once: a folder that cannot be written would otherwise log every minute.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&mut self, dir: &Path) {
        let part = dir.join(format!("{PERF}.part"));
        let path = dir.join(PERF);
        let json = self.record.to_json();
        let written = std::fs::write(&part, json.as_bytes()).and_then(|()| std::fs::rename(&part, &path));
        let Err(e) = written else { return };
        if !self.save_failed {
            self.save_failed = true;
            vox_world::note!("[perf] could not write perf.json: {e}");
        }
    }
}

/// Writes the record once every [`SAVE_EVERY`] seconds of the app's run.
#[cfg(not(target_arch = "wasm32"))]
fn save_every_minute(time: Res<Time<Real>>, mut perf: ResMut<PerfRecord>, mut last: Local<f64>) {
    let now = time.elapsed_secs_f64();
    if now - *last < SAVE_EVERY {
        return;
    }
    *last = now;
    if let Some(dir) = FOLDER.get() {
        perf.save(dir);
    }
}

/// Writes the record when the app is exiting. It runs in `Last`, the schedule after `Update` where the
/// exit is asked for, so the write is in the same frame as the request.
#[cfg(not(target_arch = "wasm32"))]
fn save_on_exit(mut exits: MessageReader<AppExit>, mut perf: ResMut<PerfRecord>) {
    if exits.read().next().is_none() {
        return;
    }
    if let Some(dir) = FOLDER.get() {
        perf.save(dir);
    }
}

/// Each frame: its time goes into the second. When a second has passed, the second is folded with
/// what the link took in and the mesh work, and the link's events are drained into the record.
fn sample(time: Res<Time<Real>>, mut perf: ResMut<PerfRecord>, mut link: Option<ResMut<WorldClient>>, store: Option<Res<DiagnosticsStore>>) {
    let now = time.elapsed_secs_f64();
    perf.frames.add(time.delta_secs() * 1000.0);
    if now - perf.last_second < SECOND {
        return;
    }
    perf.last_second = now;
    let gpu = gpu_ms(store.as_deref());
    let extra = match link.as_mut() {
        Some(w) => take_extra(&mut w.stats, gpu),
        None => Extra { gpu_ms: gpu, ..Extra::default() },
    };
    let p = &mut *perf;
    let second = p.frames.fold(now, extra);
    p.record.push_second(second);
    if let Some(w) = link.as_mut() {
        for (t, kind, text) in w.stats.events.drain(..) {
            p.record.push_event(t, kind_of(kind), &text, &p.homes);
        }
    }
}

/// Once the renderer's adapter is known, the machine part is set from it and the detail profile.
/// Set once: the adapter does not change while the app runs.
fn machine(mut done: Local<bool>, info: Option<Res<RenderAdapterInfo>>, detail: Option<Res<vox_world::detail::Detail>>, mut perf: ResMut<PerfRecord>) {
    if *done {
        return;
    }
    let Some(info) = info else { return };
    *done = true;
    let profile = detail.map(|d| format!("{:?}", d.profile).to_lowercase()).unwrap_or_default();
    let p = &mut *perf;
    let m = Machine { adapter: info.name.clone(), backend: format!("{:?}", info.backend), profile, settings: Vec::new() };
    p.record.set_machine(m, &p.homes);
}

/// The record's event kind for a session event's kind name (the kebab names the link's events use).
/// A name it does not know is a note, so a new event still lands in the record.
pub fn kind_of(name: &str) -> EventKind {
    match name {
        "connected" => EventKind::Connected,
        "hello" => EventKind::Hello,
        "welcome" => EventKind::Welcome,
        "ready" => EventKind::Ready,
        "bye" => EventKind::Bye,
        "reconnecting" => EventKind::Reconnecting,
        "closed" => EventKind::Closed,
        "travel-start" => EventKind::TravelStart,
        "travel-end" => EventKind::TravelEnd,
        "respawn" => EventKind::Respawn,
        "correction" => EventKind::Correction,
        _ => EventKind::Note,
    }
}

/// Takes this second's counters off the link and returns them as the record's [`Extra`]. The
/// counters go back to zero. The mesh backlog is a level (chunks still waiting), not a count, so
/// it stays as it is.
pub fn take_extra(stats: &mut LinkStats, gpu_ms: Option<f32>) -> Extra {
    let extra = Extra {
        cpu_ms: None,
        gpu_ms,
        mesh_ms: stats.mesh_ms,
        mesh_backlog: stats.mesh_backlog,
        chunks_in: stats.chunks_in,
        bytes_in: stats.bytes_in,
        light_in: stats.light_in,
    };
    stats.mesh_ms = 0.0;
    stats.chunks_in = 0;
    stats.bytes_in = 0;
    stats.light_in = 0;
    extra
}

/// The GPU time of the render passes this frame, in milliseconds. None when the diagnostics are
/// off (the usual case) or the GPU timed none of them.
pub(crate) fn gpu_ms(store: Option<&DiagnosticsStore>) -> Option<f32> {
    let store = store?;
    sum_finite(RENDER_SPANS.iter().map(|span| store.get(&DiagnosticPath::new(format!("render/{span}/elapsed_gpu"))).and_then(|d| d.value())))
}

/// The sum of the values that are numbers; None when there are none. NaN is what the GPU reports
/// for a pass it did not time, so it is not a value.
fn sum_finite(values: impl Iterator<Item = Option<f64>>) -> Option<f32> {
    let mut total = None;
    for v in values.flatten().filter(|v| v.is_finite()) {
        total = Some(total.unwrap_or(0.0) + v as f32);
    }
    total
}

/// The home and Vox folders and the temp folder, for scrubbing the record's text. The Vox folder is
/// found as `applog::user_dir` finds it, except for a `--data-dir` (which only the binary knows); a
/// path it misses is still scrubbed by its home folder when it lies in one. The browser has no
/// folders.
pub(crate) fn homes() -> Homes {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::path::{Path, PathBuf};
        use vox_world::appdir;

        let exe = std::env::current_exe().ok();
        let base = exe.as_deref().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
        let env_home = std::env::var_os("VOX_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
        let managed = appdir::is_managed_here(exe.as_deref());
        let vox = appdir::vox_dir_from_env(env_home, &base, managed);
        Homes::from_env(&vox, &std::env::temp_dir())
    }
    #[cfg(target_arch = "wasm32")]
    {
        Homes::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_name_maps_to_its_event_kind() {
        let pairs = [
            ("connected", EventKind::Connected),
            ("hello", EventKind::Hello),
            ("welcome", EventKind::Welcome),
            ("ready", EventKind::Ready),
            ("bye", EventKind::Bye),
            ("reconnecting", EventKind::Reconnecting),
            ("closed", EventKind::Closed),
            ("travel-start", EventKind::TravelStart),
            ("travel-end", EventKind::TravelEnd),
            ("respawn", EventKind::Respawn),
            ("correction", EventKind::Correction),
            ("note", EventKind::Note),
        ];
        for (name, kind) in pairs {
            assert_eq!(kind_of(name), kind, "{name}");
            // the name the link uses is the one the record writes
            assert_eq!(serde_json::to_value(kind).unwrap(), serde_json::Value::String(name.into()), "{name}");
        }
        assert_eq!(kind_of("something-new"), EventKind::Note, "an unknown name is a note");
    }

    #[test]
    fn folding_takes_the_counters_and_keeps_the_backlog() {
        let mut stats = LinkStats { bytes_in: 900, chunks_in: 3, light_in: 2, mesh_ms: 4.5, mesh_backlog: 7, events: Vec::new(), total: Default::default() };
        let extra = take_extra(&mut stats, Some(1.25));
        assert_eq!(
            extra,
            Extra { cpu_ms: None, gpu_ms: Some(1.25), mesh_ms: 4.5, mesh_backlog: 7, chunks_in: 3, bytes_in: 900, light_in: 2 }
        );
        assert_eq!((stats.bytes_in, stats.chunks_in, stats.light_in, stats.mesh_ms), (0, 0, 0, 0.0));
        assert_eq!(stats.mesh_backlog, 7, "the backlog is a level and stays");
        // the next second has nothing in it but the backlog
        assert_eq!(take_extra(&mut stats, None), Extra { mesh_backlog: 7, ..Extra::default() });
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_record_is_written_whole_to_perf_json_and_reads_back() {
        let dir = std::env::temp_dir().join(format!("vox-perf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut perf = PerfRecord::new(Homes::default());
        perf.record.push_event(1.0, EventKind::Connected, "connected", &Homes::default());
        perf.save(&dir);
        let text = std::fs::read_to_string(dir.join("perf.json")).unwrap();
        assert_eq!(Record::from_json(&text).unwrap().events[0].text, "connected");
        assert!(!dir.join("perf.json.part").exists(), "the part file is renamed over perf.json");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gpu_time_sums_the_timed_passes_or_is_none() {
        assert_eq!(sum_finite([Some(1.0), None, Some(f64::NAN), Some(0.5)].into_iter()), Some(1.5));
        assert_eq!(sum_finite([None, Some(f64::NAN)].into_iter()), None);
        assert_eq!(sum_finite(std::iter::empty()), None);
    }
}
