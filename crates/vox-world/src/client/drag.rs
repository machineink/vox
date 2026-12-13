//! Drag-building in play (docs/design/build-prefabs-and-drag.md, section 1): a press of Place
//! or Break edits one block as it always has; holding the button and moving the aim then stretches
//! a box from that block, one block thick in the layer of the face pressed, and letting go sends
//! the box as one solid `Fill`. The server judges it by the hand rule (`vox_core::edit::hand_fill`:
//! one thick, within twice the hand's reach, claimed plots left out). Alternate (X, or the pad's
//! West) held keeps it to a straight row; pressing the other button drops it. The box is drawn as
//! an outline while it is held. Ctrl+Z takes the newest drag back.

use bevy::prelude::*;
use vox_core::edit::{drag_box, hand_fill};
use vox_core::world::Cell;

use super::{HAND_REQUESTS, WorldClient};

/// Furthest along the aim a drag's end is looked for, in blocks: past the server's reach, so the
/// box is held at 64 a side and drawn red rather than stopping short.
const FOLLOW_MAX: f32 = 256.0;

/// A drag in progress, if any: written by `client::controls`, drawn by [`preview`].
#[derive(Resource, Default)]
pub struct Drag {
    held: Option<Held>,
    /// the request ids of the hand fills sent, newest last, for Ctrl+Z ([`undo`]); as many as
    /// the server keeps for undo (`KEPT_BUILDS` there)
    sent: Vec<u32>,
}

/// Hand fills remembered for undo: the server keeps a connection's last eight builds.
const UNDO_KEPT: usize = 8;

struct Held {
    start: Cell,
    normal: Cell,
    /// the block the box gets; 0 when it breaks
    block: u16,
    end: Cell,
    line: bool,
}

impl Drag {
    /// A press edited `start`, on the face whose normal is `normal`: a drag may grow from it.
    pub fn begin(&mut self, start: Cell, normal: Cell, block: u16) {
        self.held = Some(Held { start, normal, block, end: start, line: false });
    }

    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// Whether the drag breaks (held on Break) rather than builds.
    pub fn removing(&self) -> bool {
        self.held.as_ref().is_some_and(|h| h.block == 0)
    }

    /// One frame of a held drag: the end follows `aim` (origin and direction, in blocks) where it
    /// meets the start's layer; `line` keeps it straight. When the button is up the box is sent,
    /// if it is more than the one block the press already edited. `drop` (a wheel or menu opened,
    /// the other button pressed) ends it with nothing sent.
    pub fn step(&mut self, w: &mut WorldClient, aim: Option<(Vec3, Vec3)>, held: bool, line: bool, drop: bool) {
        let Some(h) = self.held.as_mut() else { return };
        if drop {
            self.held = None;
            return;
        }
        if let Some(end) = aim.and_then(|(o, d)| plane_end(h.start, h.normal, o, d)) {
            h.end = end;
        }
        h.line = line;
        if held {
            return;
        }
        let (min, max) = drag_box(h.start, h.normal, h.end, h.line);
        if min != max {
            let id = fill_by_hand(w, min, max, h.block);
            self.keep(id);
        }
        self.held = None;
    }

    /// Remembers hand build `id` (a drag or a stamp) for Ctrl+Z.
    pub fn keep(&mut self, id: u32) {
        if self.sent.len() == UNDO_KEPT {
            self.sent.remove(0);
        }
        self.sent.push(id);
    }

    /// The box as drawn now, and whether it breaks.
    fn shown(&self) -> Option<(Cell, Cell, bool)> {
        self.held.as_ref().map(|h| {
            let (min, max) = drag_box(h.start, h.normal, h.end, h.line);
            (min, max, h.block == 0)
        })
    }
}

/// The cell where the ray from `o` along `d` crosses the middle of the start's layer across
/// `normal`. None when the ray runs along the layer or away from it.
pub(crate) fn plane_end(start: Cell, normal: Cell, o: Vec3, d: Vec3) -> Option<Cell> {
    let axis = (0..3).find(|&i| normal[i] != 0).unwrap_or(1);
    let (o, d) = (o.to_array(), d.to_array());
    if d[axis].abs() < 1e-4 || !o.iter().chain(d.iter()).all(|v| v.is_finite()) {
        return None;
    }
    let t = (start[axis] as f32 + 0.5 - o[axis]) / d[axis];
    if !(0.0..=FOLLOW_MAX).contains(&t) {
        return None;
    }
    // `as` saturates, and `drag_box` holds the sides to 64 from the start
    Some(std::array::from_fn(|i| if i == axis { start[axis] } else { (o[i] + d[i] * t).floor() as i32 }))
}

/// Sends a hand fill: `block` (0 breaks) through the box, under a hand request id, so a refusal
/// is told as a prop's is (`WorldClient::hand_refused`) and the answer by [`done`].
fn fill_by_hand(w: &mut WorldClient, min: Cell, max: Cell, block: u16) -> u32 {
    let id = next_hand_id(w);
    w.send(&vox_core::wire::ToServer::Fill { id, min, max, block, mode: vox_core::edit::FillMode::Solid });
    id
}

pub(crate) fn next_hand_id(w: &mut WorldClient) -> u32 {
    let id = w.hand_req;
    w.hand_req = w.hand_req.checked_add(1).unwrap_or(HAND_REQUESTS);
    id
}

/// Ctrl+Z in play takes back the newest drag (the server puts the old blocks back where nothing
/// changed them since, `ToServer::Unbuild`). Edit mode keeps its own undo, on the page.
pub fn undo(
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<crate::input::UiMode>,
    editor: Option<Res<crate::editor::EditorState>>,
    mut drag: ResMut<Drag>,
    mut w: ResMut<WorldClient>,
) {
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight]);
    if !(ctrl && keys.just_pressed(KeyCode::KeyZ)) || *mode != crate::input::UiMode::Game || editor.is_some() || drag.holding() {
        return;
    }
    let Some(build) = drag.sent.pop() else {
        return w.notice("Nothing built to undo");
    };
    let id = next_hand_id(&mut w);
    w.send(&vox_core::wire::ToServer::Unbuild { id, build });
}

/// A hand fill was applied: the row or plane shows itself, so only the cells left out are told.
pub(crate) fn done(w: &mut WorldClient, left: u32) {
    if left > 0 {
        w.notice(format!("{left} blocks left as they were (someone's plot, or in the way)"));
    }
}

/// Draws the held drag's box: green to build, red to break, grey where the hand rule refuses it
/// (one thick and within twice the hand's reach; an editor may fill further).
pub fn preview(drag: Option<Res<Drag>>, w: Res<WorldClient>, mut draw: Gizmos) {
    let Some((min, max, removing)) = drag.as_deref().and_then(Drag::shown) else { return };
    let size = if w.block_size > 0.0 { w.block_size } else { vox_core::BLOCK_M };
    let editor = w.rights.as_ref().is_some_and(|r| r.editor);
    let colour = if !editor && !hand_fill(w.body.pos, min, max) {
        Color::srgba(0.6, 0.6, 0.6, 0.7)
    } else if removing {
        Color::srgba(1.0, 0.3, 0.25, 0.9)
    } else {
        Color::srgba(0.3, 1.0, 0.4, 0.9)
    };
    let centre: [f32; 3] = std::array::from_fn(|i| (min[i] as f32 + max[i] as f32 + 1.0) * 0.5);
    let extent: [f32; 3] = std::array::from_fn(|i| (i64::from(max[i]) - i64::from(min[i]) + 1) as f32);
    draw.cube(Transform::from_translation(Vec3::from_array(centre) * size).with_scale(Vec3::from_array(extent) * size), colour);
}

/// Drag-building: the [`Drag`] the controls keep and its outline, drawn after them.
pub struct DragPlugin;

impl Plugin for DragPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Drag>().add_systems(Update, (
            (undo, super::stamp::put_away).before(super::controls),
            (preview, super::stamp::preview).after(super::controls),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_is_where_the_aim_meets_the_start_layer() {
        // looking down at 45 degrees from 4 blocks above a floor layer at y 0
        let end = plane_end([0, 0, 0], [0, 1, 0], Vec3::new(0.5, 4.5, 0.5), Vec3::new(1.0, -1.0, 0.0).normalize());
        assert_eq!(end, Some([4, 0, 0]));
        // a wall layer at x 3, looked at from the side
        let end = plane_end([3, 2, 0], [-1, 0, 0], Vec3::new(0.5, 2.5, 0.5), Vec3::new(1.0, 0.5, 1.0).normalize());
        assert_eq!(end, Some([3, 4, 3]));
        // level with the layer, or looking away from it: none
        assert_eq!(plane_end([0, 0, 0], [0, 1, 0], Vec3::new(0.5, 4.5, 0.5), Vec3::X), None);
        assert_eq!(plane_end([0, 0, 0], [0, 1, 0], Vec3::new(0.5, 4.5, 0.5), Vec3::Y), None);
        assert_eq!(plane_end([0, 0, 0], [0, 1, 0], Vec3::new(f32::NAN, 4.5, 0.5), -Vec3::Y), None);
    }
}
