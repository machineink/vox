//! Walking, looking and building from the input actions.

use super::*;
use crate::drops::{ClickTarget, DropHit};
use vox_core::body::{Body, Occupancy};
use vox_core::movement::{MoveCmd, MoveEnv, MoveState, Tuning, push_from_others, push_of, quantise_push, step};
use vox_core::shape::Box16;
use vox_core::walk_shape::FULL_CUBE;
use vox_core::world::Cell;

/// May the player fly? Not in a world with damage: the server cannot tell a flight from a fall, so
/// a flier who lands would be hurt by the drop (health.md section c). Edit mode keeps its flight
/// (a lead decision in health.md), so it is allowed whatever the damage.
fn fly_allowed(damage: bool, edit: bool) -> bool {
    edit || !damage
}

/// The lowest water level (of 8) that holds a fall to the sinking pace. A film of one to three
/// eighths lets you drop through it as before (docs/design/water.md section 7).
const SINK_LEVEL: u8 = 4;

/// The click raycast never reaches further than this, whatever the zoom, in blocks.
const CLICK_REACH_MAX: f32 = 1024.0;
/// The shortest click reach, in blocks: what it was before it followed the zoom.
const CLICK_REACH_MIN: f32 = 160.0;
/// Half the camera's vertical field of view (Bevy's default, 45°), for the screen's top edge.
const HALF_FOV_Y: f32 = std::f32::consts::FRAC_PI_8;

/// How far a click's ray looks for the ground from above, in blocks: far enough to hit flat
/// ground at the top edge of the screen. The camera sits `zoom` metres back along a tilted view
/// from your chest (`camera::diablo_tilt`), so it is `zoom * sin(tilt) + chest` high and the
/// top edge looks `tilt - half fov` below the horizon. Zoomed out that is about 250 blocks, more
/// than the old 160, and the screen's corners are farther still, so it carries a margin. Kept
/// inside `CLICK_REACH_MIN..=CLICK_REACH_MAX`.
pub(crate) fn click_reach(zoom: f32, block_m: f32) -> f32 {
    let tilt = diablo_tilt(zoom);
    let height = zoom * tilt.sin() + vox_core::in_blocks(1.2) * block_m;
    let edge = (tilt - HALF_FOV_Y).max(0.05);
    let metres = height / edge.sin() * 1.5;
    let reach = metres / block_m;
    // a NaN zoom (a page command can set one) must not give the ray an endless reach
    if reach.is_nan() { CLICK_REACH_MIN } else { reach.clamp(CLICK_REACH_MIN, CLICK_REACH_MAX) }
}

/// The optional resources the walk reads: the wheels, the prop cells, the plant cells, the
/// editor's view and its outbox (in edit mode; the outbox takes a brush's refusal), and the
/// blocks (their shapes; without a palette every solid block is a cube), and the agents on screen
/// (players are pushed off them as off other players).
type Overlay<'w> = (
    Option<Res<'w, crate::wheel::Wheels>>,
    Option<Res<'w, crate::props::PropOccupancy>>,
    Option<Res<'w, crate::plants::PlantCells>>,
    Option<Res<'w, crate::editor::view::EditorView>>,
    Option<ResMut<'w, crate::editor::EditorOutbox>>,
    Option<Res<'w, crate::blocks::Blocks>>,
    Option<ResMut<'w, crate::wheel::ShapeMenu>>,
    Option<Res<'w, crate::entities::WorldEntities>>,
    Option<Res<'w, crate::agents::AgentViews>>,
    Option<ResMut<'w, super::drag::Drag>>,
    Option<Res<'w, crate::combat::ClientCombat>>,
);

/// The shape of the block at `c` in this app's palette. A connecting block (a fence, wall, pane or
/// stair corner) takes its arms from its four horizontal neighbours, read from the view only when
/// it connects (`Palette::shape_around`); both the walk and the pick use this.
fn shape_at<'a>(w: &'a WorldClient, pal: &'a crate::blocks::Palette, c: Cell) -> Option<&'a vox_core::shape::Shape> {
    let id = w.local(w.view.get(c));
    pal.shape_around(id, || vox_core::walk_shape::AROUND.map(|d| w.local(w.view.get([c[0] + d[0], c[1] + d[1], c[2] + d[2]]))))
}

/// The boxes of each cell a walking body meets: a solid block's shape (a slab, stairs, a post),
/// or a full cube where the block has none. Air and liquids are `None`, as `stands_on` says. The
/// cell holds the server's block id, so the shape is looked up by this app's id (`WorldClient::local`).
/// The floor and the palette-less client use cubes, as before shapes.
fn block_boxes<'a>(w: &'a WorldClient, pal: Option<&'a crate::blocks::Palette>) -> impl Fn(Cell) -> Option<&'a [Box16]> + Copy + 'a {
    move |c: Cell| {
        if !w.stands_on(c) {
            return None;
        }
        Some(vox_core::walk_shape::boxes(pal.and_then(|p| shape_at(w, p, c))))
    }
}

/// What a walking body is stopped by, as boxes per cell: the blocks (their shapes, from
/// `blocks`), the props (whole cells) and the plants' trunks (whole cells). A body that starts
/// inside a trunk (after a spawn or a portal) can walk out of it, as `Body::escaping` allows. Only
/// a trunk that is not a real block is soft: a block is never opened, even where a trunk is too.
fn walk_boxes<'a, B: Fn(Cell) -> Option<&'a [Box16]> + 'a>(body: &Body, blocks: B, props: &'a Occupancy, trunks: &'a Occupancy) -> impl Fn(Cell) -> Option<&'a [Box16]> + use<'a, B> {
    // the trunks the body overlaps now are open to it (`Body::escaping`, taken when called)
    let inside = body.overlapped();
    move |c: Cell| {
        if props.contains(c) {
            return Some(FULL_CUBE);
        }
        match blocks(c) {
            Some(b) => Some(b),
            None => (trunks.contains(c) && !inside.contains(&c)).then_some(FULL_CUBE),
        }
    }
}

/// What the walk reads besides the body and the command: the blocks' shapes, the cells the props
/// and trunks hold, the plants, the agents and the tuning. The live steps and the replay of the
/// server's `Moved` (`predict_move`) both go through it, so the two cannot come to differ.
#[derive(Clone, Copy)]
pub(super) struct Walk<'a> {
    pub pal: Option<&'a crate::blocks::Palette>,
    pub props: &'a Occupancy,
    pub trunks: &'a Occupancy,
    pub plants: Option<&'a crate::plants::PlantCells>,
    pub agents: Option<&'a crate::agents::AgentViews>,
    pub tuning: Tuning,
    pub edit: bool,
}

impl Walk<'_> {
    /// The surroundings of `body` where it stands: read before every step, as the server reads them
    /// (`world/walk.rs`), so a frame holding several steps changes speed at the same step.
    fn env(&self, w: &WorldClient, body: &Body, push: [f32; 2]) -> MoveEnv {
        // the biome you're in: slower on sand, snow and mud; lighter in space (vox_core::biome::rules)
        let rules = w.biome_rules_at(body.pos);
        // a walk is slowed where the body stands in a crown or cover (not while flying, which passes
        // through them)
        let slow = if w.fly { 1.0 } else { body.slow(|c| self.plants.map_or(1.0, |p| p.slow_at(c))) };
        // water slows a fall (ADR 0004 decision 9): in water of level 4 or more the fall is held to
        // a sinking pace (`movement::step` does it, told `in_water`)
        let feet = body.pos.map(|v| v.floor() as i32);
        let sinks = |c: [i32; 3]| w.water_level(w.view.get(c)) >= SINK_LEVEL;
        let in_water = sinks([feet[0], feet[1] + 1, feet[2]]) || sinks(feet);
        MoveEnv {
            falling: w.falling,
            biome_gravity: rules.gravity,
            speed_factor: rules.speed,
            slow,
            in_water,
            push,
            tuning: self.tuning,
            size: w.block_size,
        }
    }

    /// The push the others give `body` where it stands: a velocity from their places, so solid cells
    /// and step-up still hold (none while flying or editing, which pass through). As the bytes the
    /// server is told, and walked with as such ([`Walk::step`]), so both walks take the same push.
    pub(super) fn felt(&self, w: &WorldClient, body: &Body) -> [i8; 2] {
        if w.fly || self.edit {
            return [0, 0];
        }
        let mut others: Vec<(u32, [f32; 3])> = w.others_at().into_iter().map(|(id, p)| (id, p.to_array())).collect();
        // agents push a player as players do, drawn where the player sees them
        if let Some(views) = self.agents {
            others.extend(views.drawn_blocks(w.block_size).into_iter().map(|(id, p)| (crate::agents::push_id(id), p)));
        }
        quantise_push(push_from_others(body.pos, w.you.unwrap_or(u32::MAX), &others, w.scale()), w.scale())
    }

    /// One step of the walk, in the surroundings of the body as this step finds it, pushed by `felt`
    /// ([`Walk::felt`]) and against what stops it there.
    pub(super) fn step(&self, w: &WorldClient, ms: &mut MoveState, cmd: MoveCmd, felt: [i8; 2]) {
        let env = self.env(w, &ms.body, push_of(felt, w.scale()));
        let boxes = walk_boxes(&ms.body, block_boxes(w, self.pal), self.props, self.trunks);
        step(ms, cmd, &env, boxes);
    }

    /// Takes up the server's waiting `Moved`, if there is one, replaying with this walk.
    pub(super) fn reconcile(&self, w: &mut WorldClient) {
        if w.predict.has_moved() {
            predict_move::apply_moved(w, |wr, ms, cmd, felt| self.step(wr, ms, cmd, felt));
        }
    }
}

/// Whether a pointer may target `cell` (and so break it, build against it, or outline it). The server
/// refuses an edit outside the world's bounds (`Why::Outside`), and on a planet tile the ground past
/// them is the neighbouring tile's, which you walk on but do not build in: no target there.
pub(crate) fn may_target(bounds: vox_core::Bounds, cell: Cell) -> bool {
    bounds.contains(cell)
}

/// The cell a block goes in when placed on the face `h` shows: the cell past its own, along its normal.
fn placed_cell(h: Hit) -> Cell {
    [h.cell[0] + h.normal[0], h.cell[1] + h.normal[1], h.cell[2] + h.normal[2]]
}

/// What a fresh press of Place does with the hit of the aim: a prop within reach is used (its id
/// is returned, and the press places nothing); anything else is a placement, as before. Pure, so
/// the choice is tested on its own. `prop_in_reach` says whether a prop is within [`REACH_M`].
pub fn use_or_place(hit: Option<crate::editor::pick::Hit>, prop_in_reach: impl Fn(vox_core::entity::EntityId) -> bool) -> Option<vox_core::entity::EntityId> {
    match hit {
        Some(crate::editor::pick::Hit::Entity { id, .. }) if prop_in_reach(id) => Some(id),
        _ => None,
    }
}

/// Walking, flying, looking, choosing and building.
///
/// Diablo camera (the default, except in a witness, script, measurement or picture run, which
/// starts in first person; `--camera first|behind|diablo` chooses): WASD or the left stick walk
/// relative to the screen, a left click (or holding it) walks to the point under the mouse, the
/// wheel zooms, Q and R turn the view, right click builds where the mouse points, Shift + right
/// click takes a block away. F5 (the View action) goes round the views: first person, behind, from above.
/// Behind camera: the mouse looks round once captured and the crosshair builds.
///
/// Walking, looking and building, from [`crate::input::Actions`] (keyboard and mouse or a
/// gamepad, whichever is in use). Held break and place repeat, as in a creative world.
#[allow(clippy::too_many_arguments)]
pub fn controls(
    mut w: ResMut<WorldClient>,
    mut av: ResMut<crate::LocalAvatar>,
    actions: Res<crate::input::Actions>,
    settings: Res<crate::input::InputSettings>,
    active: Res<crate::input::ActiveDevice>,
    mode: Res<crate::input::UiMode>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<crate::WorldCamera>>,
    real: Res<Time<Real>>,
    mut walkers: Query<&mut Transform, With<Walker>>,
    mut shown: Query<&mut Visibility>,
    mut repeat: Local<BuildRepeat>,
    // the wheels (if they are in), the prop cells that block walking (if props are in) and the
    // plants' cells (if plants are in); one parameter, to stay within Bevy's sixteen
    overlay: Overlay<'_>,
    mut editor: Option<ResMut<crate::editor::EditorState>>,
) {
    let (wheels, props, plant_cells, editor_view, mut outbox, blocks, mut shapes, world_entities, agents, mut drag, combat) = overlay;
    // combat mode (`combat`): the pointer attacks and the number keys use abilities, so the clicks
    // do not walk or build and the digits do not pick blocks
    let combat_on = combat.as_ref().is_some_and(|c| c.on);
    let pal = blocks.as_ref().and_then(|b| b.palette.as_ref());
    // a wheel open has the mouse and the right stick, and you stand still while you choose
    let wheel_open = wheels.as_ref().is_some_and(|q| q.is_open());
    // in the emote wheel the left stick looks round, to aim at what to lock on to (the right
    // stick is picking the emote)
    let emote_aim = wheels.as_ref().is_some_and(|q| q.open == Some(crate::wheel::WheelKind::Emotes));
    // this frame's click is not known to be a pick until the mouse is looked at below
    if let Some(e) = editor.as_mut() {
        e.pointer_claimed = false;
    }
    // before the frame logs a command: a new world's link starts with fresh ones (`predict_move`)
    {
        let w = &mut *w;
        w.predict.on_link(w.url.as_deref());
    }
    if !w.active() {
        // nothing steps the body, so it is drawn where it is
        w.predict.advance(0.0, false);
        return;
    }
    let cmds = std::mem::take(&mut w.cmds);
    let stood = w.body.pos;
    for c in cmds {
        run_command(&mut w, &c);
    }
    if w.body.pos != stood {
        // a `goto`: the commands before it lead to the old place
        w.predict.clear_cmds();
    }
    // arriving (or through a portal, or by a waypoint until its ground is here): a button already
    // held then doesn't count
    if !w.ready || w.watch || w.holding_arrival() {
        repeat.armed = false;
        // nothing steps the body, so it is drawn where it is
        w.predict.advance(0.0, false);
        // nor is it walking: nothing waiting to be sent or taken up is kept
        w.predict.stand();
        return;
    }
    // a menu is open: it has the input, and the mouse
    if *mode == crate::input::UiMode::Menu {
        if let Ok((_, mut c)) = windows.single_mut() {
            if w.captured {
                c.grab_mode = CursorGrabMode::None;
                c.visible = true;
                w.captured = false;
            }
        }
        repeat.held = None;
        repeat.armed = false;
        // nothing steps the body while a menu is open, so it is drawn where it is, not a step behind
        w.predict.advance(0.0, false);
        return;
    }
    use crate::input::Action as A;
    let dt = real.delta_secs().min(0.25);
    let size = w.block_size;
    let now = w.now();
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let pad_active = active.is_gamepad();
    // edit mode is the editor's state being there (EditorPlugin is added only then): the player
    // always flies, at the edit flight's speed (editor::camera)
    let edit = editor.is_some();
    // the editor's view (editor::view) is on once the world is ready: the camera is its, and the
    // body stands still (no walking, flying, turning or mouse look). Clicks still build and pick.
    let view_on = editor_view.as_ref().is_some_and(|v| v.active);
    // a right or middle press that moved is an orbit or a pan, not a click (see EditorView)
    let view_dragged = editor_view.as_ref().is_some_and(|v| v.dragged_this_press);
    // the walk's numbers (`feel`): the editor keeps its own flight speed
    let tune = feel::tuning();
    let fly_speed = if edit { crate::editor::camera::EDIT_FLY } else { tune.fly };
    let up_speed = if edit { fly_speed } else { tune.fly_up };
    // with an editor tool that takes the click (Select picks, Portal places a doorway: see
    // Tool::consumes_click) a click neither breaks a block nor walks to the point
    // in play mode (the editor's view let go) the clicks are the player's own again
    let click_taken = view_on && editor.as_ref().and_then(|e| e.tool).is_some_and(|t| t.consumes_click());
    // no props in the world (or none loaded): the blocks alone stop the body
    let no_props = Occupancy::default();
    let occupancy = props.as_ref().map_or(&no_props, |p| &p.0);
    // plant trunks block like props; a crown or the ground cover slows you (`plants::PlantCells`)
    let no_trunks = Occupancy::default();
    let trunks = plant_cells.as_ref().map_or(&no_trunks, |p| &p.trunks);
    let walk = Walk {
        pal,
        props: occupancy,
        trunks,
        plants: plant_cells.as_deref(),
        agents: agents.as_deref(),
        // edit mode flies at its own speed, both ways
        tuning: Tuning { fly: fly_speed, fly_up: up_speed, ..*tune },
        edit,
    };
    // the server's word first, so this frame walks on from it
    walk.reconcile(&mut w);
    if actions.just_pressed(A::View) && !view_on {
        w.cam_mode = w.cam_mode.next();
        let s = w.cam_mode.label();
        w.notice(s);
    }
    let diablo = w.cam_mode == CamMode::Diablo;
    // your own body is out of sight in first person
    if let Some(root) = av.root {
        if let Ok(mut v) = shown.get_mut(root) {
            let want = if w.cam_mode == CamMode::First { Visibility::Hidden } else { Visibility::Inherited };
            if *v != want {
                *v = want;
            }
        }
    }
    // ---- the mouse: captured for looking (first person, behind); a pointer from above.
    // The click that captures it does nothing else.
    let clicked = (mouse.just_pressed(MouseButton::Left), mouse.just_pressed(MouseButton::Right));
    let mut swallowed = false;
    let mut cursor_at = None;
    if let Ok((win, mut c)) = windows.single_mut() {
        if diablo || view_on {
            if w.captured {
                c.grab_mode = CursorGrabMode::None;
                c.visible = true;
                w.captured = false;
            }
            cursor_at = win.cursor_position();
        } else if !w.captured && (clicked.0 || clicked.1) && !pad_active {
            c.grab_mode = CursorGrabMode::Locked;
            c.visible = false;
            w.captured = true;
            swallowed = true;
        }
    }
    if let Some(e) = editor.as_mut() {
        e.pointer_claimed = swallowed;
    }
    // the ray under the pointer, from where the camera was last frame
    w.pick = None;
    if let (Some(pos), Ok((cam, gt))) = (cursor_at, cams.single()) {
        if let Ok(ray) = cam.viewport_to_world(gt, pos) {
            w.pick = Some((ray.origin / size, Vec3::from(ray.direction)));
        }
    }
    // ---- look and zoom (not while a wheel has the mouse and stick)
    if w.captured && !diablo && !wheel_open {
        w.cam_yaw -= actions.mouse_delta.x * settings.mouse_look;
        w.cam_pitch -= actions.mouse_delta.y * settings.mouse_look;
    }
    // (a pad's left stick only: on the keyboard WASD would turn it, and the view stays put; from
    // above, the stick turns the view but doesn't zoom; the look setting's inversion applies)
    let look = if emote_aim && pad_active {
        let m = actions.movement;
        let y = if diablo { 0.0 } else if settings.invert_y { -m.y } else { m.y };
        Vec2::new(m.x, y)
    } else if wheel_open || view_on {
        Vec2::ZERO
    } else {
        actions.look_stick
    };
    if look != Vec2::ZERO {
        w.cam_yaw -= look.x * settings.stick_look * dt;
        if diablo {
            w.zoom = (w.zoom * (1.0 - look.y * 1.5 * dt)).clamp(4.0, 45.0);
        } else {
            w.cam_pitch += look.y * settings.stick_look * 0.75 * dt;
        }
    }
    w.cam_pitch = w.cam_pitch.clamp(-1.45, 1.3);
    if diablo {
        // Q and R turn the view an eighth of a turn
        if keys.just_pressed(KeyCode::KeyQ) {
            w.cam_yaw += std::f32::consts::FRAC_PI_4;
        }
        if keys.just_pressed(KeyCode::KeyR) {
            w.cam_yaw -= std::f32::consts::FRAC_PI_4;
        }
    }
    // ---- moving
    let mut stick = if wheel_open { Vec2::ZERO } else { actions.movement };
    let mut jump = actions.just_pressed(A::Jump) && !wheel_open;
    jump |= std::mem::take(&mut w.auto_jump);
    if let Some((dir, until)) = w.auto {
        if now < until {
            stick += dir;
        } else {
            w.auto = None;
        }
    }
    let up = actions.pressed(A::Jump) && !wheel_open;
    let down = actions.pressed(A::Down) && !wheel_open;
    let run = actions.pressed(A::Sprint);
    // fly: its own button, or jump twice quickly
    let mut toggle_fly = actions.just_pressed(A::Fly) && !wheel_open;
    if jump {
        if now - repeat.last_jump < 0.3 {
            toggle_fly = true;
            repeat.last_jump = -1.0;
        } else {
            repeat.last_jump = now;
        }
    }
    // ---- the quick blocks: the number keys, and (if bound) next and previous; while a wheel
    // is open, the mouse wheel turns its pages instead
    if let Some(i) = actions.digit.filter(|_| !wheel_open && !combat_on)
        && i < w.hotbar.len()
    {
        w.slot = i;
        w.hand_prop = None;
        if let Some(s) = shapes.as_mut() {
            s.held = None;
        }
    }
    let mut cycle = if wheel_open { 0 } else { actions.just_pressed(A::HotbarNext) as i32 - actions.just_pressed(A::HotbarPrev) as i32 };
    if actions.scroll.abs() > 0.0 && !wheel_open {
        if view_on && !shift {
            // the editor's view zooms on the wheel (editor::view); Shift+wheel still cycles
        } else if diablo && !shift {
            // the wheel zooms the camera in and out
            w.zoom = (w.zoom * (1.0 - actions.scroll.signum() * 0.12)).clamp(4.0, 45.0);
        } else {
            cycle -= actions.scroll.signum() as i32;
        }
    }
    if cycle != 0 && !w.hotbar.is_empty() {
        let n = w.hotbar.len() as i32;
        w.slot = ((w.slot as i32 + cycle).rem_euclid(n)) as usize;
        w.hand_prop = None;
        if let Some(s) = shapes.as_mut() {
            s.held = None;
        }
    }
    if edit {
        // nothing turns the edit flight off
        if !w.fly {
            w.fly = true;
            w.vy = 0.0;
        }
    } else if !fly_allowed(w.damage, edit) {
        // the toggle does nothing here, and a flight begun before (in edit mode) is over
        w.fly = false;
    } else if toggle_fly {
        w.fly = !w.fly;
        w.vy = 0.0;
        let s = if w.fly { "Flying" } else { "Walking" };
        w.notice(s);
    }
    // ---- breaking and placing: on press, then again while held as long as the aim stays put
    // (holding the button and looking round must not sweep blocks away)
    let turned = actions.mouse_delta.length() * settings.mouse_look * w.captured as i32 as f32
        + actions.look_stick.length() * settings.stick_look * dt;
    let (mut place, mut remove) = (false, false);
    // whether this frame's place is a press and not a repeat of a held button: Use happens once per press
    let mut press_place = false;
    if wheel_open {
        // a wheel's choosing is not building; a button held as it closes doesn't count
        repeat.held = None;
        repeat.armed = false;
    } else if (diablo || view_on) && !pad_active {
        // from above, the pointer builds: right click places, shift and right click removes. In
        // the editor's view a right press may start an orbit, so its click counts on the release,
        // and not when the press moved
        let click = !combat_on && if view_on { mouse.just_released(MouseButton::Right) && !view_dragged } else { clicked.1 };
        place = click && !shift;
        remove = click && shift;
        press_place = place;
    } else if !swallowed {
        let mut held = (actions.pressed(A::Break), actions.pressed(A::Place));
        let mut just = (actions.just_pressed(A::Break), actions.just_pressed(A::Place));
        // the click of a tool that takes it is the Break action; it must not reach the repeat
        // (zeroed before the step, so the repeat timer does not latch on it)
        if click_taken {
            held.0 = false;
            just.0 = false;
        }
        (remove, place) = repeat.step(held, just, now, turned);
        press_place = place && just.1;
    }
    // in the editor's view a middle press that became a pan is not a pick: the pick counts on the release
    let pick = if view_on { actions.just_released(A::Pick) && !view_dragged } else { actions.just_pressed(A::Pick) };
    let pick = pick && !wheel_open;
    // ---- where to walk
    let stick = stick.clamp_length_max(1.0);
    // "forward" is up the screen: the camera's direction on the ground. In a Diablo camera it
    // turns with the camera while a key is held. Through a cut to a fixed camera it stays as it
    // was until you let go (`move_yaw`, set by `arrive`)
    let screen_yaw = {
        let d = w.cam_dir;
        if d.x.abs() + d.z.abs() > 1e-3 { (-d.x).atan2(-d.z) } else { w.cam_yaw }
    };
    let basis = if stick.length() > 0.1 {
        if diablo { w.move_yaw.unwrap_or(screen_yaw) } else { *w.move_yaw.get_or_insert(screen_yaw) }
    } else {
        w.move_yaw = None;
        screen_yaw
    };
    let fwd = Vec3::new(-basis.sin(), 0.0, -basis.cos());
    let right = Vec3::new(basis.cos(), 0.0, -basis.sin());
    let mut dir = fwd * stick.y + right * stick.x;
    // a click (or holding the button) on the ground walks there; a press that has talked does not
    let (held_down, fresh_press) = (mouse.pressed(MouseButton::Left), mouse.just_pressed(MouseButton::Left));
    let talk_free = w.click_talk.track(held_down, fresh_press);
    let press_free = repeat.click_drop.track(held_down, fresh_press) && talk_free;
    if diablo
        && press_free
        && !wheel_open
        && mouse.pressed(MouseButton::Left)
        // in combat mode the left click attacks: Shift + Left walks there instead
        && shift == combat_on
        && !click_taken
        && !view_on
        && let Some((o, d)) = w.pick
    {
        // a press on a talkable person walks up to them (`talk::ClickTalk`); a click elsewhere forgets them
        let fresh = mouse.just_pressed(MouseButton::Left);
        let reach = click_reach(w.zoom_now, size);
        let ground = ray::raycast_with(|c| w.solid_at(c), o.to_array(), d.to_array(), reach);
        // a block between the pointer and a person hides them: the click is on the block
        let wall = ground.as_ref().map_or(reach, |h| h.distance);
        let at_agent = agents.as_deref().and_then(|a| w.click_talk.aim(a, (o, d), wall, size, fresh));
        // a press on loot lying there takes it (or walks up to it) instead of walking to the ground
        // behind it, and the drop is kept for the length of the press (`drops::ClickDrop`)
        let at_drop = if at_agent.is_none() && fresh { repeat.click_drop.press(crate::drops::pick(&w.items.drops, (o, d), wall, size, Vec3::from(w.body.pos))) } else { None };
        let ground_spot = ground.map(|h| IVec3::from(h.cell).as_vec3() + Vec3::new(0.5, 1.0, 0.5));
        match crate::drops::click_target(at_agent, at_drop, repeat.click_drop.held(), ground_spot) {
            Some(ClickTarget::Agent(feet)) => {
                if fresh {
                    w.goal = Some(feet);
                }
            }
            Some(ClickTarget::Drop(DropHit::Take(id))) => {
                w.goal = None;
                w.pickup(id);
            }
            Some(ClickTarget::Drop(DropHit::Walk(spot))) | Some(ClickTarget::Held(spot)) | Some(ClickTarget::Ground(spot)) => w.goal = Some(spot),
            None => {}
        }
    }
    if dir.length() > 0.1 {
        w.goal = None;
        w.click_talk.clear();
    } else if let Some(g) = w.goal {
        let to = Vec3::new(g.x - w.body.pos[0], 0.0, g.z - w.body.pos[2]);
        if to.length() < 0.4 {
            w.goal = None;
        } else {
            dir = to.normalize() * (to.length() / 2.0).clamp(0.35, 1.0);
        }
    }
    let me = Vec3::from(w.body.pos);
    match agents.as_deref().and_then(|a| w.click_talk.step(a, me, size)) {
        Some(crate::talk::ClickStep::Walk(feet)) => w.goal = Some(feet),
        Some(crate::talk::ClickStep::Talk(agent)) => {
            w.goal = None;
            w.send(&vox_core::wire::ToServer::Talk { agent });
        }
        None => {}
    }
    // a fly-to (the page's go-to, editor::camera) gives way to the player's own motion: any
    // walking, flying or click-to-walk cancels it; while it runs, the keys add nothing, so the
    // total speed stays at the flight's
    let mut flying_to = false;
    if let Some(s) = editor.as_mut().filter(|s| s.fly_to.is_some()) {
        if dir.length() > 0.1 || up || down {
            s.fly_to = None;
        } else {
            flying_to = true;
        }
    }
    if flying_to {
        dir = Vec3::ZERO;
    }
    // the biome you're in: slower on sand, snow and mud; lighter in space (vox_core::biome::rules)
    let rules = w.biome_rules_at(w.body.pos);
    let speed = if w.fly { fly_speed } else { (if run { tune.run } else { tune.walk }) * feel::biome_speed(rules.speed) } / size;
    // in fixed steps of 1/60 s (`predict_move`), as many as the frame's time holds, so a slow frame
    // (or a slow machine) still moves in real time and a fast one may make none; the frame then
    // draws the body between its last two places (none while the editor's view is on: the body
    // stands still)
    let frame = real.delta_secs().min(predict_move::MAX_FRAME_S);
    let steps = w.predict.advance(frame, !view_on);
    // crossing to a world not yet greeted: what is walked now waits to be sent, so only so much
    let waiting = w.travelling() && !w.session.greeted();
    let steps = w.predict.held_steps(steps, waiting) as usize;
    if steps == 0 && waiting && w.predict.full() {
        // held: standing, so the clip does not walk in place
        w.velocity = [0.0; 3];
    }
    // the editor's view holds the body still: it starts again from rest, not at its old speed
    if view_on {
        w.move_v = [0.0; 2];
    }
    // a jump pressed in a frame with no step waits for the next one; one pressed while the
    // editor's view holds the body is dropped (`advance` just cleared the latch)
    w.predict.latch_jump(jump && !view_on);
    let mut jump = steps > 0 && w.predict.take_jump();
    let before = w.body.pos;
    // a floor, row or stamp built through the body (the server takes a fill without looking at the
    // builder's box) would hold it fast: lift it onto what was built
    if steps > 0 && !w.fly {
        let mut body = w.body;
        let popped = {
            let wr: &WorldClient = &w;
            let boxes = walk_boxes(&body, block_boxes(wr, pal), occupancy, trunks);
            body.pop_out(boxes, w.player().height + 1.0)
        };
        if popped {
            w.body = body;
            w.vy = w.vy.max(0.0);
        }
    }
    // the walk itself is the shared step (`vox_core::movement`): its velocity eases toward what the
    // keys ask, quick to start and quicker to stop and slower in the air; flying takes the ask at
    // once; the push from others is added on top and is not eased
    let mut flags = 0;
    for (on, flag) in [(run, MoveCmd::RUN), (w.fly, MoveCmd::FLY), (up, MoveCmd::UP), (down, MoveCmd::DOWN)] {
        if on {
            flags |= flag;
        }
    }
    let mut ms = MoveState { body: w.body, vy: w.vy, move_v: w.move_v, grounded: w.grounded };
    for i in 0..steps {
        let was_grounded = ms.grounded;
        let cmd = MoveCmd { dir: MoveCmd::quantise([dir.x, dir.z]), flags: if jump { flags | MoveCmd::JUMP } else { flags } };
        let from = ms.body.pos;
        let felt = walk.felt(&w, &ms.body);
        walk.step(&w, &mut ms, cmd, felt);
        w.predict.push_felt(cmd, felt);
        if i + 1 == steps {
            w.predict.moved(from, ms.body.pos);
        }
        // a jump is used up once it has left the ground; until then it waits for it
        if was_grounded && !w.fly {
            jump = false;
        }
    }
    w.body = ms.body;
    w.vy = ms.vy;
    w.grounded = ms.grounded;
    w.move_v = ms.move_v;
    // how fast we really moved, for a crossing to carry on
    // (a frame with no step keeps the last speed; the editor's view has none)
    let stepped = steps as f32 * predict_move::STEP_S;
    if steps > 0 {
        let v = [0, 1, 2].map(|i| (w.body.pos[i] - before[i]) / stepped);
        w.velocity = if v.iter().all(|x| x.is_finite()) { v } else { [0.0; 3] };
    } else if view_on {
        w.velocity = [0.0; 3];
    }
    // walking to a point and stuck against something: give up
    if steps > 0 && w.goal.is_some() && dir.length() > 0.1 {
        let moved = Vec2::new(w.body.pos[0] - before[0], w.body.pos[2] - before[2]).length();
        if moved < speed * stepped * 0.05 {
            w.goal = None;
            w.click_talk.clear();
        }
    }
    // at a tile's edge that leads on: over it
    if !view_on {
        w.edge_check();
    }
    // asked the way down and not answered yet: hold the fall above the reset below
    w.hold_for_answer();
    if !view_on && w.body.pos[1] < w.view.confirmed.bounds.lo[1] as f32 - vox_core::in_blocks(10.0) {
        w.body.pos = w.spawn;
        w.vy = 0.0;
        w.move_v = [0.0; 2];
        // the commands logged, and any answer to them, were for the body that fell
        w.predict.clear_cmds();
        w.notice("Back to the start");
    }
    // ---- face where you walk; walk while moving
    let moving = dir.length() > 0.1 && !view_on;
    if w.cam_mode == CamMode::First && !view_on {
        // in first person you face where you look
        w.yaw = screen_yaw + std::f32::consts::PI;
    } else if moving {
        let goal = dir.x.atan2(dir.z);
        let mut d = goal - w.yaw;
        d = (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        w.yaw += d * (1.0 - (-frame * tune.turn).exp());
    }
    // the clip follows the speed the body really made this frame (`w.velocity` is blocks a
    // second), not the keys: a flyer low and level walks too, and a wall stops the stride
    let ground = Vec2::new(w.velocity[0], w.velocity[2]).length() * size;
    let (mut gait, mut rate) = feel::gait(ground, w.grounded, w.velocity[1] * size, w.fly);
    // a fall lasts until the ground: at a jump's top the body is slow for a moment, and the clip
    // must not drop to a stand and back
    if av.gait == feel::Gait::Fall && !w.grounded && !w.fly {
        (gait, rate) = (feel::Gait::Fall, 1.0);
    }
    // `walking` keeps its old meaning (keys held, on foot): Vox Stream reads it to loop its walk
    let walking = moving && !w.fly && av.can_walk;
    if walking != w.moving {
        w.moving = walking;
        av.walking = walking;
    }
    // the gait changes rarely; the rate follows the speed, so it is only written when it moved
    if av.gait != gait {
        av.gait = gait;
    }
    if (av.gait_rate - rate).abs() > 1e-3 {
        av.gait_rate = rate;
    }
    if let Some(e) = w.walker
        && let Ok(mut t) = walkers.get_mut(e)
    {
        t.translation = Vec3::from(w.drawn_pos()) * size;
        t.rotation = Quat::from_rotation_y(w.yaw);
    }
    // ---- what you'd build on: the crosshair (behind), the pointer (from above), or with a
    // controller from above, the spot in front of your feet
    let head = Vec3::from(w.body.pos) + Vec3::Y * w.player().eyes;
    let reach_b = w.scale().blocks(REACH_M);
    let in_reach = |h: &Hit| {
        // the editor's view reaches as far as the pointer's ray does, not only as far as the body
        view_on
            || {
                let d2: f32 = (0..3).map(|i| (h.cell[i] as f32 + 0.5 - head[i]).powi(2)).sum();
                d2 <= reach_b * reach_b
            }
    };
    // the ray the aim goes along (origin and direction, in blocks) and how far it reaches
    let aim: Option<(Vec3, Vec3, f32)> = if diablo || view_on {
        let from_pad = pad_active || cursor_at.is_none();
        if from_pad {
            let ahead = Vec3::new(w.yaw.sin(), 0.0, w.yaw.cos());
            Some((head, (ahead * 2.2 - Vec3::Y * 1.6).normalize(), w.scale().blocks(4.0)))
        } else {
            w.pick.map(|(o, d)| (o, d, crate::editor::pick::PICK_REACH))
        }
    } else {
        let f = facing(w.cam_yaw, w.cam_pitch);
        let cam = w.cam_at / size;
        // start the ray level with the head, so blocks between the camera and you don't count
        let start = cam + f * (head - cam).dot(f).max(0.0);
        Some((start, f, w.scale().blocks(REACH_M + 2.0)))
    };
    // (the pad's ray is 4 m, well inside REACH, so the reach filter only matters for the others)
    // a shaped block (a slab, a post) is hit where its boxes are, not as a whole cube
    w.target = aim.and_then(|(o, d, max)| ray::raycast_shaped(pick_boxes(&w, pal), o.to_array(), d.to_array(), max)).filter(in_reach);
    w.target = w.target.filter(|h| may_target(w.view.confirmed.bounds, h.cell));
    // a held drag (client::drag) follows the aim and is sent on release; it builds nothing else meanwhile
    if let Some(d) = drag.as_deref_mut().filter(|d| d.holding()) {
        let mouse_held = (diablo || view_on) && !pad_active && mouse.pressed(MouseButton::Right);
        let (on, other) = if d.removing() { (A::Break, A::Place) } else { (A::Place, A::Break) };
        let held = mouse_held || actions.pressed(on);
        d.step(&mut w, aim.map(|(o, d, _)| (o, d)), held, actions.pressed(A::Alternate), wheel_open || edit || actions.just_pressed(other));
        (place, remove) = (false, false);
    }
    // likewise a held pull of a blueprint that stretches (client::stamp)
    if w.hand_print.as_ref().is_some_and(|h| h.pulling()) {
        let held = ((diablo || view_on) && !pad_active && mouse.pressed(MouseButton::Right)) || actions.pressed(A::Place);
        let sent = super::stamp::step(&mut w, aim.map(|(o, d, _)| (o, d)), held, wheel_open || edit || actions.just_pressed(A::Break));
        if let Some((id, d)) = sent.zip(drag.as_deref_mut()) {
            d.keep(id);
        }
        (place, remove) = (false, false);
    }
    let pick = pick && !drag.as_deref().is_some_and(|d| d.holding());
    // Use wins over placing: a fresh press of Place whose nearest hit is a prop within reach uses
    // it and places nothing. A held Place repeats placement only. Edit mode is building, so its
    // place click always places a block, even beside a prop (the player's Use is not for the editor).
    let use_id = match (aim, place && press_place && !remove && !edit, world_entities.as_deref()) {
        (Some((o, d, max)), true, Some(ents)) => {
            let props = ents.prop_boxes();
            let hit = crate::editor::pick::pick(o.to_array(), d.to_array(), max, |c| w.pick_solid_at(c), &[], &props);
            // the prop's box centre, as the eye's distance, the same reach as a block
            let reach = |id: vox_core::entity::EntityId| {
                props.iter().any(|(i, b)| *i == id && ((Vec3::from(b.min) + Vec3::from(b.max)) * 0.5).distance(head) <= reach_b)
            };
            use_or_place(hit, reach)
        }
        _ => None,
    };
    // a fresh press of Place at a talkable agent in front of you talks to it (talk.rs)
    let talk_to = agents.as_deref().and_then(|a| a.target).filter(|_| place && press_place && !remove && !edit);
    if let Some(agent) = talk_to {
        w.send(&vox_core::wire::ToServer::Talk { agent });
    } else if let Some(id) = use_id {
        w.use_prop(id);
    } else if let Some(h) = w.target {
        if remove {
            // edit mode's brush breaks by a fill; otherwise the block is edited as it always was
            if !crate::editor::fill::brush_click(&w, editor.as_deref_mut(), outbox.as_deref_mut(), h.cell, h.normal, false, 0) {
                w.edit(h.cell, 0);
                if let Some(d) = drag.as_deref_mut().filter(|_| !edit) {
                    d.begin(h.cell, h.normal, 0);
                }
            }
        } else if place && !edit && !down && pal.and_then(|p| p.def(w.local(w.view.get(h.cell)))).is_some_and(|d| d.usable) {
            // a usable block (a door, a lever) is used by a press, never built against; holding
            // the button does not toggle it again. Sneak to build against it instead.
            if press_place {
                w.use_block(h.cell);
            }
        } else if place && !may_target(w.view.confirmed.bounds, placed_cell(h)) {
            // a block there would be past the bounds: the server refuses it, so none is offered
        } else if place && !edit && w.hand_print.is_some() {
            // a blueprint in your hand: stamped by a press, its front toward you (client::stamp)
            if press_place && let Some((id, d)) = super::stamp::press(&mut w, placed_cell(h)).zip(drag.as_deref_mut()) {
                d.keep(id);
            }
        } else if place && !edit && w.hand_prop.is_some() {
            // a prop in your hand: put it down on the face you point at, facing you
            let c = placed_cell(h);
            let yaw = prop_yaw(w.yaw);
            w.put_prop(c, yaw);
        } else if place {
            let c = placed_cell(h);
            // a shape family in hand builds the variant it chooses for the way you face and where
            // you hit; the base when the palette has no such variant. The editor's Blocks tool
            // keeps the page's choice.
            let family = if matches!(editor.as_ref().and_then(|e| e.tool), Some(crate::editor::bridge::Tool::Blocks)) {
                None
            } else {
                shapes.as_ref().and_then(|s| s.held.as_ref()).filter(|(base, _)| *base == w.selected()).and_then(|(base, fam)| {
                    let hit = [h.at[0] - c[0] as f32, h.at[1] - c[1] as f32, h.at[2] - c[2] as f32];
                    family_block(w.block_name(*base), fam, facing_of_yaw(w.yaw), hit, side_of(h.normal), |n| w.block_id(n))
                })
            };
            let b = family.unwrap_or(placed_block(
                editor.as_ref().and_then(|e| e.tool),
                editor.as_ref().and_then(|e| e.block.as_deref()),
                |n| w.block_id(n),
                w.selected(),
            ));
            if !crate::editor::fill::brush_click(&w, editor.as_deref_mut(), outbox.as_deref_mut(), h.cell, h.normal, true, b) {
                w.edit(c, b);
                if let Some(d) = drag.as_deref_mut().filter(|_| !edit) {
                    d.begin(c, h.normal, b);
                }
            }
        } else if pick {
            let b = w.view.get(h.cell);
            w.pick_block(b);
            if let Some(s) = shapes.as_mut() {
                s.held = None;
            }
        }
    }
}

/// The facing (in [`vox_core::entity::PROP_YAWS`] steps) of a prop put down by a player facing
/// `yaw` (radians, as `WorldClient::yaw`): turned to face them, the nearest step.
pub fn prop_yaw(yaw: f32) -> u8 {
    let steps = vox_core::entity::PROP_YAWS as f32;
    let turn = (yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    ((turn * steps).round() as i32).rem_euclid(steps as i32) as u8
}

/// The block a place click builds. With the editor's Blocks tool, it is the block the page
/// chose, found by name in this world's palette (`lookup`); otherwise, or when the name is not
/// in the palette, it is the hotbar's block.
pub fn placed_block(
    tool: Option<crate::editor::bridge::Tool>,
    chosen: Option<&str>,
    lookup: impl Fn(&str) -> Option<u16>,
    hotbar: u16,
) -> u16 {
    match (tool, chosen) {
        (Some(crate::editor::bridge::Tool::Blocks), Some(name)) => lookup(name).unwrap_or(hotbar),
        _ => hotbar,
    }
}

/// The boxes of each cell a pointing ray meets: a solid block's shape, or a cube where it has
/// none. Air, and what can't be picked, are `None`, so the ray goes through. A shaped block is
/// hit where it is drawn (block-catalogue.md, section 7).
fn pick_boxes<'a>(w: &'a WorldClient, pal: Option<&'a crate::blocks::Palette>) -> impl Fn(Cell) -> Option<&'a [Box16]> + Copy + 'a {
    move |c: Cell| {
        if !w.pick_solid_at(c) {
            return None;
        }
        Some(vox_core::walk_shape::boxes(pal.and_then(|p| shape_at(w, p, c))))
    }
}

/// The side of a block a ray came in through, from the hit's normal (the way from the block to
/// the cell the block goes in). `None` when the ray started inside.
fn side_of(n: [i32; 3]) -> Option<vox_core::shape::Side> {
    use vox_core::shape::Side;
    let axis = (0..3).find(|&i| n[i] != 0)?;
    Some(match (axis, n[axis] > 0) {
        (0, true) => Side::PosX,
        (0, false) => Side::NegX,
        (1, true) => Side::PosY,
        (1, false) => Side::NegY,
        (_, true) => Side::PosZ,
        (_, false) => Side::NegZ,
    })
}

/// The way a stair, door or trapdoor faces, for a player whose heading is `yaw` (radians, as
/// `WorldClient::yaw`: the heading is `(sin, cos)` on the ground). It is the way back toward the
/// player, so a stair's step lands on the far side from them: looking north (yaw pi) gives South,
/// whose step is on the north half. North is -z, east +x.
///
/// `WorldClient::yaw` is the avatar's heading, not the camera's: in first person it follows the
/// look, otherwise it turns toward the way you walk. A player who stands still keeps the heading of
/// their last step, so a stair placed that way faces where they last walked, not where they look.
pub(crate) fn facing_of_yaw(yaw: f32) -> vox_core::shape::Facing {
    use vox_core::shape::Facing;
    let (x, z) = (-yaw.sin(), -yaw.cos());
    if z.abs() >= x.abs() {
        if z < 0.0 { Facing::North } else { Facing::South }
    } else if x > 0.0 {
        Facing::East
    } else {
        Facing::West
    }
}

/// The block a place click builds for a shape family in hand: the variant `family` chooses for
/// the way the player faces and where the ray hit (`vox_core::shape::choose_variant`), found by
/// name in the palette (`lookup`). `None` when there is no such variant; the caller places the
/// base then.
pub fn family_block(
    base: &str,
    family: &str,
    facing: vox_core::shape::Facing,
    hit: [f32; 3],
    side: Option<vox_core::shape::Side>,
    lookup: impl Fn(&str) -> Option<u16>,
) -> Option<u16> {
    let key = vox_core::shape::choose_variant(family, facing, hit, side)?;
    lookup(&vox_core::shape::variant_name(base, family, &key))
}

/// Held break and place, repeating; and when jump was last pressed (twice quickly flies).
#[derive(Default)]
pub struct BuildRepeat {
    held: Option<(crate::input::Action, f64)>,
    last_jump: f64,
    /// how far the view has turned since the button went down (radians)
    turned: f32,
    /// both buttons were up since the game last got the input back (arriving, a menu closing):
    /// a button already held then doesn't count
    armed: bool,
    /// the loot a left press chose, for the length of the press (`drops::ClickDrop`)
    click_drop: crate::drops::ClickDrop,
}

impl BuildRepeat {
    /// Turning further than this while holding stops the repeat until the next press.
    pub const TURN: f32 = 0.06;
    pub const FIRST: f64 = 0.3;
    pub const AGAIN: f64 = 0.22;

    /// Given (break, place) held and just pressed this frame, the time, and how far the view
    /// turned this frame: whether to break and whether to place now.
    pub fn step(&mut self, held: (bool, bool), just: (bool, bool), now: f64, turned: f32) -> (bool, bool) {
        use crate::input::Action as A;
        if !self.armed {
            self.armed = !held.0 && !held.1;
            self.held = None;
            return (false, false);
        }
        let mut out = (false, false);
        for (act, h, j) in [(A::Break, held.0, just.0), (A::Place, held.1, just.1)] {
            let fire = if j {
                self.held = Some((act, now + Self::FIRST));
                self.turned = 0.0;
                true
            } else if h && self.held.is_some_and(|(a, _)| a == act) {
                self.turned += turned;
                if self.turned > Self::TURN {
                    // looked away: no more until it's pressed again
                    self.held = None;
                    false
                } else if self.held.is_some_and(|(_, at)| now >= at) {
                    self.held = Some((act, now + Self::AGAIN));
                    true
                } else {
                    false
                }
            } else {
                if !h && self.held.is_some_and(|(a, _)| a == act) {
                    self.held = None;
                }
                false
            };
            if act == A::Break {
                out.0 = fire;
            } else {
                out.1 = fire;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
