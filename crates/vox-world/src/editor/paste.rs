//! The Paste tool in edit mode: a click on a block sets the spot, the outline of the clipboard
//! turned and placed there follows it (green where the rules allow the paste, red where they
//! refuse it), and Enter or the page's Paste sends it. The clipboard is on the server, so the
//! client holds only its size and solid count (`EditorState::clip`) and draws no blocks: the
//! outline is the whole preview (docs/design/copy-paste.md, section 6). The rules are judged here
//! as the server judges them (`check_paste`); the server makes the real call.

use bevy::prelude::*;
use vox_core::edit::{FillCheck, check_paste, turn_size};
use vox_core::entity::EntityWhy;
use vox_core::world::Cell;

use super::bridge::{Event, FillChoice, Tool};
use super::fill::{anchor, draw_box, refused, with_check};
use super::view::EditorView;
use super::{ClipInfo, EditorOutbox, EditorState, send_paste};
use crate::client::WorldClient;
use crate::input::{Action, Actions, UiMode};

/// The Paste tool's spot: the lowest corner the clipboard lands on, set by a click and dropped by
/// Esc or a change of tool. `told` is the last outline the page was given (so it hears changes).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct PasteTool {
    pub at: Option<Cell>,
    told: Option<Event>,
}

/// The corners of a clipboard of `size` turned `turn` quarter turns, with its lowest corner at
/// `at`. Saturating, so a spot at the top of the range does not wrap (`check_paste` refuses it).
pub fn paste_box(at: Cell, size: [u8; 3], turn: u8) -> (Cell, Cell) {
    let turned = turn_size(size, turn);
    let max: Cell = std::array::from_fn(|i| at[i].saturating_add(i32::from(turned[i]).max(1) - 1));
    (at, max)
}

/// How many cells a paste touches: the clipboard's solid cells, or with `air` the whole turned box.
pub fn paste_cells(clip: ClipInfo, turn: u8, air: bool) -> u32 {
    if !air {
        return clip.solid;
    }
    let t = turn_size(clip.size, turn);
    u32::from(t[0]) * u32::from(t[1]) * u32::from(t[2])
}

/// The local refusal of a paste at `at`, as the rules judge it for this player (`check_paste`),
/// with the sentence the page shows. None when they allow it.
fn paste_refusal(w: &WorldClient, at: Cell, size: [u8; 3], turn: u8) -> Option<(EntityWhy, String)> {
    match with_check(w, |check: &FillCheck| check_paste(check, at, size, turn)) {
        Ok(_) => None,
        Err(why) => Some((why, why.to_string())),
    }
}

/// The spot is gone: nothing is held, and the page hears `NoBox` if it had been told of the outline.
fn drop_spot(tool: &mut PasteTool, outbox: &mut EditorOutbox) {
    tool.at = None;
    if tool.told.take().is_some() {
        outbox.0.push(Event::NoBox {});
    }
}

/// Drives the Paste tool, in edit mode with the editor's view on: a click on a block sets the spot
/// (the face's outer side, as the Box tool's anchor does), Esc drops it, and Enter or the page's
/// Paste sends the clipboard there. Runs after the controls, so a press that captured the mouse is
/// known.
#[allow(clippy::too_many_arguments)]
pub fn paste_tool(
    actions: Res<Actions>,
    mode: Res<UiMode>,
    keys: Res<ButtonInput<KeyCode>>,
    w: Res<WorldClient>,
    view: Option<Res<EditorView>>,
    mut state: ResMut<EditorState>,
    mut outbox: ResMut<EditorOutbox>,
    mut tool: ResMut<PasteTool>,
    mut draw: Gizmos,
) {
    // a Paste from the page is taken whatever the tool: with the tool not held it is refused
    let request = state.paste_request.take();
    let active = state.tool == Some(Tool::Paste)
        && view.as_ref().is_some_and(|v| v.active)
        && w.active()
        && w.ready
        && *mode != UiMode::Menu;
    if !active {
        drop_spot(&mut tool, &mut outbox);
        if let Some(page) = request {
            outbox.0.push(refused(page, "Nothing", "the Paste tool isn't held"));
        }
        return;
    }

    let enter = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter);
    // the click that sets the spot is the tool's own: controls does not break the block under it
    let press = actions.just_pressed(Action::Break) && !state.pointer_claimed;
    if press && let Some(hit) = w.target {
        tool.at = Some(anchor(FillChoice::Solid, hit.cell, hit.normal));
    }
    if actions.just_pressed(Action::Back) {
        tool.at = None;
    }

    // the outline, when there is a clipboard and a spot; the page hears it only when it changes
    match (tool.at, state.clip) {
        (Some(at), Some(clip)) => {
            let turn = state.paste_turn;
            let (min, max) = paste_box(at, clip.size, turn);
            let why = paste_refusal(&w, at, clip.size, turn);
            let event = Event::Box {
                min,
                max,
                cells: paste_cells(clip, turn, state.paste_air),
                why: why.as_ref().map(|(_, text)| text.clone()),
                reason: why.as_ref().map(|(why, _)| format!("{why:?}")),
            };
            draw_box(&mut draw, min, max, why.is_none(), w.block_size());
            if tool.told.as_ref() != Some(&event) {
                tool.told = Some(event.clone());
                outbox.0.push(event);
            }
        }
        _ => {
            if tool.told.take().is_some() {
                outbox.0.push(Event::NoBox {});
            }
        }
    }

    // Enter sends without a `ref`; the page's Paste sends with its own
    let send = request.or(enter.then_some(None));
    if let Some(page) = send {
        match (tool.at, state.clip) {
            (Some(at), Some(clip)) => {
                let turn = state.paste_turn;
                match paste_refusal(&w, at, clip.size, turn) {
                    Some((why, text)) => outbox.0.push(refused(page, format!("{why:?}"), text)),
                    None => {
                        if let Err(event) = send_paste(&w, &mut state, at, page) {
                            outbox.0.push(event);
                        }
                    }
                }
            }
            _ if request.is_some() => {
                let text = if state.clip.is_none() {
                    "copy a box first"
                } else {
                    "click a block to set where the paste goes"
                };
                outbox.0.push(refused(page, "Nothing", text));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::edit::{PlotArea, Role};
    use vox_core::world::Bounds;

    fn check<'a>(role: Role, account: Option<u64>, plots: &'a [PlotArea]) -> FillCheck<'a> {
        FillCheck {
            role,
            account,
            bounds: Bounds::default(),
            plots,
            palette_len: 5,
            feet: None,
        }
    }

    #[test]
    fn editor_paste_box_turns_the_corners_a_quarter_at_a_time() {
        // a 2 x 3 x 4 clipboard: turned, its x and z swap (4 x 3 x 2)
        let at = [1, 0, 1];
        assert_eq!(paste_box(at, [2, 3, 4], 0), (at, [2, 2, 4]));
        assert_eq!(paste_box(at, [2, 3, 4], 1), (at, [4, 2, 2]));
        assert_eq!(paste_box(at, [2, 3, 4], 2), (at, [2, 2, 4]));
        assert_eq!(paste_box(at, [2, 3, 4], 3), (at, [4, 2, 2]));
        // a spot at the top of the range saturates instead of wrapping
        let top = [i32::MAX, 0, 0];
        assert_eq!(paste_box(top, [2, 1, 1], 0).1[0], i32::MAX);
    }

    #[test]
    fn editor_paste_count_is_the_solid_cells_or_the_turned_volume_with_air() {
        let clip = ClipInfo { size: [2, 3, 4], solid: 5 };
        assert_eq!(paste_cells(clip, 0, false), 5);
        assert_eq!(paste_cells(clip, 0, true), 24);
        // a turn keeps the volume; the air count follows the turned box
        assert_eq!(paste_cells(clip, 1, true), 24);
        assert_eq!(paste_cells(ClipInfo { size: [1, 2, 3], solid: 0 }, 1, true), 6);
    }

    #[test]
    fn editor_paste_builder_is_refused_on_open_ground_and_editor_is_not() {
        let open = [0, 0, 0];
        let size = [2, 2, 2];
        assert_eq!(check_paste(&check(Role::Builder, Some(1), &[]), open, size, 0), Err(EntityWhy::NotYours));
        assert!(check_paste(&check(Role::Editor, Some(1), &[]), open, size, 0).is_ok());
    }

    #[test]
    fn editor_paste_turn_that_leaves_the_world_is_refused() {
        // the world's x runs to 511 (its high bound is exclusive); a 1 x 1 x 2 clipboard at x 511
        // fits turned as it is, and turned a quarter it sticks out at x 512
        let c = check(Role::Editor, Some(1), &[]);
        let at = [511, 0, 0];
        assert!(check_paste(&c, at, [1, 1, 2], 0).is_ok());
        assert_eq!(check_paste(&c, at, [1, 1, 2], 1), Err(EntityWhy::Outside));
    }
}
