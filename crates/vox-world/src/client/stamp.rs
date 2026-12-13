//! A blueprint in your hand (docs/design/build-prefabs-and-drag.md, section 2): taken from the
//! Blocks screen's Blueprints tab, it is stamped by a press of Place where you aim, its front (the
//! blueprint's z 0) toward you and its bottom middle on the cell a block would go. The server
//! expands it (`ToServer::Stamp`) and judges it by the hand rule (`vox_core::edit::stamp_in_reach`);
//! the box it will fill is drawn while it is held. Ctrl+Z takes a stamp back as it does a drag.
//!
//! The blueprint leaves your hand when another thing goes in it: a prop, another slot, or a
//! different block in the slot it was taken on.

use bevy::prelude::*;
use vox_core::blueprint::{Blueprint, stock};
use vox_core::edit::{stamp_in_reach, turn_cell, turn_size};
use vox_core::shape::Facing;
use vox_core::world::Cell;

use super::WorldClient;

/// The blueprint in hand and the blocks its slots get.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InHand {
    pub name: String,
    pub slots: Vec<u16>,
    /// the quick slot and its block when it was taken: either changing puts it away
    slot: (usize, u16),
}

/// The slot a stamp's material choice swaps: the one called `main`, else the first.
pub fn main_slot(b: &Blueprint) -> usize {
    b.slots.iter().position(|s| s.name == "main").unwrap_or(0)
}

/// Puts stock blueprint `k` in hand, with `main` (when given) in place of its main slot's default.
/// Nothing when a default block is not in this world's palette.
pub fn take(w: &mut WorldClient, k: usize, main: Option<u16>) {
    let Some(b) = stock().get(k) else { return };
    let Some(mut slots) = b.defaults(|n| w.block_id(n)) else {
        return w.notice("That blueprint's blocks are not in this world");
    };
    if let Some(m) = main.filter(|m| *m != 0) {
        slots[main_slot(b)] = m;
    }
    w.hand_prop = None;
    let slot = (w.slot, w.selected());
    w.hand_print = Some(InHand { name: b.name.clone(), slots, slot });
}

/// The quarter turn that sets a blueprint's front toward `facing` (the way back toward the player):
/// clockwise from above, north (z 0) goes east on one turn.
pub fn turn_of(facing: Facing) -> u8 {
    match facing {
        Facing::North => 0,
        Facing::East => 1,
        Facing::South => 2,
        Facing::West => 3,
    }
}

/// The lowest corner of blueprint `b` turned `turn` with its front middle bottom cell on `cell`,
/// and the box's far corner.
pub fn stamp_box(b: &Blueprint, cell: Cell, turn: u8) -> (Cell, Cell) {
    let anchor = turn_cell(b.size, [b.size[0] / 2, 0, 0], turn, false);
    let at: Cell = std::array::from_fn(|i| cell[i].saturating_sub(i32::from(anchor[i])));
    let size = turn_size(b.size, turn);
    (at, std::array::from_fn(|i| at[i].saturating_add(i32::from(size[i]) - 1)))
}

/// Stamps the blueprint in hand with its front middle on `cell`, its front toward the player,
/// under a hand request id (so a refusal is told as a prop's is). Returns the id, for undo.
pub fn stamp(w: &mut WorldClient, cell: Cell) -> Option<u32> {
    let hand = w.hand_print.clone()?;
    let b = vox_core::blueprint::find(&hand.name)?;
    let turn = turn_of(super::controls::facing_of_yaw(w.yaw));
    let (at, _) = stamp_box(b, cell, turn);
    let id = super::drag::next_hand_id(w);
    w.send(&vox_core::wire::ToServer::Stamp { id, blueprint: hand.name, at, turn, mirror: false, slots: hand.slots });
    Some(id)
}

/// Puts the blueprint away when something else went in the hand.
pub fn put_away(mut w: ResMut<WorldClient>) {
    let changed = w.hand_print.as_ref().is_some_and(|h| w.hand_prop.is_some() || h.slot != (w.slot, w.selected()));
    if changed {
        w.hand_print = None;
    }
}

/// Draws where the blueprint in hand would go: white where the hand may stamp it, grey where it
/// is past twice the hand's reach (an editor may stamp further).
pub fn preview(w: Res<WorldClient>, mut draw: Gizmos) {
    let (Some(hand), Some(h)) = (w.hand_print.as_ref(), w.target) else { return };
    let Some(b) = vox_core::blueprint::find(&hand.name) else { return };
    let cell: Cell = std::array::from_fn(|i| h.cell[i].saturating_add(h.normal[i]));
    let (min, max) = stamp_box(b, cell, turn_of(super::controls::facing_of_yaw(w.yaw)));
    let size = if w.block_size > 0.0 { w.block_size } else { vox_core::BLOCK_M };
    let editor = w.rights.as_ref().is_some_and(|r| r.editor);
    let colour = if editor || stamp_in_reach(w.body.pos, min, max) { Color::srgba(1.0, 1.0, 1.0, 0.9) } else { Color::srgba(0.6, 0.6, 0.6, 0.7) };
    let centre: [f32; 3] = std::array::from_fn(|i| (min[i] as f32 + max[i] as f32 + 1.0) * 0.5);
    let extent: [f32; 3] = std::array::from_fn(|i| (i64::from(max[i]) - i64::from(min[i]) + 1) as f32);
    draw.cube(Transform::from_translation(Vec3::from_array(centre) * size).with_scale(Vec3::from_array(extent) * size), colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_sits_on_the_cell_with_its_front_toward_the_player() {
        let wall = vox_core::blueprint::find("wall").unwrap();
        assert_eq!(wall.size, [8, 10, 1]);
        // facing north (no turn): 8 across x, centred on the cell, one deep
        assert_eq!(stamp_box(wall, [10, 5, 20], 0), ([6, 5, 20], [13, 14, 20]));
        // a quarter turn: along z instead, still centred, still on the cell's floor
        let (min, max) = stamp_box(wall, [10, 5, 20], 1);
        assert_eq!((min[0], max[0]), (10, 10));
        assert!(min[2] <= 20 && max[2] >= 20 && max[2] - min[2] == 7);
        assert_eq!(min[1], 5);
        // a stair: its first step (z 0) is on the cell whichever way it turns
        let stair = vox_core::blueprint::find("stair_straight").unwrap();
        for turn in 0..4 {
            let (min, max) = stamp_box(stair, [0, 0, 0], turn);
            let front = turn_cell(stair.size, [stair.size[0] / 2, 0, 0], turn, false);
            let at: Cell = std::array::from_fn(|i| min[i] + i32::from(front[i]));
            assert_eq!(at, [0, 0, 0], "turn {turn}");
            assert!((0..3).all(|i| min[i] <= max[i]));
        }
        assert_eq!(turn_of(Facing::South), 2);
    }
}
