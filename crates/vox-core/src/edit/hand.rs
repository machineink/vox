//! The hand rule for box fills in play (docs/design/build-prefabs-and-drag.md, sections 1 and 4):
//! what a player may place one block at a time, they may place as a dragged row or plane. The box a
//! drag makes, whether a box passes the rule, and whether a builder owns a box outright.

use super::{EYES, MAX_FILL_SIDE, PlotArea, REACH, fill_box, in_own_plot};
use crate::world::Cell;

/// How far, in blocks from the eyes, a hand fill reaches: twice [`REACH`], since a dragged row
/// starts at the hand and runs away from it (docs/design/build-prefabs-and-drag.md, section 4).
pub const HAND_FILL_REACH: f32 = 2.0 * REACH;

/// The hand rule: what a player may place one block at a time, they may place as a row or a
/// plane by dragging (docs/design/build-prefabs-and-drag.md, section 4). A box is a hand fill when
/// it is one block thick on some axis and the middle of each of its corners is within
/// [`HAND_FILL_REACH`] of the eyes of a player standing at `feet` (a ball holds the box when it
/// holds its corners). Claimed plots are the caller's to skip, as a fill's are.
pub fn hand_fill(feet: [f32; 3], min: Cell, max: Cell) -> bool {
    if !feet.iter().all(|v| v.is_finite()) {
        return false;
    }
    let Some((min, max)) = fill_box(min, max) else { return false };
    let flat = (0..3).any(|i| min[i] == max[i]);
    let eye = [feet[0], feet[1] + EYES, feet[2]];
    let near = |c: Cell| (0..3).map(|i| (c[i] as f32 + 0.5 - eye[i]).powi(2)).sum::<f32>() <= HAND_FILL_REACH * HAND_FILL_REACH;
    let corners = (0..8).map(|k| std::array::from_fn(|i| if k >> i & 1 == 0 { min[i] } else { max[i] }));
    flat && corners.into_iter().all(|c: Cell| near(c))
}

/// Whether a blueprint stamped by hand from `feet` is in reach: the middle of each of the box's
/// corners within [`HAND_FILL_REACH`] of the eyes. A stamp need not be one block thick.
pub fn stamp_in_reach(feet: [f32; 3], min: Cell, max: Cell) -> bool {
    let eye = [feet[0], feet[1] + EYES, feet[2]];
    let near = |c: Cell| (0..3).map(|i| (c[i] as f32 + 0.5 - eye[i]).powi(2)).sum::<f32>() <= HAND_FILL_REACH * HAND_FILL_REACH;
    feet.iter().all(|v| v.is_finite()) && (0..8).all(|k: u32| near(std::array::from_fn(|i| if k >> i & 1 == 0 { min[i] } else { max[i] })))
}

/// The box a drag makes (docs/design/build-prefabs-and-drag.md, section 1): from the cell it
/// started on to the cell `end`, held to the start's layer across `normal` (the face clicked), so
/// the box is one block thick. `line` keeps only the longer of the two other axes, for a straight
/// row. Each side is held to [`MAX_FILL_SIDE`], counted from the start. Returns ordered corners.
pub fn drag_box(start: Cell, normal: Cell, end: Cell, line: bool) -> (Cell, Cell) {
    // the axis the clicked face points along; a zero normal (none known) holds y, a floor
    let across = (0..3).find(|&i| normal[i] != 0).unwrap_or(1);
    let reach = MAX_FILL_SIDE - 1;
    let mut to: Cell = std::array::from_fn(|i| {
        if i == across {
            start[i]
        } else {
            let d = (i64::from(end[i]) - i64::from(start[i])).clamp(-i64::from(reach), i64::from(reach));
            (i64::from(start[i]) + d).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        }
    });
    if line {
        let others: Vec<usize> = (0..3).filter(|&i| i != across).collect();
        let span = |i: usize| (i64::from(to[i]) - i64::from(start[i])).abs();
        let short = if span(others[0]) >= span(others[1]) { others[1] } else { others[0] };
        to[short] = start[short];
    }
    let min = std::array::from_fn(|i| start[i].min(to[i]));
    let max = std::array::from_fn(|i| start[i].max(to[i]));
    (min, max)
}

/// Whether every column of the box lies in a plot where `account` builds.
pub fn owns_box(plots: &[PlotArea], account: u64, min: Cell, max: Cell) -> bool {
    (min[0]..=max[0]).all(|x| (min[2]..=max[2]).all(|z| in_own_plot(plots, account, [x, min[1], z])))
}

#[cfg(test)]
mod tests {
    use super::super::{Bounds, EntityWhy, FillCheck, FillMode, Role, check_fill};
    use super::*;

    fn fill_ctx(role: Role, account: Option<u64>, plots: &[PlotArea]) -> FillCheck<'_> {
        FillCheck { role, account, bounds: Bounds::default(), plots, palette_len: 5, feet: None }
    }

    #[test]
    fn hand_fill_is_one_thick_and_in_reach() {
        let feet = [0.5, 0.0, 0.5];
        let r = HAND_FILL_REACH as i32;
        // a row on the floor ahead, a wall ahead, a plane of 20 x 20 at the feet
        assert!(hand_fill(feet, [0, -1, 0], [r - 2, -1, 0]));
        assert!(hand_fill(feet, [3, 0, -5], [3, 10, 5]));
        assert!(hand_fill(feet, [-10, -1, -10], [9, -1, 9]));
        // two thick, one corner out of reach, a side over 64, a position that is not a number
        assert!(!hand_fill(feet, [0, -1, 0], [5, 0, 5]));
        assert!(!hand_fill(feet, [0, -1, 0], [r + 2, -1, 0]));
        assert!(!hand_fill(feet, [-40, -1, 0], [40, -1, 0]));
        assert!(!hand_fill([f32::NAN, 0.0, 0.0], [0, -1, 0], [1, -1, 0]));
    }

    #[test]
    fn builder_fills_by_hand_outside_their_plots() {
        let plots = [PlotArea { x0: 100, z0: 100, x1: 120, z1: 120, builders: vec![1] }];
        let mut c = fill_ctx(Role::Builder, Some(1), &plots);
        let row = ([0, -1, 0], [10, -1, 0]);
        // without a position (edit mode) a builder outside their plot is refused, as before
        assert_eq!(check_fill(&c, row.0, row.1, 1, FillMode::Solid), Err(EntityWhy::NotYours));
        c.feet = Some([0.5, 0.0, 0.5]);
        assert_eq!(check_fill(&c, row.0, row.1, 1, FillMode::Solid).map(|r| r.2), Ok(11));
        assert_eq!(check_fill(&c, row.0, row.1, 0, FillMode::Solid).map(|r| r.2), Ok(11), "a dragged break");
        // only solid, one thick and in reach
        assert_eq!(check_fill(&c, row.0, row.1, 1, FillMode::Hollow), Err(EntityWhy::NotYours));
        assert_eq!(check_fill(&c, [0, -1, 0], [10, 0, 1], 1, FillMode::Solid), Err(EntityWhy::NotYours));
        assert_eq!(check_fill(&c, [70, -1, 0], [72, -1, 0], 1, FillMode::Solid), Err(EntityWhy::NotYours));
        // in their own plot any box still goes, wherever they stand
        assert_eq!(check_fill(&c, [100, 0, 100], [104, 4, 104], 1, FillMode::Hollow).map(|r| r.2), Ok(125));
        // a guest is still refused
        let mut guest = fill_ctx(Role::Builder, None, &plots);
        guest.feet = Some([0.5, 0.0, 0.5]);
        assert_eq!(check_fill(&guest, row.0, row.1, 1, FillMode::Solid), Err(EntityWhy::NotYours));
    }

    #[test]
    fn drag_box_holds_the_clicked_layer() {
        // on a floor (face up): y stays at the start's, x and z follow the end
        assert_eq!(drag_box([0, 0, 0], [0, 1, 0], [5, 3, -2], false), ([0, 0, -2], [5, 0, 0]));
        // on a wall facing +x: x stays
        assert_eq!(drag_box([4, 1, 0], [1, 0, 0], [9, 6, 3], false), ([4, 1, 0], [4, 6, 3]));
        // a line keeps the longer axis only
        assert_eq!(drag_box([0, 0, 0], [0, 1, 0], [5, 3, -2], true), ([0, 0, 0], [5, 0, 0]));
        assert_eq!(drag_box([0, 0, 0], [0, -1, 0], [1, 0, -7], true), ([0, 0, -7], [0, 0, 0]));
        // sides are held to 64 from the start, and the far corners do not overflow
        assert_eq!(drag_box([0, 0, 0], [0, 1, 0], [500, 0, -500], false), ([0, 0, -63], [63, 0, 0]));
        let (min, max) = drag_box([i32::MAX, 0, 0], [0, 1, 0], [i32::MIN, 0, 0], false);
        assert_eq!(fill_box(min, max), Some((min, max)));
    }
}
