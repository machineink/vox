use super::*;
use crate::planet::Params;
use crate::terrain::mix;

fn planet() -> Planet {
    Planet::new(7, [200, 200], Params::default()).unwrap()
}

/// A hash of every field of every column in `columns`, in order.
fn fold(columns: impl Iterator<Item = (i32, i32)>, p: &Planet) -> u64 {
    columns.fold(0u64, |h, (x, z)| {
        let c = p.column(x, z);
        [
            i64::from(c.height),
            i64::from(c.water),
            i64::from(c.biome),
            i64::from(c.river),
            i64::from(c.ice),
        ]
        .iter()
        .fold(h, |h, &f| mix(h.rotate_left(7) ^ f as u64))
    })
}

#[test]
fn wrap_is_exact() {
    let p = planet();
    let w = p.width() as i32;
    for x in (-600..w - 600).step_by(3001) {
        for z in (-600..p.height() as i32).step_by(2003) {
            let here = p.column(x, z);
            assert_eq!(p.column(x + w, z), here, "x {x} z {z}");
            assert_eq!(p.column(x - w, z), here, "x {x} z {z}");
        }
    }
}

#[test]
fn tile_edges_wrap_by_a_whole_map_and_step_gently() {
    let p = planet();
    let w = p.width() as i32;
    for i in [0, 1, 99, 198, 199] {
        for j in [0, 50, 199] {
            for lx in (-512..512).step_by(61) {
                for lz in (-512..512).step_by(127) {
                    let (x, z) = (i * TILE + lx, j * TILE + lz);
                    let here = p.column(x, z);
                    // the same map column reached through the tile one map away
                    assert_eq!(p.column(x + w, z), here, "tile {i},{j} lx {lx} lz {lz}");
                }
            }
        }
    }
    // the two columns either side of a tile edge are map neighbours, and differ little
    for i in [0, 100, 199] {
        for z in [-512, 0, 300] {
            let mut prev = p.column(i * TILE - 512, z).height;
            for lx in -511..512 {
                let next = p.column(i * TILE + lx, z).height;
                assert!(
                    (next - prev).abs() <= 16,
                    "step {} at tile {i} lx {lx} z {z}",
                    next - prev
                );
                prev = next;
            }
        }
    }
}

#[test]
fn heights_stay_in_range() {
    let p = planet();
    let (w, h) = (p.width(), p.height());
    let sea = i64::from(SEA);
    let lo = sea - i64::from(p.params.ocean_m) * 4 - 16;
    let hi = sea + (i64::from(p.params.mountain_m) + i64::from(p.params.continent_m)) * 4 + 64;
    for a in 0..64 {
        for b in 0..64 {
            let x = (a * w / 64 - 512) as i32;
            let z = (b * h / 64 - 512) as i32;
            let c = p.column(x, z);
            assert!(
                i64::from(c.height) >= lo && i64::from(c.height) <= hi,
                "{c:?} at {x},{z}"
            );
            assert!(c.water >= c.height, "{c:?} at {x},{z}");
        }
    }
}

#[test]
fn rivers_have_water_above_their_bed() {
    // Lakes off: a lake cell is a lake whatever river crosses it (pgn.9), and lakes have
    // their own tests in `map`; these tests are the river's own.
    let p = Planet::new(
        7,
        [200, 200],
        Params {
            lake_permille: 0,
            ..Params::default()
        },
    )
    .unwrap();
    let c = p.cell as i64;
    let mut rivers = 0;
    for cy in 0..p.grid[1] {
        for cx in 0..p.grid[0] {
            // edge rows have no downstream, so no line of their own
            if !p.is_river(cx, cy) || p.downstream(cx, cy).is_none() {
                continue;
            }
            // a cell's centre lies on its own line, so it is always in the channel
            let x = (cx as i64 * c + c / 2 - 512) as i32;
            let z = (cy as i64 * c + c / 2 - 512) as i32;
            let col = p.column(x, z);
            assert!(col.river, "river cell {cx},{cy}: {col:?}");
            assert!(col.water > col.height, "river cell {cx},{cy}: {col:?}");
            rivers += 1;
        }
    }
    assert!(rivers > 0, "no river cell on the 200x200 test planet");
    println!("river cells on the test planet: {rivers}");
}

#[test]
fn river_banks_sit_in_the_ground() {
    // lakes off: a lake cell is a lake whatever river crosses it, so the bank checks are
    // about rivers only
    let p = Planet::new(
        7,
        [200, 200],
        Params {
            lake_permille: 0,
            ..Params::default()
        },
    )
    .unwrap();
    banks_hold(&p);
}

#[test]
fn river_banks_sit_in_the_ground_with_meanders() {
    banks_hold(
        &Planet::new(
            7,
            [200, 200],
            Params {
                landform_permille: 1000,
                lake_permille: 0,
                ..Params::default()
            },
        )
        .unwrap(),
    );
}

/// The bank checks on a river window of `p` (see the test above).
fn banks_hold(p: &Planet) {
    let c = i64::from(p.cell);
    // the first river cell well above the sea, so its window holds no shore
    let (cx, cy) = (0..p.grid[1])
        .flat_map(|cy| (0..p.grid[0]).map(move |cx| (cx, cy)))
        .find(|&(cx, cy)| {
            p.is_river(cx, cy)
                && p.downstream(cx, cy).is_some()
                && p.height_at_cell(cx, cy) > SEA + 100
        })
        .expect("a river cell away from the sea on the test planet");
    // a 400 by 400 block window centred on that cell's centre, with a ring of one column
    // around it so every column in the window has its four neighbours
    let mx = (cx as i64 * c + c / 2 - 512) as i32;
    let mz = (cy as i64 * c + c / 2 - 512) as i32;
    const N: i32 = 402;
    let (x0, z0) = (mx - 201, mz - 201);
    let cols: Vec<Column> = (0..N * N)
        .map(|k| p.column(x0 + k % N, z0 + k / N))
        .collect();
    let at = |i: i32, j: i32| cols[(j * N + i) as usize];

    // a river column's water stays on the ground: each neighbour is a river, a sea column,
    // or ground at most a block under the water
    let mut rivers = 0;
    for j in 1..N - 1 {
        for i in 1..N - 1 {
            let col = at(i, j);
            if !(col.river && col.water > col.height) {
                continue;
            }
            rivers += 1;
            for (di, dj) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let nb = at(i + di, j + dj);
                assert!(
                    nb.river || nb.height < SEA || nb.height >= col.water - 1,
                    "river column at {},{} with water {} next to {nb:?}",
                    x0 + i,
                    z0 + j,
                    col.water
                );
            }
        }
    }
    assert!(rivers > 0, "no river column in the window at {mx},{mz}");

    // no cliffs: the largest height step between neighbours in the window
    let mut worst = 0;
    for j in 0..N {
        for i in 0..N {
            if i + 1 < N {
                worst = worst.max((at(i + 1, j).height - at(i, j).height).abs());
            }
            if j + 1 < N {
                worst = worst.max((at(i, j + 1).height - at(i, j).height).abs());
            }
        }
    }
    println!("river window at {mx},{mz}: {rivers} river columns, largest step {worst} blocks");
    assert!(worst <= 12, "a step of {worst} blocks (3 m) at {mx},{mz}");
}

/// A river cell well above the sea on `p`, with a downstream cell: the first in row order.
fn river_cell_away_from_sea(p: &Planet) -> (usize, usize) {
    (0..p.grid[1])
        .flat_map(|cy| (0..p.grid[0]).map(move |cx| (cx, cy)))
        .find(|&(cx, cy)| {
            p.is_river(cx, cy)
                && p.downstream(cx, cy).is_some()
                && p.height_at_cell(cx, cy) > SEA + 100
        })
        .expect("a river cell away from the sea")
}

#[test]
fn meander_zero_equals_version_2() {
    // With both new switches at 0 the rivers and lakes are version 2's. The hash of a 402 by
    // 402 window over a river is pinned from version 2's output, before the meander existed.
    let p = Planet::new(
        7,
        [200, 200],
        Params {
            landform_permille: 0,
            lake_permille: 0,
            ..Params::default()
        },
    )
    .unwrap();
    let c = i64::from(p.cell);
    let (cx, cy) = river_cell_away_from_sea(&p);
    let mx = (cx as i64 * c + c / 2 - 512) as i32;
    let mz = (cy as i64 * c + c / 2 - 512) as i32;
    const N: i32 = 402;
    let (x0, z0) = (mx - 201, mz - 201);
    let got = fold((0..N * N).map(|k| (x0 + k % N, z0 + k / N)), &p);
    println!("river window hash at {mx},{mz}: {got:#x}");
    // Pinned from version 2's output before the meander and the lakes (`river window hash`).
    assert_eq!(got, 0x7f64_c9e4_fe99_993b);
}

#[test]
fn river_surface_never_rises_downstream() {
    // Every river line that starts in a 40 by 40 cell window. Its water is sampled at each
    // column within 4 blocks of the line, nearest to it, with a river in the channel; sorted by
    // the share along the line, the water never rises.
    let p = Planet::new(
        7,
        [200, 200],
        Params {
            landform_permille: 1000,
            lake_permille: 0,
            ..Params::default()
        },
    )
    .unwrap();
    let c = i64::from(p.cell);
    let (w, sea) = (p.width(), i64::from(SEA));
    // The line of river cell `(cx, cy)` as the generator draws it at full bend: its ends and
    // the line itself. None for a cell with no line of its own.
    let line_of = |cx: usize, cy: usize| -> Option<(Line, [i64; 2], [i64; 2], i64)> {
        if !p.is_river(cx, cy) || p.lake_level(cx, cy).is_some() {
            return None;
        }
        let (dx, dy) = p.downstream(cx, cy)?;
        let a = [cx as i64 * c + c / 2, cy as i64 * c + c / 2];
        let b = [dx as i64 * c + c / 2, dy as i64 * c + c / 2];
        let width = (8 + 2 * i64::from(p.flow(cx, cy)).isqrt()).clamp(8, 64);
        let line = Line::new(p.seed, w, a, b, river::push(c, 1024, 1000));
        Some((line, a, b, width))
    };
    let (mut lines, mut samples) = (0, 0);
    for cy in 60..100 {
        for cx in 60..100 {
            let Some((line, a, b, width)) = line_of(cx, cy) else {
                continue;
            };
            lines += 1;
            let mut on_line: Vec<(i64, i64)> = Vec::new();
            let (lo, hi) = (
                [a[0].min(b[0]) - width * 4, a[1].min(b[1]) - width * 4],
                [a[0].max(b[0]) + width * 4, a[1].max(b[1]) + width * 4],
            );
            for v in (lo[1]..hi[1]).step_by(4) {
                for u in (lo[0]..hi[0]).step_by(4) {
                    let near = line.nearest(u, v);
                    if near.d > 4 {
                        continue;
                    }
                    // Only where this line is the strict nearest of the lines around it: at a
                    // junction the column takes another line's surface, which is not this one's.
                    let rival = (cy.max(2) - 2..=cy + 2)
                        .flat_map(|ry| (cx.max(2) - 2..=cx + 2).map(move |rx| (rx, ry)))
                        .filter(|&(rx, ry)| (rx, ry) != (cx, cy))
                        .any(|(rx, ry)| {
                            line_of(rx, ry)
                                .is_some_and(|(other, ..)| other.nearest(u, v).d <= near.d)
                        });
                    if rival {
                        continue;
                    }
                    let col = p.column((u - 512) as i32, (v - 512) as i32);
                    if col.river {
                        on_line.push((near.share, i64::from(col.water)));
                    }
                }
            }
            on_line.sort_unstable();
            samples += on_line.len();
            for pair in on_line.windows(2) {
                assert!(
                    pair[1].1 <= pair[0].1,
                    "line from {a:?} to {b:?}: water {} at share {} then {} at {}",
                    pair[0].1,
                    pair[0].0,
                    pair[1].1,
                    pair[1].0
                );
            }
            assert!(on_line.iter().all(|&(_, wat)| wat >= sea));
        }
    }
    println!("river lines {lines}, samples {samples}");
    assert!(lines > 0 && samples > 0, "no river line in the window");
}

#[test]
fn river_columns_agree_across_tile_edges() {
    // Every cell edge is a tile edge: a river crossing it has one column either side. Where
    // both are in the channel their water and ground move little, the same bound as the
    // tile-edge step test above.
    let p = Planet::new(
        7,
        [200, 200],
        Params {
            landform_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    let c = i64::from(p.cell);
    let mut crossings = 0;
    for cy in 60..100 {
        for cx in 60..100 {
            if !p.is_river(cx, cy) {
                continue;
            }
            let edge = cx as i64 * c;
            for v in (cy as i64 * c..(cy as i64 + 1) * c).step_by(8) {
                let (x, z) = ((edge - 512) as i32, (v - 512) as i32);
                let (left, right) = (p.column(x - 1, z), p.column(x, z));
                if left.river && right.river {
                    crossings += 1;
                    assert!(
                        (left.water - right.water).abs() <= 16
                            && (left.height - right.height).abs() <= 16,
                        "river across the tile edge at {x},{z}: {left:?} then {right:?}"
                    );
                }
            }
        }
    }
    println!("river crossings of tile edges: {crossings}");
    assert!(crossings > 0, "no river crosses a tile edge in the window");
}

#[test]
fn a_lake_column_is_flat_water_over_lower_ground() {
    let p = Planet::new(
        7,
        [200, 200],
        Params {
            landform_permille: 1000,
            lake_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    let c = i64::from(p.cell);
    // a lake's pour cell: its filled height is the lake's level, and its bed lies under it
    let (cx, cy) = (0..p.grid[1])
        .flat_map(|cy| (0..p.grid[0]).map(move |cx| (cx, cy)))
        .find(|&(cx, cy)| p.lake_level(cx, cy) == Some(p.height_at_cell(cx, cy)))
        .expect("a lake's pour cell on the test planet");
    let level = i64::from(p.lake_level(cx, cy).unwrap());
    let centre = p.column(
        (cx as i64 * c + c / 2 - 512) as i32,
        (cy as i64 * c + c / 2 - 512) as i32,
    );
    assert!(!centre.river, "{centre:?}");
    assert!(
        i64::from(centre.height) < level,
        "{centre:?} under level {level}"
    );
    assert_eq!(i64::from(centre.water), level, "{centre:?}");
    // across the cell: wherever there is water it is the lake's level, over lower ground
    let mut wet = 0;
    for v in (cy as i64 * c..(cy as i64 + 1) * c).step_by(16) {
        for u in (cx as i64 * c..(cx as i64 + 1) * c).step_by(16) {
            let col = p.column((u - 512) as i32, (v - 512) as i32);
            if col.water > col.height {
                wet += 1;
                assert_eq!(i64::from(col.water), level, "{col:?} at {u},{v}");
                assert!(!col.river, "{col:?} at {u},{v}");
            }
        }
    }
    println!("lake cell {cx},{cy}: level {level}, wet columns {wet}");
    assert!(wet > 0);
}

/// The flow of a river line from cell `from` to `to` in blocks, as `Line::flow` rounds it: an
/// axis is -1, 0 or 1, and an axis of at least half the length's share is non-zero.
fn expected_flow(p: &Planet, from: (usize, usize), to: (usize, usize)) -> [i8; 2] {
    let c = i64::from(p.cell);
    let g = p.grid[0] as i64;
    // the downstream cell may lie across the east-west wrap: take the nearer copy
    let dx = (to.0 as i64 - from.0 as i64).rem_euclid(g);
    let dx = (if dx > g / 2 { dx - g } else { dx }) * c;
    let dy = (to.1 as i64 - from.1 as i64) * c;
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

#[test]
fn water_at_sea_is_sea() {
    let p = planet();
    let mut sea = 0;
    for z in (0..p.height() as i32).step_by(509) {
        for x in (0..p.width() as i32).step_by(1021) {
            let col = p.column(x, z);
            if col.height < SEA && !col.river {
                sea += 1;
                let w = p.water_at(x, z);
                assert_eq!(
                    w,
                    Some(WaterCol {
                        level: SEA,
                        kind: WaterKind::Sea,
                        flow: [0, 0],
                    }),
                    "{col:?} at {x},{z}"
                );
            }
        }
    }
    assert!(sea > 0, "no sea column sampled");
}

#[test]
fn water_at_river_flows_downstream() {
    // With no bend (landform 0) a river's flow is its straight line's, rounded per axis. With
    // the bends (landform 1000) it is the nearest piece's, which still points downstream.
    for landform in [0, 1000] {
        let p = Planet::new(
            7,
            [200, 200],
            Params {
                landform_permille: landform,
                ..Params::default()
            },
        )
        .unwrap();
        let c = i64::from(p.cell);
        let mut rivers = 0;
        for cy in 0..p.grid[1] {
            for cx in 0..p.grid[0] {
                // edge rows have no downstream, and a lake cell's water is a lake
                let Some(to) = p.downstream(cx, cy) else {
                    continue;
                };
                if !p.is_river(cx, cy) || p.lake_level(cx, cy).is_some() {
                    continue;
                }
                // the cell's centre is on its own line, which is the nearest one
                let x = (cx as i64 * c + c / 2 - 512) as i32;
                let z = (cy as i64 * c + c / 2 - 512) as i32;
                let w = p
                    .water_at(x, z)
                    .unwrap_or_else(|| panic!("no water at river cell {cx},{cy}"));
                assert_eq!(w.kind, WaterKind::River, "cell {cx},{cy}: {w:?}");
                assert_ne!(w.flow, [0, 0], "cell {cx},{cy}");
                let want = expected_flow(&p, (cx, cy), to);
                if landform == 0 {
                    assert_eq!(w.flow, want, "cell {cx},{cy}");
                } else {
                    // a bent piece runs downstream: its flow has a positive dot product with
                    // the straight line from this cell to the next
                    let (dx, dy) = (want[0] as i64, want[1] as i64);
                    let dot =
                        i64::from(w.flow[0]) * dx.signum() + i64::from(w.flow[1]) * dy.signum();
                    assert!(
                        dot > 0,
                        "flow {:?} against {want:?} at cell {cx},{cy}",
                        w.flow
                    );
                }
                rivers += 1;
            }
        }
        assert!(rivers > 0, "no river cell on the test planet");
    }
}

#[test]
fn water_at_lake_is_one_flat_level() {
    let p = Planet::new(
        7,
        [200, 200],
        Params {
            landform_permille: 1000,
            lake_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    let c = i64::from(p.cell);
    let (cx, cy) = (0..p.grid[1])
        .flat_map(|cy| (0..p.grid[0]).map(move |cx| (cx, cy)))
        .find(|&(cx, cy)| p.lake_level(cx, cy) == Some(p.height_at_cell(cx, cy)))
        .expect("a lake's pour cell on the test planet");
    let level = p.lake_level(cx, cy).unwrap();
    let lake = |kind_level| WaterCol {
        level: kind_level,
        kind: WaterKind::Lake,
        flow: [0, 0],
    };
    let centre = p
        .water_at(
            (cx as i64 * c + c / 2 - 512) as i32,
            (cy as i64 * c + c / 2 - 512) as i32,
        )
        .expect("a lake's centre holds water");
    assert_eq!(centre, lake(level));
    let mut wet = 0;
    for v in (cy as i64 * c..(cy as i64 + 1) * c).step_by(16) {
        for u in (cx as i64 * c..(cx as i64 + 1) * c).step_by(16) {
            if let Some(w) = p.water_at((u - 512) as i32, (v - 512) as i32) {
                wet += 1;
                assert_eq!(w, lake(level), "at {u},{v}");
            }
        }
    }
    assert!(wet > 0, "no wet column in the lake cell");
}

#[test]
fn water_at_dry_land_is_none() {
    let p = planet();
    let mut dry = 0;
    for z in (0..p.height() as i32).step_by(509) {
        for x in (0..p.width() as i32).step_by(1021) {
            let col = p.column(x, z);
            let w = p.water_at(x, z);
            assert_eq!(w.is_some(), col.water > col.height, "{col:?} at {x},{z}");
            dry += u32::from(w.is_none());
        }
    }
    assert!(dry > 0, "no dry column sampled");
}

#[test]
fn water_at_level_is_the_column_water() {
    // Every kind on a planet with rivers, lakes and the sea, and a window across a placed
    // shape: `water_at` and `column` agree at each sample.
    let mut p = Planet::new(
        7,
        [200, 200],
        Params {
            landform_permille: 1000,
            lake_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    let c = i64::from(p.cell);
    let mut kinds = [0u32; 3];
    for cy in (0..p.grid[1]).step_by(2) {
        for cx in (0..p.grid[0]).step_by(2) {
            for (fu, fv) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                let u = cx as i64 * c + fu * c / 4;
                let v = cy as i64 * c + fv * c / 4;
                agree_at(&p, (u - 512) as i32, (v - 512) as i32, &mut kinds);
            }
        }
    }
    assert!(kinds[WaterKind::Sea as usize] > 0, "no sea sampled");
    assert!(kinds[WaterKind::River as usize] > 0, "no river sampled");
    println!("water kinds sampled (sea, lake, river): {kinds:?}");

    // a place set into the sea's edge, with its blend: the window round it still agrees
    p.set_places(vec![place(
        [10, 10],
        [0, SEA + 4, 0],
        [-40, -40],
        [40, 40],
        64,
    )])
    .unwrap();
    let (ox, oz) = (10 * TILE, 10 * TILE);
    let mut placed = [0u32; 3];
    for z in (oz - 120..oz + 120).step_by(3) {
        for x in (ox - 120..ox + 120).step_by(3) {
            agree_at(&p, x, z, &mut placed);
        }
    }
}

/// Checks that `water_at` and `column` agree at `(x, z)`, and counts the kind of water there
/// into `kinds` (indexed by `WaterKind as usize`).
fn agree_at(p: &Planet, x: i32, z: i32, kinds: &mut [u32; 3]) {
    let col = p.column(x, z);
    let w = p.water_at(x, z);
    assert_eq!(w.is_some(), col.water > col.height, "{col:?} at {x},{z}");
    if let Some(w) = w {
        assert_eq!(w.level, col.water, "{col:?} at {x},{z}");
        assert_eq!(w.kind == WaterKind::River, col.river, "{col:?} at {x},{z}");
        kinds[w.kind as usize] += 1;
    }
}

#[test]
fn ice_caps_sit_at_the_ends() {
    let p = planet();
    let band = i64::from(p.params.ice_rows) * i64::from(TILE);
    assert!(p.column(0, -512).ice);
    assert!(p.column(0, p.height() as i32 - 513).ice);
    assert!(!p.column(0, (p.height() / 2) as i32).ice);
    let row = band as i32 - 512;
    assert!(p.column(0, row - 1).ice);
    assert!(!p.column(0, row).ice);
}

/// Counts the biomes of columns sampled every `stride` blocks over the whole map.
fn biome_counts(p: &Planet, stride: usize) -> Vec<u32> {
    let mut counts = vec![0u32; biome::table().biomes.len()];
    for z in (-512..p.height() as i32 - 512).step_by(stride) {
        for x in (-512..p.width() as i32 - 512).step_by(stride) {
            counts[usize::from(p.column(x, z).biome)] += 1;
        }
    }
    counts
}

#[test]
#[ignore = "about 30 million columns: cargo test --release -p vox-core every_biome -- --ignored --nocapture"]
fn every_biome_v2_can_choose_appears() {
    let p = planet();
    let counts = biome_counts(&p, 37);
    let t = biome::table();
    for (i, b) in t.biomes.iter().enumerate() {
        println!("{:>12} {}", b.id, counts[i]);
    }
    // space and ash wastes come from the atlas's own rules, not from v2
    for b in &t.biomes {
        if b.id == "space" || b.id == "ash_wastes" {
            continue;
        }
        let id = t.id(&b.id).unwrap();
        assert!(counts[usize::from(id)] > 0, "biome {} never chosen", b.id);
    }
}

#[test]
#[ignore = "timing: cargo test --release -p vox-core column_cost -- --ignored --nocapture"]
fn column_cost() {
    let p = planet();
    let started = std::time::Instant::now();
    let mut sum = 0i64;
    for k in 0..1_000_000i32 {
        let c = p.column(
            k.wrapping_mul(7919) % 200_000 - 512,
            k.wrapping_mul(104_729) % 200_000 - 512,
        );
        sum = sum.wrapping_add(i64::from(c.height));
    }
    println!(
        "1M column() calls took {:?} (checksum {sum})",
        started.elapsed()
    );
}

#[test]
fn column_golden_is_pinned() {
    let p = Planet::new(7, [64, 32], Params::default()).unwrap();
    let (w, h) = (p.width(), p.height());
    let samples = (0..256).flat_map(|b| {
        (0..256).map(move |a| ((a * w / 256 - 512) as i32, (b * h / 256 - 512) as i32))
    });
    let got = fold(samples, &p);
    println!("golden column hash (seed 7, 64x32 tiles, 256x256 samples): {got:#x}");
    // Pins today's output (planet VERSION 3, with the new-feature defaults: landforms,
    // caves, lakes and wildlife on). Changing the ground means raising VERSION and this value
    // together.
    const GOLDEN: u64 = 0xb5be_3a0f_c3c7_ed77;
    assert_eq!(got, GOLDEN);
}

/// A place with floor -1 (so its ground is `at[1] - 1`), blend `blend`, and the given
/// footprint on `tile`, its origin at `at`.
fn place(tile: [i32; 2], at: [i32; 3], lo: [i32; 2], hi: [i32; 2], blend: i32) -> PlaceShape {
    PlaceShape {
        name: "test".into(),
        tile,
        at,
        lo,
        hi,
        floor: -1,
        blend,
        biome: "meadow".into(),
    }
}

#[test]
fn a_place_flattens_its_footprint_and_eases_out() {
    let mut p = planet();
    let (cx, cz) = (10 * TILE, 10 * TILE);
    let h0 = p.natural_column(cx, cz).height;
    // the floor is at.y + floor, which is h0
    p.set_places(vec![place(
        [10, 10],
        [0, h0 + 1, 0],
        [-50, -40],
        [50, 40],
        64,
    )])
    .unwrap();
    let meadow = biome::table().id("meadow").unwrap();
    for x in cx - 50..cx + 50 {
        for z in cz - 40..cz + 40 {
            let c = p.column(x, z);
            assert_eq!(c.height, h0, "x {x} z {z}");
            assert_eq!(c.water, h0, "x {x} z {z}");
            assert!(!c.river && !c.ice, "x {x} z {z}");
            assert_eq!(c.biome, meadow, "x {x} z {z}");
        }
    }
    // one block outside the footprint, the ground is within two blocks of the floor
    for (x, z) in [(cx + 50, cz), (cx - 51, cz), (cx, cz + 40), (cx, cz - 41)] {
        let c = p.column(x, z);
        assert!((c.height - h0).abs() <= 2, "{c:?} at {x},{z}");
    }
    // 64 blocks out (the blend), the ground is the generated ground again
    for (x, z) in [(cx + 49 + 64, cz), (cx - 50 - 64, cz), (cx, cz + 39 + 64)] {
        assert_eq!(p.column(x, z), p.natural_column(x, z), "at {x},{z}");
    }
    assert_eq!(
        p.column(cx + 500, cz + 300),
        p.natural_column(cx + 500, cz + 300)
    );
}

#[test]
fn a_place_across_the_wrap_is_flat_on_both_sides() {
    let mut p = planet();
    let w = p.width() as i32;
    // on tile [0, 10], origin at map x -512: the footprint (x -562 to -463) straddles the wrap
    let cz = 10 * TILE;
    let h0 = p.natural_column(-512, cz).height;
    p.set_places(vec![place(
        [0, 10],
        [-512, h0 + 1, 0],
        [-50, -40],
        [50, 40],
        64,
    )])
    .unwrap();
    for x in -562..-462 {
        for z in cz - 40..cz + 40 {
            let c = p.column(x, z);
            assert_eq!(c.height, h0, "x {x} z {z}");
            assert_eq!(c.water, h0, "x {x} z {z}");
            // the same column reached through the wrap
            assert_eq!(p.column(x + w, z), c, "x {x} z {z}");
        }
    }
    for x in [-462, -563] {
        let c = p.column(x, cz);
        assert!((c.height - h0).abs() <= 2, "{c:?} at {x}");
    }
    for x in [-399, -626] {
        assert_eq!(p.column(x, cz), p.natural_column(x, cz), "at {x}");
    }
}

#[test]
fn set_places_refuses_what_it_cannot_shape() {
    let mut p = planet();
    let ok = place([10, 10], [0, 0, 0], [-50, -40], [50, 40], 64);
    let mut refused = |bad: Vec<PlaceShape>| {
        assert!(p.set_places(bad).is_err());
        assert!(p.places().is_empty());
    };
    refused(vec![ok.clone(); 65]);
    refused(vec![place([10, 10], [0, 0, 0], [-50, -40], [50, 40], 1025)]);
    refused(vec![place([10, 10], [0, 0, 0], [-50, -40], [50, 40], -1)]);
    refused(vec![place(
        [10, 10],
        [0, 0, 0],
        [-2049, -40],
        [2048, 40],
        64,
    )]);
    refused(vec![place(
        [10, 10],
        [0, 0, 0],
        [-50, -2049],
        [50, 2048],
        64,
    )]);
    refused(vec![place([10, 10], [0, 0, 0], [50, -40], [50, 40], 64)]);
    refused(vec![place([10, 10], [0, 0, 0], [-50, 40], [50, 40], 64)]);
    refused(vec![PlaceShape {
        biome: "no_such_biome".into(),
        ..ok.clone()
    }]);
    refused(vec![place([200, 0], [0, 0, 0], [-50, -40], [50, 40], 64)]);
    refused(vec![place([-1, 0], [0, 0, 0], [-50, -40], [50, 40], 64)]);
    refused(vec![place([0, 200], [0, 0, 0], [-50, -40], [50, 40], 64)]);
    // the widest footprint (4096 a side) and the widest blend are allowed
    p.set_places(vec![place(
        [10, 10],
        [0, 0, 0],
        [-2048, -2048],
        [2048, 2048],
        1024,
    )])
    .unwrap();
    assert_eq!(p.places().len(), 1);
}
