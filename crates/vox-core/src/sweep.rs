//! Sweeping a box through the blocks: the first solid block that a box touches when it moves
//! in a straight line. The box is given in blocks, as [`crate::body::Body`] is. Projectiles
//! use it (`combat::shot`); thrown and falling things will too.

use crate::world::Cell;

/// Most cells one sweep may look at. A longer move returns None instead of being walked, so an
/// untrusted length cannot stall the caller. A per-tick move of a few blocks covers at most a
/// few hundred cells, so 4,096 leaves room for a long throw and no more.
const MAX_CELLS: f64 = 4096.0;

/// The first contact of a swept box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// how far along the move, 0 to 1 (a fraction of `to - from`)
    pub t: f32,
    /// the axis the box was stopped along, as the unit step back against the move
    pub normal: [i32; 3],
    /// the solid block hit
    pub cell: Cell,
}

/// Move a box centred at `from`, with half extents `half` (blocks), in a straight line to `to`.
/// Returns the first contact with a solid block, or None.
///
/// A box that already overlaps a solid block at the start is not stopped by it, so a box inside
/// a solid can leave. Touching a face is not overlapping. A zero-length move, non-finite input,
/// or a sweep over more than 4,096 cells returns None.
pub fn sweep_box(
    from: [f32; 3],
    to: [f32; 3],
    half: [f32; 3],
    solid: &impl Fn(Cell) -> bool,
) -> Option<Hit> {
    if !from.iter().chain(&to).chain(&half).all(|v| v.is_finite()) || half.iter().any(|h| *h < 0.0)
    {
        return None;
    }
    let d: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
    if d.iter().all(|v| *v == 0.0) {
        return None;
    }
    // The cells the whole swept box touches: the box's extent over the move, cell by cell.
    let lo: [f32; 3] = std::array::from_fn(|i| from[i].min(to[i]) - half[i]);
    let hi: [f32; 3] = std::array::from_fn(|i| from[i].max(to[i]) + half[i]);
    let first: [i32; 3] = lo.map(|v| v.floor() as i32);
    let last: [i32; 3] = hi.map(|v| (v.ceil() as i32).saturating_sub(1));
    let mut count = 1.0f64;
    for i in 0..3 {
        let n = f64::from(last[i]) - f64::from(first[i]) + 1.0;
        if n <= 0.0 {
            return None;
        }
        count *= n;
    }
    if count > MAX_CELLS {
        return None;
    }
    let mut best: Option<(f32, usize, Cell)> = None;
    let mut best_t = f32::INFINITY;
    for x in first[0]..=last[0] {
        for y in first[1]..=last[1] {
            for z in first[2]..=last[2] {
                let c = [x, y, z];
                let Some((enter, _, axis)) = overlap_span(from, d, half, c) else {
                    continue;
                };
                // Ignore a cell the box already overlaps at the start, and anything before the
                // move or after it. The first contact is the earliest entry.
                if enter < 0.0 || enter >= 1.0 || enter >= best_t {
                    continue;
                }
                if solid(c) {
                    best = Some((enter, axis, c));
                    best_t = enter;
                }
            }
        }
    }
    best.map(|(t, axis, cell)| {
        let mut normal = [0; 3];
        normal[axis] = if d[axis] > 0.0 { -1 } else { 1 };
        Hit { t, normal, cell }
    })
}

/// The span of `t` over which the moving box (at `from + t * d`) overlaps cell `c`, as
/// `(enter, leave, axis)`: the axis is the one the box comes in along. None when the box never
/// overlaps the cell. Overlap is open, so a face touching does not count.
fn overlap_span(from: [f32; 3], d: [f32; 3], half: [f32; 3], c: Cell) -> Option<(f32, f32, usize)> {
    let mut enter = f32::NEG_INFINITY;
    let mut leave = f32::INFINITY;
    let mut axis = 0;
    for i in 0..3 {
        let bottom = c[i] as f32;
        let top = bottom + 1.0;
        let (p, h) = (from[i], half[i]);
        if d[i] == 0.0 {
            if !(p - h < top && p + h > bottom) {
                return None;
            }
            continue;
        }
        // when the low face reaches the top of the cell, and the high face the bottom
        let at_top = (top - p + h) / d[i];
        let at_bottom = (bottom - p - h) / d[i];
        let (lo, hi) = if d[i] > 0.0 {
            (at_bottom, at_top)
        } else {
            (at_top, at_bottom)
        };
        if lo > enter {
            enter = lo;
            axis = i;
        }
        leave = leave.min(hi);
    }
    (enter < leave).then_some((enter, leave, axis))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// xorshift64, so the tests need no random-number crate.
    struct Rng(u64);

    impl Rng {
        fn word(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        fn unit(&mut self) -> f32 {
            (self.word() >> 40) as f32 / (1u64 << 24) as f32
        }

        fn range(&mut self, lo: f32, hi: f32) -> f32 {
            lo + (hi - lo) * self.unit()
        }
    }

    /// The cells a box at `p` may overlap.
    fn touching(p: [f32; 3], half: [f32; 3]) -> Vec<Cell> {
        let lo: [i32; 3] = std::array::from_fn(|i| (p[i] - half[i]).floor() as i32);
        let hi: [i32; 3] = std::array::from_fn(|i| (p[i] + half[i]).ceil() as i32 - 1);
        let mut out = Vec::new();
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    out.push([x, y, z]);
                }
            }
        }
        out
    }

    /// Does the box at `p` overlap cell `c` (open overlap, as `sweep_box` counts it)?
    fn overlaps(p: [f32; 3], half: [f32; 3], c: Cell) -> bool {
        (0..3).all(|i| p[i] - half[i] < c[i] as f32 + 1.0 && p[i] + half[i] > c[i] as f32)
    }

    /// The reference: step the box in pieces of `1 / steps_per_cell` of a cell and return the
    /// distance (in blocks) to the first piece that overlaps a solid cell the box did not
    /// already overlap. A piece can skip an overlap shorter than itself, so this can report a
    /// later contact than `sweep_box` does; the test checks that case with finer steps.
    fn stepper(
        from: [f32; 3],
        to: [f32; 3],
        half: [f32; 3],
        solid: &impl Fn(Cell) -> bool,
        steps_per_cell: f32,
    ) -> Option<f32> {
        let d: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
        let len = d.iter().map(|v| v * v).sum::<f32>().sqrt();
        if len <= 0.0 {
            return None;
        }
        let n = (len * steps_per_cell).ceil().max(1.0) as usize;
        for k in 1..=n {
            let s = k as f32 / n as f32;
            let p: [f32; 3] = std::array::from_fn(|i| from[i] + d[i] * s);
            for c in touching(p, half) {
                if solid(c) && overlaps(p, half, c) && !overlaps(from, half, c) {
                    return Some(s * len);
                }
            }
        }
        None
    }

    fn check_normal(h: Hit, d: [f32; 3]) {
        assert!((0.0..=1.0).contains(&h.t), "t {}", h.t);
        let nonzero: Vec<usize> = (0..3).filter(|&i| h.normal[i] != 0).collect();
        assert_eq!(nonzero.len(), 1, "normal {:?}", h.normal);
        let i = nonzero[0];
        assert!(
            h.normal[i].abs() == 1 && d[i] != 0.0,
            "normal {:?} for move {d:?}",
            h.normal
        );
        assert_eq!(
            h.normal[i] > 0,
            d[i] < 0.0,
            "normal {:?} for move {d:?}",
            h.normal
        );
    }

    #[test]
    fn sweep_agrees_with_a_stepper_on_random_scenes() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let (mut both, mut skipped_thin, mut stepper_missed) = (0u32, 0u32, 0u32);
        for _ in 0..3000 {
            let field: Vec<bool> = (0..12 * 12 * 12).map(|_| rng.unit() < 0.2).collect();
            let solid = |c: Cell| {
                (0..3).all(|i| (0..12).contains(&c[i]))
                    && field[((c[0] * 12 + c[1]) * 12 + c[2]) as usize]
            };
            let from: [f32; 3] = std::array::from_fn(|_| rng.range(-2.0, 14.0));
            let half: [f32; 3] = std::array::from_fn(|_| rng.range(0.1, 1.0));
            let to: [f32; 3] = std::array::from_fn(|i| {
                if rng.unit() < 0.15 {
                    from[i]
                } else {
                    from[i] + rng.range(-8.0, 8.0)
                }
            });
            let d: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
            let len = d.iter().map(|v| v * v).sum::<f32>().sqrt();
            let scene = format!("from {from:?} to {to:?} half {half:?}");
            match (
                sweep_box(from, to, half, &solid),
                stepper(from, to, half, &solid, 64.0),
            ) {
                (None, None) => {}
                (Some(h), None) => {
                    check_normal(h, d);
                    stepper_missed += 1;
                }
                (None, Some(s)) => {
                    panic!("sweep missed a contact at {s}: {scene}");
                }
                (Some(h), Some(s)) => {
                    check_normal(h, d);
                    let e = h.t * len;
                    if (e - s).abs() <= 0.02 {
                        both += 1;
                    } else {
                        // the 1/64 stepper skipped a thin overlap; a 1/4096 stepper must agree
                        let fine = stepper(from, to, half, &solid, 4096.0).expect(&scene);
                        assert!(
                            (e - fine).abs() <= 0.02,
                            "sweep {e} fine stepper {fine}: {scene}"
                        );
                        skipped_thin += 1;
                    }
                }
            }
        }
        eprintln!(
            "sweep vs stepper over 3000 scenes: {both} agree within 0.02, {skipped_thin} differ only where the 1/64 stepper skips a thin overlap, {stepper_missed} sweep-only contacts (the stepper found no contact at all)"
        );
        assert!(both > 300, "too few contacts in the random scenes: {both}");
    }

    #[test]
    fn axis_hits_report_the_stopped_axis() {
        // into a wall on +x: the box's high face (its centre plus 0.25) reaches x = 5
        let wall = |c: Cell| c == [5, 0, 0];
        let h = sweep_box([0.5, 0.5, 0.5], [10.5, 0.5, 0.5], [0.25; 3], &wall).unwrap();
        assert_eq!(h.cell, [5, 0, 0]);
        assert_eq!(h.normal, [-1, 0, 0]);
        assert!((h.t - 0.425).abs() < 1e-4, "t {}", h.t);

        // into a wall on -x
        let wall = |c: Cell| c == [0, 0, 0];
        let h = sweep_box([10.5, 0.5, 0.5], [-10.5, 0.5, 0.5], [0.25; 3], &wall).unwrap();
        assert_eq!(h.cell, [0, 0, 0]);
        assert_eq!(h.normal, [1, 0, 0]);
        assert!((h.t - 9.25 / 21.0).abs() < 1e-4, "t {}", h.t);

        // falling onto a floor: the feet (the box's low face) reach y = 0
        let floor = |c: Cell| c[1] == -1;
        let h = sweep_box([0.5, 3.0, 0.5], [0.5, -2.0, 0.5], [0.3, 0.9, 0.3], &floor).unwrap();
        assert_eq!(h.cell, [0, -1, 0]);
        assert_eq!(h.normal, [0, 1, 0]);
        assert!((h.t - 0.42).abs() < 1e-4, "t {}", h.t);

        // stopping above the floor is no contact
        assert!(sweep_box([0.5, 3.0, 0.5], [0.5, 1.0, 0.5], [0.3, 0.9, 0.3], &floor).is_none());
    }

    #[test]
    fn a_diagonal_move_clips_a_corner() {
        // a cube of side 1 at (0, 0, 0.5) moving to (4, 3, 0.5) reaches the block at (2, 2, 0)
        // at t = 0.5: its x overlap starts at t = 0.375, its y overlap at t = 0.5, so it is
        // stopped along y.
        let block = |c: Cell| c == [2, 2, 0];
        let h = sweep_box([0.0, 0.0, 0.5], [4.0, 3.0, 0.5], [0.5; 3], &block).unwrap();
        assert_eq!(h.cell, [2, 2, 0]);
        assert_eq!(h.normal, [0, -1, 0]);
        assert!((h.t - 0.5).abs() < 1e-5, "t {}", h.t);
        // aimed past the block's corner, it misses
        assert!(sweep_box([0.0, 0.0, 0.5], [4.0, 1.0, 0.5], [0.5; 3], &block).is_none());
    }

    #[test]
    fn a_box_inside_a_solid_is_not_stuck() {
        // the box starts inside the block (0, 0, 0), walks out through it, and is stopped by
        // the block at (0, 0, 3)
        let solid = |c: Cell| c == [0, 0, 0] || c == [0, 0, 3];
        let h = sweep_box([0.5, 0.5, 0.5], [0.5, 0.5, 5.5], [0.25; 3], &solid).unwrap();
        assert_eq!(h.cell, [0, 0, 3]);
        assert_eq!(h.normal, [0, 0, -1]);
        assert!((h.t - 0.45).abs() < 1e-4, "t {}", h.t);
        // with nothing else in the way, it gets out
        let only_start = |c: Cell| c == [0, 0, 0];
        assert!(sweep_box([0.5, 0.5, 0.5], [0.5, 0.5, 5.5], [0.25; 3], &only_start).is_none());
    }

    #[test]
    fn a_long_move_is_capped() {
        let far_wall = |c: Cell| c[0] == 500_000;
        assert!(
            sweep_box(
                [0.5, 0.5, 0.5],
                [1.0e6 + 0.5, 0.5, 0.5],
                [0.5; 3],
                &far_wall
            )
            .is_none()
        );
        // a move of about 3,000 cells (under the cap) is still walked
        let wall = |c: Cell| c[0] == 3_000;
        let h = sweep_box([0.5, 0.5, 0.5], [3_000.5, 0.5, 0.5], [0.5; 3], &wall).unwrap();
        assert_eq!(h.cell, [3_000, 0, 0]);
    }

    #[test]
    fn bad_input_is_no_contact() {
        let all = |_: Cell| true;
        let nan = f32::NAN;
        assert!(sweep_box([nan, 0.5, 0.5], [3.0, 0.5, 0.5], [0.25; 3], &all).is_none());
        assert!(sweep_box([0.5; 3], [f32::INFINITY, 0.5, 0.5], [0.25; 3], &all).is_none());
        assert!(sweep_box([0.5; 3], [3.0, 0.5, 0.5], [nan, 0.25, 0.25], &all).is_none());
        assert!(sweep_box([0.5; 3], [3.0, 0.5, 0.5], [-0.25, 0.25, 0.25], &all).is_none());
        // zero-length moves
        assert!(sweep_box([0.5; 3], [0.5; 3], [0.25; 3], &all).is_none());
    }

    #[test]
    fn negative_coordinates() {
        let block = |c: Cell| c == [-3, -1, -3];
        let h = sweep_box([-6.5, -0.5, -2.5], [-0.5, -0.5, -2.5], [0.25; 3], &block).unwrap();
        assert_eq!(h.cell, [-3, -1, -3]);
        assert_eq!(h.normal, [-1, 0, 0]);
        assert!((h.t - 3.25 / 6.0).abs() < 1e-4, "t {}", h.t);
    }
}
