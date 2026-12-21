//! A spike for frame generation: can this stack (Bevy 0.20 on wgpu) show a generated frame
//! between two real ones at an even pace? It draws no game; it draws a scene with a tunable cost
//! and presents it three ways, and reports how even the presents are.
//!
//! `FG_MODE`:
//!   `plain`  every update renders the scene and presents it (the baseline);
//!   `vsync`  one present per update at the display's rate; the scene is rendered on every second update
//!            into an image (the real frame), and the updates in between present a 50/50 blend of the
//!            last two real frames (the generated frame; a plain blend stands in for the interpolation
//!            shader). The window shows real frame k-1, then the blend of k-1 and k, then k, so a real
//!            frame is shown one update late. Fifo present, so every present lands on a vblank;
//!   `timed`  the same, with Immediate present: after a real frame's GPU work is known to be done the
//!            blend is presented at once, and the real frame is presented half its interval later (the
//!            update sleeps), the "present it when it is due" approach for an uncapped or VRR display.
//! `FG_COST` is the scene's size (spheres, default 4000); `FG_SECONDS` the length of the run (default 20).
//!
//! Output: `framegen_pacing.csv` beside the run, and a summary line: for each phase (the update that
//! presents a real frame, the one that presents a generated frame) the interval to the next present.
//! There is no display timing in wgpu, so a present's time is modelled from what is measured: the
//! time the GPU finished that update's work (`on_submitted_work_done`), put on the display's vblank
//! grid (`FG_HZ`, default 60) in the order the presents were queued, one per vblank for Fifo; the
//! `update` columns are the CPU's own interval between updates.
//!
//! `cargo run --release -p vox-client --example framegen_pacing`

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::renderer::RenderQueue;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::window::PresentMode;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Plain,
    Vsync,
    Timed,
}

#[derive(Resource)]
struct Config {
    mode: Mode,
    seconds: f32,
    hz: f64,
}

/// The two images the scene is drawn into, one after the other.
#[derive(Resource)]
struct Targets([Handle<Image>; 2]);

#[derive(Component)]
struct SceneCamera;
#[derive(Component)]
struct Older;
#[derive(Component)]
struct Newer;

/// One update's record.
#[derive(Clone, Copy)]
struct Tick {
    /// when the update started, seconds from the first
    start: f64,
    /// whether it presents a real frame (or a generated one, or a plain frame)
    real: bool,
    /// when the GPU finished it, seconds from the first (filled when known)
    done: Option<f64>,
}

#[derive(Resource)]
struct Log {
    t0: Instant,
    ticks: Vec<Tick>,
    done_rx: Mutex2<Receiver<(usize, Instant)>>,
    count: usize,
    interval: f64,
}

type Mutex2<T> = std::sync::Mutex<T>;

/// The number of the update, copied into the render world with the frame it belongs to (rendering is
/// pipelined: the render world draws update n while the main world runs update n+1).
#[derive(Resource, Clone, Copy, ExtractResource)]
#[extract_app(RenderApp)]
struct FrameNo(usize);

#[derive(Resource)]
struct RenderSide {
    tx: Sender<(usize, Instant)>,
}

fn main() {
    let mode = match std::env::var("FG_MODE").as_deref() {
        Ok("vsync") => Mode::Vsync,
        Ok("timed") => Mode::Timed,
        _ => Mode::Plain,
    };
    let seconds = std::env::var("FG_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let hz = std::env::var("FG_HZ").ok().and_then(|s| s.parse().ok()).unwrap_or(60.0);
    let (tx, rx) = channel();
    let present_mode = if mode == Mode::Timed { PresentMode::Immediate } else { PresentMode::Fifo };
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window { present_mode, resolution: (1280, 720).into(), title: "framegen pacing".into(), ..default() }),
        ..default()
    }))
    .insert_resource(Config { mode, seconds, hz })
    .insert_resource(Log { t0: Instant::now(), ticks: Vec::new(), done_rx: Mutex2::new(rx), count: 0, interval: 1.0 / 30.0 })
    .insert_resource(FrameNo(0))
    .add_plugins(ExtractResourcePlugin::<FrameNo>::default())
    .add_systems(Startup, setup)
    .add_systems(Update, (frame, finish).chain());
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.insert_resource(RenderSide { tx });
        render.add_systems(Render, watch_gpu.in_set(RenderSystems::Cleanup));
    }
    app.run();
}

/// Asks the queue to say when everything submitted so far is done, tagged with the update's number.
fn watch_gpu(side: Res<RenderSide>, queue: Res<RenderQueue>, frame: Res<FrameNo>, device: Res<bevy::render::renderer::RenderDevice>, mut poller: Local<bool>) {
    if !*poller {
        // the completion callbacks run when the device is polled, and the render world polls it once a frame:
        // a thread of its own polls it between frames, so the main world can wait for a frame's GPU work
        *poller = true;
        let d = device.wgpu_device().clone();
        std::thread::spawn(move || {
            loop {
                let _ = d.poll(bevy::render::render_resource::PollType::Poll);
                std::thread::sleep(Duration::from_micros(200));
            }
        });
    }
    let n = frame.0;
    let tx = side.tx.clone();
    queue.on_submitted_work_done(move || {
        let _ = tx.send((n, Instant::now()));
    });
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>, cfg: Res<Config>) {
    let n: usize = std::env::var("FG_COST").ok().and_then(|s| s.parse().ok()).unwrap_or(4000);
    let sphere = meshes.add(Sphere::new(0.45).mesh().uv(48, 24));
    let mat = mats.add(StandardMaterial { base_color: Color::srgb(0.8, 0.6, 0.4), perceptual_roughness: 0.4, ..default() });
    let side = (n as f32).sqrt().ceil() as usize;
    for i in 0..n {
        commands.spawn((Mesh3d(sphere.clone()), MeshMaterial3d(mat.clone()), Transform::from_xyz((i % side) as f32 - side as f32 / 2.0, 0.0, -((i / side) as f32))));
    }
    commands.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(20.0, 40.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let mk = |images: &mut Assets<Image>| images.add(Image::new_target_texture(1280, 720, TextureFormat::Rgba8Unorm, Some(TextureFormat::Rgba8UnormSrgb)));
    let a = mk(&mut images);
    let b = mk(&mut images);
    let camera_at = Transform::from_xyz(0.0, 6.0, 12.0).looking_at(Vec3::new(0.0, 0.0, -((n as f32).sqrt() / 2.0)), Vec3::Y);
    if cfg.mode == Mode::Plain {
        commands.spawn((Camera3d::default(), camera_at, SceneCamera));
        return;
    }
    // the scene goes into an image; a 2D camera puts the last two images on the window
    commands.spawn((Camera3d::default(), Camera { order: -1, ..default() }, RenderTarget::Image(a.clone().into()), camera_at, SceneCamera));
    commands.spawn((Camera2d, Camera { order: 0, ..default() }));
    commands.spawn((Sprite { image: b.clone(), custom_size: Some(Vec2::new(1280.0, 720.0)), ..default() }, Transform::from_xyz(0.0, 0.0, 0.0), Older));
    commands.spawn((Sprite { image: a.clone(), custom_size: Some(Vec2::new(1280.0, 720.0)), color: Color::srgba(1.0, 1.0, 1.0, 0.0), ..default() }, Transform::from_xyz(0.0, 0.0, 1.0), Newer));
    commands.insert_resource(Targets([a, b]));
}

#[allow(clippy::too_many_arguments)]
/// The updates. Even update `2k` renders the scene into image `k % 2` (real frame k) and presents real
/// frame k-1 alone; odd update `2k+1` presents the blend of real frames k-1 and k, which is the generated
/// frame between them. The window therefore shows k-1, the blend, k, the blend...: real frame k is shown
/// two updates after it was drawn.
fn frame(
    mut log: ResMut<Log>,
    cfg: Res<Config>,
    mut frame_no: ResMut<FrameNo>,
    targets: Option<Res<Targets>>,
    mut scene: Query<&mut Camera, With<SceneCamera>>,
    mut older: Query<&mut Sprite, (With<Older>, Without<Newer>)>,
    mut newer: Query<&mut Sprite, (With<Newer>, Without<Older>)>,
    mut commands: Commands,
    cameras: Query<Entity, With<SceneCamera>>,
) {
    // collect what the GPU has finished
    {
        let rx = log.done_rx.lock().unwrap_or_else(|e| e.into_inner());
        let done: Vec<_> = rx.try_iter().collect();
        drop(rx);
        let t0 = log.t0;
        for (n, at) in done {
            if let Some(t) = log.ticks.get_mut(n) {
                t.done = Some(at.duration_since(t0).as_secs_f64());
            }
        }
    }
    let n = log.count;
    log.count += 1;
    frame_no.0 = n;
    let start = log.t0.elapsed().as_secs_f64();
    match cfg.mode {
        Mode::Plain => log.ticks.push(Tick { start, real: true, done: None }),
        Mode::Vsync | Mode::Timed => {
            let Some(targets) = targets else { return };
            let k = n / 2;
            let real_update = n.is_multiple_of(2);
            if let Ok(mut cam) = scene.single_mut() {
                cam.is_active = real_update;
            }
            if real_update && let Ok(e) = cameras.single() {
                commands.entity(e).insert(RenderTarget::Image(targets.0[k % 2].clone().into()));
            }
            if let (Ok(mut o), Ok(mut w)) = (older.single_mut(), newer.single_mut()) {
                o.image = targets.0[(k + 1) % 2].clone();
                w.image = targets.0[k % 2].clone();
                w.color = Color::srgba(1.0, 1.0, 1.0, if real_update { 0.0 } else { 0.5 });
            }
            if cfg.mode == Mode::Timed && !real_update {
                // the generated frame is due when the real frame it follows is done, and the real frame after it
                // half an interval later. Wait here for the real update's GPU work to finish (its present is
                // held behind it), then submit this one at once; the next update sleeps the half interval.
                let waited = Instant::now();
                while log.ticks.get(n - 1).is_some_and(|t| t.done.is_none()) && waited.elapsed() < Duration::from_millis(250) {
                    std::thread::sleep(Duration::from_micros(300));
                    let rx = log.done_rx.lock().unwrap_or_else(|e| e.into_inner());
                    let done: Vec<_> = rx.try_iter().collect();
                    drop(rx);
                    let t0 = log.t0;
                    for (m, at) in done {
                        if let Some(t) = log.ticks.get_mut(m) {
                            t.done = Some(at.duration_since(t0).as_secs_f64());
                        }
                    }
                }
                if std::env::var_os("FG_DEBUG").is_some() {
                    eprintln!("update {n}: waited {:?} for update {} (done: {})", waited.elapsed(), n - 1, log.ticks.get(n - 1).is_some_and(|t| t.done.is_some()));
                }
            } else if cfg.mode == Mode::Timed && n > 0 {
                std::thread::sleep(Duration::from_secs_f64(log.interval / 2.0));
            }
            let at = log.t0.elapsed().as_secs_f64();
            log.ticks.push(Tick { start: at, real: real_update, done: None });
            if real_update {
                // the interval between real frames, from the GPU completions known so far
                let reals: Vec<f64> = log.ticks.iter().filter(|t| t.real).filter_map(|t| t.done).collect();
                if let [.., a, b] = reals[..] {
                    log.interval = (log.interval * 0.8 + (b - a) * 0.2).clamp(0.004, 0.2);
                }
            }
        }
    }
}

/// Ends the run and writes what was measured.
fn finish(log: Res<Log>, cfg: Res<Config>, mut exit: MessageWriter<AppExit>) {
    if log.t0.elapsed().as_secs_f32() < cfg.seconds {
        return;
    }
    let ticks: Vec<Tick> = log.ticks.iter().skip(60).copied().collect();
    let mut csv = String::from("start_s,real,gpu_done_s\n");
    for t in &log.ticks {
        csv.push_str(&format!("{:.6},{},{}\n", t.start, u8::from(t.real), t.done.map_or(String::new(), |d| format!("{d:.6}"))));
    }
    let _ = std::fs::write("framegen_pacing.csv", csv);
    // CPU interval between updates, by the phase of the update that is ending
    let (mut cpu_real, mut cpu_gen) = (Vec::new(), Vec::new());
    for w in ticks.windows(2) {
        let dt = (w[1].start - w[0].start) * 1000.0;
        if w[0].real { cpu_real.push(dt) } else { cpu_gen.push(dt) }
    }
    // modelled display times: each present is shown on the first vblank at or after the GPU finishes it and
    // after the one before (one present per vblank, in order)
    let vb = 1.0 / cfg.hz;
    let mut shown: Vec<(bool, f64)> = Vec::new();
    let mut prev = f64::MIN;
    for t in &ticks {
        let Some(done) = t.done else { continue };
        let at = ((done / vb).ceil() * vb).max(prev + vb * 0.999);
        // the immediate (timed) mode shows it at once, not on a grid
        let at = if cfg.mode == Mode::Timed { done.max(prev) } else { at };
        shown.push((t.real, at));
        prev = at;
    }
    let (mut disp_real, mut disp_gen) = (Vec::new(), Vec::new());
    for w in shown.windows(2) {
        let dt = (w[1].1 - w[0].1) * 1000.0;
        if w[0].0 { disp_real.push(dt) } else { disp_gen.push(dt) }
    }
    let stat = |v: &[f64]| {
        if v.is_empty() {
            return "n/a".to_string();
        }
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
        let mut s = v.to_vec();
        s.sort_by(f64::total_cmp);
        format!("mean {mean:.2} sd {sd:.2} p95 {:.2} max {:.2}", s[(s.len() as f64 * 0.95) as usize % s.len()], s[s.len() - 1])
    };
    let updates = ticks.len() as f64;
    let span = ticks.last().map_or(0.0, |t| t.start) - ticks.first().map_or(0.0, |t| t.start);
    println!("framegen_pacing mode {:?}: {:.1} updates/s", cfg.mode, updates / span.max(1e-9));
    println!("  update interval after a real-frame update (ms): {}", stat(&cpu_real));
    println!("  update interval after a generated update (ms):  {}", stat(&cpu_gen));
    println!("  modelled display interval after a real frame (ms):      {}", stat(&disp_real));
    println!("  modelled display interval after a generated frame (ms): {}", stat(&disp_gen));
    exit.write(AppExit::Success);
}
