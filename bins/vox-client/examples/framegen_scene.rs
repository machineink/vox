//! Frame generation on a scene that costs little on the CPU and a tunable amount on the GPU, so its
//! pacing and its pictures can be looked at without the game's own load: a field of spheres, a
//! camera orbiting at a steady rate (so the motion is known), FSR 2 as the upscaler, and a HUD (a
//! frame counter that changes every update) over it.
//!
//! `FG` is `on` or `off` (default on); `FG_COST` the number of spheres (default 3000) and `FG_TESS` how finely each is cut (default 48; more makes it GPU-bound); `FG_SPEED`
//! the orbit in degrees a second (default 30); `FG_SECONDS` / `FG_WARMUP` the timed run (default 20
//! and 4). `VOX_FRAMEGEN_LOG=<csv>` times the run (`framegen_log.rs`); `VOX_FRAMEGEN_DUMP=<folder>`
//! saves the real frame before, the generated frame and the real frame after; `VOX_FRAMEGEN_PIN=1`
//! keeps generation on whatever the frame rate. `tools/dev/framegen_bench.sh` is the game's own run.
//!
//! `cargo run --release -p vox-client --example framegen_scene`

#[path = "../src/framegen_log.rs"]
mod framegen_log;

use bevy::{app::AppExit, prelude::*, render::view::screenshot::{Screenshot, save_to_disk}, window::PresentMode};
use vox_world::{WorldCamera, framegen, upscale};

#[derive(Component)]
struct Counter;

fn main() {
    let on = std::env::var("FG").map_or(true, |v| v != "off");
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window { present_mode: PresentMode::Fifo, resolution: (1280, 720).into(), title: "framegen scene".into(), ..default() }),
        ..default()
    }))
    .insert_resource(upscale::Settings { mode: upscale::Mode::Fsr2, scale: 0.67, ..default() })
    .insert_resource(framegen::Settings { enabled: on })
    .add_plugins((upscale::UpscalePlugin, framegen::FrameGenPlugin))
    .add_systems(Startup, setup)
    .init_resource::<Angles>()
    .add_systems(Update, (orbit, count, still_shot))
    .add_systems(Last, (note_angle, write_angles));
    framegen_log::install(&mut app);
    app.run();
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let n: usize = std::env::var("FG_COST").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let tess: u32 = std::env::var("FG_TESS").ok().and_then(|s| s.parse().ok()).unwrap_or(48);
    let sphere = meshes.add(Sphere::new(0.45).mesh().uv(tess, tess / 2));
    let colours = [Color::srgb(0.85, 0.35, 0.3), Color::srgb(0.3, 0.6, 0.85), Color::srgb(0.9, 0.8, 0.3), Color::srgb(0.4, 0.8, 0.45)];
    let mats: Vec<_> = colours.iter().map(|c| mats.add(StandardMaterial { base_color: *c, perceptual_roughness: 0.45, ..default() })).collect();
    let side = (n as f32).sqrt().ceil() as usize;
    for i in 0..n {
        let (x, z) = ((i % side) as f32 - side as f32 / 2.0, (i / side) as f32 - side as f32 / 2.0);
        // a few at different heights, so there is parallax
        let y = ((i * 7919) % 5) as f32 * 0.6;
        commands.spawn((Mesh3d(sphere.clone()), MeshMaterial3d(mats[i % 4].clone()), Transform::from_xyz(x * 1.3, y, z * 1.3)));
    }
    commands.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(20.0, 40.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y)));
    commands.spawn((Camera3d::default(), WorldCamera, Transform::from_xyz(0.0, 4.0, 14.0).looking_at(Vec3::ZERO, Vec3::Y), Msaa::Off));
    commands.spawn((Text::new("frame 0"), Node { position_type: PositionType::Absolute, top: Val::Px(12.0), left: Val::Px(12.0), ..default() }, TextFont { font_size: bevy::text::FontSize::Px(28.0), ..default() }, Counter));
}

/// The camera's angle (degrees) at every update, and whether the update drew the world: written to
/// `FG_ANGLES=<file>` at the end of a run, so a generated frame can be compared with the world drawn
/// at the angle half way between the two real frames' (`FG_ANGLE=<degrees>` holds the camera still
/// at one angle; `FG_SHOT=<png>` saves the window after a while and quits).
#[derive(Resource, Default)]
struct Angles {
    now: f32,
    rows: Vec<(f32, bool)>,
}

fn note_angle(mut a: ResMut<Angles>, state: Res<framegen::FrameState>) {
    let row = (a.now, state.active && state.real);
    a.rows.push(row);
}

fn write_angles(a: Res<Angles>, mut exit: MessageReader<AppExit>) {
    if exit.read().next().is_some()
        && let Ok(path) = std::env::var("FG_ANGLES")
    {
        let text: String = a.rows.iter().enumerate().map(|(i, (deg, real))| format!("{i},{deg},{}\n", u8::from(*real))).collect();
        let _ = std::fs::write(path, text);
    }
}

fn still_shot(mut commands: Commands, mut n: Local<u32>, mut exit: MessageWriter<AppExit>) {
    let Ok(path) = std::env::var("FG_SHOT") else { return };
    *n += 1;
    if *n == 60 {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
    if *n == 100 {
        exit.write(AppExit::Success);
    }
}

/// The camera goes round at a steady rate on the game's clock, which frame generation pauses on the
/// updates it adds.
fn orbit(time: Res<Time>, mut angles: ResMut<Angles>, mut cam: Query<&mut Transform, With<WorldCamera>>) {
    let speed: f32 = std::env::var("FG_SPEED").ok().and_then(|s| s.parse().ok()).unwrap_or(30.0);
    let deg = std::env::var("FG_ANGLE").ok().and_then(|s| s.parse().ok()).unwrap_or_else(|| time.elapsed_secs() * speed);
    angles.now = deg;
    let a = deg.to_radians();
    for mut t in &mut cam {
        *t = Transform::from_xyz(a.sin() * 14.0, 4.0, a.cos() * 14.0).looking_at(Vec3::new(0.0, 1.0, 0.0), Vec3::Y);
    }
}

fn count(mut n: Local<u64>, mut text: Query<&mut Text, With<Counter>>) {
    *n += 1;
    for mut t in &mut text {
        t.0 = format!("frame {}", *n);
    }
}
