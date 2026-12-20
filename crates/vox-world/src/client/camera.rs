//! The views: first person, behind the shoulder, from above, fixed shots and the watcher's
//! drift.

use super::*;

/// The camera's forward direction for a turn and tilt.
pub(super) fn facing(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos())
}

/// The behind camera: behind and a little right of the head, pulled in if a block is in the
/// way. Metres.
pub(super) fn behind_spot(w: &WorldClient) -> Vec3 {
    let size = w.block_size;
    let f = facing(w.cam_yaw, w.cam_pitch);
    let right = Vec3::new(w.cam_yaw.cos(), 0.0, -w.cam_yaw.sin());
    let head = (Vec3::from(w.body.pos) + Vec3::Y * (w.player().eyes + w.scale().blocks(0.2))) * size;
    let back = (-f * CAM_DIST + right * 0.45).normalize();
    let dist = (CAM_DIST * CAM_DIST + 0.45 * 0.45).sqrt();
    let hit = ray::raycast_with(|c| w.solid_at(c), (head / size).to_array(), back.to_array(), dist / size);
    let d = hit.map_or(dist, |h| (h.distance * size - 0.15).max(0.2));
    head + back * d
}

/// Bevy's default far plane, in metres. First person, behind you, a fixed shot, the editor, the
/// watcher, the portal echoes and a player with no ground under them can see the horizon, so they
/// keep it.
pub const FAR_FULL: f32 = 1000.0;
/// The Diablo camera's vertical field of view (Bevy's default), in radians.
const FOV_Y: f32 = std::f32::consts::FRAC_PI_4;
/// The widest window the far plane is fitted for (21:9); a 16:9 window needs less.
const FIT_ASPECT: f32 = 21.0 / 9.0;
/// How far below the ground under you the far plane still reaches, in metres: three chunks of
/// 8 m, for a hill, a shore or a cliff edge with lower ground past it.
const FAR_DROP: f32 = 24.0;
/// How far below you [`ground_under`] looks for ground, in blocks. Past it the far plane is
/// [`FAR_FULL`]: a player that far up (a fall from orbit, a flight) sees a long way down.
const GROUND_REACH: f32 = 256.0;

/// The height of the ground under the player's feet, in metres, from a ray straight down; `None`
/// when there is none within [`GROUND_REACH`] blocks (a fall, or chunks not here yet).
fn ground_under(w: &WorldClient) -> Option<f32> {
    // start half a block up, so feet exactly on a block's top are not taken for inside it
    let [x, y, z] = w.body.pos;
    let hit = ray::raycast_with(|c| w.solid_at(c), [x, y + 0.5, z], [0.0, -1.0, 0.0], GROUND_REACH)?;
    Some(hit.at[1] * w.block_size)
}

/// The far plane for a camera mode, its distance from the focus (`zoom`, metres), its downward
/// tilt (`pitch`, radians) and the focus's height above the ground under the player
/// (`focus_height`, metres; `None` when there is no ground to measure). From above nothing past
/// the farthest corner of the screen, on a ground [`FAR_DROP`] below the one under you, is on
/// it (docs/design/audit-2026-12-19-engine-rendering.md, 5.1), so the rings and far chunks beyond
/// it need not be drawn. Every other mode keeps [`FAR_FULL`].
pub fn far_for(mode: CamMode, zoom: f32, pitch: f32, focus_height: Option<f32>) -> f32 {
    let Some(focus_height) = focus_height else { return FAR_FULL };
    if mode != CamMode::Diablo || !zoom.is_finite() || !pitch.is_finite() || !focus_height.is_finite() {
        return FAR_FULL;
    }
    let height = (zoom * pitch.sin() + focus_height.max(0.0)) + FAR_DROP;
    // the top corner of the screen looks furthest: a ray up the view by half the field, out
    // sideways by half the width
    let half = (FOV_Y * 0.5).tan();
    let (f, up, right) = (Vec3::new(0.0, -pitch.sin(), -pitch.cos()), Vec3::new(0.0, pitch.cos(), -pitch.sin()), Vec3::X);
    let ray = f + up * half + right * (half * FIT_ASPECT);
    if ray.y >= -0.05 {
        // the top of the screen reaches the horizon: no gain, and no bound to give
        return FAR_FULL;
    }
    ((height / -ray.y) * ray.length()).clamp(30.0, FAR_FULL)
}

/// The Diablo camera's downward tilt at a zoom: steeper the further out, 38° close in and 62° at
/// the farthest zoom.
fn diablo_tilt(zoom: f32) -> f32 {
    (38.0 + 24.0 * ((zoom - 4.0) / 41.0).clamp(0.0, 1.0)).to_radians()
}

/// Set the camera's far plane. It grows at once, so ground that comes into reach is never
/// clipped, and shrinks only when it is more than a tenth too far: a few metres is not visible,
/// and the projection is only borrowed mutably (marked changed) when it is really set.
fn fit_far(mut proj: Mut<Projection>, far: f32) {
    let now = match &*proj {
        Projection::Perspective(p) => p.far,
        _ => return,
    };
    if (far > now || now - far > 0.1 * now)
        && let Projection::Perspective(p) = &mut *proj
    {
        p.far = far;
    }
}

/// The camera: Diablo-style from above (zooming in and out, the tilt steepening as it goes
/// out), behind you, or a world's fixed shot for where you are, blended smoothly between.
/// Gizmo lines go round the block you'd build on.
pub fn camera(
    mut w: ResMut<WorldClient>,
    real: Res<Time<Real>>,
    mut cams: Query<(&mut Transform, &mut Projection), With<crate::WorldCamera>>,
    mut gizmos: Gizmos,
    mut clear: ResMut<ClearColor>,
    // in edit mode the editor's own view (orbit, pan, zoom) stands in for the follow camera
    editor_view: Option<Res<crate::editor::view::EditorView>>,
) {
    if !w.active() || !w.ready {
        return;
    }
    // a sky instead of the show's background
    let sky = Color::srgb(0.55, 0.74, 0.95);
    if clear.0 != sky {
        clear.0 = sky;
    }
    let dt = real.delta_secs().min(0.25);
    let size = w.block_size;
    if w.watch {
        // a slow drift round where people arrive, high enough to see them come and go
        let t = w.now() as f32;
        let centre = Vec3::from(w.spawn) * size + Vec3::Y * 1.5;
        let angle = t * 0.045;
        let radius = 15.0 + 2.5 * (t * 0.07).sin();
        let at = centre + Vec3::new(angle.cos() * radius, 6.5 + 1.5 * (t * 0.05).sin(), angle.sin() * radius);
        let dir = (centre - at).normalize_or(Vec3::NEG_Z);
        w.cam_at = at;
        w.cam_dir = dir;
        for (mut c, proj) in &mut cams {
            *c = Transform::from_translation(at).looking_to(dir, Vec3::Y);
            fit_far(proj, FAR_FULL);
        }
        return;
    }
    if let Some(v) = editor_view.as_deref().filter(|v| v.active) {
        let (at, dir) = v.eye();
        w.cam_at = at;
        w.cam_dir = dir;
        for (mut c, proj) in &mut cams {
            *c = Transform::from_translation(at).looking_to(dir, Vec3::Y);
            fit_far(proj, FAR_FULL);
        }
        if let Some(h) = w.target {
            let centre = (IVec3::from(h.cell).as_vec3() + Vec3::splat(0.5)) * size;
            gizmos.cube(Transform::from_translation(centre).with_scale(Vec3::splat(size * 1.02)), Color::srgba(1.0, 1.0, 1.0, 0.8));
        }
        return;
    }
    let ease = |rate: f32| 1.0 - (-dt * rate).exp();
    let chest = (Vec3::from(w.body.pos) + Vec3::Y * vox_core::in_blocks(1.2)) * size;
    let focus = match w.focus {
        Some(f) if f.distance(chest) < 6.0 => f.lerp(chest, ease(9.0)),
        _ => chest,
    };
    w.focus = Some(focus);
    w.zoom_now += (w.zoom - w.zoom_now) * ease(8.0);
    // ---- the follow camera
    let tilt = diablo_tilt(w.zoom_now);
    let (follow_at, follow_dir) = match w.cam_mode {
        CamMode::Diablo => {
            let dir = facing(w.cam_yaw, -tilt);
            (focus - dir * w.zoom_now, dir)
        }
        CamMode::Behind => (behind_spot(&w), facing(w.cam_yaw, w.cam_pitch)),
        CamMode::First => ((Vec3::from(w.body.pos) + Vec3::Y * w.player().eyes) * size, facing(w.cam_yaw, w.cam_pitch)),
    };
    // ---- a fixed shot for where you are
    let here = w.body.pos;
    // (fixed shots are for the views from outside you)
    let zone = if w.cam_mode == CamMode::First && w.forced_shot.is_none() {
        None
    } else {
        w.forced_shot.or_else(|| w.shots.iter().position(|s| s.contains(here)))
    };
    if zone.is_some() {
        if zone != w.shot {
            w.last_shot = w.shot.or(w.last_shot);
        }
        w.shot = zone;
    } else if w.shot.is_some() {
        w.last_shot = w.shot.take();
    }
    let want = if w.shot.is_some() { 1.0 } else { 0.0 };
    w.shot_blend += (want - w.shot_blend) * ease(2.6);
    let shot_view = |i: usize| {
        let s = &w.shots[i];
        let look = s.look.unwrap_or(chest);
        (s.at, (look - s.at).normalize_or(Vec3::NEG_Z))
    };
    let (at, dir) = match w.shot.or(w.last_shot) {
        Some(i) if w.shot_blend > 0.001 => {
            let (sa, sd) = shot_view(i);
            let k = w.shot_blend * w.shot_blend * (3.0 - 2.0 * w.shot_blend);
            (follow_at.lerp(sa, k), follow_dir.lerp(sd, k).normalize_or(sd))
        }
        _ => (follow_at, follow_dir),
    };
    w.cam_at = at;
    w.cam_dir = dir;
    // a fixed shot may look anywhere, so only the follow camera alone gets the fitted plane
    let far = if w.shot_blend > 0.001 || w.cam_mode != CamMode::Diablo {
        FAR_FULL
    } else {
        far_for(w.cam_mode, w.zoom_now, tilt, ground_under(&w).map(|g| focus.y - g))
    };
    for (mut t, proj) in &mut cams {
        *t = Transform::from_translation(at).looking_to(dir, Vec3::Y);
        fit_far(proj, far);
    }
    if let Some(h) = w.target {
        let centre = (IVec3::from(h.cell).as_vec3() + Vec3::splat(0.5)) * size;
        gizmos.cube(Transform::from_translation(centre).with_scale(Vec3::splat(size * 1.02)), Color::srgba(1.0, 1.0, 1.0, 0.8));
    }
    if let Some(g) = w.goal {
        let p = Vec3::new(g.x, g.y.floor(), g.z) * size + Vec3::Y * 0.02;
        gizmos.circle(Isometry3d::new(p, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)), 0.25, Color::srgba(1.0, 1.0, 1.0, 0.7));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    /// The focus's height above the ground for a player standing on it: your chest, 1.2 m up.
    const FOCUS_HEIGHT: f32 = 1.2;

    /// Whether every ground point the Diablo camera sees, on a plane `below` metres under the
    /// ground at the player, is inside the far plane, by distance along the ray (longer than the
    /// depth the plane clips by) and by depth; windows from 4:3 to 21:9.
    fn sees_inside(zoom: f32, focus_height: f32, below: f32, far: f32) {
        let half = (FOV_Y * 0.5).tan();
        let pitch = diablo_tilt(zoom);
        let eye = Vec3::new(0.0, zoom * pitch.sin() + focus_height + below, 0.0);
        let rot = Quat::from_rotation_x(-pitch);
        for aspect in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
            for i in 0..=20 {
                for j in 0..=20 {
                    let (x, y) = (i as f32 / 10.0 - 1.0, j as f32 / 10.0 - 1.0);
                    let ray = rot * Vec3::new(x * half * aspect, y * half, -1.0);
                    if ray.y >= 0.0 {
                        continue; // sky: the audit shows none at these tilts
                    }
                    let along = eye.y / -ray.y;
                    let ground = along * ray.length();
                    assert!(ground <= far, "zoom {zoom} aspect {aspect} below {below}: ground at {ground} m, far {far} m");
                    assert!(along <= far, "zoom {zoom} aspect {aspect} below {below}: depth {along} m, far {far} m");
                }
            }
        }
    }

    /// Every visible ground distance of 5.1, at the zoom stops of the audit's table, is inside the
    /// far plane, and so is ground [`FAR_DROP`] below the player's.
    #[test]
    fn far_plane_fits_zoom() {
        // the audit's table: the farthest corner at 16:9 is 17, 34, 53 and 78 m
        let reach = [(4.0, 17.0), (13.0, 34.0), (25.0, 53.0), (45.0, 78.0)];
        for (zoom, table) in reach {
            let far = far_for(CamMode::Diablo, zoom, diablo_tilt(zoom), Some(FOCUS_HEIGHT));
            assert!(far < FAR_FULL, "zoom {zoom}: far {far} is no tighter than the default");
            assert!(far >= table, "zoom {zoom}: far {far} m is inside the table's {table} m");
            sees_inside(zoom, FOCUS_HEIGHT, 0.0, far);
        }
    }

    #[test]
    fn far_plane_reaches_ground_that_falls_away() {
        for zoom in [4.0_f32, 13.0, 45.0] {
            let far = far_for(CamMode::Diablo, zoom, diablo_tilt(zoom), Some(FOCUS_HEIGHT));
            sees_inside(zoom, FOCUS_HEIGHT, FAR_DROP, far);
        }
    }

    /// A player 40 m up (a flight or a fall) has the ground in reach, not culled.
    #[test]
    fn far_plane_reaches_ground_below_an_airborne_player() {
        for zoom in [4.0_f32, 13.0, 25.0] {
            let high = 40.0 + FOCUS_HEIGHT;
            let far = far_for(CamMode::Diablo, zoom, diablo_tilt(zoom), Some(high));
            assert!(far > far_for(CamMode::Diablo, zoom, diablo_tilt(zoom), Some(FOCUS_HEIGHT)));
            sees_inside(zoom, high, 0.0, far);
            sees_inside(zoom, high, FAR_DROP, far);
        }
    }

    #[test]
    fn the_other_views_keep_the_full_far_plane() {
        for mode in [CamMode::First, CamMode::Behind] {
            assert_eq!(far_for(mode, 13.0, 0.7, Some(FOCUS_HEIGHT)), FAR_FULL);
        }
        assert_eq!(far_for(CamMode::Diablo, f32::NAN, 0.7, Some(FOCUS_HEIGHT)), FAR_FULL);
        // no ground within reach: the ground may be a long way down
        assert_eq!(far_for(CamMode::Diablo, 13.0, 0.7, None), FAR_FULL);
        // a tilt that shows the horizon has no bound
        assert_eq!(far_for(CamMode::Diablo, 13.0, 0.2, Some(FOCUS_HEIGHT)), FAR_FULL);
    }

    /// The camera's far plane grows at once and shrinks only past a tenth.
    #[test]
    fn fit_far_grows_at_once_and_shrinks_late() {
        let mut app = App::new();
        let id = app.world_mut().spawn(Projection::Perspective(PerspectiveProjection { far: 100.0, ..default() })).id();
        let far_of = |app: &App| match app.world().get::<Projection>(id).unwrap() {
            Projection::Perspective(p) => p.far,
            _ => unreachable!(),
        };
        let set = |app: &mut App, far: f32| {
            app.world_mut().run_system_once(move |mut q: Query<&mut Projection>| fit_far(q.single_mut().unwrap(), far)).unwrap();
        };
        set(&mut app, 105.0);
        assert_eq!(far_of(&app), 105.0);
        set(&mut app, 100.0);
        assert_eq!(far_of(&app), 105.0, "a drop under a tenth is kept");
        set(&mut app, 90.0);
        assert_eq!(far_of(&app), 90.0);
    }
}
