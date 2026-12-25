//! Measurement mode: with `VOX_FRAME_LOG` set, the client writes a CSV row per frame (frame time,
//! the GPU's passes, far-field and mesh work, entity counts, memory) and a summary at the end, so a
//! change to the renderer can be compared with a run before it. [`CSV_HEADER`] names the columns,
//! and the run starts in first person unless `--camera` says otherwise.

use std::fmt::Write as _;
use std::path::PathBuf;

use bevy::{
    app::AppExit,
    diagnostic::{DiagnosticPath, DiagnosticsStore},
    ecs::system::SystemParam,
    prelude::*,
};
use vox_world::{
    client as world,
    client::{ChunkMesh, FarRing, Walker},
    far_tree::FarTreeData,
    pose::Remote,
};

/// The CSV's header; [`csv_row`] writes its columns in this order.
pub const CSV_HEADER: &str = "frame,frame_ms,gpu_main_opaque_ms,gpu_far_march_ms,gpu_main_transparent_ms,gpu_upscale_ms,gpu_prepass_ms,far_ms,far_rings,far_backlog,far_meshed,far_roots,far_words,far_build_ms,rss_kb,mesh_ms,mesh_backlog,chunks_in,bytes_in,light_in,y_m,vy_mps,far_stale,ring_covered,far_planned,far_missing,gpu_shadow_ms,gpu_bloom_ms,gpu_dof_ms,gpu_tonemapping_ms,gpu_lightprobe_ms,gpu_volumetric_fog_ms,n_mesh3d,n_chunk_parts,n_rings,n_plants,n_characters";

/// Frames over these, in ms: 60 and 30 frames a second.
const OVER_60FPS_MS: f64 = 16.7;
const OVER_30FPS_MS: f64 = 33.3;

/// The render spans the frame log times beyond the three main passes, as `RenderDiagnosticsPlugin`
/// names them (Bevy 0.20.1): the directional shadow passes, then bloom, depth of field,
/// tonemapping and volumetric fog. The env-map filter has five (`LIGHTPROBE_SPANS`).
const SHADOW_SPAN: &str = "per_view_shadow_pass";
const BLOOM_SPAN: &str = "bloom";
const DOF_SPAN: &str = "depth_of_field";
const TONEMAPPING_SPAN: &str = "tonemapping";
const VOLUMETRIC_FOG_SPAN: &str = "volumetric_lighting";
/// The passes that filter an environment map (`lightprobe_*`); the column is their sum.
const LIGHTPROBE_SPANS: [&str; 5] = [
    "lightprobe_copy",
    "lightprobe_downsampling_first_pass",
    "lightprobe_downsampling_second_pass",
    "lightprobe_radiance_map",
    "lightprobe_irradiance_map",
];

/// What a measurement run does, from the environment.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// the CSV file; the summary goes beside it as `<path>.summary.txt`
    pub path: PathBuf,
    /// names the run in the summary
    pub label: String,
    /// seconds from the world settling to the first recorded row
    pub warmup: f64,
    /// rows recorded (at least one)
    pub frames: usize,
    /// `world:` commands run once when the world settles
    pub commands: Vec<String>,
    /// `(metres, seconds)`: teleport this far along +x every so many seconds while recording
    pub walk: Option<(f32, f64)>,
}

impl Config {
    /// The run the environment asks for, or None when `VOX_FRAME_LOG` is unset or empty.
    pub fn from_env() -> Option<Config> {
        let path = std::env::var("VOX_FRAME_LOG").ok().filter(|p| !p.trim().is_empty())?;
        Some(Config {
            path: PathBuf::from(path),
            label: std::env::var("VOX_FRAME_LABEL").ok().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).unwrap_or_else(|| "unlabelled".into()),
            warmup: env_parse("VOX_FRAME_WARMUP").unwrap_or(6.0),
            frames: env_parse::<usize>("VOX_FRAME_FRAMES").unwrap_or(600).max(1),
            commands: std::env::var("VOX_MEASURE_DO")
                .unwrap_or_default()
                .split(';')
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(String::from)
                .collect(),
            walk: std::env::var("VOX_WALK").ok().and_then(|v| parse_walk(&v)),
        })
    }
}

fn env_parse<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(name).ok()?.trim().parse().ok()
}

/// `VOX_WALK`'s `<metres>:<seconds>`: both positive numbers, or nothing.
fn parse_walk(v: &str) -> Option<(f32, f64)> {
    let (metres, seconds) = v.split_once(':')?;
    let metres: f32 = metres.trim().parse().ok()?;
    let seconds: f64 = seconds.trim().parse().ok()?;
    (metres.is_finite() && seconds.is_finite() && metres > 0.0 && seconds > 0.0).then_some((metres, seconds))
}

/// One recorded frame. A GPU time is NaN when the GPU did not time that pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub frame: usize,
    /// real time between this frame and the last, ms
    pub frame_ms: f64,
    pub gpu_main_opaque_ms: f64,
    pub gpu_far_march_ms: f64,
    pub gpu_main_transparent_ms: f64,
    /// the upscaler's two passes (EASU and RCAS), ms; NaN with none
    pub gpu_upscale_ms: f64,
    /// the depth and motion-vector prepasses (only a camera that asks for them, the temporal upscaler's, has any)
    pub gpu_prepass_ms: f64,
    /// the far field's system time this frame, ms
    pub far_ms: f64,
    pub far_rings: usize,
    pub far_backlog: usize,
    pub far_meshed: usize,
    /// the far tree: roots, words, and how long the last build took (ms)
    pub far_roots: usize,
    pub far_words: usize,
    pub far_build_ms: f64,
    /// resident memory, kB (Linux; 0 elsewhere)
    pub rss_kb: u64,
    /// the link's work this frame (see `LinkSeen`): mesh time in ms, the chunks still waiting
    /// to be meshed, the chunks and light updates taken in, and the bytes taken in
    pub mesh_ms: f64,
    pub mesh_backlog: usize,
    pub chunks_in: usize,
    pub bytes_in: u64,
    pub light_in: usize,
    /// the body's height (m) and vertical speed (m/s, negative falling): a fall's popping is read
    /// against them
    pub y_m: f64,
    pub vy_mps: f64,
    /// far rings waiting to be made again (`FarStats::stale`), and the chunks a ring stands in for
    /// until then (`WorldClient::ring_covered`): the handover's backlog
    pub far_stale: usize,
    pub ring_covered: usize,
    /// ring chunks planned, and those with nothing on screen yet (`FarStats::planned`, `missing`):
    /// where the ground is still missing
    pub far_planned: usize,
    pub far_missing: usize,
    /// GPU times of the passes the three above leave out, each summed over every camera and view
    /// that ran it this frame (NaN when the pass did not run this frame or was not timed):
    /// directional (per-view) shadow passes (point and spot shadows are not timed by Bevy), bloom,
    /// depth of field, tonemapping, the env-map filter (`lightprobe_*`, summed) and volumetric fog
    pub gpu_shadow_ms: f64,
    pub gpu_bloom_ms: f64,
    pub gpu_dof_ms: f64,
    pub gpu_tonemapping_ms: f64,
    pub gpu_lightprobe_ms: f64,
    pub gpu_volumetric_fog_ms: f64,
    /// what the renderer is given: every `Mesh3d`, the parts under chunk entities, the far rings,
    /// plants and characters (remote players and the one you walk as)
    pub n_mesh3d: usize,
    pub n_chunk_parts: usize,
    pub n_rings: usize,
    pub n_plants: usize,
    pub n_characters: usize,
}

/// When the world was first ready and first settled, in seconds from the app's start; None
/// if it never was.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Times {
    pub ready_s: Option<f64>,
    pub settled_s: Option<f64>,
}

/// The link's totals as the last frame saw them (`LinkStats::total`, never reset), so each
/// frame's share is a plain difference; perf.rs's once-a-second reset can't race it.
#[derive(Default)]
struct LinkSeen {
    total: world::LinkTotals,
}

/// One frame's share of the link's work, as the row takes it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct LinkFrame {
    bytes_in: u64,
    chunks_in: usize,
    light_in: usize,
    mesh_ms: f64,
    mesh_backlog: usize,
}

impl LinkSeen {
    /// This frame's link work: the totals' increase since the last frame.
    fn step(&mut self, s: &world::LinkStats) -> LinkFrame {
        let (now, was) = (s.total, self.total);
        self.total = now;
        LinkFrame {
            bytes_in: now.bytes_in.saturating_sub(was.bytes_in),
            chunks_in: usize::try_from(now.chunks_in.saturating_sub(was.chunks_in)).unwrap_or(usize::MAX),
            light_in: usize::try_from(now.light_in.saturating_sub(was.light_in)).unwrap_or(usize::MAX),
            mesh_ms: (now.mesh_ms - was.mesh_ms).max(0.0),
            // the backlog is a level, not a count, so it is read as it is
            mesh_backlog: s.mesh_backlog as usize,
        }
    }
}

/// A number for the CSV: three decimals, or an empty cell when it is not a number.
fn cell(v: f64) -> String {
    if v.is_finite() { format!("{v:.3}") } else { String::new() }
}

/// One CSV line for `r`, in [`CSV_HEADER`]'s order.
pub fn csv_row(r: &Row) -> String {
    [
        r.frame.to_string(),
        cell(r.frame_ms),
        cell(r.gpu_main_opaque_ms),
        cell(r.gpu_far_march_ms),
        cell(r.gpu_main_transparent_ms),
        cell(r.gpu_upscale_ms),
        cell(r.gpu_prepass_ms),
        cell(r.far_ms),
        r.far_rings.to_string(),
        r.far_backlog.to_string(),
        r.far_meshed.to_string(),
        r.far_roots.to_string(),
        r.far_words.to_string(),
        cell(r.far_build_ms),
        r.rss_kb.to_string(),
        cell(r.mesh_ms),
        r.mesh_backlog.to_string(),
        r.chunks_in.to_string(),
        r.bytes_in.to_string(),
        r.light_in.to_string(),
        cell(r.y_m),
        cell(r.vy_mps),
        r.far_stale.to_string(),
        r.ring_covered.to_string(),
        r.far_planned.to_string(),
        r.far_missing.to_string(),
        cell(r.gpu_shadow_ms),
        cell(r.gpu_bloom_ms),
        cell(r.gpu_dof_ms),
        cell(r.gpu_tonemapping_ms),
        cell(r.gpu_lightprobe_ms),
        cell(r.gpu_volumetric_fog_ms),
        r.n_mesh3d.to_string(),
        r.n_chunk_parts.to_string(),
        r.n_rings.to_string(),
        r.n_plants.to_string(),
        r.n_characters.to_string(),
    ]
    .join(",")
}

/// The numbers that are numbers (NaN marks a missing measurement), sorted.
fn finite_sorted(values: &[f64]) -> Vec<f64> {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    v
}

/// The median (the mean of the two middle values when the count is even); NaN when empty.
pub fn median(values: &[f64]) -> f64 {
    let v = finite_sorted(values);
    match v.len() {
        0 => f64::NAN,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

/// The nearest-rank percentile `p` (0 to 100); NaN when empty.
pub fn percentile(values: &[f64], p: f64) -> f64 {
    let v = finite_sorted(values);
    if v.is_empty() {
        return f64::NAN;
    }
    // rank = ceil(p * n / 100), written so that exact percentages stay exact
    let rank = (p * v.len() as f64 / 100.0).ceil() as usize;
    v[rank.clamp(1, v.len()) - 1]
}

/// The largest number; NaN when there is none.
pub fn max(values: &[f64]) -> f64 {
    finite_sorted(values).last().copied().unwrap_or(f64::NAN)
}

/// How many numbers are over `limit`.
pub fn count_over(values: &[f64], limit: f64) -> usize {
    values.iter().filter(|v| v.is_finite() && **v > limit).count()
}

/// A time for the log and the summary: three decimals, or `n/a`.
fn shown(v: f64) -> String {
    if v.is_finite() { format!("{v:.3}") } else { "n/a".into() }
}

fn shown_opt(v: Option<f64>) -> String {
    v.map_or_else(|| "n/a".into(), shown)
}

/// The one line the log shows for a run.
pub fn headline(config: &Config, rows: &[Row], times: &Times) -> String {
    let frame: Vec<f64> = rows.iter().map(|r| r.frame_ms).collect();
    let far: Vec<f64> = rows.iter().map(|r| r.gpu_far_march_ms).collect();
    format!(
        "[measure] label={} frames={} median={} p95={} max={} gpu_far_march_median={} settled_s={}",
        config.label,
        rows.len(),
        shown(median(&frame)),
        shown(percentile(&frame, 95.0)),
        shown(max(&frame)),
        shown(median(&far)),
        shown_opt(times.settled_s),
    )
}

/// The summary file's text: frame time and each GPU pass, with the far field's build time, the
/// load times (when the world was ready and settled), and the link's mesh work and bytes.
pub fn summary(config: &Config, rows: &[Row], times: &Times) -> String {
    let column = |f: fn(&Row) -> f64| -> Vec<f64> { rows.iter().map(f).collect() };
    let mut out = String::new();
    let _ = writeln!(out, "label: {}", config.label);
    let _ = writeln!(out, "frames: {}", rows.len());
    let _ = writeln!(out, "ready_s: {}", shown_opt(times.ready_s));
    let _ = writeln!(out, "settled_s: {}", shown_opt(times.settled_s));
    let series = [
        ("frame_ms", column(|r| r.frame_ms)),
        ("gpu_main_opaque_ms", column(|r| r.gpu_main_opaque_ms)),
        ("gpu_far_march_ms", column(|r| r.gpu_far_march_ms)),
        ("gpu_main_transparent_ms", column(|r| r.gpu_main_transparent_ms)),
        ("gpu_upscale_ms", column(|r| r.gpu_upscale_ms)),
        ("gpu_prepass_ms", column(|r| r.gpu_prepass_ms)),
        ("gpu_shadow_ms", column(|r| r.gpu_shadow_ms)),
        ("gpu_bloom_ms", column(|r| r.gpu_bloom_ms)),
        ("gpu_dof_ms", column(|r| r.gpu_dof_ms)),
        ("gpu_tonemapping_ms", column(|r| r.gpu_tonemapping_ms)),
        ("gpu_lightprobe_ms", column(|r| r.gpu_lightprobe_ms)),
        ("gpu_volumetric_fog_ms", column(|r| r.gpu_volumetric_fog_ms)),
        ("far_ms", column(|r| r.far_ms)),
        ("mesh_ms", column(|r| r.mesh_ms)),
    ];
    for (name, values) in &series {
        let _ = writeln!(
            out,
            "{name}: median {} p95 {} max {}",
            shown(median(values)),
            shown(percentile(values, 95.0)),
            shown(max(values)),
        );
    }
    let frame = &series[0].1;
    let _ = writeln!(out, "frames over {OVER_60FPS_MS} ms: {}", count_over(frame, OVER_60FPS_MS));
    let _ = writeln!(out, "frames over {OVER_30FPS_MS} ms: {}", count_over(frame, OVER_30FPS_MS));
    // entity counts: how much the renderer is given, as a level over the run
    let counts: [(&str, Vec<f64>); 5] = [
        ("n_mesh3d", rows.iter().map(|r| r.n_mesh3d as f64).collect()),
        ("n_chunk_parts", rows.iter().map(|r| r.n_chunk_parts as f64).collect()),
        ("n_rings", rows.iter().map(|r| r.n_rings as f64).collect()),
        ("n_plants", rows.iter().map(|r| r.n_plants as f64).collect()),
        ("n_characters", rows.iter().map(|r| r.n_characters as f64).collect()),
    ];
    for (name, values) in &counts {
        let _ = writeln!(out, "{name}: median {:.0} max {:.0}", median(values), max(values));
    }
    let _ = writeln!(out, "far build_ms max: {}", shown(max(&column(|r| r.far_build_ms))));
    let _ = writeln!(out, "rss_kb max: {}", rows.iter().map(|r| r.rss_kb).max().unwrap_or(0));
    let _ = writeln!(out, "mesh_backlog max: {}", rows.iter().map(|r| r.mesh_backlog).max().unwrap_or(0));
    // the link's bytes over the recorded seconds (the rows' frame times add up to them)
    let seconds = rows.iter().map(|r| r.frame_ms).sum::<f64>() / 1000.0;
    let kb: f64 = rows.iter().map(|r| r.bytes_in as f64).sum::<f64>() / 1024.0;
    let _ = writeln!(out, "kb_in_per_s: {}", if seconds > 0.0 { shown(kb / seconds) } else { "n/a".into() });
    out
}

/// The run's state: what it does, the rows so far, and when the world settled.
#[derive(Resource)]
pub struct FrameLog {
    config: Config,
    pub rows: Vec<Row>,
    /// when the world was first settled (real seconds since start); the warm-up counts from it
    pub started: Option<f64>,
    /// the next walk step (real seconds) and the x it teleports to, in blocks
    walk: Option<(f64, f32)>,
    done: bool,
    /// the link's counters as the last frame saw them (see `LinkSeen`)
    seen: LinkSeen,
    /// when the world was first ready and first settled
    pub times: Times,
}

impl FrameLog {
    pub fn new(config: Config) -> FrameLog {
        FrameLog { config, rows: Vec::new(), started: None, walk: None, done: false, seen: LinkSeen::default(), times: Times::default() }
    }
}

/// The latest GPU time of a render span, from the path `RenderDiagnosticsPlugin` writes
/// (`render/<span>/elapsed_gpu`); NaN when the GPU did not time it this frame.
fn gpu_ms(store: &DiagnosticsStore, span: &str) -> f64 {
    store.get(&DiagnosticPath::new(format!("render/{span}/elapsed_gpu"))).and_then(|d| d.value()).unwrap_or(f64::NAN)
}

/// One frame's time for a span from its measurements, oldest first, as (time, ms) pairs: the sum
/// of every measurement stamped with the latest one's time. Bevy stamps all the spans closed in one
/// frame (early and late passes, one per camera or view) with the same `Instant`, and adds them to
/// the path in turn, so the latest value alone is only the last span of the frame. NaN when there
/// is none, or when the latest is older than `newest` (the pass did not run this frame; the store
/// would otherwise repeat its last figure in every later row).
fn frame_sum<T: PartialOrd + Copy>(measurements: impl Iterator<Item = (T, f64)>, newest: Option<T>) -> f64 {
    let all: Vec<(T, f64)> = measurements.collect();
    let Some(&(latest, _)) = all.last() else { return f64::NAN };
    if newest.is_some_and(|n| n > latest) {
        return f64::NAN;
    }
    all.iter().filter(|(t, _)| *t == latest).map(|(_, v)| v).sum()
}

/// The time of the newest GPU span measurement of any pass: what "this frame" means for
/// [`gpu_frame_ms`].
fn newest_gpu_time(store: &DiagnosticsStore) -> Option<std::time::Instant> {
    store
        .iter()
        .filter(|d| d.path().as_str().starts_with("render/") && d.path().as_str().ends_with("/elapsed_gpu"))
        .filter_map(|d| d.measurements().last().map(|m| m.time))
        .max()
}

/// A render span's GPU time over this frame, summed over its views (see [`frame_sum`]).
fn gpu_frame_ms(store: &DiagnosticsStore, span: &str, newest: Option<std::time::Instant>) -> f64 {
    let path = DiagnosticPath::new(format!("render/{span}/elapsed_gpu"));
    match store.get(&path) {
        Some(d) => frame_sum(d.measurements().map(|m| (m.time, m.value)), newest),
        None => f64::NAN,
    }
}

/// The sum of [`gpu_frame_ms`] over `spans`; NaN when none of them ran this frame.
fn gpu_frame_ms_sum(store: &DiagnosticsStore, spans: &[&str], newest: Option<std::time::Instant>) -> f64 {
    let times: Vec<f64> = spans.iter().map(|s| gpu_frame_ms(store, s, newest)).filter(|t| t.is_finite()).collect();
    if times.is_empty() { f64::NAN } else { times.iter().sum() }
}

/// The `VmRSS:` figure (kB) in the text of `/proc/self/status`.
fn parse_vmrss(status: &str) -> Option<u64> {
    status.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|v| v.split_whitespace().next()).and_then(|n| n.parse().ok())
}

/// Resident memory in kB; 0 where it is not read (only Linux has `/proc/self/status`).
pub(crate) fn resident_kb() -> u64 {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/self/status").ok().and_then(|s| parse_vmrss(&s)).unwrap_or(0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        0
    }
}

/// Remote players and the one you walk as.
type CharacterFilter = Or<(With<Remote>, With<Walker>)>;

/// The queries behind the entity counts, in one parameter (a `Name` is the only mark a plant has).
#[derive(SystemParam)]
pub struct EntityCounts<'w, 's> {
    meshes: Query<'w, 's, (), With<Mesh3d>>,
    chunks: Query<'w, 's, &'static Children, With<ChunkMesh>>,
    rings: Query<'w, 's, (), With<FarRing>>,
    names: Query<'w, 's, &'static Name>,
    characters: Query<'w, 's, (), CharacterFilter>,
}

/// Runs in `Last`. Once the world settles it queues the `VOX_MEASURE_DO` commands; after the
/// warm-up it records a row each frame (and walks, if asked); when the rows are in it writes
/// the files and quits. Reading in `Last` sees the render work of the frame before, which is
/// when the GPU times of this frame are synced.
#[allow(clippy::too_many_arguments)] // a Bevy system: one parameter per resource it reads
pub fn record(
    mut log: ResMut<FrameLog>,
    mut w: ResMut<world::WorldClient>,
    diagnostics: Res<DiagnosticsStore>,
    time: Res<Time<Real>>,
    stats: Res<world::FarStats>,
    tree: Option<Res<FarTreeData>>,
    counts: EntityCounts,
    mut exit: MessageWriter<AppExit>,
) {
    if log.done {
        return;
    }
    let now = time.elapsed_secs_f64();
    // each time is taken on the first frame it is true, warm-up or not
    if log.times.ready_s.is_none() && w.ready {
        log.times.ready_s = Some(now);
    }
    if log.times.settled_s.is_none() && w.settled() {
        log.times.settled_s = Some(now);
    }
    // read every frame, not only the recorded ones, so each row is one frame's increase
    let link = log.seen.step(&w.stats);
    let started = match log.started {
        Some(t) => t,
        None => {
            if !w.settled() {
                return;
            }
            log.started = Some(now);
            w.cmds.extend(log.config.commands.iter().cloned());
            return;
        }
    };
    if now - started < log.config.warmup {
        return;
    }

    if let Some((metres, every)) = log.config.walk {
        let (next, x) = log.walk.get_or_insert((now + every, w.body.pos[0]));
        if now >= *next {
            // a step is one metres' worth of blocks; the next waits a full interval, so a
            // slow frame does not buy a burst of steps
            *x += metres / vox_core::BLOCK_M;
            *next = now + every;
            let [_, y, z] = w.body.pos;
            let step = format!("goto:{:.4}:{:.4}:{:.4}", *x, y, z);
            w.cmds.push(step);
        }
    }

    let empty = FarTreeData::default();
    let tree: &FarTreeData = tree.as_deref().unwrap_or(&empty);
    let newest = newest_gpu_time(&diagnostics);
    let row = Row {
        frame: log.rows.len() + 1,
        frame_ms: time.delta_secs_f64() * 1000.0,
        gpu_main_opaque_ms: gpu_ms(&diagnostics, "main_opaque_pass_3d"),
        gpu_far_march_ms: gpu_ms(&diagnostics, "far_march_pass"),
        gpu_main_transparent_ms: gpu_ms(&diagnostics, "main_transparent_pass_3d"),
        gpu_upscale_ms: {
            let spans = ["fsr1_easu", "fsr2_resolve", "fsr1_rcas"].map(|n| gpu_ms(&diagnostics, n));
            // a pass that did not run (bilinear has no RCAS) adds nothing; none at all is NaN
            if spans.iter().all(|v| v.is_nan()) { f64::NAN } else { spans.iter().map(|v| v.max(0.0)).sum() }
        },
        gpu_prepass_ms: {
            let spans = ["early prepass", "late prepass"].map(|n| gpu_ms(&diagnostics, n));
            if spans.iter().all(|v| v.is_nan()) { f64::NAN } else { spans.iter().map(|v| v.max(0.0)).sum() }
        },
        far_ms: f64::from(stats.ms_last_frame),
        far_rings: stats.rings,
        far_backlog: stats.backlog,
        far_meshed: stats.meshed_last_frame,
        far_roots: tree.roots,
        far_words: tree.words.len(),
        far_build_ms: f64::from(tree.build_ms),
        rss_kb: resident_kb(),
        mesh_ms: link.mesh_ms,
        mesh_backlog: link.mesh_backlog,
        chunks_in: link.chunks_in,
        bytes_in: link.bytes_in,
        light_in: link.light_in,
        y_m: f64::from(w.body.pos[1] * vox_core::BLOCK_M),
        vy_mps: f64::from(w.velocity()[1] * vox_core::BLOCK_M),
        far_stale: stats.stale,
        ring_covered: w.ring_covered(),
        far_planned: stats.planned,
        far_missing: stats.missing,
        gpu_shadow_ms: gpu_frame_ms(&diagnostics, SHADOW_SPAN, newest),
        gpu_bloom_ms: gpu_frame_ms(&diagnostics, BLOOM_SPAN, newest),
        gpu_dof_ms: gpu_frame_ms(&diagnostics, DOF_SPAN, newest),
        gpu_tonemapping_ms: gpu_frame_ms(&diagnostics, TONEMAPPING_SPAN, newest),
        gpu_lightprobe_ms: gpu_frame_ms_sum(&diagnostics, &LIGHTPROBE_SPANS, newest),
        gpu_volumetric_fog_ms: gpu_frame_ms(&diagnostics, VOLUMETRIC_FOG_SPAN, newest),
        n_mesh3d: counts.meshes.iter().count(),
        n_chunk_parts: counts.chunks.iter().map(|c| c.len()).sum(),
        n_rings: counts.rings.iter().count(),
        n_plants: counts.names.iter().filter(|n| n.as_str() == "plant").count(),
        n_characters: counts.characters.iter().count(),
    };
    log.rows.push(row);
    if log.rows.len() < log.config.frames {
        return;
    }

    log.done = true;
    let mut csv = String::from(CSV_HEADER);
    csv.push('\n');
    for r in &log.rows {
        csv.push_str(&csv_row(r));
        csv.push('\n');
    }
    let summary_path = PathBuf::from(format!("{}.summary.txt", log.config.path.display()));
    let text = summary(&log.config, &log.rows, &log.times);
    match std::fs::write(&log.config.path, csv) {
        Ok(()) => vox_world::note!("[measure] wrote {}", log.config.path.display()),
        Err(e) => vox_world::note!("[measure] could not write {}: {e}", log.config.path.display()),
    }
    match std::fs::write(&summary_path, &text) {
        Ok(()) => vox_world::note!("[measure] wrote {}", summary_path.display()),
        Err(e) => vox_world::note!("[measure] could not write {}: {e}", summary_path.display()),
    }
    vox_world::note!("{}", headline(&log.config, &log.rows, &log.times));
    exit.write(AppExit::Success);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_of_odd_and_even_counts() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(median(&[7.0]), 7.0);
    }

    #[test]
    fn percentile_is_nearest_rank() {
        let hundred: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&hundred, 95.0), 95.0);
        assert_eq!(percentile(&hundred, 100.0), 100.0);
        let twenty: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(percentile(&twenty, 95.0), 19.0);
        assert_eq!(percentile(&[5.0], 95.0), 5.0);
    }

    #[test]
    fn missing_values_are_left_out() {
        let v = [10.0, f64::NAN, 20.0];
        assert_eq!(median(&v), 15.0);
        assert_eq!(max(&v), 20.0);
        assert_eq!(count_over(&v, 15.0), 1);
    }

    #[test]
    fn empty_input_has_no_statistics() {
        assert!(median(&[]).is_nan());
        assert!(percentile(&[], 95.0).is_nan());
        assert!(max(&[f64::NAN]).is_nan());
        assert_eq!(count_over(&[], 16.7), 0);
    }

    #[test]
    fn count_over_is_strict() {
        let v = [16.0, 16.7, 16.8, 33.3, 40.0];
        assert_eq!(count_over(&v, 16.7), 3);
        assert_eq!(count_over(&v, 33.3), 1);
    }

    #[test]
    fn csv_row_has_one_cell_per_header_column() {
        let row = Row {
            frame: 3,
            frame_ms: 16.5,
            gpu_main_opaque_ms: 0.25,
            gpu_far_march_ms: f64::NAN,
            gpu_main_transparent_ms: f64::NAN,
            gpu_upscale_ms: f64::NAN,
            gpu_prepass_ms: f64::NAN,
            far_words: 42,
            rss_kb: 1000,
            gpu_shadow_ms: 1.5,
            gpu_bloom_ms: f64::NAN,
            n_mesh3d: 900,
            n_characters: 2,
            ..Row::default()
        };
        let line = csv_row(&row);
        assert_eq!(line.split(',').count(), CSV_HEADER.split(',').count());
        assert_eq!(line, "3,16.500,0.250,,,,,0.000,0,0,0,0,42,0.000,1000,0.000,0,0,0,0,0.000,0.000,0,0,0,0,1.500,,0.000,0.000,0.000,0.000,900,0,0,0,2");
    }

    #[test]
    fn summary_and_headline_show_the_numbers() {
        let config = Config { path: "x.csv".into(), label: "void".into(), warmup: 6.0, frames: 3, commands: vec![], walk: None };
        let rows: Vec<Row> = [10.0, 20.0, 40.0]
            .iter()
            .enumerate()
            .map(|(i, &ms)| Row {
                frame: i + 1,
                frame_ms: ms,
                gpu_far_march_ms: 1.0,
                gpu_main_opaque_ms: f64::NAN,
                gpu_main_transparent_ms: f64::NAN,
                gpu_shadow_ms: 0.5,
                gpu_bloom_ms: f64::NAN,
                n_mesh3d: 1000 + i,
                n_plants: 7,
                ..Row::default()
            })
            .collect();
        let times = Times { ready_s: Some(1.25), settled_s: Some(2.5) };
        assert_eq!(
            headline(&config, &rows, &times),
            "[measure] label=void frames=3 median=20.000 p95=40.000 max=40.000 gpu_far_march_median=1.000 settled_s=2.500"
        );
        let text = summary(&config, &rows, &times);
        assert!(text.contains("ready_s: 1.250\n"), "{text}");
        assert!(text.contains("settled_s: 2.500\n"), "{text}");
        assert!(text.contains("mesh_backlog max: 0\n"), "{text}");
        assert!(text.contains("kb_in_per_s: 0.000\n"), "{text}");
        assert!(text.contains("frames over 16.7 ms: 2\n"), "{text}");
        assert!(text.contains("frames over 33.3 ms: 1\n"), "{text}");
        assert!(text.contains("gpu_far_march_ms: median 1.000 p95 1.000 max 1.000\n"), "{text}");
        assert!(text.contains("gpu_main_opaque_ms: median n/a p95 n/a max n/a\n"), "{text}");
        assert!(text.contains("gpu_shadow_ms: median 0.500 p95 0.500 max 0.500\n"), "{text}");
        assert!(text.contains("gpu_bloom_ms: median n/a p95 n/a max n/a\n"), "{text}");
        assert!(text.contains("n_mesh3d: median 1001 max 1002\n"), "{text}");
        assert!(text.contains("n_plants: median 7 max 7\n"), "{text}");
    }

    #[test]
    fn frame_sum_adds_the_spans_of_the_latest_frame_only() {
        // two spans in the latest frame (an early and a late pass), one in an older frame
        let m = [(1u32, 9.0), (2, 0.5), (2, 0.25)];
        assert_eq!(frame_sum(m.iter().copied(), Some(2)), 0.75);
        assert_eq!(frame_sum(m.iter().copied(), None), 0.75);
        // a pass that did not run this frame: something else is newer
        assert!(frame_sum(m.iter().copied(), Some(3)).is_nan());
        assert!(frame_sum(std::iter::empty::<(u32, f64)>(), Some(3)).is_nan());
    }

    #[test]
    fn gpu_frame_ms_reads_a_store() {
        use bevy::diagnostic::{Diagnostic, DiagnosticMeasurement};
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_millis(16);
        let mut store = DiagnosticsStore::default();
        let mut add = |span: &str, list: &[(Instant, f64)]| {
            let mut d = Diagnostic::new(DiagnosticPath::new(format!("render/{span}/elapsed_gpu")));
            for &(time, value) in list {
                d.add_measurement(DiagnosticMeasurement { time, value });
            }
            store.add(d);
        };
        add("per_view_shadow_pass", &[(t0, 1.0), (t1, 2.0), (t1, 0.01)]);
        add("lightprobe_copy", &[(t1, 0.25)]);
        add("lightprobe_radiance_map", &[(t1, 0.5)]);
        add("bloom", &[(t0, 0.7)]);
        let newest = newest_gpu_time(&store);
        assert_eq!(newest, Some(t1));
        assert_eq!(gpu_frame_ms(&store, SHADOW_SPAN, newest), 2.01);
        assert_eq!(gpu_frame_ms_sum(&store, &LIGHTPROBE_SPANS, newest), 0.75);
        assert!(gpu_frame_ms(&store, BLOOM_SPAN, newest).is_nan(), "bloom last ran a frame ago");
        assert!(gpu_frame_ms(&store, DOF_SPAN, newest).is_nan(), "never ran");
        assert!(gpu_frame_ms_sum(&store, &["depth_of_field"], newest).is_nan());
    }

    #[test]
    fn walk_needs_two_positive_numbers() {
        assert_eq!(parse_walk("1.5:2"), Some((1.5, 2.0)));
        assert_eq!(parse_walk("0:2"), None);
        assert_eq!(parse_walk("1"), None);
        assert_eq!(parse_walk("1:-3"), None);
    }

    #[test]
    fn link_step_reads_each_frames_increase() {
        let mut seen = LinkSeen::default();
        let total = world::LinkTotals { bytes_in: 900, chunks_in: 3, light_in: 2, mesh_ms: 4.5 };
        let mut stats = world::LinkStats { mesh_backlog: 7, total, ..Default::default() };
        let first = seen.step(&stats);
        assert_eq!((first.bytes_in, first.chunks_in, first.light_in, first.mesh_ms, first.mesh_backlog), (900, 3, 2, 4.5, 7));
        let again = seen.step(&stats);
        assert_eq!((again.bytes_in, again.chunks_in, again.light_in, again.mesh_ms), (0, 0, 0, 0.0));
        assert_eq!(again.mesh_backlog, 7, "the backlog is a level and stays");
        // perf.rs zeroes the per-second counters; the totals go on, so nothing is lost or counted twice
        stats.bytes_in = 0;
        stats.total.bytes_in += 50;
        assert_eq!(seen.step(&stats).bytes_in, 50);
    }

    #[test]
    fn vmrss_is_read_from_status_text() {
        let status = "Name:\tvox\nVmPeak:\t  999 kB\nVmRSS:\t   12345 kB\nThreads:\t9\n";
        assert_eq!(parse_vmrss(status), Some(12345));
        assert_eq!(parse_vmrss("Name:\tvox\n"), None);
    }
}
