//! The game's own rows in the F3 performance overlay (`vox_hud`, added in `lib.rs`): the mesh work,
//! what came in from the world, the link's status and the far rings' backlog. The overlay measures
//! the frame times, the GPU and the memory itself; these rows come from the last whole second of
//! the session's performance record (`perf.rs`), so what they show is what `perf.json` keeps.

use bevy::prelude::*;
use vox_hud::{PerfHudExtras, PerfHudSystems};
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
    }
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
