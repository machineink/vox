//! A blueprint in your hand (docs/design/build-prefabs-and-drag.md, section 2): taken from the
//! Blocks screen's Blueprints tab, it is stamped by a press of Place where you aim, its front (the
//! blueprint's z 0) toward you and its bottom middle on the cell a block would go. The server
//! expands it (`ToServer::Stamp`) and judges it by the hand rule (`vox_core::edit::stamp_in_reach`);
//! the box it will fill is drawn while it is held. Ctrl+Z takes a stamp back as it does a drag.
//!
//! A blueprint that stretches (walls, fences, floors, stairs) is stamped when Place is let go, and
//! holding it while the aim moves along the blueprint's width repeats it side by side, either way,
//! up to 64 blocks (`ToServer::Stamp`'s `copies`).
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
    /// a press held on a blueprint that stretches: where it started, its turn, and where the aim is
    pull: Option<(Cell, u8, Cell)>,
}

impl InHand {
    /// Whether Place is held on a blueprint that stretches ([`step`] follows it).
    pub fn pulling(&self) -> bool {
        self.pull.is_some()
    }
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
    w.hand_print = Some(InHand { name: b.name.clone(), slots, slot, pull: None });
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

/// The lowest corner of `copies` of blueprint `b` side by side, turned `turn`, with the first
/// copy's front middle bottom cell on `cell`, and the box's far corner.
pub fn stamp_box(b: &Blueprint, cell: Cell, turn: u8, copies: u8) -> (Cell, Cell) {
    let size = [b.size[0].saturating_mul(copies.max(1)), b.size[1], b.size[2]];
    let anchor = turn_cell(size, [b.size[0] / 2, 0, 0], turn, false);
    let at: Cell = std::array::from_fn(|i| cell[i].saturating_sub(i32::from(anchor[i])));
    let size = turn_size(size, turn);
    (at, std::array::from_fn(|i| at[i].saturating_add(i32::from(size[i]) - 1)))
}

/// The way a blueprint's x runs in the world when turned `turn` (north is -z, east +x).
fn across(turn: u8) -> Cell {
    [[1, 0, 0], [0, 0, 1], [-1, 0, 0], [0, 0, -1]][usize::from(turn % 4)]
}

/// How many copies of `b` a pull from `start` to `end` makes, and where the first copy's front
/// middle goes: the pull's length along the blueprint's width, rounded to whole copies, either way.
pub fn pulled(b: &Blueprint, start: Cell, turn: u8, end: Cell) -> (u8, Cell) {
    let dir = across(turn);
    let along: i64 = (0..3).map(|i| (i64::from(end[i]) - i64::from(start[i])) * i64::from(dir[i])).sum();
    let width = i64::from(b.size[0].max(1));
    let copies = (1 + (along.abs() + width / 2) / width).min(i64::from(b.most_copies())) as u8;
    if along >= 0 {
        return (copies, start);
    }
    // backwards: the copies run the other way, so the first one starts further back
    let back = (i32::from(copies) - 1) * i32::from(b.size[0]);
    (copies, std::array::from_fn(|i| start[i].saturating_sub(back * dir[i])))
}

/// Sends a stamp of the blueprint in hand: `copies` with the first one's front middle on `cell`,
/// turned `turn`, under a hand request id (so a refusal is told as a prop's is). Returns the id.
fn send(w: &mut WorldClient, cell: Cell, turn: u8, copies: u8) -> Option<u32> {
    let hand = w.hand_print.clone()?;
    let b = vox_core::blueprint::find(&hand.name)?;
    let (at, _) = stamp_box(b, cell, turn, copies);
    let id = super::drag::next_hand_id(w);
    w.send(&vox_core::wire::ToServer::Stamp { id, blueprint: hand.name, at, turn, mirror: false, slots: hand.slots, copies });
    Some(id)
}

/// A press of Place with a blueprint in hand at `cell`, its front toward the player: stamped now,
/// or (one that stretches) held for [`step`]. Returns the id of a stamp sent, for undo.
pub fn press(w: &mut WorldClient, cell: Cell) -> Option<u32> {
    let turn = turn_of(super::controls::facing_of_yaw(w.yaw));
    let hand = w.hand_print.as_mut()?;
    if vox_core::blueprint::find(&hand.name).is_some_and(|b| b.stretch) {
        hand.pull = Some((cell, turn, cell));
        return None;
    }
    send(w, cell, turn, 1)
}

/// One frame of a held pull: the end follows `aim` (origin and direction, in blocks) on the start's
/// layer; letting go stamps the copies, and `drop` (a wheel or menu, Break) ends it with none.
/// Returns the id of a stamp sent, for undo.
pub fn step(w: &mut WorldClient, aim: Option<(Vec3, Vec3)>, held: bool, drop: bool) -> Option<u32> {
    let hand = w.hand_print.as_mut()?;
    let (start, turn, end) = hand.pull?;
    let end = aim.and_then(|(o, d)| super::drag::plane_end(start, [0, 1, 0], o, d)).unwrap_or(end);
    hand.pull = (held && !drop).then_some((start, turn, end));
    if held || drop {
        return None;
    }
    let (copies, cell) = pulled(vox_core::blueprint::find(&hand.name)?, start, turn, end);
    send(w, cell, turn, copies)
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
    let Some(hand) = w.hand_print.as_ref() else { return };
    let Some(b) = vox_core::blueprint::find(&hand.name) else { return };
    let (min, max) = match (hand.pull, w.target) {
        (Some((start, turn, end)), _) => {
            let (copies, cell) = pulled(b, start, turn, end);
            stamp_box(b, cell, turn, copies)
        }
        (None, Some(h)) => {
            let cell: Cell = std::array::from_fn(|i| h.cell[i].saturating_add(h.normal[i]));
            stamp_box(b, cell, turn_of(super::controls::facing_of_yaw(w.yaw)), 1)
        }
        (None, None) => return,
    };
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
        assert_eq!(stamp_box(wall, [10, 5, 20], 0, 1), ([6, 5, 20], [13, 14, 20]));
        // a quarter turn: along z instead, still centred, still on the cell's floor
        let (min, max) = stamp_box(wall, [10, 5, 20], 1, 1);
        assert_eq!((min[0], max[0]), (10, 10));
        assert!(min[2] <= 20 && max[2] >= 20 && max[2] - min[2] == 7);
        assert_eq!(min[1], 5);
        // a stair: its first step (z 0) is on the cell whichever way it turns
        let stair = vox_core::blueprint::find("stair_straight").unwrap();
        for turn in 0..4 {
            let (min, max) = stamp_box(stair, [0, 0, 0], turn, 1);
            let front = turn_cell(stair.size, [stair.size[0] / 2, 0, 0], turn, false);
            let at: Cell = std::array::from_fn(|i| min[i] + i32::from(front[i]));
            assert_eq!(at, [0, 0, 0], "turn {turn}");
            assert!((0..3).all(|i| min[i] <= max[i]));
        }
        assert_eq!(turn_of(Facing::South), 2);
    }

    #[test]
    fn a_pull_makes_whole_copies_either_way_along_the_width() {
        let wall = vox_core::blueprint::find("wall").unwrap();
        // facing north, a wall runs along x: 8 wide
        assert_eq!(pulled(wall, [0, 0, 0], 0, [0, 0, 0]), (1, [0, 0, 0]));
        assert_eq!(pulled(wall, [0, 0, 0], 0, [3, 0, 9]), (1, [0, 0, 0]), "under half a wall, and depth does not count");
        assert_eq!(pulled(wall, [0, 0, 0], 0, [12, 0, 0]), (3, [0, 0, 0]), "12 rounds to 1.5 walls on: three");
        // backwards: the first copy moves back so the last one ends on the start
        let (copies, cell) = pulled(wall, [0, 0, 0], 0, [-16, 0, 0]);
        assert_eq!((copies, cell), (3, [-16, 0, 0]));
        let (min, max) = stamp_box(wall, cell, 0, copies);
        assert_eq!((min[0], max[0]), (-20, 3), "three walls, the last centred on the start");
        // a quarter turn runs along z; far pulls stop at 64 blocks
        assert_eq!(pulled(wall, [0, 0, 0], 1, [0, 0, 500]).0, 8);
        assert_eq!(stamp_box(wall, [0, 0, 0], 1, 8).1[2] - stamp_box(wall, [0, 0, 0], 1, 8).0[2], 63);
        // a column does not stretch
        assert_eq!(pulled(vox_core::blueprint::find("column_square").unwrap(), [0, 0, 0], 0, [40, 0, 0]).0, 1);
    }
}
