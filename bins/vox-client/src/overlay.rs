//! The game's own rows in the F3 performance overlay (`vox_hud`, added in `lib.rs`): the mesh work,
//! what came in from the world, the link's status and the far rings' backlog. The overlay measures
//! the frame times, the GPU and the memory itself; these rows come from the last whole second of
//! the session's performance record (`perf.rs`), so what they show is what `perf.json` keeps.
//!
//! F3 steps the overlay full, compact, mini (one line: frame rate, frame time, GPU time, VRAM, RAM,
//! ping, then the settings below) and hidden. The line is `vox_hud`'s `PerfHudMode::Mini`; the
//! game adds its quality level and detail profile to it, and leaves its own rows (mesh work,
//! what came in, the link, the far backlog) to the larger panels, where there is room.

use bevy::prelude::*;
use vox_hud::{FrameGeneration, FrameGenerationState, PerfHudConfig, PerfHudExtras, PerfHudMode, PerfHudSystems};
use vox_world::framegen::{FrameGenSystems, Settings as FrameGenSettings, Status as FrameGenStatus, WhyNot};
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
        app.add_systems(Update, refresh.before(PerfHudSystems::Refresh));
        // tells the overlay about generated frames, in the update that shows them (see `frame_generation`)
        app.add_systems(Update, frame_generation.after(FrameGenSystems).before(PerfHudSystems::Sample));
    }
}

/// What the overlay should say about frame generation: Running while frames are being made, Paused when
/// it is on in the settings but the governor has it off (the frame rate was too low), Off otherwise (also
/// when it cannot run here, which the Graphics screen says). `Status::generated_frame` is true in the
/// update that puts a generated frame on screen: rendering is pipelined, so the frame a real update
/// interpolates is shown during the update after it, and that is the one marked, so the overlay's
/// per-frame times and colours line up with what the display got.
fn frame_generation(status: Option<Res<FrameGenStatus>>, settings: Option<Res<FrameGenSettings>>, generation: Option<ResMut<FrameGeneration>>) {
    let (Some(status), Some(mut generation)) = (status, generation) else { return };
    let want = if status.running {
        FrameGenerationState::Running
    } else if settings.is_some_and(|s| s.enabled) && status.why_not == Some(WhyNot::CapMissed) {
        FrameGenerationState::Paused
    } else {
        FrameGenerationState::Off
    };
    if generation.state != want {
        generation.state = want;
    }
    if status.running && status.generated_frame {
        generation.mark_generated();
    }
}

#[allow(clippy::too_many_arguments)]
fn refresh(
    real: Res<Time<Real>>,
    perf: Res<PerfRecord>,
    link: Option<Res<WorldClient>>,
    far: Option<Res<FarStats>>,
    hud: Option<ResMut<PerfHudExtras>>,
    cfg: Option<Res<PerfHudConfig>>,
    render: Option<Res<vox_world::WorldRender>>,
    detail: Option<Res<vox_world::detail::Detail>>,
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
    // what the line shows of the game: its quality level and detail profile (the line has room for
    // little else, so the mini step leaves the rows below out and the larger panels have them)
    if let Some(r) = render.as_deref() {
        hud.set_setting("QUALITY", r.level.name().to_uppercase());
    }
    if let Some(d) = detail.as_deref() {
        hud.set_setting("PROFILE", format!("{:?}", d.profile).to_uppercase());
    }
    let mini = cfg.as_deref().is_some_and(|c| c.mode == PerfHudMode::Mini);
    for (label, value) in rows(perf.last(), status, backlog) {
        if mini {
            hud.remove_setting(label);
        } else {
            hud.set_setting(label, value);
        }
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
