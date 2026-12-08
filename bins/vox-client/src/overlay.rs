//! The F3 performance overlay: a few lines of text under the frame rate, top right. It shows the
//! last whole second of the session's performance record (`perf.rs`), the link's status and the
//! far rings' backlog. It keeps no numbers of its own, so what it shows is what `perf.json` keeps.
//! Hidden until F3 is pressed.

use bevy::prelude::*;
use vox_support::perf::Second;
use vox_world::client::{FarStats, WorldClient};

use crate::perf::PerfRecord;

/// The key that shows and hides the overlay. A raw key, not an action: it is a developer's tool,
/// not a binding a player sets.
const TOGGLE: KeyCode = KeyCode::F3;
/// How often the text is rewritten, in real seconds: the record folds once a second.
const EVERY: f32 = 1.0;

/// Adds the overlay. It is spawned hidden; F3 toggles it.
pub struct OverlayPlugin;

impl Plugin for OverlayPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn).add_systems(Update, (toggle, refresh).chain());
    }
}

#[derive(Component)]
struct OverlayText;

/// The overlay's text, top right, under the frame rate (which sits at 8 px with its padding).
fn spawn(mut commands: Commands) {
    commands.spawn((
        Text::new(""),
        TextFont { font_size: bevy::text::FontSize::Px(14.0), ..default() },
        TextColor(Color::srgb(0.95, 0.95, 0.95)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(44.0),
            right: Val::Px(8.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.05, 0.08, 0.55)),
        Visibility::Hidden,
        OverlayText,
    ));
}

/// F3 shows the overlay if it is hidden and hides it if it is shown.
fn toggle(keys: Res<ButtonInput<KeyCode>>, mut q: Query<&mut Visibility, With<OverlayText>>) {
    if !keys.just_pressed(TOGGLE) {
        return;
    }
    for mut v in &mut q {
        *v = if *v == Visibility::Visible { Visibility::Hidden } else { Visibility::Visible };
    }
}

/// Rewrites the text once a second, and at once when the overlay is shown, so it never shows a
/// blank or an old second for longer than the wait.
fn refresh(
    real: Res<Time<Real>>,
    perf: Res<PerfRecord>,
    link: Option<Res<WorldClient>>,
    far: Option<Res<FarStats>>,
    shown: Query<(), (Changed<Visibility>, With<OverlayText>)>,
    mut last: Local<f32>,
    mut q: Query<(&mut Text, &Visibility), With<OverlayText>>,
) {
    let now = real.elapsed_secs();
    if now - *last < EVERY && shown.is_empty() {
        return;
    }
    // hidden (the default): no text to lay out every second
    if q.iter().all(|(_, v)| *v == Visibility::Hidden) {
        return;
    }
    *last = now;
    let status = link.as_ref().map(|w| w.status.as_str()).unwrap_or("");
    let backlog = far.as_ref().map(|f| f.backlog).unwrap_or(0);
    let text = match perf.last() {
        Some(s) => lines(s, status, backlog).join("\n"),
        None => "waiting for the first second".to_string(),
    };
    for (mut t, _) in &mut q {
        t.0.clone_from(&text);
    }
}

/// The overlay's lines for one second: the frame times (the median and the worst frame), the GPU
/// time when the diagnostics measured it, the mesh work and its backlog, what came in from the
/// world, the link's status and the far rings' backlog. There is no ping in the client, so none is
/// shown. The rates are per second because each record second is one second's work.
fn lines(s: &Second, status: &str, far_backlog: usize) -> Vec<String> {
    let mut out = vec![
        format!("fps {}", s.frames),
        format!("frame ms  median {:.1}  worst {:.1}", s.frame_ms_med, s.frame_ms_max),
    ];
    if let Some(gpu) = s.gpu_ms {
        out.push(format!("gpu ms    {gpu:.1}"));
    }
    out.push(format!("mesh ms {:.1}  backlog {}", s.mesh_ms, s.mesh_backlog));
    out.push(format!("in  chunks/s {}  KB/s {:.1}  light/s {}", s.chunks_in, s.bytes_in as f64 / 1024.0, s.light_in));
    let link = if status.is_empty() { "-" } else { status };
    out.push(format!("link {link}"));
    out.push(format!("far backlog {far_backlog}"));
    out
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
    fn the_text_has_the_second_the_link_and_the_far_backlog() {
        assert_eq!(
            lines(&sample(), "In yard", 9),
            vec![
                "fps 58",
                "frame ms  median 16.6  worst 31.5",
                "gpu ms    4.5",
                "mesh ms 2.5  backlog 17",
                "in  chunks/s 3  KB/s 2.0  light/s 5",
                "link In yard",
                "far backlog 9",
            ]
        );
    }

    #[test]
    fn no_gpu_line_without_a_gpu_time_and_a_dash_for_no_status() {
        let s = Second { gpu_ms: None, ..sample() };
        let text = lines(&s, "", 0);
        assert_eq!(text.len(), 6, "the gpu line is left out");
        assert!(!text.iter().any(|l| l.starts_with("gpu")));
        assert_eq!(text[4], "link -");
        assert_eq!(text[5], "far backlog 0");
    }
}
