//! What a walking body meets in a block, shared by the client's walk (`vox-world`) and the server's,
//! so the two cannot read a door, a stair or a fence differently. The shapes are `shape`'s; here is
//! only how a cell picks one.

use crate::shape::{Box16, Connect, Neighbour, Shape, connect};
use crate::world::Cell;

/// One full cube: the boxes of a solid block that has no shape.
pub const FULL_CUBE: &[Box16] = &[Box16::FULL];

/// The four horizontal neighbours a connecting block reads, as offsets from its cell, in
/// `shape::Facing::ALL` order: north, east, south, west.
pub const AROUND: [Cell; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];

/// What a block counts as beside a connecting one: a connecting block, a full solid cube, or None
/// for air, see-through and liquid blocks, and any other shape. A glass pane is a connecting
/// block, so it is checked before the see-through test. `gate` is a gate variant, which a fence
/// reaches as it reaches another fence; `see_through` is air, glass, a liquid or a flame.
pub fn neighbour(kind: Option<Connect>, gate: bool, see_through: bool, own: Option<&Shape>) -> Option<Neighbour> {
    if let Some(c) = kind {
        return Some(Neighbour::Block(c));
    }
    if gate {
        return Some(Neighbour::Block(Connect::Fence));
    }
    if see_through {
        return None;
    }
    match own {
        Some(s) if !s.is_full() => None,
        _ => Some(Neighbour::Cube),
    }
}

/// The shape of a block in its cell. A connecting block takes its arms and corners from `around`
/// (its neighbours, in [`AROUND`] order); any other has its `own`. `around` is only called for a
/// connecting block, so the caller reads the world only where it must.
pub fn shape_around(kind: Option<Connect>, own: Option<&Shape>, around: impl FnOnce() -> [Option<Neighbour>; 4]) -> Option<&Shape> {
    match kind {
        Some(kind) => Some(connect(kind, around())),
        None => own,
    }
}

/// The boxes a body collides with in a solid block: its shape's, or a full cube with none.
pub fn boxes(shape: Option<&Shape>) -> &[Box16] {
    shape.map_or(FULL_CUBE, Shape::boxes)
}
