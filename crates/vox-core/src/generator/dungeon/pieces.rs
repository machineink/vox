//! Corridor pieces from templates (`docs/design/world-generators.md`, "Dungeon corridor pieces"): a
//! pool `<pool>_corridor` holds short lengths of corridor, and a straight run of a plan's corridor
//! is dressed with them. The plan is not touched, so its solvability and every marker stay as they
//! were; a piece is laid only where none of its blocks falls in any air the plan carved, and a
//! dungeon with no such pool, or none that fits the contract, is exactly what it was.
//!
//! The contract of a piece: 5 blocks wide (x), 5 or more high (y), `PIECE_MIN` to `PIECE_MAX` long
//! (z); the corridor's axis is its middle column (x = 2) and its floor is layer 0, the block the
//! walker stands on; the core `x` 1 to 3, `y` 1 to 4 is air all along. Walls, ceiling, floor and
//! hung lanterns are what a piece carries.

use super::plan::{AirBox, Plan};
use crate::generator::template::{Placement, Template, Transform};
use crate::terrain::mix;
use std::sync::Arc;

pub const PIECE_WIDTH: i32 = 5;
pub const PIECE_MIN: i32 = 2;
pub const PIECE_MAX: i32 = 8;

/// Cells of a run's two ends left bare: a turn's air is beside them, and the shell is two wide.
const MARGIN: usize = 2;

/// Whether `t` keeps to the piece contract.
pub fn fits(t: &Template) -> bool {
    let [w, h, n] = t.spec.size;
    w == PIECE_WIDTH
        && h >= 5
        && (PIECE_MIN..=PIECE_MAX).contains(&n)
        && t.cells()
            .iter()
            .all(|(c, _)| !((1..=3).contains(&c[0]) && (1..=4).contains(&c[1])))
}

/// The pieces for `plan` from `pool`'s templates (those that [`fits`]), in a fixed order.
pub fn pieces(plan: &Plan, pool: &[Arc<Template>], seed: u64) -> Vec<Placement> {
    let pool: Vec<&Arc<Template>> = pool.iter().filter(|t| fits(t)).collect();
    if pool.is_empty() {
        return Vec::new();
    }
    let air = plan.air();
    let mut out: Vec<Placement> = Vec::new();
    for (ci, c) in plan.corridors.iter().enumerate() {
        let m = c.path.len();
        let mut i = 0;
        while i + 1 < m {
            // the run from i: same direction and level
            let d = [
                c.path[i + 1][0] - c.path[i][0],
                c.path[i + 1][1] - c.path[i][1],
            ];
            let mut j = i + 1;
            while j + 1 < m
                && [
                    c.path[j + 1][0] - c.path[j][0],
                    c.path[j + 1][1] - c.path[j][1],
                ] == d
                && c.ys[j + 1] == c.ys[i]
            {
                j += 1;
            }
            let straight = c.ys[j] == c.ys[i] && (d[0].abs() + d[1].abs()) == 1;
            if straight && j - i + 1 > 2 * MARGIN {
                lay(plan, &air, &pool, (ci, i, j), seed, &mut out);
            }
            i = j.max(i + 1);
        }
    }
    out
}

fn lay(
    plan: &Plan,
    air: &[AirBox],
    pool: &[&Arc<Template>],
    (ci, i, j): (usize, usize, usize),
    seed: u64,
    out: &mut Vec<Placement>,
) {
    let c = &plan.corridors[ci];
    let (a, b) = (c.path[i + MARGIN], c.path[j - MARGIN]);
    let y = c.ys[i];
    let along_x = a[1] == b[1];
    let (lo, hi) = if along_x {
        (a[0].min(b[0]), a[0].max(b[0]))
    } else {
        (a[1].min(b[1]), a[1].max(b[1]))
    };
    // the run's cells lo..=hi are dressed from the start, piece after piece
    let mut at = lo;
    let mut k = 0u64;
    while at <= hi {
        let t = pool[(mix(seed ^ (ci as u64) << 32 ^ at as u64 ^ k) % pool.len() as u64) as usize];
        k += 1;
        let n = t.spec.size[2];
        if at + n - 1 > hi {
            // a shorter piece may still end the run
            match pool
                .iter()
                .filter(|p| p.spec.size[2] <= hi - at + 1)
                .max_by_key(|p| p.spec.size[2])
            {
                Some(p) => {
                    place(
                        air,
                        p,
                        (along_x, at, if along_x { a[1] } else { a[0] }, y),
                        out,
                    );
                    at += p.spec.size[2];
                }
                None => break,
            }
            continue;
        }
        place(
            air,
            t,
            (along_x, at, if along_x { a[1] } else { a[0] }, y),
            out,
        );
        at += n;
    }
}

fn place(
    air: &[AirBox],
    t: &Arc<Template>,
    (along_x, at, cross, y): (bool, i32, i32, i32),
    out: &mut Vec<Placement>,
) {
    let (tf, low) = if along_x {
        (
            Transform {
                turns: 1,
                mirror: false,
            },
            [i64::from(at), i64::from(y) - 1, i64::from(cross) - 2],
        )
    } else {
        (
            Transform {
                turns: 0,
                mirror: false,
            },
            [i64::from(cross) - 2, i64::from(y) - 1, i64::from(at)],
        )
    };
    let p = Placement {
        template: t.clone(),
        at: low,
        transform: tf,
        swaps: Vec::new(),
    };
    // none of the piece's blocks may land in air the plan carved
    let clear = t.cells().iter().all(|(cell, _)| {
        let w = p.world_cell(*cell);
        !air.iter()
            .any(|b| (0..3).all(|k| w[k] >= i64::from(b.min[k]) && w[k] < i64::from(b.max[k])))
    });
    if clear {
        out.push(p);
    }
}
