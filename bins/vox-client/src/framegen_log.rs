//! `VOX_FRAMEGEN_LOG=<file.csv>`: times frame generation as it runs (native only). Once it has been
//! running for `VOX_FRAMEGEN_WARMUP` seconds (default 5) every update is a row (its phase, how long
//! it took, and the GPU time of the interpolation pass), and after `VOX_FRAMEGEN_SECONDS` (default
//! 20) the file and a summary are written and the game quits. The interval between updates is what
//! the display paces (on a vsync present mode an update ends when its frame is presented), so its
//! spread is the spread of the presents. The summary is `<file>.summary.txt`.

use bevy::{
    app::{App, AppExit, Last},
    diagnostic::{DiagnosticPath, DiagnosticsStore},
    ecs::{
        message::MessageWriter,
        system::{Local, Res},
    },
    time::{Real, Time},
};
use vox_world::framegen::{FrameState, Status};

pub fn install(app: &mut App) {
    let Ok(path) = std::env::var("VOX_FRAMEGEN_LOG") else { return };
    if !app.is_plugin_added::<bevy::render::diagnostic::RenderDiagnosticsPlugin>() {
        app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);
    }
    app.insert_resource(Log { path, ..Default::default() }).add_systems(Last, record);
}

#[derive(bevy::ecs::resource::Resource, Default)]
struct Log {
    path: String,
}

#[derive(Default)]
struct Rows {
    started: Option<f64>,
    running_since: Option<f64>,
    t0: Option<f64>,
    /// (real update, interval to this update from the one before, interp GPU ms)
    rows: Vec<(bool, f64, f64)>,
    off_rows: Vec<f64>,
}

fn stat(v: &[f64]) -> String {
    if v.is_empty() {
        return "n/a".into();
    }
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let at = |q: f64| s[((s.len() as f64 * q) as usize).min(s.len() - 1)];
    format!("mean {mean:.2} sd {sd:.2} p50 {:.2} p95 {:.2} p99 {:.2} max {:.2}", at(0.5), at(0.95), at(0.99), s[s.len() - 1])
}

fn record(log: Res<Log>, status: Res<Status>, frame: Res<FrameState>, time: Res<Time<Real>>, store: Res<DiagnosticsStore>, mut rows: Local<Rows>, mut exit: MessageWriter<AppExit>) {
    let warm: f64 = std::env::var("VOX_FRAMEGEN_WARMUP").ok().and_then(|v| v.parse().ok()).unwrap_or(5.0);
    let seconds: f64 = std::env::var("VOX_FRAMEGEN_SECONDS").ok().and_then(|v| v.parse().ok()).unwrap_or(20.0);
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs_f64() * 1000.0;
    // the warm-up counts from when generation first runs (or, with it off, from the start: the baseline)
    let start = *rows.started.get_or_insert(now);
    if status.running && rows.running_since.is_none() {
        rows.running_since = Some(now);
    }
    if now - rows.running_since.unwrap_or(start) < warm {
        return;
    }
    let t0 = *rows.t0.get_or_insert(now);
    let gpu = store.get(&DiagnosticPath::new("render/framegen_interp/elapsed_gpu")).and_then(|d| d.value()).unwrap_or(f64::NAN);
    if frame.active {
        rows.rows.push((frame.real, dt, gpu));
    } else {
        rows.off_rows.push(dt);
    }
    if now - t0 < seconds {
        return;
    }
    let mut csv = String::from("real,interval_ms,interp_gpu_ms\n");
    for (r, d, g) in &rows.rows {
        csv.push_str(&format!("{},{d:.3},{g:.4}\n", u8::from(*r)));
    }
    let _ = std::fs::write(&log.path, csv);
    // an update's interval is the time since the update before; the one after a real update is the
    // generated update's
    let (mut after_real, mut after_gen) = (Vec::new(), Vec::new());
    for w in rows.rows.windows(2) {
        if w[0].0 { after_real.push(w[1].1) } else { after_gen.push(w[1].1) }
    }
    let all: Vec<f64> = rows.rows.iter().map(|r| r.1).collect();
    let gpu: Vec<f64> = rows.rows.iter().filter(|r| r.0 && r.2.is_finite()).map(|r| r.2).collect();
    let span = rows.rows.len() as f64 / all.iter().sum::<f64>().max(1e-9) * 1000.0;
    let text = format!(
        "frame generation, {} updates ({:.1} updates/s)\n  interval, every update (ms):        {}\n  interval, real then generated (ms): {}\n  interval, generated then real (ms): {}\n  interpolation pass GPU (ms):        {}\n  updates with generation off (ms):   {}\n",
        rows.rows.len(),
        span,
        stat(&all),
        stat(&after_real),
        stat(&after_gen),
        stat(&gpu),
        stat(&rows.off_rows),
    );
    let _ = std::fs::write(format!("{}.summary.txt", log.path), &text);
    print!("{text}");
    exit.write(AppExit::Success);
}
