//! River lines: the meander, the monotone surface and the flow of one river line
//! (`docs/design/procgen.md`, section 3, "Rivers").
//!
//! A river runs from one cell's centre to its downstream cell's centre. The line is cut into four
//! pieces. Its three inner corners are pushed sideways by a hash of the two centres, so a line
//! bends the same way from every tile that reads it. The surface falls along the line and never
//! rises downstream. A push of 0 gives the straight line of version 2.
//!
//! Pure and integer, as the rest of the generator. `ground.rs` picks the channel from these
//! pieces; nothing here knows about columns or water.

use super::ground::ease;
use crate::terrain::mix;

/// Pieces in a river line: four, each about a quarter of a cell.
pub(crate) const PIECES: usize = 4;

/// A river line: the corners from the upstream centre to the downstream one, and the arc length
/// up to each corner (in blocks, each piece's length rounded down).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pts: [[i64; 2]; PIECES + 1],
    arc: [i64; PIECES + 1],
}

/// The nearest point of a line to a column: how far it is, which piece it is on, and how far
/// along the whole line it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Near {
    /// Distance to the line, in blocks, rounded down.
    pub d: i64,
    /// The piece the nearest point is on, `0..PIECES`.
    pub piece: usize,
    /// The share of the line's length from the upstream end to the nearest point, `0..=1024`.
    pub share: i64,
}

/// The most a corner may be pushed sideways, in blocks, for a line of `cell` blocks at `strength`
/// (0..=1024) and `landform` (0..=1000 permille). A sixteenth of a cell at full strength, and 0
/// when either factor is 0 (the straight line).
pub(crate) fn push(cell: i64, strength: i64, landform: i64) -> i64 {
    cell / 16 * strength.clamp(0, 1024) * landform.clamp(0, 1000) / (1024 * 1000)
}

/// A value in -1024..=1024 for the corner `k` of the line from `a` to `b`. The hash reads `a`
/// reduced to the first map copy, so a line has the same bends from every copy of its cells.
fn bend(seed: u64, width: i64, a: [i64; 2], b: [i64; 2], k: usize) -> i64 {
    let ax = a[0].rem_euclid(width);
    let bx = ax + (b[0] - a[0]);
    let h = mix(seed
        ^ mix((ax as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (a[1] as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
            ^ (bx as u64).wrapping_mul(0x8cb9_2ba7_2f3d_8dd7)
            ^ (b[1] as u64).wrapping_mul(0x1656_67b1_9e37_79f9)
            ^ (k as u64) << 56));
    (h % 2049) as i64 - 1024
}

impl Line {
    /// The line from `a` to `b` (cell centres, in map blocks; `b` may be a copy across the
    /// east-west wrap of `width` blocks). Its inner corners move sideways by up to `push` blocks.
    /// `push` 0, or `a` equal to `b`, gives the straight line.
    pub(crate) fn new(seed: u64, width: i64, a: [i64; 2], b: [i64; 2], push: i64) -> Line {
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let len = (ex * ex + ey * ey).isqrt();
        let mut pts = [a; PIECES + 1];
        pts[PIECES] = b;
        for (k, pt) in pts.iter_mut().enumerate().take(PIECES).skip(1) {
            let (x, y) = (
                a[0] + ex * k as i64 / PIECES as i64,
                a[1] + ey * k as i64 / PIECES as i64,
            );
            // Sideways is the normal (-ey, ex); a bend of 1024 moves the corner `push` blocks.
            let (ox, oy) = if len > 0 && push > 0 {
                let r = bend(seed, width, a, b, k);
                (-ey * r * push / (len * 1024), ex * r * push / (len * 1024))
            } else {
                (0, 0)
            };
            *pt = [x + ox, y + oy];
        }
        let mut arc = [0; PIECES + 1];
        for k in 0..PIECES {
            let (dx, dy) = (pts[k + 1][0] - pts[k][0], pts[k + 1][1] - pts[k][1]);
            arc[k + 1] = arc[k] + (dx * dx + dy * dy).isqrt();
        }
        Line { pts, arc }
    }

    /// The nearest point of the line to `(u, v)`, with the piece it is on and its share of the
    /// line. Ties between pieces go to the upstream one. The share is taken from each piece's
    /// rounded length, so it rises exactly from one piece to the next.
    pub(crate) fn nearest(&self, u: i64, v: i64) -> Near {
        let total = self.arc[PIECES];
        let mut best: Option<(i64, Near)> = None;
        for k in 0..PIECES {
            let (p, q) = (self.pts[k], self.pts[k + 1]);
            let (ex, ey) = (q[0] - p[0], q[1] - p[1]);
            let len2 = ex * ex + ey * ey;
            // where the column projects on the piece, 0..=1024 along it
            let t = (((u - p[0]) * ex + (v - p[1]) * ey) * 1024)
                .checked_div(len2)
                .unwrap_or(0)
                .clamp(0, 1024);
            let (qx, qy) = (p[0] + ex * t / 1024, p[1] + ey * t / 1024);
            let d2 = (u - qx) * (u - qx) + (v - qy) * (v - qy);
            if best.is_some_and(|(b, _)| d2 >= b) {
                continue;
            }
            let along = self.arc[k] + (self.arc[k + 1] - self.arc[k]) * t / 1024;
            let share = if total > 0 { along * 1024 / total } else { 0 };
            best = Some((
                d2,
                Near {
                    d: d2.isqrt(),
                    piece: k,
                    share,
                },
            ));
        }
        best.map_or(
            Near {
                d: 0,
                piece: 0,
                share: 0,
            },
            |(_, n)| n,
        )
    }

    /// The downstream direction of a piece, rounded per axis: an axis is `±1` when its share of
    /// the piece's length is at least a half (`4·d² >= len²`), else 0. So an axis-aligned piece
    /// gives one non-zero axis and a diagonal gives two.
    pub(crate) fn flow(&self, piece: usize) -> [i8; 2] {
        let (p, q) = (self.pts[piece], self.pts[piece + 1]);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let len2 = dx * dx + dy * dy;
        let axis = |d: i64| {
            if 4 * d * d >= len2 {
                d.signum() as i8
            } else {
                0
            }
        };
        [axis(dx), axis(dy)]
    }
}

/// The river's surface at `share` (0..=1024 of the line's length, from upstream): the two cell
/// heights blended by a smoothstep, two blocks down, and never under `sea`. The upstream height
/// must be the higher, and then the surface never rises downstream (the blend and the clamp are
/// both non-increasing).
pub(crate) fn surface(upstream: i64, downstream: i64, share: i64, sea: i64) -> i64 {
    let t = share.clamp(0, 1024);
    (upstream + (downstream - upstream) * ease(t) / 1024 - 2).max(sea)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u64 = 7;
    const WIDTH: i64 = 204_800;
    const CELL: i64 = 1024;

    #[test]
    fn pieces_start_and_end_at_cell_centres() {
        let (a, b) = ([512, 512], [512 + CELL, 512 + 2 * CELL]);
        let line = Line::new(SEED, WIDTH, a, b, push(CELL, 1024, 1000));
        assert_eq!(line.pts[0], a);
        assert_eq!(line.pts[PIECES], b);
        // each inner corner is within the push of its straight-line place
        for k in 1..PIECES {
            let k = k as i64;
            let base = [a[0] + (b[0] - a[0]) * k / 4, a[1] + (b[1] - a[1]) * k / 4];
            let p = line.pts[k as usize];
            let off = (p[0] - base[0]).abs().max((p[1] - base[1]).abs());
            assert!(
                off <= push(CELL, 1024, 1000) + 1,
                "corner {k} is {off} blocks off"
            );
        }
        // with the push at 0 the line is straight, and it is the same line from every copy
        let straight = Line::new(SEED, WIDTH, a, b, 0);
        assert_eq!(
            straight.pts[2],
            [a[0] + (b[0] - a[0]) / 2, a[1] + (b[1] - a[1]) / 2]
        );
    }

    #[test]
    fn line_is_the_same_from_every_wrap_copy() {
        let (a, b) = ([512, 512], [512 + CELL, 1536]);
        let here = Line::new(SEED, WIDTH, a, b, 64);
        let copy = Line::new(SEED, WIDTH, [a[0] + WIDTH, a[1]], [b[0] + WIDTH, b[1]], 64);
        for k in 0..=PIECES {
            assert_eq!(copy.pts[k][0], here.pts[k][0] + WIDTH);
            assert_eq!(copy.pts[k][1], here.pts[k][1]);
        }
    }

    #[test]
    fn surface_never_rises_along_a_line() {
        // the surface as a function of the share: never rising, for a few heights and sea levels
        for (hi, lo, sea) in [
            (900, 700, 600),
            (900, 899, 0),
            (2000, -40, 500),
            (700, 699, 690),
        ] {
            let mut prev = surface(hi, lo, 0, sea);
            for share in 1..=1024 {
                let s = surface(hi, lo, share, sea);
                assert!(s <= prev, "rose from {prev} to {s} at share {share}");
                assert!(s >= sea, "under sea level at share {share}");
                prev = s;
            }
        }
        // and along a meandering line: the share rises with the distance walked, and so the
        // surface falls
        let line = Line::new(
            SEED,
            WIDTH,
            [512, 512],
            [512 + CELL, 512 + CELL],
            push(CELL, 1024, 1000),
        );
        let (hi, lo, sea) = (900, 700, 600);
        let mut prev = (0, i64::MAX);
        for k in 0..PIECES {
            let (p, q) = (line.pts[k], line.pts[k + 1]);
            for s in 0..=64 {
                let (x, y) = (p[0] + (q[0] - p[0]) * s / 64, p[1] + (q[1] - p[1]) * s / 64);
                let n = line.nearest(x, y);
                let surf = surface(hi, lo, n.share, sea);
                assert!(
                    n.share >= prev.0,
                    "share fell from {} to {} at {x},{y}",
                    prev.0,
                    n.share
                );
                assert!(
                    surf <= prev.1,
                    "surface rose from {} to {surf} at {x},{y}",
                    prev.1
                );
                prev = (n.share, surf);
            }
        }
    }

    #[test]
    fn flow_rounds_per_axis() {
        // straight lines (push 0) so the pieces are exactly the line
        let east = Line::new(SEED, WIDTH, [0, 0], [CELL, 0], 0);
        for k in 0..PIECES {
            assert_eq!(east.flow(k), [1, 0]);
        }
        let west = Line::new(SEED, WIDTH, [CELL, 0], [0, 0], 0);
        assert_eq!(west.flow(0), [-1, 0]);
        let diag = Line::new(SEED, WIDTH, [0, 0], [CELL, CELL], 0);
        assert_eq!(diag.flow(0), [1, 1]);
        // a shallow diagonal: 3 to 1 is nearer to the x axis than to 45 degrees
        let shallow = Line::new(SEED, WIDTH, [0, 0], [3 * CELL, CELL], 0);
        assert_eq!(shallow.flow(0), [1, 0]);
    }

    #[test]
    fn meander_stays_inside_the_nine_cells() {
        // every line between two neighbouring centres, in every direction, from cells in and
        // across the wrap: all corners stay within the 3 x 3 cells around the upstream cell
        let p = push(CELL, 1024, 1000);
        assert_eq!(p, CELL / 16);
        assert_eq!(push(CELL, 0, 1000), 0);
        assert_eq!(push(CELL, 1024, 0), 0);
        for (cx, cy) in [(0i64, 0i64), (5, 7), (WIDTH / CELL - 1, 3)] {
            let a = [cx * CELL + CELL / 2, cy * CELL + CELL / 2];
            for (dx, dy) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
            ] {
                let b = [a[0] + dx * CELL, a[1] + dy * CELL];
                let line = Line::new(SEED, WIDTH, a, b, p);
                for pt in line.pts {
                    assert!(
                        ((cx - 1) * CELL..(cx + 2) * CELL).contains(&pt[0]),
                        "x {} outside the nine cells of {cx},{cy}",
                        pt[0]
                    );
                    assert!(
                        ((cy - 1) * CELL..(cy + 2) * CELL).contains(&pt[1]),
                        "y {} outside the nine cells of {cx},{cy}",
                        pt[1]
                    );
                }
            }
        }
    }
}
