//! The editor's own camera. In edit mode the view orbits, pans and zooms round a focus point
//! (metres) and the player's body stands still. [`EditorView`] holds that view; [`view_input`]
//! reads the mouse and keys into it; `client::camera` takes [`EditorView::eye`] for the camera
//! while the view is active, and `client::controls` leaves the body alone. The arithmetic is in
//! the methods on [`EditorView`], which are tested on their own.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use vox_core::entity::EntityId;
use vox_core::ray;

use super::camera::fly_target;
use super::pick;
use super::EditorState;
use crate::WorldCamera;
use crate::client::WorldClient;
use crate::entities::WorldEntities;
use crate::input::{Action as A, Actions, UiMode};

const DEG: f32 = std::f32::consts::PI / 180.0;

/// The closest and the farthest the focus is from the eye, metres.
pub const MIN_DISTANCE: f32 = 2.0;
pub const MAX_DISTANCE: f32 = 120.0;
/// The pitch's limits, radians: -89° looks almost straight down, -5° almost level.
pub const MIN_PITCH: f32 = -89.0 * DEG;
pub const MAX_PITCH: f32 = -5.0 * DEG;
/// Plan's pitch: straight down (a hair short of it, so the view has a forward).
pub const PLAN_PITCH: f32 = -89.9 * DEG;
/// The distance is multiplied by this for each wheel notch in.
pub const ZOOM_STEP: f32 = 0.85;
/// Radians a pixel of right-drag turns the view (the player's mouse-look default).
pub const ORBIT_PER_PX: f32 = 0.0035;
/// Middle-drag moves the focus this fraction of the distance per pixel.
pub const PAN_PER_PX: f32 = 0.0015;
/// Ground pan and raise/lower: this fraction of the distance a second.
pub const PAN_RATE: f32 = 0.6;
/// A press that moves less than this (pixels, all told) is a click, not a drag.
pub const DRAG_PX: f32 = 4.0;
/// Where the view starts, from the body: this far back, and this steep.
const START_DISTANCE: f32 = 12.0;
const START_PITCH: f32 = -45.0 * DEG;

/// Plan looks straight down with north up; Orbit turns with the yaw and pitch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Orbit,
    Plan,
}

/// The editor's view. Inactive outside edit mode's ready world: then the camera and the
/// controls keep their own behaviour.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct EditorView {
    /// the point orbited, metres (kept inside the world's bounds by [`view_input`])
    pub focus: Vec3,
    /// as `client::camera::facing` uses them (radians)
    pub yaw: f32,
    pub pitch: f32,
    /// eye to focus, metres
    pub distance: f32,
    pub mode: ViewMode,
    /// the view is drawn and drives the camera; false until the world is ready
    pub active: bool,
    /// play mode, chosen by the author (P, or the page's Play): the view is inactive while it is
    /// set. It survives a travel: a world started while playing stays in play.
    pub playing: bool,
    /// the press in progress moved [`DRAG_PX`] or more. Set by [`view_input`] and kept after
    /// the release, so `client::controls` can tell a drag from a click on the release frame.
    /// Cleared when the next press starts.
    pub dragged_this_press: bool,
}

impl Default for EditorView {
    fn default() -> Self {
        Self::from_body(Vec3::ZERO, 0.0)
    }
}

impl EditorView {
    /// A view on `pos_m` (metres), [`START_DISTANCE`] back at [`START_PITCH`], turned to `yaw`.
    /// Not active: the caller turns it on once the world is ready.
    pub fn from_body(pos_m: Vec3, yaw: f32) -> Self {
        Self {
            focus: pos_m,
            yaw,
            pitch: START_PITCH,
            distance: START_DISTANCE,
            mode: ViewMode::Orbit,
            active: false,
            playing: false,
            dragged_this_press: false,
        }
    }

    /// The view for a world that has just become ready: [`Self::from_body`], active unless the
    /// author is playing. Travelling while playing keeps the play; travelling while editing
    /// starts the editor view at the arrival.
    pub fn for_ready_world(pos_m: Vec3, yaw: f32, playing: bool) -> Self {
        let mut v = Self::from_body(pos_m, yaw);
        v.playing = playing;
        v.active = !playing;
        v
    }

    /// Play mode on or off. The focus, turn and distance are kept, so turning play off returns
    /// to the view where it was.
    pub fn set_playing(&mut self, on: bool) {
        self.playing = on;
        self.active = !on;
    }

    /// P: switches between the editor view and play mode.
    pub fn toggle_play(&mut self) {
        self.set_playing(!self.playing);
    }

    /// The yaw and pitch the view is drawn with: Plan ignores the turn and looks straight down.
    fn angles(&self) -> (f32, f32) {
        match self.mode {
            ViewMode::Orbit => (self.yaw, self.pitch),
            ViewMode::Plan => (0.0, PLAN_PITCH),
        }
    }

    /// The look direction (unit), and the camera's right and up in the view plane (unit).
    fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let (yaw, pitch) = self.angles();
        let dir = facing(yaw, pitch);
        let right = dir.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(dir);
        (dir, right, up)
    }

    /// A drag of `dx`, `dy` pixels turns the view (Orbit only; Plan does not turn).
    /// Pitch stays within [`MIN_PITCH`]..[`MAX_PITCH`].
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw - dx * ORBIT_PER_PX).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch - dy * ORBIT_PER_PX).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// A middle-drag of `dx`, `dy` pixels moves the focus in the view plane, by an amount that
    /// grows with the distance: the scene follows the pointer.
    pub fn pan_view(&mut self, dx: f32, dy: f32) {
        let (_, right, up) = self.basis();
        let k = self.distance * PAN_PER_PX;
        self.focus += (-right * dx + up * dy) * k;
    }

    /// Moves the focus on the ground plane: `forward` and `right` are the axes (each -1 to 1,
    /// at most length 1 together), `dt` seconds. The speed is [`PAN_RATE`] of the distance a
    /// second, so a close view pans slowly and a far one quickly.
    pub fn pan_ground(&mut self, forward: f32, right: f32, dt: f32) {
        let (yaw, _) = self.angles();
        let fwd = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
        let side = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let axes = Vec2::new(right, forward).clamp_length_max(1.0);
        self.focus += (fwd * axes.y + side * axes.x) * self.distance * PAN_RATE * dt;
    }

    /// Raises (`amount` > 0) or lowers the focus, at the rate of [`Self::pan_ground`].
    pub fn lift(&mut self, amount: f32, dt: f32) {
        self.focus.y += amount * self.distance * PAN_RATE * dt;
    }

    /// Wheel notches (positive is in): the distance is multiplied by [`ZOOM_STEP`] for each,
    /// within [`MIN_DISTANCE`]..[`MAX_DISTANCE`]. With `towards` (metres), the focus moves toward
    /// it by the part the distance changed, so the point under the pointer stays under it.
    pub fn zoom(&mut self, notches: f32, towards: Option<Vec3>) {
        // a non-finite wheel value would make the distance NaN (and stay so): nothing to do
        if !notches.is_finite() {
            return;
        }
        let old = self.distance;
        self.distance = (old * ZOOM_STEP.powf(notches)).clamp(MIN_DISTANCE, MAX_DISTANCE);
        if let Some(p) = towards {
            let t = 1.0 - self.distance / old;
            self.focus = self.focus.lerp(p, t);
        }
    }

    /// Keeps the focus inside the box `lo`..`hi` (metres).
    pub fn clamp_focus(&mut self, lo: Vec3, hi: Vec3) {
        self.focus = self.focus.clamp(lo, hi);
    }

    /// Plan and Orbit switch; Plan keeps the turn for when Orbit comes back.
    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            ViewMode::Orbit => ViewMode::Plan,
            ViewMode::Plan => ViewMode::Orbit,
        };
    }

    /// Where the camera stands (metres) and the way it looks (unit): `distance` back from the
    /// focus along the look direction.
    pub fn eye(&self) -> (Vec3, Vec3) {
        let (yaw, pitch) = self.angles();
        let dir = facing(yaw, pitch);
        (self.focus - dir * self.distance, dir)
    }
}

/// The camera's forward direction for a turn and tilt. The same as `client::camera::facing`,
/// which is private to the client module, so the formula is repeated here.
fn facing(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos())
}

/// The focus in blocks, for the client to stream round, while the view is active; None when it
/// is off (play mode, or the world not ready), so the client streams round the body again.
pub fn focus_blocks(view: &EditorView, block_size: f32) -> Option<[f32; 3]> {
    view.active.then(|| (view.focus / block_size).to_array())
}

/// Starts the view from the body each time the world becomes ready, looking the way the camera
/// was. While the world is not ready the view is off, so the camera and the controls keep their
/// own behaviour.
pub fn start_view(w: Res<WorldClient>, mut view: ResMut<EditorView>, mut started: Local<bool>) {
    if !(w.active() && w.ready) {
        *started = false;
        if view.active {
            view.active = false;
        }
        return;
    }
    if *started {
        return;
    }
    *started = true;
    // read first: the view is borrowed mutably for the assignment
    let playing = view.playing;
    *view = EditorView::for_ready_world(Vec3::from(w.body.pos) * w.block_size(), w.cam_yaw, playing);
}

/// P switches between the editor view and play mode, once the world is ready and no menu is open.
/// It runs whether or not the view is active: play mode is what turns the view off.
pub fn play_key(w: Res<WorldClient>, mode: Res<UiMode>, keys: Res<ButtonInput<KeyCode>>, mut view: ResMut<EditorView>) {
    if !(w.active() && w.ready) || *mode == UiMode::Menu {
        return;
    }
    if keys.just_pressed(KeyCode::KeyP) {
        view.toggle_play();
    }
}

/// The block under the pointer, in metres (the centre of its cell), if the pointer's ray hits
/// one within the pick's reach. None when there is no pointer or no hit.
fn pointer_hit(
    w: &WorldClient,
    windows: &Query<&Window, With<PrimaryWindow>>,
    cams: &Query<(&Camera, &GlobalTransform), With<WorldCamera>>,
) -> Option<Vec3> {
    let win = windows.single().ok()?;
    let (cam, gt) = cams.single().ok()?;
    let (origin, dir) = pick::cursor_ray(w, win, cam, gt)?;
    let solid = pick::solid(w);
    let hit = ray::raycast_with(solid, origin, dir, pick::PICK_REACH)?;
    Some((IVec3::from(hit.cell).as_vec3() + Vec3::splat(0.5)) * w.block_size())
}

/// Reads the mouse and keys into the editor view, while it is active and no menu is open.
/// Right-drag orbits (Orbit only), middle-drag pans, the wheel zooms towards the pointer, the
/// movement keys pan on the ground, Space and Shift raise and lower the focus, F focuses on the
/// selection (else the pointer's block), Home on the body, V switches Orbit and Plan. A press
/// that moves less than [`DRAG_PX`] is a click, which `client::controls` still acts on. Each
/// frame the focus also goes to the client as `view_from` (what the chunks stream round), before
/// the menu check, so a menu does not leave the stream on the body.
#[allow(clippy::too_many_arguments)]
pub fn view_input(
    mut view: ResMut<EditorView>,
    mut w: ResMut<WorldClient>,
    actions: Res<Actions>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mode: Res<UiMode>,
    real: Res<Time<Real>>,
    state: Res<EditorState>,
    entities: Res<WorldEntities>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<WorldCamera>>,
    mut press: Local<Option<(MouseButton, f32)>>,
) {
    let from = focus_blocks(&view, w.block_size());
    if w.view_from != from {
        w.view_from = from;
    }
    if !view.active || *mode == UiMode::Menu {
        *press = None;
        // a press that began before a menu opened must not count as a drag after it closes
        view.dragged_this_press = false;
        return;
    }
    let size = w.block_size();
    let bounds = w.view.confirmed.bounds;
    let lo = Vec3::from(bounds.lo.map(|c| c as f32)) * size;
    let hi = Vec3::from(bounds.hi.map(|c| c as f32)) * size;
    let dt = real.delta_secs().min(0.25);

    // ---- the mouse: a drag orbits (right) or pans (middle); a press that moves less is a click
    if let Some(b) = [MouseButton::Right, MouseButton::Middle].into_iter().find(|b| mouse.just_pressed(*b)) {
        *press = Some((b, 0.0));
        view.dragged_this_press = false;
    }
    let mut finished = false;
    if let Some((b, travel)) = &mut *press {
        if mouse.pressed(*b) {
            let moved = actions.mouse_delta;
            *travel += moved.length();
            if *travel >= DRAG_PX {
                view.dragged_this_press = true;
                match *b {
                    MouseButton::Right if view.mode == ViewMode::Orbit => view.orbit(moved.x, moved.y),
                    MouseButton::Middle => view.pan_view(moved.x, moved.y),
                    _ => {}
                }
            }
        } else {
            finished = true;
        }
    }
    if finished {
        *press = None;
    }
    // Shift+wheel is left to the hotbar (client::controls)
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if actions.scroll != 0.0 && !shift {
        let towards = pointer_hit(&w, &windows, &cams);
        view.zoom(actions.scroll, towards);
    }

    // ---- the keys: pan on the ground (WASD, or the left stick), raise and lower, and the rest
    let m = actions.movement;
    view.pan_ground(m.y, m.x, dt);
    view.lift(f32::from(actions.pressed(A::Jump)) - f32::from(actions.pressed(A::Down)), dt);
    // a bare V only: Ctrl+V picks the Paste tool on the page, and must not also switch the view
    let chord = [KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight]
        .into_iter()
        .any(|k| keys.pressed(k));
    if keys.just_pressed(KeyCode::KeyV) && !chord {
        view.toggle_mode();
    }
    if keys.just_pressed(KeyCode::Home) {
        view.focus = Vec3::from(w.body.pos) * size;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        // the selection's place (in front of it, see `fly_target`), else the block under the pointer
        let selected = state
            .selected
            .and_then(|id| entities.map.get(&EntityId(id)))
            .and_then(|(_, c)| fly_target(c))
            .map(|t| Vec3::from(t) * size);
        if let Some(p) = selected.or_else(|| pointer_hit(&w, &windows, &cams)) {
            view.focus = p;
        }
    }
    view.clamp_focus(lo, hi);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    fn close_v(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn view_from_is_the_focus_in_blocks_only_while_active() {
        let mut v = EditorView::from_body(Vec3::new(8.0, 2.0, -4.0), 0.0);
        assert_eq!(focus_blocks(&v, 0.25), None, "off: the client streams round the body");
        v.active = true;
        assert_eq!(focus_blocks(&v, 0.25), Some([32.0, 8.0, -16.0]), "metres to blocks");
        v.active = false;
        assert_eq!(focus_blocks(&v, 0.25), None, "back in play mode: cleared");
    }

    #[test]
    fn from_body_starts_twelve_metres_back_at_forty_five_degrees() {
        let v = EditorView::from_body(Vec3::new(4.0, 1.0, -2.0), 0.5);
        assert_eq!(v.focus, Vec3::new(4.0, 1.0, -2.0));
        assert!(close(v.distance, 12.0));
        assert!(close(v.pitch, -45.0 * DEG));
        assert!(close(v.yaw, 0.5));
        assert_eq!(v.mode, ViewMode::Orbit);
        assert!(!v.active && !v.dragged_this_press);
        // the eye is 12 m from the focus, above it and looking down at it
        let (at, dir) = v.eye();
        assert!(close((at - v.focus).length(), 12.0));
        assert!(at.y > v.focus.y && dir.y < 0.0);
        assert!(close_v(at + dir * 12.0, v.focus), "the look direction points at the focus");
    }

    #[test]
    fn orbit_turns_by_the_pixels_and_keeps_the_pitch_in_range() {
        let mut v = EditorView::from_body(Vec3::ZERO, 0.0);
        v.orbit(100.0, 0.0);
        assert!(close(v.yaw, (-100.0 * ORBIT_PER_PX).rem_euclid(std::f32::consts::TAU)));
        assert!(close(v.pitch, -45.0 * DEG), "no vertical movement, no change");
        v.orbit(0.0, 1.0e6);
        assert!(close(v.pitch, MIN_PITCH), "steepest at -89°: {}", v.pitch);
        v.orbit(0.0, -1.0e6);
        assert!(close(v.pitch, MAX_PITCH), "flattest at -5°: {}", v.pitch);
    }

    #[test]
    fn pan_view_moves_the_scene_with_the_pointer() {
        // yaw 0, 45° down: right is +x, up is +y (and -z, away from the viewer)
        let mut v = EditorView::from_body(Vec3::ZERO, 0.0);
        let k = v.distance * PAN_PER_PX;
        v.pan_view(10.0, 0.0);
        assert!(close(v.focus.x, -10.0 * k), "dragged right: the focus goes left, so the scene goes right");
        assert!(close(v.focus.y, 0.0) && close(v.focus.z, 0.0));
        let mut u = EditorView::from_body(Vec3::ZERO, 0.0);
        u.pan_view(0.0, 10.0);
        assert!(u.focus.y > 0.0, "dragged down: the focus rises, so the scene goes down");
        // the step grows with the distance
        let mut far = EditorView::from_body(Vec3::ZERO, 0.0);
        far.distance = 24.0;
        far.pan_view(10.0, 0.0);
        assert!(close(far.focus.x, -2.0 * v.focus.x.abs()), "twice the distance, twice the step");
    }

    #[test]
    fn pan_ground_follows_the_turn_and_the_distance() {
        let mut v = EditorView::from_body(Vec3::ZERO, 0.0);
        v.pan_ground(1.0, 0.0, 1.0);
        let step = 12.0 * PAN_RATE;
        assert!(close(v.focus.z, -step) && close(v.focus.x, 0.0) && close(v.focus.y, 0.0), "{:?}", v.focus);
        let mut r = EditorView::from_body(Vec3::ZERO, 0.0);
        r.pan_ground(0.0, 1.0, 1.0);
        assert!(close(r.focus.x, step), "right is +x at yaw 0");
        // diagonal input is not faster than straight
        let mut d = EditorView::from_body(Vec3::ZERO, 0.0);
        d.pan_ground(1.0, 1.0, 1.0);
        assert!((d.focus.length() - step).abs() < 1e-3, "{:?}", d.focus);
        // at twice the distance, twice the speed
        let mut f = EditorView::from_body(Vec3::ZERO, 0.0);
        f.distance = 24.0;
        f.pan_ground(1.0, 0.0, 1.0);
        assert!(close(f.focus.z, -2.0 * step));
    }

    #[test]
    fn lift_raises_and_lowers_the_focus() {
        let mut v = EditorView::from_body(Vec3::ZERO, 0.0);
        v.lift(1.0, 0.5);
        assert!(close(v.focus.y, 12.0 * PAN_RATE * 0.5));
        v.lift(-1.0, 0.5);
        assert!(close(v.focus.y, 0.0));
    }

    #[test]
    fn zoom_multiplies_the_distance_within_the_limits() {
        let mut v = EditorView::from_body(Vec3::ZERO, 0.0);
        v.zoom(1.0, None);
        assert!(close(v.distance, 12.0 * ZOOM_STEP));
        v.zoom(-1.0, None);
        assert!(close(v.distance, 12.0));
        v.zoom(1000.0, None);
        assert!(close(v.distance, MIN_DISTANCE));
        v.zoom(-1000.0, None);
        assert!(close(v.distance, MAX_DISTANCE));
        v.zoom(f32::NAN, None);
        assert!(close(v.distance, MAX_DISTANCE), "a NaN wheel changes nothing");
    }

    #[test]
    fn zoom_towards_a_point_keeps_that_point_on_the_same_ray() {
        let mut v = EditorView::from_body(Vec3::new(0.0, 2.0, 0.0), 0.7);
        let (eye, dir) = v.eye();
        // a point 5 m beyond the focus, on the view ray
        let p = v.focus + dir * 5.0;
        v.zoom(2.0, Some(p));
        let (eye2, dir2) = v.eye();
        assert!(close_v(dir2, dir), "the look direction does not change");
        assert!(close_v((p - eye2).normalize(), dir), "the point is still straight ahead of the eye");
        assert!(eye2.distance(eye) > 0.0, "the eye moved in");
    }

    #[test]
    fn clamp_focus_keeps_it_inside_the_box() {
        let mut v = EditorView::from_body(Vec3::new(500.0, -5.0, 3.0), 0.0);
        v.clamp_focus(Vec3::new(0.0, 0.0, 0.0), Vec3::new(256.0, 64.0, 256.0));
        assert_eq!(v.focus, Vec3::new(256.0, 0.0, 3.0));
    }

    #[test]
    fn plan_looks_straight_down_north_up_whatever_the_turn() {
        let mut v = EditorView::from_body(Vec3::ZERO, 1.0);
        v.mode = ViewMode::Plan;
        let (_, dir) = v.eye();
        assert!(close(dir.x, 0.0), "no sideways look: {dir:?}");
        assert!(dir.y < -0.999 && dir.z < 0.0, "straight down, a hair toward -z: {dir:?}");
        // the eye is above the focus at the distance
        let (at, _) = v.eye();
        assert!(close((at - v.focus).length(), 12.0) && at.y > 0.0);
        // Plan ignores the turn; Orbit gets it back
        v.toggle_mode();
        assert_eq!(v.mode, ViewMode::Orbit);
        let (_, back) = v.eye();
        assert!(close(back.x, -(1.0f32).sin() * (-45.0 * DEG).cos()), "the turn is kept: {back:?}");
    }

    #[test]
    fn plan_pans_north_and_south_on_the_ground() {
        let mut v = EditorView::from_body(Vec3::ZERO, 0.6);
        v.mode = ViewMode::Plan;
        v.pan_ground(1.0, 0.0, 1.0);
        assert!(v.focus.z < 0.0 && close(v.focus.x, 0.0), "forward is north (-z): {:?}", v.focus);
        let mut u = EditorView::from_body(Vec3::ZERO, 0.6);
        u.mode = ViewMode::Plan;
        u.pan_view(0.0, 10.0);
        assert!(u.focus.z < 0.0, "dragged down in Plan: the scene goes south, the focus goes north");
    }

    #[test]
    fn toggling_play_twice_returns_to_the_same_view() {
        let mut v = EditorView::from_body(Vec3::new(3.0, 1.0, -7.0), 0.4);
        v.active = true;
        v.orbit(30.0, 10.0);
        v.zoom(1.0, None);
        let before = v;
        v.toggle_play();
        assert!(v.playing && !v.active, "play: the view is off");
        v.toggle_play();
        assert!(!v.playing && v.active, "editing again: the view is on");
        assert_eq!(v.focus, before.focus);
        assert_eq!(v, before, "the turn and distance are kept too");
    }

    #[test]
    fn set_playing_hands_the_stream_back_to_the_body() {
        let mut v = EditorView::from_body(Vec3::new(8.0, 2.0, -4.0), 0.0);
        v.active = true;
        assert!(focus_blocks(&v, 0.25).is_some());
        v.set_playing(true);
        assert!(v.playing && !v.active);
        assert_eq!(focus_blocks(&v, 0.25), None, "play: streaming follows the body");
        v.set_playing(false);
        assert_eq!(v.focus, Vec3::new(8.0, 2.0, -4.0), "the focus is kept");
        assert!(v.active);
    }

    #[test]
    fn a_world_started_while_playing_stays_in_play() {
        let body = Vec3::new(1.0, 2.0, 3.0);
        let playing = EditorView::for_ready_world(body, 0.2, true);
        assert!(playing.playing && !playing.active, "travel in play: still in play");
        assert_eq!(playing.focus, body, "the start is from the body");
        let editing = EditorView::for_ready_world(body, 0.2, false);
        assert!(!editing.playing && editing.active, "travel while editing: the editor view at the arrival");
    }
}
