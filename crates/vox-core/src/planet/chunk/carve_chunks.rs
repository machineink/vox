//! The tests of `chunk.rs`'s caves (`docs/design/procgen.md`, section 2): the carved chunks across
//! faces, the water rule, the far fill and the cave switch at 0 (moved out of line with `tests.rs`).

use super::*;
use crate::planet::Params;
use crate::planet::caves::Segment;
use crate::planet::ground::WaterKind;
use crate::world::Bounds;
use std::collections::HashMap;

/// A palette with every block name the biome table uses, plus water and snow, sorted.
fn palette() -> Vec<String> {
    let mut names = vec!["water".to_string(), "snow".to_string()];
    for b in &biome::table().biomes {
        names.extend(b.ground.top.iter().cloned());
        names.push(b.ground.under.clone());
        names.push(b.ground.deep.clone());
    }
    names.sort();
    names.dedup();
    names
}

/// The test planet with caves, and the same planet with the cave switch at 0. Lakes and
/// landforms are on, so both kinds of water and the arches are there.
fn pair() -> (Planet, Planet) {
    let make = |cave_permille| {
        Planet::new(
            7,
            [200, 200],
            Params {
                landform_permille: 1000,
                lake_permille: 1000,
                cave_permille,
                ..Params::default()
            },
        )
        .unwrap()
    };
    (make(300), make(0))
}

/// The map's middle, in block coordinates on tile `[0, 0]`: a chunk corner.
fn centre(p: &Planet) -> (i32, i32) {
    ((p.width() / 2 - 512) as i32, (p.height() / 2 - 512) as i32)
}

/// The world of `planet`'s ground over the chunk-aligned box `lo..hi` (blocks), on tile `[0, 0]`.
fn world_over(planet: &Planet, lo: [i32; 3], hi: [i32; 3]) -> World {
    let mut world = World::new(Bounds { lo, hi }, 1000);
    planet.fill(&mut world, [0, 0], &palette());
    world
}

/// Whether block `g` is carved: solid ground that the cave world leaves as air.
fn carved(ground: &World, caves: &World, g: [i32; 3]) -> bool {
    ground.get(g) != 0 && caves.get(g) == 0
}

/// The spheres a segment is stamped with, in `stamp`'s steps. No culling: the reference.
fn sphere_steps(s: &Segment) -> Vec<([i64; 3], i64)> {
    let a = s.a.map(i64::from);
    let b = s.b.map(i64::from);
    let span = (0..3).map(|i| (b[i] - a[i]).abs()).max().unwrap_or(0);
    let n = ((span + 1) / 2).max(1);
    (0..=n)
        .map(|k| {
            let p = [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k / n);
            let r = i64::from(s.ra) + (i64::from(s.rb) - i64::from(s.ra)) * k / n;
            (p, r)
        })
        .collect()
}

/// The six face neighbours of a block.
const FACES: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Whether block `n` is generated water: above its column's ground, under the column's water
/// top.
fn is_water(p: &Planet, n: [i32; 3]) -> bool {
    p.water_at(n[0], n[2])
        .is_some_and(|w| n[1] > p.column(n[0], n[2]).height && n[1] <= w.level)
}

/// Grid points (block x, z) where the water is of `want`, in cell order, at most `limit`. A
/// point is looked for in each cell that holds such water, on an 8-block grid.
fn water_points(p: &Planet, want: WaterKind, limit: usize) -> Vec<(i32, i32)> {
    let cell = i64::from(p.cell);
    let mut out = Vec::new();
    for cy in 0..p.grid[1] {
        for cx in 0..p.grid[0] {
            let holds = match want {
                WaterKind::River => p.is_river(cx, cy),
                WaterKind::Lake => p.lake_level(cx, cy).is_some(),
                WaterKind::Sea => true,
            };
            if !holds {
                continue;
            }
            let (u0, v0) = (cx as i64 * cell, cy as i64 * cell);
            for v in (v0..v0 + cell).step_by(8) {
                for u in (u0..u0 + cell).step_by(8) {
                    let (x, z) = ((u - 512) as i32, (v - 512) as i32);
                    // a sea point must have dry land within 24 blocks, so it is a coast
                    let coast = want != WaterKind::Sea
                        || [(24, 0), (-24, 0), (0, 24), (0, -24)]
                            .iter()
                            .any(|&(dx, dz)| {
                                let c = p.column(x + dx, z + dz);
                                c.water <= c.height
                            });
                    if coast && p.water_at(x, z).is_some_and(|w| w.kind == want) {
                        out.push((x, z));
                        if out.len() == limit {
                            return out;
                        }
                    }
                }
            }
        }
    }
    out
}

/// A cave crossing a chunk face cuts the same blocks on both sides: the chunks either side of
/// the face agree with the rule applied to the whole row of blocks at once. Four faces are
/// checked, each where carving reaches one side of the face (so a chunk the other side skips
/// shows up). The rule includes each column's floor, `height - CAVE_DEPTH`.
#[test]
fn cave_chunks_agree_across_faces() {
    let (caves_p, ground_p) = pair();
    let (cx, cz) = centre(&caves_p);
    let lo = [cx - 256, -256, cz - 256];
    let hi = [cx + 256, 512, cz + 256];
    let caves = world_over(&caves_p, lo, hi);
    let ground = world_over(&ground_p, lo, hi);
    let mut faces = Vec::new();
    'search: for ay in (lo[1]..hi[1]).step_by(32) {
        for az in (lo[2]..hi[2] - 32).step_by(32) {
            for ax in (lo[0]..hi[0] - 32).step_by(32) {
                let touches = (0..32).any(|ly| {
                    (0..32).any(|lz| {
                        carved(&ground, &caves, [ax + 31, ay + ly, az + lz])
                            || carved(&ground, &caves, [ax + 32, ay + ly, az + lz])
                    })
                });
                if touches {
                    faces.push([ax, ay, az]);
                    if faces.len() == 4 {
                        break 'search;
                    }
                }
            }
        }
    }
    assert!(
        !faces.is_empty(),
        "no cave meets a chunk face in the test window"
    );
    for [ax, ay, az] in faces {
        check_face(&caves_p, &ground, &caves, [ax, ay, az]);
    }
}

/// The 64 × 32 × 32 box from `[ax, ay, az]` checked block by block against the rule: a block
/// is cut when a sphere of the cuts that reach the box holds it, under its column's ceiling (a
/// mouth's tail under its tail roof) and over its column's floor.
fn check_face(caves_p: &Planet, ground: &World, caves: &World, [ax, ay, az]: [i32; 3]) {
    // The reference: every block of the two chunks against every sphere of the cuts that
    // reach them, under the roof of its column (each chunk's roofs, read once). The cuts come
    // from `chunk_cuts`, so the mouths are in the reference too. The window is whole chunks.
    let mut bodies: Vec<([i64; 3], i64)> = Vec::new();
    let mut tails: Vec<([i64; 3], i64)> = Vec::new();
    for kz in az.div_euclid(CHUNK)..=(az + 31).div_euclid(CHUNK) {
        for ky in ay.div_euclid(CHUNK)..=(ay + 31).div_euclid(CHUNK) {
            for kx in ax.div_euclid(CHUNK)..=(ax + 63).div_euclid(CHUNK) {
                let origin = [kx, ky, kz].map(|k| i64::from(k) * i64::from(CHUNK));
                let (segments, cut_tails) = carve::chunk_cuts(caves_p, origin);
                bodies.extend(segments.iter().flat_map(sphere_steps));
                tails.extend(cut_tails.iter().flat_map(sphere_steps));
            }
        }
    }
    // per chunk column: the roofs, the tail roofs and the floors (`z` major, as the chunk's
    // columns are)
    type Columns = ([i64; 1024], [i64; 1024], [i64; 1024]);
    let mut roofs: HashMap<(i32, i32), Columns> = HashMap::new();
    for x in ax..ax + 64 {
        for y in ay..ay + 32 {
            for z in az..az + 32 {
                let g = [x, y, z];
                let key = (x.div_euclid(CHUNK), z.div_euclid(CHUNK));
                let (roof, tail_roof, floor) = roofs.entry(key).or_insert_with(|| {
                    let floor: [i64; 1024] = std::array::from_fn(|i| {
                        let fx = key.0 * CHUNK + (i as i32) % CHUNK;
                        let fz = key.1 * CHUNK + (i as i32) / CHUNK;
                        i64::from(caves_p.column(fx, fz).height) - carve::CAVE_DEPTH
                    });
                    let chunk = ChunkKey([key.0, 0, key.1]);
                    (
                        carve::ceilings(caves_p, [0, 0], chunk),
                        carve::tail_roofs(caves_p, [0, 0], chunk),
                        floor,
                    )
                });
                let col = ((z - key.1 * CHUNK) * CHUNK + (x - key.0 * CHUNK)) as usize;
                let gi = g.map(i64::from);
                let cut = gi[1] >= floor[col]
                    && ((gi[1] <= roof[col]
                        && bodies.iter().any(|&(q, r)| carve::inside(q, r, gi)))
                        || (gi[1] <= tail_roof[col]
                            && tails.iter().any(|&(q, r)| carve::inside(q, r, gi))));
                let want = if cut { 0 } else { ground.get(g) };
                assert_eq!(caves.get(g), want, "block {g:?}");
            }
        }
    }
}

/// No carved block touches generated water (the ceiling rule, `carve.rs`), over the chunks
/// around a river, a lake and a coast.
#[test]
fn no_cave_cell_touches_water() {
    let (caves_p, ground_p) = pair();
    for want in [WaterKind::River, WaterKind::Lake, WaterKind::Sea] {
        let points = water_points(&caves_p, want, 3);
        assert!(!points.is_empty(), "no {want:?} on the test planet");
        // carved blocks near this kind of water, over its points
        let mut carved_near = 0usize;
        for (wx, wz) in points {
            let h = caves_p.column(wx, wz).height;
            let (kx0, kx1) = ((wx - 64).div_euclid(CHUNK), (wx + 64).div_euclid(CHUNK));
            let (kz0, kz1) = ((wz - 64).div_euclid(CHUNK), (wz + 64).div_euclid(CHUNK));
            let lo = [
                kx0 * CHUNK,
                (h - 264).div_euclid(CHUNK) * CHUNK,
                kz0 * CHUNK,
            ];
            let hi = [
                (kx1 + 1) * CHUNK,
                (h + 96).div_euclid(CHUNK) * CHUNK + CHUNK,
                (kz1 + 1) * CHUNK,
            ];
            let caves = world_over(&caves_p, lo, hi);
            let ground = world_over(&ground_p, lo, hi);
            for ky in lo[1].div_euclid(CHUNK)..hi[1].div_euclid(CHUNK) {
                for kz in kz0..=kz1 {
                    for kx in kx0..=kx1 {
                        let key = ChunkKey([kx, ky, kz]);
                        // a chunk the caves left alone holds no carved block
                        if caves.chunk(key) == ground.chunk(key) {
                            continue;
                        }
                        let o = [kx * CHUNK, ky * CHUNK, kz * CHUNK];
                        for ly in 0..CHUNK {
                            for lz in 0..CHUNK {
                                for lx in 0..CHUNK {
                                    let g = [o[0] + lx, o[1] + ly, o[2] + lz];
                                    if !carved(&ground, &caves, g) {
                                        continue;
                                    }
                                    carved_near += 1;
                                    for d in FACES {
                                        let n = [g[0] + d[0], g[1] + d[1], g[2] + d[2]];
                                        assert!(
                                            !is_water(&caves_p, n),
                                            "cave block {g:?} touches water at {n:?} ({want:?})"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(
            carved_near > 0,
            "no cave near {want:?} water on the test planet"
        );
    }
}

/// With the cave switch at 0 a chunk is the columns and the arches and nothing more: the cave
/// pass changes no block, so the ground is version 2's.
#[test]
fn cave_permille_zero_equals_version_2() {
    let (_, ground_p) = pair();
    let pal = palette();
    let blocks = Blocks::new(&pal);
    let tile = [0, 0];
    let (cx, cz) = centre(&ground_p);
    let (kx0, kz0) = (cx.div_euclid(CHUNK), cz.div_euclid(CHUNK));
    let mut solid = 0usize;
    for kz in kz0 - 2..kz0 + 2 {
        for kx in kx0 - 2..kx0 + 2 {
            let cols = ground_p.chunk_column(tile, kx, kz, &blocks);
            let arches = ground_p.chunk_arches(tile, kx, kz);
            for ky in -8..16 {
                let key = ChunkKey([kx, ky, kz]);
                let mut want = fill_chunk(key, &cols, &blocks);
                carve_arches(tile, key, &arches, &mut want);
                let got = ground_p.chunk(tile, key, &pal);
                assert!(
                    got == want,
                    "chunk {:?} changed by the cave pass with the switch at 0",
                    key.0
                );
                solid += usize::from(!got.is_empty());
            }
        }
    }
    assert!(solid > 0, "no ground in the window");
}

/// A chunk below the cave band (under every column's `height - 200`) skips the cave work and
/// is one deep block, made by the fast path.
#[test]
fn a_deep_chunk_keeps_the_fast_path() {
    let (caves_p, ground_p) = pair();
    let pal = palette();
    let blocks = Blocks::new(&pal);
    let tile = [3, 5];
    let mut checked = 0;
    for kz in 0..2 {
        for kx in 0..2 {
            let cols = caves_p.chunk_column(tile, kx, kz, &blocks);
            let lowest = cols.iter().map(|l| l.height).min().unwrap_or(0);
            // the chunk whose top lies under the band's floor (`lowest - CAVE_DEPTH`)
            let ky =
                (lowest - carve::CAVE_DEPTH - i64::from(CHUNK)).div_euclid(i64::from(CHUNK));
            let key = ChunkKey([kx, ky as i32, kz]);
            assert!(
                !cave_candidate(key, &cols),
                "{:?} is in the cave band",
                key.0
            );
            assert!(
                cols.iter().all(|l| l.deep == cols[0].deep),
                "the columns name different deep blocks"
            );
            let got = caves_p.chunk(tile, key, &pal);
            let stone = got.get([0, 0, 0]);
            assert!(
                stone != 0 && got == Chunk::filled(stone),
                "{:?} is not one block",
                key.0
            );
            assert!(
                got == ground_p.chunk(tile, key, &pal),
                "{:?} differs from no caves",
                key.0
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 4);
}

/// The far fill and the full fill agree in every block at or above `height - 24` under each
/// column's surface, and differ somewhere deeper: the far skip is in use.
#[test]
fn fill_far_agrees_above_24_under_the_surface() {
    let (caves_p, _) = pair();
    let (cx, cz) = centre(&caves_p);
    let lo = [cx - 256, -256, cz - 256];
    let hi = [cx + 256, 512, cz + 256];
    let mut full = World::new(Bounds { lo, hi }, 1000);
    caves_p.fill_with(&mut full, [0, 0], &palette(), Detail::Full);
    let mut far = World::new(Bounds { lo, hi }, 1000);
    caves_p.fill_with(&mut far, [0, 0], &palette(), Detail::Far);
    let mut deeper = 0;
    for z in lo[2]..hi[2] {
        for x in lo[0]..hi[0] {
            let height = i64::from(caves_p.column(x, z).height);
            for y in lo[1]..hi[1] {
                let (f, n) = (full.get([x, y, z]), far.get([x, y, z]));
                if i64::from(y) >= height - FAR_CAVE_DEPTH {
                    assert_eq!(f, n, "block {:?} is above the far depth", [x, y, z]);
                } else if f != n {
                    deeper += 1;
                }
            }
        }
    }
    assert!(deeper > 0, "no cave deeper than 24 in the window: the far skip did nothing");
}

/// With the cave switch at 0 there is nothing to skip: the far fill is the full fill, chunk
/// for chunk.
#[test]
fn fill_far_is_full_with_the_cave_switch_at_0() {
    let (_, ground_p) = pair();
    let (cx, cz) = centre(&ground_p);
    let lo = [cx - 64, -64, cz - 64];
    let hi = [cx + 64, 320, cz + 64];
    let mut full = World::new(Bounds { lo, hi }, 1000);
    ground_p.fill_with(&mut full, [0, 0], &palette(), Detail::Full);
    let mut far = World::new(Bounds { lo, hi }, 1000);
    ground_p.fill_with(&mut far, [0, 0], &palette(), Detail::Far);
    let span = |a: i32, b: i32| a.div_euclid(CHUNK)..=(b - 1).div_euclid(CHUNK);
    let mut made = 0;
    for kz in span(lo[2], hi[2]) {
        for ky in span(lo[1], hi[1]) {
            for kx in span(lo[0], hi[0]) {
                let key = ChunkKey([kx, ky, kz]);
                assert_eq!(full.chunk(key), far.chunk(key), "chunk {:?}", key.0);
                made += usize::from(full.chunk(key).is_some());
            }
        }
    }
    assert!(made > 0, "no ground in the window");
}

/// How long `chunk` takes for the cave band's chunks, in release. Run by hand:
/// `cargo test -p vox-core carve_chunks::timing --release -- --ignored --nocapture`.
#[test]
#[ignore = "timing only; run in release"]
fn timing_cave_chunks() {
    let (caves_p, _) = pair();
    let pal = palette();
    let blocks = Blocks::new(&pal);
    let tile = [0, 0];
    let (cx, cz) = centre(&caves_p);
    let mut keys = Vec::new();
    for kz in cz / CHUNK - 4..cz / CHUNK + 4 {
        for kx in cx / CHUNK - 4..cx / CHUNK + 4 {
            let cols = caves_p.chunk_column(tile, kx, kz, &blocks);
            let top = cols.iter().map(|l| l.height).max().unwrap_or(0);
            let lo = (top - carve::CAVE_DEPTH).div_euclid(i64::from(CHUNK));
            // the band runs to the highest surface: a mouth's tail reaches it
            let hi = top.div_euclid(i64::from(CHUNK));
            for ky in lo..=hi {
                keys.push(ChunkKey([kx, ky as i32, kz]));
            }
        }
    }
    let start = std::time::Instant::now();
    for key in &keys {
        let c = caves_p.chunk(tile, *key, &pal);
        std::hint::black_box(&c);
    }
    let took = start.elapsed();
    println!(
        "chunk(): {} cave-band chunks in {took:?} ({:.3} ms each)",
        keys.len(),
        took.as_secs_f64() * 1e3 / keys.len().max(1) as f64
    );
}
