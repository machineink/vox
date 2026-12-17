//! The game's own rows in the F3 performance overlay (`vox_hud`, added in `lib.rs`): the mesh work,
//! what came in from the world, the link's status and the far rings' backlog. The overlay measures
//! the frame times, the GPU and the memory itself; these rows come from the last whole second of
//! the session's performance record (`perf.rs`), so what they show is what `perf.json` keeps.
//!
//! It also adds a fourth step to F3, after the compact panel and before it hides: one small line
//! of text, `60 fps 16.6 ms | gpu 6.2 ms | vram 1.3 GB | ram 0.6 GB | low`, for play on a handheld
//! where a panel is in the way. F3 then steps full, compact, line, hidden. The game has no DLSS or
//! FSR upscaler to report, so the line has none.

use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
    render::renderer::RenderDevice,
};
use vox_hud::{PerfHudConfig, PerfHudExtras, PerfHudMode, PerfHudSystems};
use vox_support::perf::Second;
use vox_world::client::{FarStats, WorldClient};

use crate::perf::PerfRecord;

/// How often the rows are rewritten, in real seconds: the record folds once a second.
const EVERY: f32 = 1.0;

/// Fills the overlay's game rows. Does nothing where the overlay is left out (watching,
/// measurement runs, pictures).
pub struct OverlayPlugin;

impl Plugin for OverlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MiniHud>()
            .add_systems(Startup, spawn_mini)
            // F3 on the line steps to hidden: set the panel to compact first, and the hud's own
            // toggle (in `Sample`) then takes it to hidden in the same frame
            .add_systems(Update, line_leaves.before(PerfHudSystems::Sample))
            // F3 on the compact panel hides it: the line takes its place
            .add_systems(Update, (line_arrives, update_mini).chain().after(PerfHudSystems::Sample))
            .add_systems(Update, refresh.before(PerfHudSystems::Refresh));
    }
}

/// Whether the one-line overlay is the step F3 is on.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct MiniHud {
    pub on: bool,
}

/// The line's text node.
#[derive(Component)]
struct MiniLine;

/// The line's frame: top right, as the panel is, small and dim.
fn spawn_mini(mut commands: Commands) {
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, top: px(6), right: px(6), padding: UiRect::axes(px(5), px(2)), display: Display::None, ..default() },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
            GlobalZIndex(900),
            MiniLine,
        ))
        .with_children(|p| {
            p.spawn((Text::new(""), TextFont { font_size: bevy::text::FontSize::Px(11.0), ..default() }, TextColor(Color::srgb(0.85, 0.92, 1.0))));
        });
}

/// F3 pressed while the line shows: the next step is hidden, which the panel's own cycle makes from
/// compact.
fn line_leaves(keys: Option<Res<ButtonInput<KeyCode>>>, mut mini: ResMut<MiniHud>, cfg: Option<ResMut<PerfHudConfig>>) {
    let (Some(keys), Some(mut cfg)) = (keys, cfg) else { return };
    if mini.on && cfg.toggle_key.is_some_and(|k| keys.just_pressed(k)) {
        mini.on = false;
        cfg.enabled = true;
        cfg.mode = PerfHudMode::Compact;
    }
}

/// F3 pressed on the compact panel: the cycle hid it, and the line shows instead.
fn line_arrives(keys: Option<Res<ButtonInput<KeyCode>>>, mut mini: ResMut<MiniHud>, cfg: Option<Res<PerfHudConfig>>, mut was: Local<(bool, Option<PerfHudMode>)>) {
    let Some(cfg) = cfg else { return };
    let pressed = keys.is_some_and(|k| cfg.toggle_key.is_some_and(|key| k.just_pressed(key)));
    if pressed && was.0 && was.1 == Some(PerfHudMode::Compact) && !cfg.enabled {
        mini.on = true;
    }
    *was = (cfg.enabled, Some(cfg.mode));
}

/// Rewrites the line twice a second while it shows, and shows or hides its frame.
#[allow(clippy::too_many_arguments)]
fn update_mini(
    mini: Res<MiniHud>,
    real: Res<Time<Real>>,
    store: Option<Res<DiagnosticsStore>>,
    device: Option<Res<RenderDevice>>,
    render: Option<Res<vox_world::WorldRender>>,
    mut frame: Query<(&mut Node, &Children), With<MiniLine>>,
    mut texts: Query<&mut Text>,
    mut last: Local<f32>,
) {
    let Ok((mut node, children)) = frame.single_mut() else { return };
    node.display = if mini.on { Display::Flex } else { Display::None };
    let now = real.elapsed_secs();
    if !mini.on || now - *last < 0.5 {
        return;
    }
    *last = now;
    let fps = store.as_deref().and_then(|s| s.get(&FrameTimeDiagnosticsPlugin::FPS)).and_then(|d| d.smoothed());
    let ms = store.as_deref().and_then(|s| s.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)).and_then(|d| d.smoothed());
    let gpu = crate::perf::gpu_ms(store.as_deref());
    let vram = vram_mb(device.as_deref());
    let level = render.as_deref().map(|r| r.level.name().to_string());
    let line = mini_line(fps, ms, gpu, vram, ram_mb(), level.as_deref());
    if let Some(mut t) = children.first().and_then(|c| texts.get_mut(*c).ok()) {
        t.0 = line;
    }
}

/// The GPU's memory in use, MiB: the card's own count where the amdgpu driver gives it, else what the
/// GPU allocator holds (Vulkan and Direct3D 12). None where neither says.
fn vram_mb(device: Option<&RenderDevice>) -> Option<f64> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        for i in 0..4 {
            if let Some(bytes) = std::fs::read_to_string(format!("/sys/class/drm/card{i}/device/mem_info_vram_used")).ok().and_then(|t| t.trim().parse::<f64>().ok()) {
                return Some(bytes / 1_048_576.0);
            }
        }
        device?.wgpu_device().generate_allocator_report().map(|r| r.total_allocated_bytes as f64 / 1_048_576.0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = device;
        None
    }
}

/// This process's resident memory, MiB (native only).
fn ram_mb() -> Option<f64> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Some(crate::measure::resident_kb() as f64 / 1024.0).filter(|m| *m > 0.0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

/// The line: what it knows, in a fixed order, with a dash for what it does not.
fn mini_line(fps: Option<f64>, ms: Option<f64>, gpu: Option<f32>, vram_mb: Option<f64>, ram_mb: Option<f64>, level: Option<&str>) -> String {
    let gb = |mb: Option<f64>| mb.map_or("-".to_string(), |m| format!("{:.1} GB", m / 1024.0));
    let mut parts = vec![
        format!("{} fps {} ms", fps.map_or("-".to_string(), |f| format!("{f:.0}")), ms.map_or("-".to_string(), |m| format!("{m:.1}"))),
        format!("gpu {} ms", gpu.map_or("-".to_string(), |g| format!("{g:.1}"))),
        format!("vram {}", gb(vram_mb)),
        format!("ram {}", gb(ram_mb)),
    ];
    if let Some(l) = level {
        parts.push(l.to_string());
    }
    parts.join(" | ")
}

fn refresh(
    real: Res<Time<Real>>,
    perf: Res<PerfRecord>,
    link: Option<Res<WorldClient>>,
    far: Option<Res<FarStats>>,
    hud: Option<ResMut<PerfHudExtras>>,
    mut last: Local<f32>,
) {
    let Some(mut hud) = hud else { return };
    let now = real.elapsed_secs();
    if now - *last < EVERY {
        return;
    }
    *last = now;
    let status = link.as_ref().map(|w| w.status.as_str()).unwrap_or("");
    let backlog = far.as_ref().map(|f| f.backlog).unwrap_or(0);
    for (label, value) in rows(perf.last(), status, backlog) {
        hud.set_setting(label, value);
    }
}

/// The game's rows for one second: the mesh work and its backlog, what came in from the world, the
/// link's status and the far rings' backlog. The rates are per second because each record second
/// is one second's work. Before the first second the record's rows read "-".
fn rows(s: Option<&Second>, status: &str, far_backlog: usize) -> [(&'static str, String); 4] {
    let (mesh, incoming) = match s {
        Some(s) => (
            format!("{:.1} ms, backlog {}", s.mesh_ms, s.mesh_backlog),
            format!("{} chunks/s, {:.1} KB/s, {} light/s", s.chunks_in, s.bytes_in as f64 / 1024.0, s.light_in),
        ),
        None => ("-".into(), "-".into()),
    };
    let link = if status.is_empty() { "-" } else { status };
    [("MESH", mesh), ("IN", incoming), ("LINK", link.to_string()), ("FAR BACKLOG", far_backlog.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Second {
        Second {
            t: 12.0,
            frames: 58,
            frame_ms_min: 14.0,
            frame_ms_med: 16.6,
            frame_ms_max: 31.5,
            cpu_ms: None,
            gpu_ms: Some(4.5),
            mesh_ms: 2.5,
            mesh_backlog: 17,
            chunks_in: 3,
            bytes_in: 2048,
            light_in: 5,
        }
    }

    #[test]
    fn the_line_has_a_dash_for_what_it_does_not_know() {
        assert_eq!(mini_line(Some(59.6), Some(16.8), Some(6.24), Some(1331.0), Some(615.0), Some("low")), "60 fps 16.8 ms | gpu 6.2 ms | vram 1.3 GB | ram 0.6 GB | low");
        assert_eq!(mini_line(None, None, None, None, None, None), "- fps - ms | gpu - ms | vram - | ram -");
    }

    /// F3 steps full, compact, the line, hidden, and back to full.
    #[test]
    fn f3_steps_through_the_line() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<MiniHud>()
            .insert_resource(PerfHudConfig { mode: PerfHudMode::Full, ..default() })
            .add_systems(Update, line_leaves.before(PerfHudSystems::Sample))
            .add_systems(Update, vox_hud_toggle.in_set(PerfHudSystems::Sample))
            .add_systems(Update, line_arrives.after(PerfHudSystems::Sample));
        let mut state = Vec::new();
        for _ in 0..5 {
            {
                let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keys.clear();
                keys.press(KeyCode::F3);
            }
            app.update();
            let cfg = app.world().resource::<PerfHudConfig>();
            state.push((cfg.enabled, cfg.mode, app.world().resource::<MiniHud>().on));
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::F3);
        }
        // from Full: compact, the line (panel hidden, line on), hidden, full, compact
        assert_eq!(
            state,
            vec![
                (true, PerfHudMode::Compact, false),
                (false, PerfHudMode::Compact, true),
                (false, PerfHudMode::Compact, false),
                (true, PerfHudMode::Full, false),
                (true, PerfHudMode::Compact, false),
            ]
        );
    }

    /// The panel's own toggle, as vox_hud writes it (`ui::toggle` is private to the crate).
    fn vox_hud_toggle(keys: Res<ButtonInput<KeyCode>>, mut cfg: ResMut<PerfHudConfig>) {
        if keys.just_pressed(KeyCode::F3) {
            cfg.cycle();
        }
    }

    #[test]
    fn the_rows_have_the_second_the_link_and_the_far_backlog() {
        let r = rows(Some(&sample()), "In yard", 9);
        let got: Vec<(&str, &str)> = r.iter().map(|(l, v)| (*l, v.as_str())).collect();
        assert_eq!(
            got,
            vec![
                ("MESH", "2.5 ms, backlog 17"),
                ("IN", "3 chunks/s, 2.0 KB/s, 5 light/s"),
                ("LINK", "In yard"),
                ("FAR BACKLOG", "9"),
            ]
        );
    }

    #[test]
    fn dashes_before_the_first_second_and_for_no_status() {
        let r = rows(None, "", 0);
        assert_eq!(r[0].1, "-");
        assert_eq!(r[1].1, "-");
        assert_eq!(r[2].1, "-");
        assert_eq!(r[3].1, "0");
    }
}
