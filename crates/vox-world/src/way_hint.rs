//! A hint at the top of the screen toward the nearest waypoint you have not found yet in this world
//! (docs/design/waypoints.md, "Finding them"): a tick at its bearing, a "?" and the rough distance.
//! It gives a direction and a distance to the nearest one only, not a map; found waypoints get none
//! (the Travel screen covers them). The maths is plain functions, tested without Bevy.
//!
//! Camera convention: `cam_yaw` 0 looks toward -z and the facing is `(-sin yaw, 0, -cos yaw)`, so a
//! larger yaw turns left; a target's bearing is `atan2(-dx, -dz)` and "left of the view" is positive.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::*;
use vox_core::BLOCK_M;
use vox_core::entity::EntityId;

use crate::{
    client::{ArrivalVeil, WorldClient, waypoints},
    entities::WorldEntities,
    input::{UiMode, hints::HintStyle},
};

/// How far away an unfound waypoint is hinted at, metres.
pub const HINT_RANGE_M: f32 = 200.0;
/// Inside this the hint is at full strength, metres; it fades to [`FAINTEST`] at the range.
pub const HINT_NEAR_M: f32 = 40.0;
/// The alpha of a hint at the edge of the range.
pub const FAINTEST: f32 = 0.3;
/// The strip's half-width as a share of the screen's width; a bearing of 90 degrees reaches its end.
const STRIP_HALF: f32 = 0.15;

/// `a` turned into (-PI, PI].
pub fn wrap_pi(a: f32) -> f32 {
    let r = (a + PI).rem_euclid(TAU) - PI;
    if r <= -PI { PI } else { r }
}

/// The bearing of a target `(dx, dz)` blocks away from the camera facing `cam_yaw`, radians in
/// (-PI, PI]: 0 straight ahead, positive to the left, PI behind.
pub fn relative_bearing(cam_yaw: f32, dx: f32, dz: f32) -> f32 {
    wrap_pi((-dx).atan2(-dz) - cam_yaw)
}

/// Where on the strip a relative bearing falls: -1 (left end) to 1 (right end), the second value
/// true when the target is outside the 90 degrees either side and so is held at the end.
pub fn strip_x(rel: f32) -> (f32, bool) {
    let x = -rel / FRAC_PI_2;
    (x.clamp(-1.0, 1.0), x.abs() > 1.0)
}

/// How strong the hint is at `dist_m`: 1 within [`HINT_NEAR_M`], [`FAINTEST`] at [`HINT_RANGE_M`],
/// 0 beyond it.
pub fn fade(dist_m: f32) -> f32 {
    if !dist_m.is_finite() || dist_m > HINT_RANGE_M {
        return 0.0;
    }
    let t = ((dist_m - HINT_NEAR_M) / (HINT_RANGE_M - HINT_NEAR_M)).clamp(0.0, 1.0);
    1.0 - t * (1.0 - FAINTEST)
}

/// The distance as the hint says it: rounded to 10 m, at least 10.
pub fn distance_label(dist_m: f32) -> String {
    let r = ((dist_m / 10.0).round() as i32).max(1) * 10;
    format!("~{r} m")
}

/// The nearest of the candidates `(id, offset in blocks)` within range: its id, offset and distance
/// in metres.
pub fn nearest(cands: impl IntoIterator<Item = (EntityId, [f32; 3])>) -> Option<(EntityId, [f32; 3], f32)> {
    cands
        .into_iter()
        .map(|(id, d)| (id, d, (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() * BLOCK_M))
        .filter(|(_, _, m)| m.is_finite() && *m <= HINT_RANGE_M)
        .min_by(|a, b| a.2.total_cmp(&b.2))
}

#[derive(Component)]
struct HintRoot;
#[derive(Component)]
struct HintGlyph;
#[derive(Component)]
struct HintDistance;

fn spawn(mut commands: Commands, style: Res<HintStyle>) {
    let font = |px: f32| TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(px), ..default() };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                left: Val::Percent(50.0),
                width: Val::Px(90.0),
                margin: UiRect::left(Val::Px(-45.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
            Pickable::IGNORE,
            Visibility::Hidden,
            HintRoot,
        ))
        .with_children(|c| {
            c.spawn((Text::new("?"), font(26.0), TextColor(Color::srgb(0.98, 0.9, 0.55)), crate::input::hints::pixel_shadow(), HintGlyph));
            c.spawn((Text::new(""), font(14.0), TextColor(Color::srgb(0.98, 0.98, 1.0)), crate::input::hints::pixel_shadow(), HintDistance));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update(
    w: Res<WorldClient>,
    mode: Res<UiMode>,
    entities: Res<WorldEntities>,
    settings: Res<crate::input::InputSettings>,
    idle: Res<crate::hud::HudIdle>,
    veil: Query<(), With<ArrivalVeil>>,
    mut root: Query<(&mut Node, &mut Visibility), With<HintRoot>>,
    mut glyph: Query<&mut TextColor, (With<HintGlyph>, Without<HintDistance>)>,
    mut dist: Query<(&mut Text, &mut TextColor), (With<HintDistance>, Without<HintGlyph>)>,
) {
    let Ok((mut node, mut vis)) = root.single_mut() else { return };
    let want = if idle.hidden { None } else { hint_for(&w, &entities, &settings, *mode, !veil.is_empty()) };
    let Some((x, alpha, label)) = want else {
        if *vis != Visibility::Hidden {
            *vis = Visibility::Hidden;
        }
        return;
    };
    *vis = Visibility::Inherited;
    node.left = Val::Percent(50.0 + 100.0 * STRIP_HALF * x);
    if let Ok(mut c) = glyph.single_mut() {
        c.0 = Color::srgba(0.98, 0.9, 0.55, alpha);
    }
    if let Ok((mut t, mut c)) = dist.single_mut() {
        if t.0 != label {
            t.0 = label;
        }
        c.0 = Color::srgba(0.98, 0.98, 1.0, alpha);
    }
}

/// The strip position, strength and text of the hint now, if there is one.
fn hint_for(w: &WorldClient, e: &WorldEntities, settings: &crate::input::InputSettings, mode: UiMode, veiled: bool) -> Option<(f32, f32, String)> {
    if !(w.active() && w.ready && !w.watch) || mode != UiMode::Game || veiled {
        return None;
    }
    // nothing is hinted before the server has said what is found: all would look unfound
    let found = w.ways.found.as_ref()?;
    let me = w.feet();
    let cands = waypoints(e).filter(|(id, _)| !found.contains(id)).map(|(id, wp)| (id, [wp.at[0] - me[0], wp.at[1] - me[1], wp.at[2] - me[2]]));
    let (_, d, m) = nearest(cands)?;
    // the minimap already shows it, as a hollow diamond
    if crate::minimap::on_minimap(settings, w.cam_yaw, [d[0] * BLOCK_M, d[2] * BLOCK_M]) {
        return None;
    }
    let (x, _) = strip_x(relative_bearing(w.cam_yaw, d[0], d[2]));
    Some((x, fade(m), distance_label(m)))
}

/// The hint toward the nearest unfound waypoint. Needs [`crate::hud::HudPlugin`]'s font.
pub struct WayHintPlugin;

impl Plugin for WayHintPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn).add_systems(Update, update);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-4;

    #[test]
    fn ahead_is_zero_and_left_is_positive() {
        // yaw 0 looks -z: a target at -z is ahead, at -x is to the left
        assert!(relative_bearing(0.0, 0.0, -10.0).abs() < EPS);
        assert!((relative_bearing(0.0, -10.0, 0.0) - FRAC_PI_2).abs() < EPS);
        assert!((relative_bearing(0.0, 10.0, 0.0) + FRAC_PI_2).abs() < EPS);
        assert!((relative_bearing(0.0, 0.0, 10.0).abs() - PI).abs() < EPS);
    }

    #[test]
    fn turning_toward_a_target_brings_it_ahead() {
        // facing -x (yaw PI/2): a target at -x is ahead
        assert!(relative_bearing(FRAC_PI_2, -10.0, 0.0).abs() < EPS);
        // yaw wraps: 2*PI + 0.2 is 0.2
        let a = relative_bearing(TAU + 0.2, 0.0, -1.0);
        assert!((a + 0.2).abs() < EPS, "{a}");
    }

    #[test]
    fn the_strip_puts_left_on_the_left_and_clamps_behind() {
        assert_eq!(strip_x(0.0), (0.0, false));
        let (l, off) = strip_x(std::f32::consts::FRAC_PI_4);
        assert!(l < 0.0 && !off);
        assert_eq!(strip_x(FRAC_PI_2), (-1.0, false));
        assert_eq!(strip_x(-2.5), (1.0, true));
        assert_eq!(strip_x(PI), (-1.0, true));
    }

    #[test]
    fn the_hint_is_strong_near_faint_far_and_gone_beyond() {
        assert_eq!(fade(10.0), 1.0);
        assert_eq!(fade(HINT_NEAR_M), 1.0);
        assert!((fade(HINT_RANGE_M) - FAINTEST).abs() < EPS);
        assert!(fade(120.0) < fade(60.0) && fade(120.0) > FAINTEST);
        assert_eq!(fade(HINT_RANGE_M + 1.0), 0.0);
        assert_eq!(fade(f32::NAN), 0.0);
    }

    #[test]
    fn the_distance_is_rounded_to_ten_metres() {
        assert_eq!(distance_label(123.0), "~120 m");
        assert_eq!(distance_label(126.0), "~130 m");
        assert_eq!(distance_label(2.0), "~10 m");
    }

    #[test]
    fn only_the_nearest_within_range_is_chosen() {
        let m = |metres: f32| [metres / BLOCK_M, 0.0, 0.0];
        let got = nearest([(EntityId(1), m(150.0)), (EntityId(2), m(80.0)), (EntityId(3), m(300.0))]).unwrap();
        assert_eq!(got.0, EntityId(2));
        assert!((got.2 - 80.0).abs() < 0.01);
        assert!(nearest([(EntityId(3), m(300.0))]).is_none());
        assert!(nearest([]).is_none());
    }
}
