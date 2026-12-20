//! Walking, looking and building from the input actions.

use super::*;
use vox_core::body::{Body, Occupancy, push_apart};
use vox_core::moves::Falling;
use vox_core::shape::Box16;
use vox_core::world::Cell;

/// One full cube: the boxes of a solid cell with no shape (and of a prop or a trunk cell).
const FULL_CUBE: &[Box16] = &[Box16::FULL];

/// How a body falls in water: no faster than [`WATER_FALL`] (a sinking pace), so a fall from
/// the sky into the sea ends in the sea, not on its floor at full speed.
const WATER_FALL: f32 = 4.0;
/// May the player fly? Not in a world with damage: the server cannot tell a flight from a fall, so
/// a flier who lands would be hurt by the drop (health.md section c). Edit mode keeps its flight
/// (a lead decision in health.md), so it is allowed whatever the damage.
fn fly_allowed(damage: bool, edit: bool) -> bool {
    edit || !damage
}

/// The lowest water level (of 8) that holds a fall to the sinking pace. A film of one to three
/// eighths lets you drop through it as before (docs/design/water.md section 7).
const SINK_LEVEL: u8 = 4;
fn water_falling(f: Falling) -> Falling {
    Falling { terminal: f.terminal.min(WATER_FALL), ..f }
}

/// Vertical speed after one step of gravity, in blocks a second, never falling faster than the
/// world's terminal speed. The world's `falling` is the same one the server's move check uses
/// (its `max_fall` is above the terminal speed, so a fall here is always accepted there).
/// `biome_gravity` is the biome's factor on gravity (`vox_core::biome::Rules::gravity`).
fn fall_step(vy: f32, falling: Falling, biome_gravity: f32, dt: f32, size: f32) -> f32 {
    (vy - falling.gravity * biome_gravity / size * dt).max(-falling.terminal / size)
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
);

/// The most a player is pushed by the others, in blocks a second (1 m/s), and the overlap it
/// takes before the push starts (a dead zone of 0.1 m, so players can stand close).
/// All three in metres; a world reads them in its own blocks.
const PUSH_MAX_M: f32 = 1.0;
const PUSH_DEAD_ZONE_M: f32 = 0.1;
/// Players farther apart than this are not looked at for a push (3 m).
const PUSH_REACH_M: f32 = 3.0;

/// The shape of the block at `c` in this app's palette. A connecting block (a fence, wall, pane or
/// stair corner) takes its arms from its four horizontal neighbours, read from the view only when
/// it connects (`Palette::shape_around`); both the walk and the pick use this.
fn shape_at<'a>(w: &'a WorldClient, pal: &'a crate::blocks::Palette, c: Cell) -> Option<&'a vox_core::shape::Shape> {
    let id = w.local(w.view.get(c));
    pal.shape_around(id, || {
        // north, east, south, west: `vox_core::shape::Facing::ALL`
        const AROUND: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
        AROUND.map(|d| w.local(w.view.get([c[0] + d[0], c[1] + d[1], c[2] + d[2]])))
    })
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
        match pal.and_then(|p| shape_at(w, p, c)) {
            Some(s) => Some(s.boxes()),
            None => Some(FULL_CUBE),
        }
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

/// The push (blocks a second, horizontal) the other players give `me` (id `my_id`): each one's
/// `push_apart`, summed and capped at [`PUSH_MAX_M`]. Positions are in blocks of `scale`. The
/// lower id breaks a tie when two stand on the same spot, so they part instead of moving together.
fn push_from_others(me: [f32; 3], my_id: u32, others: &[(u32, [f32; 3])], scale: vox_core::Scale) -> [f32; 2] {
    let p = vox_core::body::Player::at(scale);
    let (push_max, dead, reach) = (scale.blocks(PUSH_MAX_M), scale.blocks(PUSH_DEAD_ZONE_M), scale.blocks(PUSH_REACH_M));
    let mut sum = [0.0f32; 2];
    for &(id, o) in others {
        // the cheap test first: nobody farther than 3 m away is looked at
        let (dx, dz) = (o[0] - me[0], o[2] - me[2]);
        if dx * dx + dz * dz > reach * reach {
            continue;
        }
        let [px, pz] = push_apart(me, o, 2.0 * p.half, dead, push_max, my_id < id, p.height);
        sum[0] += px;
        sum[1] += pz;
    }
    let n = sum[0].hypot(sum[1]);
    if n > push_max {
        sum = sum.map(|v| v * push_max / n);
    }
    sum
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
    let (wheels, props, plant_cells, editor_view, mut outbox, blocks, mut shapes, world_entities, agents, mut drag) = overlay;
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
    if !w.active() {
        return;
    }
    let cmds = std::mem::take(&mut w.cmds);
    for c in cmds {
        run_command(&mut w, &c);
    }
    // arriving (or through a portal, or by a waypoint until its ground is here): a button already
    // held then doesn't count
    if !w.ready || w.watch || w.holding_arrival() {
        repeat.armed = false;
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
    let slow_at = |c: Cell| plant_cells.as_ref().map_or(1.0, |p| p.slow_at(c));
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
    if let Some(i) = actions.digit.filter(|_| !wheel_open)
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
        let click = if view_on { mouse.just_released(MouseButton::Right) && !view_dragged } else { clicked.1 };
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
    // a click (or holding the button) on the ground walks there
    if diablo
        && !wheel_open
        && mouse.pressed(MouseButton::Left)
        && !shift
        && !click_taken
        && !view_on
        && let Some((o, d)) = w.pick
        && let Some(h) = ray::raycast_with(|c| w.solid_at(c), o.to_array(), d.to_array(), 160.0)
    {
        let p = IVec3::from(h.cell).as_vec3() + Vec3::new(0.5, 1.0, 0.5);
        w.goal = Some(p);
    }
    if dir.length() > 0.1 {
        w.goal = None;
    } else if let Some(g) = w.goal {
        let to = Vec3::new(g.x - w.body.pos[0], 0.0, g.z - w.body.pos[2]);
        if to.length() < 0.4 {
            w.goal = None;
        } else {
            dir = to.normalize() * (to.length() / 2.0).clamp(0.35, 1.0);
        }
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
    let rules = w.biome_rules();
    let speed = if w.fly { fly_speed } else { (if run { tune.run } else { tune.walk }) * feel::biome_speed(rules.speed) } / size;
    // in steps of at most 50 ms, so a slow frame (or a slow machine) still moves in real time
    let frame = real.delta_secs().min(0.25);
    // (none while the editor's view is on: the body stands still)
    let steps = if view_on { 0 } else { (frame / 0.05).ceil().max(1.0) as usize };
    // the editor's view holds the body still: it starts again from rest, not at its old speed
    if view_on {
        w.move_v = [0.0; 2];
    }
    let dt = frame / steps.max(1) as f32;
    let mut jump = jump;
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
    // a walk is slowed where the body stands in a crown or cover (not while flying, which passes
    // through them)
    let slow = if w.fly { 1.0 } else { w.body.slow(slow_at) };
    // players push apart: a velocity from the others' places, so solid cells and step-up still
    // hold (not while flying or editing, which pass through)
    let push = if w.fly || edit {
        [0.0; 2]
    } else {
        let mut others: Vec<(u32, [f32; 3])> = w.others_at().into_iter().map(|(id, p)| (id, p.to_array())).collect();
        // agents push a player as players do, drawn where the player sees them
        if let Some(views) = &agents {
            others.extend(views.drawn_blocks(w.block_size).into_iter().map(|(id, p)| (crate::agents::push_id(id), p)));
        }
        push_from_others(w.body.pos, w.you.unwrap_or(u32::MAX), &others, w.scale())
    };
    // water slows a fall (ADR 0004 decision 9): in water of level 4 or more the fall is held to a
    // sinking pace
    let feet = w.body.pos.map(|v| v.floor() as i32);
    let sinks = |c: [i32; 3]| w.water_level(w.view.get(c)) >= SINK_LEVEL;
    let in_water = sinks([feet[0], feet[1] + 1, feet[2]]) || sinks(feet);
    let falling = if in_water { water_falling(w.falling) } else { w.falling };
    // the walk's own horizontal velocity eases toward what the keys ask (`feel::approach`): quick
    // to start and quicker to stop, and slower in the air. Flying takes the ask at once. The push
    // from others is added on top and is not eased.
    let want = {
        let v = dir * speed * slow;
        Vec2::new(v.x, v.z)
    };
    let mut walk_v = Vec2::from_array(w.move_v);
    for _ in 0..steps {
        if w.fly {
            walk_v = want;
        } else {
            let air = if w.grounded { 1.0 } else { feel::AIR_FACTOR };
            walk_v = feel::approach(walk_v, want, tune.accel * air / size, tune.decel * air / size, dt);
        }
        let mut vel = Vec3::new(walk_v.x + push[0], 0.0, walk_v.y + push[1]);
        if w.fly {
            vel.y = (up as i32 - down as i32) as f32 * up_speed / size;
        } else {
            if w.grounded && std::mem::take(&mut jump) {
                w.vy = (2.0 * w.falling.gravity * tune.jump).sqrt() / size;
            }
            // a jump leaves the ground as fast anywhere, so where gravity is light it goes higher
            w.vy = fall_step(w.vy, falling, rules.gravity, dt, size);
            vel.y = w.vy;
        }
        let step = if w.grounded && !w.fly { w.player().step_up } else { 0.0 };
        let mut body = w.body;
        let contact = {
            let wr: &WorldClient = &w;
            let boxes = walk_boxes(&body, block_boxes(wr, pal), occupancy, trunks);
            body.travel_shaped(boxes, (vel * dt).to_array(), step)
        };
        w.body = body;
        if contact.hit[1] {
            w.vy = 0.0;
        }
        // the ground is what the body would be stopped by: a trunk it starts inside is not ground
        w.grounded = !w.fly && {
            let wr: &WorldClient = &w;
            contact.ground || (w.vy <= 0.0 && wr.body.on_ground_shaped(walk_boxes(&wr.body, block_boxes(wr, pal), occupancy, trunks)))
        };
    }
    w.move_v = walk_v.to_array();
    // how fast we really moved, for a crossing to carry on
    if frame > 0.0 {
        let v = [0, 1, 2].map(|i| (w.body.pos[i] - before[i]) / frame);
        w.velocity = if v.iter().all(|x| x.is_finite()) { v } else { [0.0; 3] };
    }
    // walking to a point and stuck against something: give up
    if w.goal.is_some() && dir.length() > 0.1 {
        let moved = Vec2::new(w.body.pos[0] - before[0], w.body.pos[2] - before[2]).length();
        if moved < speed * frame * 0.05 {
            w.goal = None;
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
    if let Some(e) = w.walker {
        if let Ok(mut t) = walkers.get_mut(e) {
            t.translation = Vec3::from(w.body.pos) * size;
            t.rotation = Quat::from_rotation_y(w.yaw);
        }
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
        match pal.and_then(|p| shape_at(w, p, c)) {
            Some(s) => Some(s.boxes()),
            None => Some(FULL_CUBE),
        }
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
mod tests {
    #[test]
    fn no_flight_in_a_damage_world_except_in_edit_mode() {
        assert!(super::fly_allowed(false, false), "a world without damage flies as before");
        assert!(!super::fly_allowed(true, false), "a player does not fly where there is damage");
        assert!(super::fly_allowed(true, true), "edit mode keeps its flight");
        assert!(super::fly_allowed(false, true));
    }

    #[test]
    fn water_holds_a_fall_to_a_sinking_pace() {
        let f = super::water_falling(Falling::default());
        let mut vy = -60.0 / 0.25;
        for _ in 0..10 {
            vy = super::fall_step(vy, f, 1.0, 0.05, 0.25);
        }
        assert!(vy >= -super::WATER_FALL / 0.25 - 1e-3, "{vy}");
    }

    use super::*;
    use crate::editor::bridge::Tool;
    use vox_core::moves::Moves;
    use vox_core::body::{PLAYER_HALF, PLAYER_HEIGHT};

    #[test]
    fn a_trunk_stops_a_walker_and_a_body_inside_one_walks_out() {
        let no_props = Occupancy::default();
        let mut trunks = Occupancy::default();
        trunks.extend([[6, 10, 5]]);
        let open = |_: Cell| None;
        // from the west, walking east: the trunk's west face stops the box at x = 6 - half width
        let mut b = Body { pos: [2.5, 10.0, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let boxes = walk_boxes(&b, open, &no_props, &trunks);
        b.travel_shaped(boxes, [5.0, 0.0, 0.0], 0.0);
        assert!((b.pos[0] - (6.0 - PLAYER_HALF)).abs() < 0.05, "{:?}", b.pos);
        // a body already inside the trunk (after a portal, say) walks out of it to the west
        let mut inside = Body { pos: [6.5, 10.0, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let boxes = walk_boxes(&inside, open, &no_props, &trunks);
        inside.travel_shaped(boxes, [-2.0, 0.0, 0.0], 0.0);
        assert!(inside.pos[0] < 5.0, "{:?}", inside.pos);
    }

    #[test]
    fn a_slab_stops_a_walker_at_its_side_and_is_ground_under_its_top() {
        // a bottom slab (half a block high) in cell [6, 10, 5]; nothing else is solid
        let slab: [Box16; 1] = [Box16::new([0, 0, 0], [16, 8, 16])];
        let at = |c: Cell| (c == [6, 10, 5]).then_some(&slab[..]);
        let no_props = Occupancy::default();
        let no_trunks = Occupancy::default();
        // feet in the slab's height: the slab's west face stops the walker at x = 6 - half width
        let mut b = Body { pos: [2.5, 10.0, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let boxes = walk_boxes(&b, at, &no_props, &no_trunks);
        b.travel_shaped(boxes, [5.0, 0.0, 0.0], 0.0);
        assert!((b.pos[0] - (6.0 - PLAYER_HALF)).abs() < 0.05, "{:?}", b.pos);
        // feet on the slab's top (y = 10.5): the walker passes over it, and it is ground
        let mut top = Body { pos: [2.5, 10.5, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let boxes = walk_boxes(&top, at, &no_props, &no_trunks);
        top.travel_shaped(boxes, [5.0, 0.0, 0.0], 0.0);
        assert!(top.pos[0] > 7.0, "{:?}", top.pos);
        let mut on = Body { pos: [6.5, 10.5, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        assert!(on.on_ground_shaped(walk_boxes(&on, at, &no_props, &no_trunks)));
        on.pos[0] = 20.5;
        assert!(!on.on_ground_shaped(walk_boxes(&on, at, &no_props, &no_trunks)));
    }

    #[test]
    fn a_way_down_asked_holds_the_fall_a_block_above_the_bottom() {
        let mut w = WorldClient::new(None, "Ann".into());
        w.view.confirmed.bounds = vox_core::world::Bounds { lo: [-512, -32064, -512], hi: [512, 192, 512] };
        w.body.pos = [0.0, -32070.0, 0.0];
        w.vy = -480.0;
        // asked the way down and not answered: held at a block above the bottom, the speed kept
        w.asked_door = Some("edge:down".into());
        w.hold_for_answer();
        assert_eq!(w.body.pos[1], -32063.0);
        assert_eq!(w.vy, -480.0);
        // a fall that is not held (no ask, or another doorway) goes on past the bottom
        w.asked_door = None;
        w.body.pos[1] = -32070.0;
        w.hold_for_answer();
        assert_eq!(w.body.pos[1], -32070.0);
        w.asked_door = Some("edge:east".into());
        w.hold_for_answer();
        assert_eq!(w.body.pos[1], -32070.0);
    }

    #[test]
    fn players_push_apart_softly_and_far_ones_not_at_all() {
        let me = [10.0, 0.0, 10.0];
        // half a block apart (a player is 2.4 blocks across): pushed away, along -x; and back
        let p = push_from_others(me, 1, &[(2, [10.5, 0.0, 10.0])], vox_core::Scale::Quarter);
        assert!(p[0] < 0.0 && p[1].abs() < 1e-6, "{p:?}");
        let q = push_from_others([10.5, 0.0, 10.0], 2, &[(1, me)], vox_core::Scale::Quarter);
        assert!(q[0] > 0.0 && q[1].abs() < 1e-6, "{q:?}");
        // 30 blocks (7.5 m) away: nothing
        assert_eq!(push_from_others(me, 1, &[(2, [40.0, 0.0, 10.0])], vox_core::Scale::Quarter), [0.0, 0.0]);
        // three on one side: the sum is capped at PUSH_MAX
        let crowd = [(2, [10.5, 0.0, 10.0]), (3, [10.5, 0.0, 10.2]), (4, [10.5, 0.0, 9.8])];
        let s = push_from_others(me, 1, &crowd, vox_core::Scale::Quarter);
        assert!(s[0] < 0.0 && (s[0].hypot(s[1]) - vox_core::Scale::Quarter.blocks(PUSH_MAX_M)).abs() < 1e-4, "{s:?}");
        // on the same spot: the lower id goes to -x, the higher to +x, so they part
        let low = push_from_others(me, 1, &[(2, me)], vox_core::Scale::Quarter);
        let high = push_from_others(me, 2, &[(1, me)], vox_core::Scale::Quarter);
        assert!(low[0] < 0.0 && high[0] > 0.0 && (low[0] + high[0]).abs() < 1e-6, "{low:?} {high:?}");
    }

    #[test]
    fn an_agent_pushes_a_player_aside() {
        let me = [10.0, 0.0, 10.0];
        let agent = crate::agents::push_id(3);
        // half a block off: the player is pushed along -x
        let p = push_from_others(me, 1, &[(agent, [10.5, 0.0, 10.0])], vox_core::Scale::Quarter);
        assert!(p[0] < 0.0 && p[1].abs() < 1e-6, "{p:?}");
        // on the agent's spot: the player (the lower id) goes to -x
        let q = push_from_others(me, 1, &[(agent, me)], vox_core::Scale::Quarter);
        assert!(q[0] < 0.0 && q[1].abs() < 1e-6, "{q:?}");
    }

    #[test]
    fn editor_blocks_tool_places_the_chosen_block() {
        let lookup = |n: &str| (n == "glass").then_some(7u16);
        assert_eq!(placed_block(Some(Tool::Blocks), Some("glass"), lookup, 1), 7);
        // another tool, no choice, or a name not in the palette: the hotbar's block
        assert_eq!(placed_block(Some(Tool::Select), Some("glass"), lookup, 1), 1);
        assert_eq!(placed_block(Some(Tool::Blocks), None, lookup, 1), 1);
        assert_eq!(placed_block(Some(Tool::Blocks), Some("nope"), lookup, 1), 1);
        assert_eq!(placed_block(None, Some("glass"), lookup, 1), 1);
    }

    #[test]
    fn a_held_family_builds_its_variant_or_the_base() {
        use vox_core::shape::{Facing, Side};
        let names = ["planks_stairs_n_bottom", "planks_slab_top"];
        let lookup = |n: &str| names.iter().position(|x| *x == n).map(|i| 10 + i as u16);
        assert_eq!(family_block("planks", "stairs", Facing::North, [0.5, 0.25, 0.5], None, lookup), Some(10));
        assert_eq!(family_block("planks", "slab", Facing::North, [0.5, 0.75, 0.5], Some(Side::NegY), lookup), Some(11));
        assert_eq!(family_block("planks", "stairs", Facing::East, [0.5, 0.25, 0.5], None, lookup), None);
        assert_eq!(side_of([0, 1, 0]), Some(Side::PosY));
        assert_eq!(side_of([0, 0, 0]), None);
    }

    #[test]
    fn looking_north_places_stairs_that_climb_away_from_you() {
        use std::f32::consts::{FRAC_PI_2, PI};
        use vox_core::shape::{Facing, Shape};
        // yaw 0 heads along +z (south), so its stairs face north; a quarter turn heads east
        assert_eq!(facing_of_yaw(0.0), Facing::North);
        assert_eq!(facing_of_yaw(FRAC_PI_2), Facing::West);
        // looking north (yaw pi, heading -z): the stairs face south, and the raised step of a
        // bottom stair (y 8 to 16) is on the north half (z 0 to 8), away from the player
        assert_eq!(facing_of_yaw(PI), Facing::South);
        let stair = Shape::stairs(facing_of_yaw(PI), false);
        assert!(stair.boxes().iter().any(|b| b.min() == [0, 8, 0] && b.max() == [16, 16, 8]), "{:?}", stair.boxes());
    }

    #[test]
    fn a_shape_is_looked_up_by_this_apps_id_not_the_servers() {
        // this app's palette, and a world that numbers its blocks in another order: the server's
        // id 1 is a bottom slab here, and this app's id 1 is some other block
        let pal = crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json");
        let slab = vox_core::shape::Shape::slab(false);
        let slab_id = (1..=pal.defs.len() as u16).find(|&id| pal.shape(id) == Some(&slab)).expect("a bottom slab in the palette");
        assert_ne!(slab_id, 1);
        let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
        w.remap = std::sync::Arc::new(vec![0, slab_id]);
        w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
        w.view.confirmed.set([3, 0, 3], 1);
        assert_eq!(block_boxes(&w, Some(&pal))([3, 0, 3]), Some(slab.boxes()));
        assert_eq!(pick_boxes(&w, Some(&pal))([3, 0, 3]), Some(slab.boxes()));
    }

    #[test]
    fn a_connected_fence_row_has_rails_toward_its_neighbours_in_walk_and_pick() {
        let pal = crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json");
        let fence = pal.id("planks_fence").expect("a planks fence in the palette");
        let post = pal.shape(fence).expect("a fence has a shape").boxes();
        let mut w = WorldClient::new(Some("ws://x".into()), "me".into());
        w.remap = std::sync::Arc::new(vec![0, fence]);
        w.view = View::new(vox_core::World::new(vox_core::Bounds::default(), 2));
        // two fences side by side along x: the first has rails toward the second
        w.view.confirmed.set([3, 0, 3], 1);
        w.view.confirmed.set([4, 0, 3], 1);
        let first = block_boxes(&w, Some(&pal))([3, 0, 3]).expect("a solid fence");
        assert_eq!(first.len(), post.len() + 2, "the post and two rails toward the next fence");
        assert_eq!(pick_boxes(&w, Some(&pal))([3, 0, 3]).map(|b| b.len()), Some(post.len() + 2));
        // alone, a fence is its post
        w.view.confirmed.set([10, 0, 3], 1);
        assert_eq!(block_boxes(&w, Some(&pal))([10, 0, 3]), Some(post));
    }

    #[test]
    fn no_target_past_the_bounds_so_no_edit_is_offered_there() {
        let b = vox_core::Bounds { lo: [0, 0, 0], hi: [4, 4, 4] };
        assert!(may_target(b, [0, 0, 0]) && may_target(b, [3, 3, 3]));
        // the first cell past each face, and past the bottom: the ground of the next tile
        assert!(!may_target(b, [4, 0, 0]) && !may_target(b, [0, 4, 0]) && !may_target(b, [0, 0, 4]));
        assert!(!may_target(b, [-1, 0, 0]) && !may_target(b, [0, -1, 0]) && !may_target(b, [0, 0, -1]));
        // a block placed against the edge's inside face lands past the bounds, so it is refused too
        let edge = Hit { cell: [3, 0, 0], normal: [1, 0, 0], distance: 1.0, at: [4.0, 0.5, 0.5] };
        assert_eq!(placed_cell(edge), [4, 0, 0]);
        assert!(!may_target(b, placed_cell(edge)));
    }

    #[test]
    fn falling_stops_at_terminal_speed() {
        let size = vox_core::BLOCK_M;
        let mut vy = 0.0;
        // 20 s of free fall in 50 ms steps: the speed levels off at the terminal fall
        for _ in 0..400 {
            vy = fall_step(vy, Falling::default(), 1.0, 0.05, size);
        }
        let terminal = -vox_core::moves::TERMINAL_FALL / size;
        assert!((vy - terminal).abs() < 1e-3, "vy {vy} vs {terminal}");
    }

    #[test]
    fn a_body_and_the_check_agree_at_a_fast_terminal_fall() {
        let falling = Falling { gravity: 9.81, terminal: 120.0, max_fall: 130.0 };
        let size = vox_core::BLOCK_M;
        let spawn = [0.5, 0.0, 0.5];
        let mut m = Moves::default();
        m.set_falling(falling);
        let (mut vy, mut y, mut t) = (0.0f32, 0.0f32, 100.0f64);
        m.start([10.0, y, 0.0], t);
        // 30 s of free fall in 50 ms body steps, with a pose every 0.1 s (10 Hz), each checked
        for step in 1..=600 {
            vy = fall_step(vy, falling, 1.0, 0.05, size);
            y += vy * 0.05;
            if step % 2 == 0 {
                t += 0.1;
                assert_eq!(m.check([10.0, y, 0.0], t, size, spawn), Ok(()), "pose at {t}");
            }
        }
        assert!((vy * size + 120.0).abs() < 1e-3, "vy {} m/s", vy * size);
    }

    #[test]
    fn a_short_fall_is_not_capped() {
        let size = vox_core::BLOCK_M;
        let mut vy = 0.0;
        // 0.5 s of free fall: well under the terminal speed, so gravity alone sets it
        for _ in 0..10 {
            vy = fall_step(vy, Falling::default(), 1.0, 0.05, size);
        }
        assert!((vy - (-22.0 * 0.5 / size)).abs() < 1e-3, "vy {vy}");
    }

    #[test]
    fn use_wins_over_placing_only_for_a_prop_in_reach() {
        use crate::editor::pick::Hit;
        use vox_core::entity::EntityId;
        let prop = |id: u32| Hit::Entity { id: EntityId(id), dist: 2.0 };
        let block = Hit::Block { cell: [1, 2, 3], face: [0, 1, 0] };
        let near = |id: EntityId| id == EntityId(4);
        // a prop in reach is used, and nothing is placed
        assert_eq!(super::use_or_place(Some(prop(4)), near), Some(EntityId(4)));
        // a prop out of reach is not used: the press places as before
        assert_eq!(super::use_or_place(Some(prop(5)), near), None);
        // a block is placed, and nothing is aimed at places nothing to use
        assert_eq!(super::use_or_place(Some(block), near), None);
        assert_eq!(super::use_or_place(None, near), None);
    }
}
