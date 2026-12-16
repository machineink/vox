//! Box fills in edit mode: the Box tool, and the Blocks tool's brushes. Both send one `Fill`
//! (docs/design/editor-camera-and-volumes.md, section 3), so a click has no reach limit and can be
//! undone like any fill.
//!
//! The geometry is pure and tested on its own: [`brush_box`] (the cube a brush click fills),
//! [`brush_blocks`] (a brush's side in blocks), [`box_from_drag`] (the Box tool's corners),
//! [`step_height`] (the box's height), [`spec_for`] (the fill the page's mode asks for) and
//! [`preview`] (what the rules say of it, through `check_fill`). [`box_tool`] is the system that
//! drives the Box tool with the pointer and the keys; [`brush_click`] is what a click in edit mode
//! sends with the Blocks tool or none.
//!
//! The client judges a fill only as far as it knows the rights (see `WorldClient::judge_as`). The
//! server makes the real call, and reach is not judged here: a fill is not held to the 8 m reach.

use bevy::prelude::*;
use vox_core::edit::{FillCheck, FillMode, MAX_FILL_SIDE, check_copy, check_fill, fill_box, fill_count};
use vox_core::entity::EntityWhy;
use vox_core::world::Cell;

use super::bridge::{Brush, Event, FillChoice, Tool};
use super::undo::FillSpec;
use super::view::EditorView;
use super::{EditorOutbox, EditorState, block_named, send_copy, send_fill};
use crate::client::WorldClient;
use crate::input::{Action, Actions, UiMode};

/// The cell a box or brush starts from, given the pointer's hit and the face it came through. A
/// place works on the face's outer side; Replace and Clear work on the hit cell itself, since
/// those are the blocks they change.
pub fn anchor(choice: FillChoice, hit: Cell, normal: [i32; 3]) -> Cell {
    match choice {
        FillChoice::Replace | FillChoice::Clear => hit,
        _ => std::array::from_fn(|i| hit[i].saturating_add(normal[i])),
    }
}

/// The cube a brush click fills: `size` blocks on a side, aligned to its own grid, and holding
/// the target cell. The target is the hit cell's outer neighbour when `outer` (a place), else the
/// hit cell itself (a break). `div_euclid` floors negative cells, so the grid holds across zero.
/// A place fills only the air in the cube (see `brush_spec`), so a 2 m or 4 m brush never replaces
/// the blocks beside the one it points at.
pub fn brush_box(hit: Cell, normal: [i32; 3], size: i32, outer: bool) -> (Cell, Cell) {
    let size = size.max(1);
    let target: Cell = std::array::from_fn(|i| {
        if outer {
            hit[i].saturating_add(normal[i])
        } else {
            hit[i]
        }
    });
    let min: Cell = std::array::from_fn(|i| target[i].div_euclid(size).saturating_mul(size));
    let max: Cell = std::array::from_fn(|i| min[i].saturating_add(size - 1));
    (min, max)
}

/// A brush's side in blocks. A block is one block; a metre brush is as many blocks as a metre is
/// at `block_m` metres a block (4 at the usual 0.25 m). Clamped to a box fill's largest side, and
/// a size that cannot be worked out (no block size) is one block.
pub fn brush_blocks(brush: Brush, block_m: f32) -> i32 {
    let metres = match brush {
        Brush::Block => return 1,
        Brush::M1 => 1.0,
        Brush::M2 => 2.0,
        Brush::M4 => 4.0,
    };
    if block_m > 0.0 {
        (metres / block_m).round().clamp(1.0, MAX_FILL_SIDE as f32) as i32
    } else {
        1
    }
}

/// The Box tool's corners from a drag: the two corners in the start's layer (`start` and `end`
/// in x and z; the layer is `start`'s y), then the box extended up by `height - 1`. Each side is
/// kept to [`MAX_FILL_SIDE`] by moving `end` back toward `start`, and the height is 1 to
/// [`MAX_FILL_SIDE`]. The sums are in i64 for the same reason as `fill_box`.
pub fn box_from_drag(start: Cell, end: Cell, height: i32) -> (Cell, Cell) {
    let reach = i64::from(MAX_FILL_SIDE) - 1;
    let height = height.clamp(1, MAX_FILL_SIDE);
    let mut min = start;
    let mut max = start;
    for i in [0, 2] {
        let d = (i64::from(end[i]) - i64::from(start[i])).clamp(-reach, reach);
        let far = (i64::from(start[i]) + d) as i32;
        min[i] = start[i].min(far);
        max[i] = start[i].max(far);
    }
    max[1] = start[1].saturating_add(height - 1);
    (min, max)
}

/// The box with its height changed by `delta` blocks: the top moves, the bottom stays. The height
/// is kept to 1 to [`MAX_FILL_SIDE`]. Returns the new top corner.
pub fn step_height(min: Cell, max: Cell, delta: i32) -> Cell {
    let height = i64::from(max[1]) - i64::from(min[1]) + 1;
    let height = (height + i64::from(delta)).clamp(1, i64::from(MAX_FILL_SIDE)) as i32;
    [max[0], min[1].saturating_add(height - 1), max[2]]
}

/// The fill a brush click sends. A place writes `block` into the air of its cube and leaves every
/// block that is there (`Replace` from air, `from: 0`). A break is solid air over the cube.
pub fn brush_spec(min: Cell, max: Cell, place: bool, block: u16) -> FillSpec {
    if place {
        FillSpec { min, max, block, mode: FillMode::Replace { from: 0 } }
    } else {
        FillSpec { min, max, block: 0, mode: FillMode::Solid }
    }
}

/// The fill the page's mode asks for, over the box `min..=max` (in any order). Clear is a Solid
/// fill of air; Replace needs the block it replaces (`from`), and is None without one. None too
/// when the box is not one the rules can take (see `fill_box`).
pub fn spec_for(
    choice: FillChoice,
    from: Option<u16>,
    block: u16,
    min: Cell,
    max: Cell,
) -> Option<FillSpec> {
    let (min, max) = fill_box(min, max)?;
    let (mode, block) = match choice {
        FillChoice::Solid => (FillMode::Solid, block),
        FillChoice::Hollow => (FillMode::Hollow, block),
        FillChoice::Walls => (FillMode::Walls, block),
        FillChoice::Replace => (FillMode::Replace { from: from? }, block),
        FillChoice::Clear => (FillMode::Solid, 0),
    };
    Some(FillSpec {
        min,
        max,
        block,
        mode,
    })
}

/// What the rules say of a fill: how many cells it touches, and the reason they refuse it (None
/// when they allow it). The count is given even when they refuse, so the page can show the size.
pub fn preview(spec: &FillSpec, judge: &FillCheck) -> (u32, Option<EntityWhy>) {
    let cells = fill_count(spec.min, spec.max, spec.mode);
    match check_fill(judge, spec.min, spec.max, spec.block, spec.mode) {
        Ok(_) => (cells, None),
        Err(why) => (cells, Some(why)),
    }
}

/// [`preview`] for the world as the client has it: the player's rights as judged, the world's
/// bounds and palette.
pub fn judged(w: &WorldClient, spec: &FillSpec) -> (u32, Option<EntityWhy>) {
    with_check(w, |check| preview(spec, check))
}

/// Runs `f` with the check the client makes of a fill, a copy or a paste: the player's rights as
/// judged, the world's bounds and palette. The plot list lives for the call.
pub(super) fn with_check<T>(w: &WorldClient, f: impl FnOnce(&FillCheck) -> T) -> T {
    let (role, account, plots) = w.judge_as();
    let check = FillCheck {
        role,
        account,
        bounds: w.view.confirmed.bounds,
        plots: &plots,
        palette_len: usize::from(w.block_span()),
        feet: None,
    };
    f(&check)
}

/// The Box tool's state: nothing held, a drag from its first corner, or a box that waits for
/// Enter (or the page's Fill).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoxState {
    #[default]
    Idle,
    /// the button is down: the box is one layer, from `start` to the pointer's `end`
    Dragging { start: Cell, end: Cell },
    /// the box's corners, in order, with its height set by the keys
    Sized { min: Cell, max: Cell },
    /// a box sent as fill `id`, shown until that fill's answer: finished clears it, refused brings
    /// it back to `Sized`. Nothing is edited meanwhile (Esc still drops it).
    Sent { id: u32, min: Cell, max: Cell },
}

/// The Box tool's box and what the page was last told of it (so the page hears only changes).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct BoxTool {
    pub state: BoxState,
    told: Option<Event>,
}

/// A refusal for the page, under the `ref` of the request it answers (None for Enter).
pub(super) fn refused(page: Option<u32>, why: impl Into<String>, text: impl Into<String>) -> Event {
    Event::Refused {
        id: 0,
        r#ref: page,
        why: why.into(),
        text: text.into(),
    }
}

/// The block the Box tool fills with: the page's chosen block when this world has it, else the
/// hotbar's, as a place click's is.
fn chosen_block(w: &WorldClient, state: &EditorState) -> u16 {
    state
        .block
        .as_deref()
        .and_then(|name| block_named(w, name))
        .unwrap_or_else(|| w.selected())
}

/// The sentence the page shows for a place the author stands in. It is the one `WorldClient::edit`
/// shows for a block placed on the player.
const STANDING: &str = "You're standing there";

/// The local reason a fill is refused before the server sees it: a place (a block, not air) that
/// would stand where the author does. None when the spec does not put a block on them.
fn standing(w: &WorldClient, spec: &FillSpec) -> Option<(EntityWhy, String)> {
    (spec.block != 0 && w.stands_in(spec.min, spec.max)).then(|| (EntityWhy::Blocked, STANDING.to_string()))
}

/// The cells the fill writes, and why it is refused: the rules' reason as the client judges it, or
/// the local one (`standing`). The reason is with its sentence, as the page shows it.
fn refusal(w: &WorldClient, spec: &FillSpec) -> (u32, Option<(EntityWhy, String)>) {
    match judged(w, spec) {
        (cells, Some(why)) => {
            let text = why.to_string();
            (cells, Some((why, text)))
        }
        (cells, None) => (cells, standing(w, spec)),
    }
}

/// The `Box` event for the box `min..=max` as the page's mode and block would fill it.
fn box_event(w: &WorldClient, state: &EditorState, min: Cell, max: Cell) -> Event {
    let (cells, why) = match spec_for(
        state.fill_mode,
        state.fill_from,
        chosen_block(w, state),
        min,
        max,
    ) {
        Some(spec) => refusal(w, &spec),
        None => (
            fill_count(min, max, FillMode::Solid),
            Some((EntityWhy::Invalid, EntityWhy::Invalid.to_string())),
        ),
    };
    Event::Box {
        min,
        max,
        cells,
        why: why.as_ref().map(|(_, text)| text.clone()),
        reason: why.map(|(why, _)| format!("{why:?}")),
    }
}

/// Sends the box `min..=max` as the mode and block say. Returns what the page hears when it is
/// not sent: the rules refuse it on what the client knows, or there is no link (see `send_fill`).
fn send_box(
    w: &WorldClient,
    state: &mut EditorState,
    min: Cell,
    max: Cell,
    page: Option<u32>,
) -> Result<u32, Event> {
    let Some(spec) = spec_for(
        state.fill_mode,
        state.fill_from,
        chosen_block(w, state),
        min,
        max,
    ) else {
        return Err(refused(
            page,
            "Invalid",
            "a Replace needs the block it replaces",
        ));
    };
    if let (_, Some((why, text))) = refusal(w, &spec) {
        return Err(refused(page, format!("{why:?}"), text));
    }
    send_fill(w, state, spec, page)
}

/// Copies the box `min..=max` to the clipboard, as the Box tool's Copy asks. The rules judge it
/// first (`check_copy`), so a builder's copy of a foreign plot is refused here as the server would
/// refuse it. The box stays marked either way.
fn copy_box(w: &WorldClient, state: &mut EditorState, min: Cell, max: Cell, page: Option<u32>) -> Result<u32, Event> {
    if let Err(why) = with_check(w, |check| check_copy(check, min, max)) {
        return Err(refused(page, format!("{why:?}"), why.to_string()));
    }
    send_copy(w, state, min, max, page)
}

/// The box is gone: nothing is held, and the page hears `NoBox` if it had been told of the box.
fn drop_box(tool: &mut BoxTool, outbox: &mut EditorOutbox) {
    tool.state = BoxState::Idle;
    if tool.told.take().is_some() {
        outbox.0.push(Event::NoBox {});
    }
}

/// Draws the box as an outline: green where the rules allow it, red where they refuse it.
pub(super) fn draw_box(draw: &mut Gizmos, min: Cell, max: Cell, allowed: bool, size: f32) {
    let centre: [f32; 3] = std::array::from_fn(|i| (min[i] as f32 + max[i] as f32 + 1.0) * 0.5);
    let extent: [f32; 3] =
        std::array::from_fn(|i| (i64::from(max[i]) - i64::from(min[i]) + 1) as f32);
    let colour = if allowed {
        Color::srgba(0.3, 1.0, 0.4, 0.9)
    } else {
        Color::srgba(1.0, 0.25, 0.25, 0.9)
    };
    draw.cube(
        Transform::from_translation(Vec3::from_array(centre) * size)
            .with_scale(Vec3::from_array(extent) * size),
        colour,
    );
}

/// Drives the Box tool, in edit mode with the editor's view on: a press on the target starts a
/// box, a drag moves its far corner within the start's layer, and release sizes it at one block
/// high. Up and Down change the height (Shift: a metre). Enter, or the page's Fill, sends it; Esc
/// drops it. Runs after the controls, so a press that captured the mouse is known.
#[allow(clippy::too_many_arguments)]
pub fn box_tool(
    actions: Res<Actions>,
    mode: Res<UiMode>,
    keys: Res<ButtonInput<KeyCode>>,
    w: Res<WorldClient>,
    view: Option<Res<EditorView>>,
    mut state: ResMut<EditorState>,
    mut outbox: ResMut<EditorOutbox>,
    mut tool: ResMut<BoxTool>,
    mut draw: Gizmos,
) {
    // a Fill from the page is taken whatever the tool: with no box held it is refused
    let answers = std::mem::take(&mut state.fill_answers);
    let request = state.fill_request.take();
    let copy = state.copy_request.take();
    // a template save needs no box, only the clipboard the world holds
    if let Some(req) = state.save_request.take() {
        if let Err(ev) = super::template::send_save(&w, &mut state, req) {
            outbox.0.push(ev);
        }
    }
    let active = state.tool == Some(Tool::Box)
        && view.as_ref().is_some_and(|v| v.active)
        && w.active()
        && w.ready
        && *mode != UiMode::Menu;
    if !active {
        // the box goes with the tool, the view or the menu; nothing is sent (a fill already sent
        // is still answered, and its answer is then nothing here)
        drop_box(&mut tool, &mut outbox);
        for page in [request, copy].into_iter().flatten() {
            outbox
                .0
                .push(refused(page, "Nothing", "the Box tool isn't held"));
        }
        return;
    }

    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let enter = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter);
    // the corner the pointer is on: the face's outer side, or the cell itself for Replace and Clear
    let target = w.target.map(|h| anchor(state.fill_mode, h.cell, h.normal));
    // the Box tool takes the click (controls does not repeat it), and claimed mouse is no press
    let press = actions.just_pressed(Action::Break) && !state.pointer_claimed;
    // the answer to the box that waits for it: finished clears it, refused brings it back to adjust
    for (id, ok) in answers {
        match tool.state {
            BoxState::Sent { id: held, min, max } if held == id => {
                tool.state = if ok { BoxState::Idle } else { BoxState::Sized { min, max } };
            }
            _ => {}
        }
    }
    tool.state = match tool.state {
        BoxState::Idle => match target {
            Some(t) if press => BoxState::Dragging { start: t, end: t },
            _ => BoxState::Idle,
        },
        BoxState::Dragging { start, end } if actions.pressed(Action::Break) => BoxState::Dragging {
            start,
            end: target.unwrap_or(end),
        },
        BoxState::Dragging { start, end } => {
            let (min, max) = box_from_drag(start, target.unwrap_or(end), 1);
            BoxState::Sized { min, max }
        }
        // a fill whose answer can no longer come (the editor forgot it on a new link) lets go
        BoxState::Sent { id, .. } if !state.fill_pending(id) => BoxState::Idle,
        BoxState::Sent { .. } => tool.state,
        BoxState::Sized { min, max } => match target {
            Some(t) if press => BoxState::Dragging { start: t, end: t },
            _ => {
                let up = keys.just_pressed(KeyCode::ArrowUp);
                let down = keys.just_pressed(KeyCode::ArrowDown);
                let step = if shift {
                    vox_core::in_blocks(1.0).round() as i32
                } else {
                    1
                };
                let delta = match (up, down) {
                    (true, false) => step,
                    (false, true) => -step,
                    _ => 0,
                };
                BoxState::Sized {
                    min,
                    max: step_height(min, max, delta),
                }
            }
        },
    };
    if actions.just_pressed(Action::Back) {
        tool.state = BoxState::Idle;
    }

    let shown = match tool.state {
        BoxState::Idle => None,
        BoxState::Dragging { start, end } => Some(box_from_drag(start, end, 1)),
        BoxState::Sized { min, max } | BoxState::Sent { min, max, .. } => Some((min, max)),
    };
    match shown {
        Some((min, max)) => {
            let event = box_event(&w, &state, min, max);
            let allowed = !matches!(event, Event::Box { why: Some(_), .. });
            draw_box(&mut draw, min, max, allowed, w.block_size());
            // the page hears a box only when it changes
            if tool.told.as_ref() != Some(&event) {
                tool.told = Some(event.clone());
                outbox.0.push(event);
            }
        }
        None => {
            if tool.told.take().is_some() {
                outbox.0.push(Event::NoBox {});
            }
        }
    }

    // Enter sends without a `ref`; the page's Fill sends with its own. A Fill with no box is refused
    let send = request.or(enter.then_some(None));
    if let Some(page) = send {
        match tool.state {
            BoxState::Sized { min, max } => match send_box(&w, &mut state, min, max, page) {
                Ok(id) => tool.state = BoxState::Sent { id, min, max },
                Err(event) => outbox.0.push(event),
            },
            BoxState::Sent { .. } if request.is_some() => {
                outbox.0.push(refused(page, "Busy", "that box is already on its way"));
            }
            _ if request.is_some() => {
                outbox.0.push(refused(
                    page,
                    "Nothing",
                    "no box to fill: drag one with the Box tool first",
                ));
            }
            _ => {}
        }
    }
    // a Copy takes the box as it is and leaves it marked; the clipboard comes back as `CopyDone`
    if let Some(page) = copy {
        let sent = match tool.state {
            BoxState::Sized { min, max } => copy_box(&w, &mut state, min, max, page),
            BoxState::Sent { .. } => Err(refused(page, "Busy", "that box is already on its way")),
            _ => Err(refused(
                page,
                "Nothing",
                "no box to copy: drag one with the Box tool first",
            )),
        };
        if let Err(event) = sent {
            outbox.0.push(event);
        }
    }
}

/// A click in edit mode with the Blocks tool, or no tool, is one fill of the brush's cube: placed
/// on the clicked face's outer side with `block` (`place`, into the air only: see `brush_spec`), or
/// broken to air. A place where the author stands is refused here (see `standing`). Returns false when
/// the click is not the brush's (no editor, or another tool), and the caller edits as before.
/// A refusal from the send goes to the page's outbox when there is one, else it is dropped.
pub fn brush_click(
    w: &WorldClient,
    state: Option<&mut EditorState>,
    outbox: Option<&mut EditorOutbox>,
    hit: Cell,
    normal: [i32; 3],
    place: bool,
    block: u16,
) -> bool {
    let Some(state) = state else { return false };
    if !matches!(state.tool, None | Some(Tool::Blocks)) {
        return false;
    }
    let size = brush_blocks(state.brush, w.block_size());
    let (min, max) = brush_box(hit, normal, size, place);
    let spec = brush_spec(min, max, place, block);
    if let Some((why, text)) = standing(w, &spec) {
        if let Some(outbox) = outbox {
            outbox.0.push(refused(None, format!("{why:?}"), text));
        }
        return true;
    }
    if let Err(event) = send_fill(w, state, spec, None)
        && let Some(outbox) = outbox
    {
        outbox.0.push(event);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::edit::{PlotArea, Role};
    use vox_core::world::Bounds;

    fn check_for(plots: &[PlotArea]) -> FillCheck<'_> {
        FillCheck {
            role: Role::Editor,
            account: Some(1),
            bounds: Bounds::default(),
            plots,
            palette_len: 5,
            feet: None,
        }
    }

    fn solid(block: u16, min: Cell, max: Cell) -> FillSpec {
        FillSpec {
            min,
            max,
            block,
            mode: FillMode::Solid,
        }
    }

    #[test]
    fn brush_box_is_the_cube_on_the_grid_holding_the_target() {
        // placing on the +x face of the block at x 5: the target is 6, its cube 4..=7
        assert_eq!(
            brush_box([5, 0, 0], [1, 0, 0], 4, true),
            ([4, 0, 0], [7, 3, 3])
        );
        // breaking that block: the cube holds the hit cell itself
        assert_eq!(
            brush_box([5, 0, 0], [1, 0, 0], 4, false),
            ([4, 0, 0], [7, 3, 3])
        );
        // negative cells floor, not truncate: target -5 is in the cube -8..=-5
        assert_eq!(
            brush_box([-4, 0, 0], [-1, 0, 0], 4, true),
            ([-8, 0, 0], [-5, 3, 3])
        );
        assert_eq!(
            brush_box([-1, -1, -1], [0, 0, 0], 2, false),
            ([-2, -2, -2], [-1, -1, -1])
        );
        // one block is the target cell itself
        assert_eq!(
            brush_box([3, -4, 9], [0, 1, 0], 1, true),
            ([3, -3, 9], [3, -3, 9])
        );
    }

    #[test]
    fn brush_sizes_are_blocks_at_the_block_size() {
        assert_eq!(brush_blocks(Brush::Block, vox_core::BLOCK_M), 1);
        assert_eq!(brush_blocks(Brush::M1, vox_core::BLOCK_M), 4);
        assert_eq!(brush_blocks(Brush::M2, vox_core::BLOCK_M), 8);
        assert_eq!(brush_blocks(Brush::M4, vox_core::BLOCK_M), 16);
        assert_eq!(brush_blocks(Brush::M1, 0.5), 2);
        // no block size: one block, not a division by zero
        assert_eq!(brush_blocks(Brush::M4, 0.0), 1);
    }

    #[test]
    fn brush_place_fills_only_air_and_break_is_solid_air() {
        let place = brush_spec([0, 0, 0], [3, 3, 3], true, 7);
        assert_eq!(place.block, 7);
        assert_eq!(place.mode, FillMode::Replace { from: 0 });
        let brk = brush_spec([0, 0, 0], [3, 3, 3], false, 7);
        assert_eq!((brk.block, brk.mode), (0, FillMode::Solid));
    }

    #[test]
    fn anchor_is_outer_for_place_and_the_hit_for_replace_and_clear() {
        assert_eq!(anchor(FillChoice::Solid, [5, 0, 0], [1, 0, 0]), [6, 0, 0]);
        assert_eq!(anchor(FillChoice::Replace, [5, 0, 0], [1, 0, 0]), [5, 0, 0]);
        assert_eq!(anchor(FillChoice::Clear, [5, 0, 0], [1, 0, 0]), [5, 0, 0]);
    }

    #[test]
    fn box_from_drag_is_one_layer_then_height() {
        assert_eq!(
            box_from_drag([0, 5, 0], [3, 9, -2], 1),
            ([0, 5, -2], [3, 5, 0])
        );
        assert_eq!(
            box_from_drag([0, 5, 0], [3, 9, -2], 3),
            ([0, 5, -2], [3, 7, 0])
        );
        // each side is kept to MAX_FILL_SIDE, and the height to 1..=MAX_FILL_SIDE
        assert_eq!(
            box_from_drag([0, 0, 0], [500, 0, 0], 1),
            ([0, 0, 0], [63, 0, 0])
        );
        assert_eq!(
            box_from_drag([0, 0, 0], [-500, 0, 0], 1),
            ([-63, 0, 0], [0, 0, 0])
        );
        assert_eq!(
            box_from_drag([0, 0, 0], [0, 0, 0], 0),
            ([0, 0, 0], [0, 0, 0])
        );
        assert_eq!(
            box_from_drag([0, 0, 0], [0, 0, 0], 500),
            ([0, 0, 0], [0, 63, 0])
        );
    }

    #[test]
    fn step_height_moves_the_top_and_keeps_the_bottom() {
        let (min, max) = ([0, 0, 0], [1, 0, 1]);
        assert_eq!(step_height(min, max, 1), [1, 1, 1]);
        assert_eq!(step_height(min, max, -1), [1, 0, 1]);
        assert_eq!(step_height(min, max, 100), [1, 63, 1]);
    }

    #[test]
    fn spec_for_follows_the_mode() {
        let clear = spec_for(FillChoice::Clear, Some(3), 7, [0, 0, 0], [1, 1, 1]);
        assert_eq!(clear, Some(solid(0, [0, 0, 0], [1, 1, 1])));
        assert_eq!(
            spec_for(FillChoice::Replace, None, 7, [0, 0, 0], [1, 1, 1]),
            None
        );
        assert_eq!(
            spec_for(FillChoice::Replace, Some(3), 7, [0, 0, 0], [1, 1, 1]).map(|s| s.mode),
            Some(FillMode::Replace { from: 3 })
        );
        assert_eq!(
            spec_for(FillChoice::Walls, None, 2, [0, 0, 0], [1, 1, 1]).map(|s| s.mode),
            Some(FillMode::Walls)
        );
        // corners in either order; a box too big for the rules is not a spec
        assert_eq!(
            spec_for(FillChoice::Solid, None, 2, [3, 0, 3], [1, 0, 1]),
            Some(solid(2, [1, 0, 1], [3, 0, 3]))
        );
        assert_eq!(
            spec_for(FillChoice::Solid, None, 2, [0, 0, 0], [64, 0, 0]),
            None
        );
    }

    #[test]
    fn preview_counts_and_gives_the_refusal() {
        let judge = check_for(&[]);
        assert_eq!(preview(&solid(2, [0, 0, 0], [1, 1, 1]), &judge), (8, None));
        // block 9 is not in a palette of 5
        assert_eq!(
            preview(&solid(9, [0, 0, 0], [1, 1, 1]), &judge),
            (8, Some(EntityWhy::Invalid))
        );
        // 65 cells along x: over the side
        assert_eq!(
            preview(&solid(2, [0, 0, 0], [64, 0, 0]), &judge),
            (65, Some(EntityWhy::TooBig))
        );
        // outside the world's bounds (hi x is 512)
        assert_eq!(
            preview(&solid(2, [600, 0, 0], [601, 0, 0]), &judge),
            (2, Some(EntityWhy::Outside))
        );
    }
}
