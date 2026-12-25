//! Frame generation: the display shows twice as many frames as the world draws.
//!
//! **What it does.** The world is drawn on every second update. The update in between shows a frame
//! made from the real frames on either side of it (`render.rs`, `framegen_interp.wesl`: the motion
//! vectors and depth the upscaler already needs, a half-way blend, and the nearer surface where one
//! frame saw something the other did not). The screen therefore shows, one update at a time:
//! generated frame k (between real frames k-1 and k), real frame k, generated frame k+1, ... A real
//! frame is on screen one update after it is drawn, and the picture runs about a real frame
//! behind the simulation: the cost of interpolating rather than guessing ahead.
//!
//! **Vsync only.** Every update presents, and on a vsync present mode a present is one display
//! interval, so the output is evenly paced by the display itself with nothing to time. The real
//! frames then come at half the refresh rate: that is the cap, and it needs no code of its own. On
//! an uncapped or variable-refresh display there is nothing to hold the generated frame half way
//! between two real ones (Bevy presents one image per update and wgpu reports no present times),
//! so there it stays off. `docs/upscaling.md` has the measurements behind this.
//!
//! **What is drawn where.** The world camera draws into an image, not the window. A second camera
//! (the presenter) draws the window: a full-window `ImageNode` under everything else, showing the
//! generated frame or the last real one, and the HUD and menus on top of it, which are drawn
//! every update at the display's rate and never interpolated.
//!
//! **Time.** The world's simulation runs on real updates only (`Time<Virtual>` is paused on
//! the others and runs at double speed on the real ones), so the motion vectors, which Bevy takes
//! from the last frame the world moved, span exactly one real frame; `FrameCount`, which the
//! temporal upscalers jitter by, counts real frames too.
//!
//! **When it runs.** The player turns it on (`frame_generation = "on"` under `[graphics]`); it
//! needs FSR 2 or DLSS (their motion vectors and depth), a vsync present mode and the world camera
//! alone on the window. While it runs the [`governor`] watches whether the cap holds, and turns it
//! off (and tries again later) when it does not.

pub mod governor;
mod render;

use bevy::{
    app::{App, AppExit, Last, Plugin, Update},
    camera::{Camera, ImageRenderTarget, RenderTarget},
    diagnostic::{FrameCount, update_frame_count},
    ecs::{
        change_detection::DetectChanges,
        component::Component,
        entity::Entity,
        query::{With, Without},
        resource::Resource,
        schedule::IntoScheduleConfigs,
        message::MessageWriter,
        system::{Commands, Local, Query, Res, ResMut},
    },
    image::Image,
    asset::{Assets, Handle, RenderAssetUsages},
    math::UVec2,
    render::{
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::TextureFormat,
    },
    time::{Real, Time, Virtual},
    ui::{IsDefaultUiCamera, Node, PositionType, Val, GlobalZIndex, widget::ImageNode},
    window::{PresentMode, PrimaryWindow, Window, WindowRef},
    camera::Camera2d,
    render::view::Msaa,
};

use crate::{WorldCamera, upscale};
use governor::Governor;

/// The generated image's format as the pass draws it (a view of an `Rgba8Unorm` texture, as for a
/// camera target) and the depth image's.
pub const GENERATED_VIEW_FORMAT: TextureFormat = TextureFormat::Rgba8UnormSrgb;
pub const DEPTH_FORMAT: TextureFormat = TextureFormat::R32Float;

/// Marks the world camera while it draws for frame generation (the render side reads it).
#[derive(Component, Clone, Copy, Default, bevy::render::extract_component::ExtractComponent)]
#[extract_app(bevy::render::RenderApp)]
pub struct FrameGenCamera;

/// The camera that draws the window while frame generation runs.
#[derive(Component)]
struct Presenter;

/// The full-window image under the HUD.
#[derive(Component)]
struct Shown;

/// What the player asked for (`[graphics] frame_generation`).
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Settings {
    pub enabled: bool,
}

/// What the player can see of it (the Graphics screen says it).
#[derive(Resource, Clone, Copy, PartialEq, Debug, Default)]
pub struct Status {
    /// frames are being generated now
    pub running: bool,
    /// why it is not, when it was asked for
    pub why_not: Option<WhyNot>,
    /// seconds until it tries again, after the cap was missed
    pub retry_in: f32,
    /// the frame this update puts on screen is a generated one. Rendering is pipelined, so the frame
    /// made in a real update (the interpolated one) reaches the screen during the update after it, and
    /// this is true in that update: it is where the HUD's per-frame times line up with what is shown.
    pub generated_frame: bool,
}

/// The system that drives frame generation each update, for ordering other systems against it (the HUD's
/// report of generated frames runs after it).
#[derive(bevy::ecs::schedule::SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FrameGenSystems;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WhyNot {
    /// the upscaler is not FSR 2 or DLSS
    NeedsTemporalUpscaler,
    /// the display is not on a vsync present mode (or this is the browser)
    NeedsVsync,
    /// something else draws on the window (the intro)
    Busy,
    /// the frame rate would not hold at half the refresh rate; it tries again
    CapMissed,
}

impl WhyNot {
    pub fn text(self) -> &'static str {
        match self {
            WhyNot::NeedsTemporalUpscaler => "Needs FSR 2 or DLSS",
            WhyNot::NeedsVsync => "Needs vsync on",
            WhyNot::Busy => "Starts when the game does",
            WhyNot::CapMissed => "Paused: frame rate too low",
        }
    }
}

/// The images: the world drawn into one of two in turn, the generated frame, and the depth of each real frame
/// (the pass keeps the last one's to match surfaces between the two).
#[derive(Clone)]
pub struct Targets {
    pub real: [Handle<Image>; 2],
    pub generated: Handle<Image>,
    pub depth: [Handle<Image>; 2],
}

/// This update, as the render world needs it (copied across every update: rendering is pipelined,
/// so the render world draws update n while the main world is on n+1).
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(bevy::render::RenderApp)]
pub struct FrameState {
    pub active: bool,
    /// this update draws the world (and the generated frame)
    pub real: bool,
    /// which of the two images this real frame goes in
    pub slot: usize,
    /// there is no frame before this one to blend with
    pub reset: bool,
    pub targets: Option<Targets>,
}

struct Rig {
    targets: Targets,
    size: UVec2,
    presenter: Entity,
    shown: Entity,
    /// updates since it started: even ones are real
    index: u64,
    /// real frames drawn
    reals: u64,
    /// how long the last real update took
    last_real: f32,
}

#[derive(Resource)]
struct State {
    rig: Option<Rig>,
    governor: Governor,
    /// `VOX_FRAMEGEN_PIN=1`: the governor never turns it off (to look at, or time, a machine that
    /// cannot hold the cap)
    pinned: bool,
}

impl Default for State {
    fn default() -> Self {
        State { rig: None, governor: Governor::default(), pinned: std::env::var("VOX_FRAMEGEN_PIN").is_ok_and(|v| !v.is_empty() && v != "0") }
    }
}

pub struct FrameGenPlugin;

impl Plugin for FrameGenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Settings>()
            .init_resource::<Status>()
            .init_resource::<FrameState>()
            .init_resource::<State>()
            .add_plugins(ExtractResourcePlugin::<FrameState>::default())
            .add_systems(Update, drive.in_set(FrameGenSystems))
            // after the frame counter: a generated update gives its tick back
            .add_systems(Last, pace_time.after(update_frame_count));
        render::build(app);
    }
}

/// Every camera but the world's and the presenter's.
type OtherCameras = (With<Camera>, Without<WorldCamera>, Without<Presenter>);

/// Why the world camera cannot run frame generation right now, if it cannot.
fn blocked(
    cams: &Query<(Option<&upscale::Upscale>, Option<&upscale::DlssOn>), With<WorldCamera>>,
    window: Option<&Window>,
    others: &Query<&RenderTarget, OtherCameras>,
) -> Option<WhyNot> {
    let Ok((up, dlss)) = cams.single() else { return Some(WhyNot::Busy) };
    if !(dlss.is_some() || up.is_some_and(|u| u.temporal)) {
        return Some(WhyNot::NeedsTemporalUpscaler);
    }
    let Some(window) = window else { return Some(WhyNot::Busy) };
    let vsync = matches!(window.present_mode, PresentMode::Fifo | PresentMode::FifoRelaxed | PresentMode::AutoVsync);
    if cfg!(target_arch = "wasm32") || !vsync {
        return Some(WhyNot::NeedsVsync);
    }
    if window.physical_width() == 0 || window.physical_height() == 0 || others.iter().any(|t| matches!(t, RenderTarget::Window(_))) {
        return Some(WhyNot::Busy);
    }
    None
}

fn target_image(size: UVec2, format: TextureFormat, view: Option<TextureFormat>) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, format, view);
    // nothing to upload (it is drawn into before it is read) and nothing the CPU reads
    image.data = None;
    image.copy_on_resize = false;
    // so a picture of it can be taken (`VOX_FRAMEGEN_DUMP`)
    image.texture_descriptor.usage |= bevy::render::render_resource::TextureUsages::COPY_SRC;
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image
}

#[allow(clippy::too_many_arguments)]
fn drive(
    mut commands: Commands,
    settings: Res<Settings>,
    mut state: ResMut<State>,
    mut status: ResMut<Status>,
    mut frame: ResMut<FrameState>,
    real: Res<Time<Real>>,
    mut virtual_time: ResMut<Time<Virtual>>,
    mut images: ResMut<Assets<Image>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    monitors: Query<(&bevy::window::Monitor, bevy::ecs::query::Has<bevy::window::PrimaryMonitor>)>,
    cam_info: Query<(Option<&upscale::Upscale>, Option<&upscale::DlssOn>), With<WorldCamera>>,
    others: Query<&RenderTarget, OtherCameras>,
    mut world_cam: Query<(Entity, &mut Camera), With<WorldCamera>>,
    mut shown: Query<&mut ImageNode, With<Shown>>,
    mut dump: Local<Dump>,
    mut exit: MessageWriter<AppExit>,
) {
    let dt = real.delta_secs();
    // the frame a real update made is the one shown by the update after it (unless it was a plain copy of the real frame)
    let prev_made_generated = frame.active && frame.real && !frame.reset;
    status.generated_frame = false;
    let window = windows.single().ok();
    // the display's own interval where the system says it: the primary monitor's, else the first listed
    // (which monitor the window is on is not known here)
    let refresh = monitors
        .iter()
        .max_by_key(|(_, primary)| *primary)
        .and_then(|(m, _)| m.refresh_rate_millihertz)
        .filter(|mhz| *mhz > 0)
        .map(|mhz| 1000.0 / mhz as f32);
    let state = &mut *state;
    if settings.is_changed() {
        state.governor.reset();
    }
    let block = if settings.enabled { blocked(&cam_info, window, &others) } else { None };
    let can = settings.enabled && block.is_none();
    let size = window.map_or(UVec2::ZERO, |w| UVec2::new(w.physical_width(), w.physical_height()));

    // the governor's verdict decides while it runs; while it waits, the clock runs
    if state.rig.is_none() && can {
        state.governor.idle(dt);
    }
    let want = can && state.governor.running();
    let resized = state.rig.as_ref().is_some_and(|r| r.size != size);
    if state.rig.is_some() && (!want || resized) {
        crate::note!("[framegen] off ({})", if resized { "the window changed size" } else if !can { "not possible now" } else { "the cap was missed" });
        disengage(&mut commands, state, &mut virtual_time, &mut world_cam);
        *frame = FrameState::default();
    }
    if state.rig.is_none()
        && want
        && let (Some(window), Ok((cam, _))) = (window, world_cam.single())
    {
        crate::note!("[framegen] on at {}x{} (display refresh: {})", size.x, size.y, refresh.map_or_else(|| "unknown".to_string(), |r| format!("{:.2} Hz", 1.0 / r)));
        engage(&mut commands, state, &mut images, window, cam, size);
    }
    status.running = state.rig.is_some();
    status.why_not = match (settings.enabled, block) {
        (false, _) => None,
        (true, Some(why)) => Some(why),
        (true, None) if !state.governor.running() => Some(WhyNot::CapMissed),
        (true, None) => None,
    };
    status.retry_in = state.governor.wait_left();

    let Some(rig) = state.rig.as_mut() else { return };
    let this_real = rig.index.is_multiple_of(2);
    let first = rig.index == 0;
    if this_real && rig.index >= 2 {
        // `dt` is how long the generated update before this took, and `last_real` the real one
        if !state.pinned && !state.governor.pair(rig.last_real, dt, refresh).eq(&governor::Verdict::On) {
            // the cap is not holding: the next update draws the window as it was
            status.running = false;
            status.why_not = Some(WhyNot::CapMissed);
            status.retry_in = state.governor.wait_left();
            crate::note!("[framegen] off: the cap was missed; trying again in {:.0} s", state.governor.wait_left());
            disengage(&mut commands, state, &mut virtual_time, &mut world_cam);
            *frame = FrameState::default();
            return;
        }
    } else if !this_real {
        rig.last_real = dt;
    }
    status.generated_frame = !this_real && prev_made_generated;
    let slot = (rig.reals % 2) as usize;
    if this_real {
        rig.reals += 1;
    }
    let slot = if this_real { slot } else { 1 - slot };
    if let Ok((cam, mut camera)) = world_cam.single_mut() {
        camera.is_active = this_real;
        if this_real {
            commands.entity(cam).insert(RenderTarget::Image(ImageRenderTarget {
                handle: rig.targets.real[slot].clone(),
                scale_factor: window.map_or(1.0, |w| w.scale_factor()),
            }));
        }
    }
    if let Ok(mut node) = shown.single_mut() {
        node.image = if this_real { rig.targets.generated.clone() } else { rig.targets.real[slot].clone() };
    }
    *frame = FrameState { active: true, real: this_real, slot, reset: first || resized, targets: Some(rig.targets.clone()) };
    dump.step(&mut commands, rig, this_real, slot, &mut exit);
    rig.index += 1;
}

fn engage(commands: &mut Commands, state: &mut State, images: &mut Assets<Image>, window: &Window, cam: Entity, size: UVec2) {
    let mut real = || images.add(target_image(size, TextureFormat::Rgba8Unorm, Some(GENERATED_VIEW_FORMAT)));
    let (r0, r1, generated) = (real(), real(), real());
    let mut depth = || images.add(target_image(size, DEPTH_FORMAT, None));
    let (d0, d1) = (depth(), depth());
    let targets = Targets { real: [r0.clone(), r1], generated: generated.clone(), depth: [d0, d1] };
    let scale_factor = window.scale_factor();
    // the HUD and menus are drawn by the presenter, so they follow it
    commands.entity(cam).remove::<IsDefaultUiCamera>().insert((
        FrameGenCamera,
        RenderTarget::Image(ImageRenderTarget { handle: r0, scale_factor }),
    ));
    let presenter = commands
        .spawn((Camera2d, Camera { order: 100, ..Default::default() }, Msaa::Off, IsDefaultUiCamera, Presenter, bevy::ecs::name::Name::new("framegen presenter")))
        .id();
    let shown = commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..Default::default() },
            ImageNode::new(generated),
            GlobalZIndex(i32::MIN),
            bevy::picking::Pickable::IGNORE,
            Shown,
            bevy::ecs::name::Name::new("framegen frame"),
        ))
        .id();
    state.rig = Some(Rig { targets, size, presenter, shown, index: 0, reals: 0, last_real: 0.0 });
}

fn disengage(commands: &mut Commands, state: &mut State, time: &mut Time<Virtual>, world_cam: &mut Query<(Entity, &mut Camera), With<WorldCamera>>) {
    let Some(rig) = state.rig.take() else { return };
    commands.entity(rig.presenter).despawn();
    commands.entity(rig.shown).despawn();
    if let Ok((cam, mut camera)) = world_cam.single_mut() {
        camera.is_active = true;
        commands.entity(cam).remove::<FrameGenCamera>().insert((RenderTarget::Window(WindowRef::Primary), IsDefaultUiCamera));
    }
    time.unpause();
    time.set_relative_speed(1.0);
}

/// Sets the clock for the next update: real updates run the world at double speed (they stand for
/// two updates), generated ones pause it. A generated update gives back its tick of `FrameCount`.
fn pace_time(state: Res<State>, mut time: ResMut<Time<Virtual>>, mut count: ResMut<FrameCount>) {
    let Some(rig) = state.rig.as_ref() else { return };
    // `drive` has already counted this update: `index` is the next one's
    let this_real = (rig.index - 1).is_multiple_of(2);
    if !this_real {
        count.0 = count.0.wrapping_sub(1);
    }
    if rig.index.is_multiple_of(2) {
        time.unpause();
        time.set_relative_speed(2.0);
    } else {
        time.pause();
    }
}

/// `VOX_FRAMEGEN_DUMP=<folder>` (native only): after `VOX_FRAMEGEN_DUMP_AT` real frames (default 90)
/// it saves the real frame before (`prev.png`), the generated frame between (`gen.png`) and the real
/// frame after (`curr.png`) as the pass made them (no HUD), then quits. For looking at the
/// interpolation's quality.
#[derive(Default)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // only the native dump uses them
pub struct Dump {
    asked: bool,
    folder: Option<std::path::PathBuf>,
    at: u64,
    done_at: Option<u64>,
}

impl Dump {
    fn step(&mut self, commands: &mut Commands, rig: &Rig, real: bool, slot: usize, exit: &mut MessageWriter<AppExit>) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use bevy::render::gpu_readback::{Readback, ReadbackComplete};
            if !self.asked {
                self.asked = true;
                self.folder = std::env::var_os("VOX_FRAMEGEN_DUMP").map(Into::into);
                self.at = std::env::var("VOX_FRAMEGEN_DUMP_AT").ok().and_then(|v| v.parse().ok()).unwrap_or(90);
            }
            let Some(folder) = &self.folder else { return };
            if let Some(at) = self.done_at {
                if rig.index > at + 20 {
                    exit.write(AppExit::Success);
                }
                return;
            }
            // on the generated update after real frame `at`: all three are drawn by now
            if !real && rig.reals == self.at {
                let _ = std::fs::create_dir_all(folder);
                let (w, h) = (rig.size.x, rig.size.y);
                for (name, handle) in [("prev", &rig.targets.real[1 - slot]), ("gen", &rig.targets.generated), ("curr", &rig.targets.real[slot])] {
                    let path = folder.join(format!("{name}.png"));
                    commands.spawn(Readback::texture(handle.clone())).observe(move |t: bevy::ecs::observer::On<ReadbackComplete>, mut commands: Commands| {
                        // once: a readback repeats every frame until it is removed
                        commands.entity(t.entity).despawn();
                        let Ok(file) = std::fs::File::create(&path) else { return };
                        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
                        enc.set_color(png::ColorType::Rgba);
                        enc.set_depth(png::BitDepth::Eight);
                        if let Ok(mut writer) = enc.write_header() {
                            let _ = writer.write_image_data(&t.data);
                        }
                    });
                }
                crate::note!("[framegen] dump: real frames {} and {} (the {}th and {}th real updates since it began)", rig.reals - 1, rig.reals, rig.reals - 1, rig.reals);
                self.done_at = Some(rig.index);
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (commands, rig, real, slot, exit);
    }
}
