//! The tests of `chunk.rs`: the ground's chunks against their columns, the fill against the
//! chunk, the steep-ground rule, the wrap, the arches and snow (moved out of line to keep `chunk.rs`
//! under its budget).

use super::*;
use crate::planet::Params;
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

/// A column that is deep through the whole chunk (below its under-layer, with the same deep block).
fn deep_column(deep: Option<u16>) -> Layers {
    Layers {
        height: 1000,
        water: 1000,
        ice: false,
        top: Some(1),
        under: Some(2),
        depth: 3,
        deep,
    }
}

/// Every cell of `a` and `b` is the same block.
fn same_cells(a: &Chunk, b: &Chunk) -> bool {
    (0..CHUNK)
        .all(|y| (0..CHUNK).all(|z| (0..CHUNK).all(|x| a.get([x, y, z]) == b.get([x, y, z]))))
}

#[test]
fn a_deep_stone_chunk_is_the_same_as_one_made_cell_by_cell() {
    let blocks = Blocks {
        biomes: Vec::new(),
        water: None,
        snow: None,
    };
    // chunk 0 is y 0..31: under every column's ground (its deep layer starts 997 down)
    let cols = vec![deep_column(Some(3)); (CHUNK * CHUNK) as usize];
    let fast = fill_chunk(ChunkKey([0, 0, 0]), &cols, &blocks);
    let mut slow = Chunk::default();
    for y in 0..CHUNK {
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                slow.set([x, y, z], 3);
            }
        }
    }
    assert!(same_cells(&fast, &slow));
    assert_eq!(fast.is_empty(), slow.is_empty());
    // one column that names no deep block breaks the run: the chunk is made cell by cell, and
    // that column is air
    let mut mixed = cols.clone();
    mixed[5] = deep_column(None);
    let made = fill_chunk(ChunkKey([0, 0, 0]), &mixed, &blocks);
    assert_eq!(made.get([5, 0, 0]), 0);
    assert_eq!(made.get([6, 0, 0]), 3);
}

#[test]
fn filled_zero_is_empty_and_filled_stone_is_solid() {
    assert!(Chunk::filled(0).is_empty());
    let stone = Chunk::filled(3);
    assert!(!stone.is_empty());
    assert_eq!(stone.get([31, 31, 31]), 3);
}

fn ids_of(palette: &[String]) -> HashMap<&str, u16> {
    palette
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i as u16 + 1))
        .collect()
}

/// One cell by the rules, one column at a time: the column at map `(mx, mz)` gives the
/// layers, names come from the palette, and a name it lacks is air.
fn expected(
    planet: &Planet,
    ids: &HashMap<&str, u16>,
    mx: i32,
    mz: i32,
    col: &Column,
    y: i32,
) -> u16 {
    let id = |name: &str| ids.get(name).copied().unwrap_or(0);
    let g = &biome::table().biomes[usize::from(col.biome)].ground;
    let (h, w) = (col.height, col.water);
    if y <= h {
        if y == h {
            let pick = mix(planet.seed ^ ((planet.u_of(mx) as i32 as u64) << 32) ^ (mz as u64))
                % g.top.len().max(1) as u64;
            g.top.get(pick as usize).map_or(0, |n| id(n))
        } else if y >= h - crate::whole_blocks(g.under_m) {
            id(&g.under)
        } else {
            id(&g.deep)
        }
    } else if y <= w {
        if col.ice && y == w {
            id("snow")
        } else {
            id("water")
        }
    } else {
        0
    }
}

/// The east edge of the last tile and the west edge of the first are the same ground.
#[test]
fn chunks_agree_across_the_wrap() {
    let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
    let pal = palette();
    for (ky, kz) in [(0, 0), (-1, 3), (1, -5)] {
        let east = planet.chunk([64, 10], ChunkKey([-16, ky, kz]), &pal);
        let west = planet.chunk([0, 10], ChunkKey([-16, ky, kz]), &pal);
        assert!(east == west, "a lap of the map later, the same chunk");
        let last = planet.chunk([63, 10], ChunkKey([16, ky, kz]), &pal);
        let first = planet.chunk([0, 10], ChunkKey([-16, ky, kz]), &pal);
        assert!(last == first, "tile 63's x 512.. is tile 0's x -512..");
    }
}

#[test]
fn chunk_matches_column_by_column() {
    // The column rule's own test, so the version 2 switches are off. Caves are carved after
    // the column rule and are checked in `caves`; rock and arches need their own oracle.
    let planet = Planet::new(7, [64, 32], crate::planet::v2_params()).unwrap();
    let pal = palette();
    let ids = ids_of(&pal);
    let tile = [3, 5];
    // a 2 × 2 block of chunk columns at the tile's corner: 64 × 64 map columns
    let cols: Vec<Column> = (0..64)
        .flat_map(|lz| (0..64).map(move |lx| (lx, lz)))
        .map(|(lx, lz)| planet.column(map_coord(tile[0], lx), map_coord(tile[1], lz)))
        .collect();
    let top = cols.iter().map(|c| c.height.max(c.water)).max().unwrap();
    let (ky_lo, ky_hi) = ((-256i32).div_euclid(CHUNK), top.div_euclid(CHUNK));
    let mut solid = 0usize;
    for kz in 0..2 {
        for kx in 0..2 {
            for ky in ky_lo..=ky_hi {
                let chunk = planet.chunk(tile, ChunkKey([kx, ky, kz]), &pal);
                for cz in 0..CHUNK {
                    for cx in 0..CHUNK {
                        let (lx, lz) = (kx * CHUNK + cx, kz * CHUNK + cz);
                        let col = cols[(lz * 64 + lx) as usize];
                        let (mx, mz) =
                            (map_coord(tile[0], lx.into()), map_coord(tile[1], lz.into()));
                        for cy in 0..CHUNK {
                            let y = ky * CHUNK + cy;
                            let want = expected(&planet, &ids, mx, mz, &col, y);
                            let got = chunk.get([cx, cy, cz]);
                            assert_eq!(
                                got,
                                want,
                                "column ({mx}, {y}, {mz}) of chunk {:?}",
                                [kx, ky, kz]
                            );
                            solid += usize::from(got != 0);
                        }
                    }
                }
            }
        }
    }
    assert!(solid > 0, "the window holds no ground at all");
}

#[test]
fn fill_matches_chunk_per_key() {
    let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
    let pal = palette();
    let tile = [3, 5];
    let bounds = Bounds {
        lo: [-64, -256, -64],
        hi: [64, 512, 64],
    };
    let mut world = World::new(bounds, 1000);
    planet.fill(&mut world, tile, &pal);
    let mut any = false;
    for kz in -2..=1 {
        for kx in -2..=1 {
            for ky in -8..=15 {
                let key = ChunkKey([kx, ky, kz]);
                let want = planet.chunk(tile, key, &pal);
                let got = world.chunk(key).cloned().unwrap_or_default();
                assert!(want == got, "chunk {:?} differs from fill", key.0);
                any |= !want.is_empty();
            }
        }
    }
    assert!(any, "the window holds no ground at all");
}

/// Steep by the rule's own words: the height differs by more than 2 blocks from an edge
/// neighbour's. The test's oracle, written apart from `chunk_column`.
fn steep_by_hand(planet: &Planet, mx: i32, mz: i32) -> bool {
    let h = planet.column(mx, mz).height;
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .any(|(dx, dz)| (planet.column(mx + dx, mz + dz).height - h).abs() > 2)
}

/// Every cell of the chunks over the 64 × 64 window at tile-local `origin` in `tile` equals
/// the rule `expected` gives, which is version 2's (no rock). Returns how many of the window's
/// columns are steep, so the caller knows the window was a real test. The window must lie in
/// `tile` (both coordinates of `origin` a multiple of `CHUNK` in `0..=960`).
fn window_is_v2(planet: &Planet, tile: [i32; 2], origin: [i64; 2]) -> usize {
    let pal = palette();
    let ids = ids_of(&pal);
    let at = |lx: i64, lz: i64| {
        (
            map_coord(tile[0], origin[0] + lx),
            map_coord(tile[1], origin[1] + lz),
        )
    };
    let cols: Vec<Column> = (0..64)
        .flat_map(|lz| (0..64).map(move |lx| (lx, lz)))
        .map(|(lx, lz)| {
            let (mx, mz) = at(lx, lz);
            planet.column(mx, mz)
        })
        .collect();
    let top = cols.iter().map(|c| c.height.max(c.water)).max().unwrap();
    let (ky_lo, ky_hi) = ((-256i32).div_euclid(CHUNK), top.div_euclid(CHUNK));
    // the origin is a whole number of chunk columns, so the window's chunks are whole chunks
    let (ox, oz) = (origin[0] as i32 / CHUNK, origin[1] as i32 / CHUNK);
    for kz in 0..2 {
        for kx in 0..2 {
            for ky in ky_lo..=ky_hi {
                let key = [ox + kx, ky, oz + kz];
                let chunk = planet.chunk(tile, ChunkKey(key), &pal);
                for cz in 0..CHUNK {
                    for cx in 0..CHUNK {
                        let (lx, lz) = (kx * CHUNK + cx, kz * CHUNK + cz);
                        let col = cols[(lz * 64 + lx) as usize];
                        let (mx, mz) = at(lx.into(), lz.into());
                        for cy in 0..CHUNK {
                            let y = ky * CHUNK + cy;
                            let want = expected(planet, &ids, mx, mz, &col, y);
                            assert_eq!(
                                chunk.get([cx, cy, cz]),
                                want,
                                "column ({mx}, {y}, {mz}) of chunk {key:?}"
                            );
                        }
                    }
                }
            }
        }
    }
    (0..64)
        .flat_map(|lz| (0..64).map(move |lx| (lx, lz)))
        .filter(|&(lx, lz)| {
            let (mx, mz) = at(lx, lz);
            steep_by_hand(planet, mx, mz)
        })
        .count()
}

#[test]
fn steep_columns_show_rock() {
    let planet = Planet::new(
        7,
        [64, 32],
        Params {
            landform_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    let pal = palette();
    let ids = ids_of(&pal);
    let mut chunks: HashMap<([i32; 2], [i32; 3]), Chunk> = HashMap::new();
    let mut steep = 0usize;
    // steep columns whose deep block is not one of their biome's tops, so the rule changes
    // the top; a steep column of any other kind would pass with the rule off
    let mut visible = 0usize;
    // Steep columns are rare (under one column in a hundred with the switch on), so these
    // tiles were found by a scan, and each has one in its first 64 × 64 corner.
    for tile in [[49, 3], [49, 2], [48, 4]] {
        for kz in 0..2 {
            for kx in 0..2 {
                for lz in 0..CHUNK {
                    for lx in 0..CHUNK {
                        let (mx, mz) = (
                            map_coord(tile[0], i64::from(kx * CHUNK + lx)),
                            map_coord(tile[1], i64::from(kz * CHUNK + lz)),
                        );
                        let col = planet.column(mx, mz);
                        // the top block is at the column's height, in the chunk that holds it
                        let ky = col.height.div_euclid(CHUNK);
                        let key = [kx, ky, kz];
                        let chunk = chunks
                            .entry((tile, key))
                            .or_insert_with(|| planet.chunk(tile, ChunkKey(key), &pal));
                        let cy = col.height.rem_euclid(CHUNK);
                        let got = chunk.get([lx, cy, lz]);
                        if !steep_by_hand(&planet, mx, mz) {
                            // a flat column keeps the top its biome gives it
                            assert_eq!(
                                got,
                                expected(&planet, &ids, mx, mz, &col, col.height),
                                "flat column ({mx}, {}, {mz}) keeps its normal top",
                                col.height
                            );
                            continue;
                        }
                        let ground = &biome::table().biomes[usize::from(col.biome)].ground;
                        assert_eq!(
                            got,
                            ids[ground.deep.as_str()],
                            "steep column ({mx}, {}, {mz}) shows its deep block",
                            col.height
                        );
                        if !ground.top.contains(&ground.deep) {
                            visible += 1;
                        }
                        steep += 1;
                    }
                }
            }
        }
    }
    assert!(steep > 0, "no steep columns in the windows");
    assert!(
        visible > 0,
        "every steep column's deep block is one of its biome's tops, so the rule is not seen"
    );
}

#[test]
fn steep_columns_unchanged_with_the_switch_at_0() {
    let planet = Planet::new(7, [64, 32], crate::planet::v2_params()).unwrap();
    // tile 42, 1's steep columns are on its west edge, at local z 496..500
    let steep = window_is_v2(&planet, [42, 1], [0, 480]);
    assert!(steep > 0, "the window has no steep columns to test");
}

#[test]
fn steep_columns_unchanged_inside_a_legacy_tile() {
    let planet = Planet::new(
        7,
        [64, 32],
        Params {
            landform_permille: 1000,
            legacy: vec![[42, 1]],
            ..Params::default()
        },
    )
    .unwrap();
    let steep = window_is_v2(&planet, [42, 1], [0, 480]);
    assert!(steep > 0, "the legacy window has no steep columns to test");
}

/// The chunk keys of `tile` that overlap the map box `lo..=hi` (`[x, y, z]`, inclusive).
fn keys_over(tile: [i32; 2], lo: [i32; 3], hi: [i32; 3]) -> Vec<ChunkKey> {
    let local = |m: i32, t: i32| m - t * TILE;
    let (Some((x0, x1)), Some((y0, y1)), Some((z0, z1))) = (
        key_span(local(lo[0], tile[0]), local(hi[0], tile[0]) + 1),
        key_span(lo[1], hi[1] + 1),
        key_span(local(lo[2], tile[1]), local(hi[2], tile[1]) + 1),
    ) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    for kz in z0..=z1 {
        for ky in y0..=y1 {
            for kx in x0..=x1 {
                keys.push(ChunkKey([kx, ky, kz]));
            }
        }
    }
    keys
}

/// The first opening of the test map (the one `arch.rs`'s tests use), and its tile.
fn first_arch(planet: &Planet) -> (Arch, [i32; 2]) {
    let (w, h) = (planet.width() as i32, planet.height() as i32);
    let found = planet.arches_near([-512, -4096, -512], [w - 513, 1 << 20, h - 513]);
    let a = *found.first().expect("an arch on the test map");
    (a, [a.x.div_euclid(TILE), a.z.div_euclid(TILE)])
}

/// An opening crosses chunk faces, and the chunks either side of each face cut the same cells:
/// every chunk over its box is the ground with the opening's blocks taken out.
#[test]
fn arch_chunks_agree_across_faces() {
    let planet = Planet::new(
        7,
        [64, 32],
        Params {
            landform_permille: 1000,
            cave_permille: 0,
            ..Params::default()
        },
    )
    .unwrap();
    let pal = palette();
    let blocks = Blocks::new(&pal);
    let (a, tile) = first_arch(&planet);
    let (lo, hi) = a.bounds();
    let keys = keys_over(tile, lo, hi);
    assert!(
        keys.len() > 1,
        "the opening lies in one chunk: no face to test"
    );
    let arches = planet.arches_near(lo, hi);
    let mut cut = 0usize;
    for key in keys {
        let cols = planet.chunk_column(tile, key.0[0], key.0[2], &blocks);
        let ground = fill_chunk(key, &cols, &blocks);
        let got = planet.chunk(tile, key, &pal);
        for cy in 0..CHUNK {
            for cz in 0..CHUNK {
                for cx in 0..CHUNK {
                    let x = map_coord(
                        tile[0],
                        i64::from(key.0[0]) * i64::from(CHUNK) + i64::from(cx),
                    );
                    let z = map_coord(
                        tile[1],
                        i64::from(key.0[2]) * i64::from(CHUNK) + i64::from(cz),
                    );
                    let y = key.0[1] * CHUNK + cy;
                    let open = arches.iter().any(|b| b.contains(x, y, z));
                    let base = ground.get([cx, cy, cz]);
                    let want = if open { 0 } else { base };
                    assert_eq!(
                        got.get([cx, cy, cz]),
                        want,
                        "block ({x}, {y}, {z}) of {key:?}"
                    );
                    cut += usize::from(open && base != 0);
                }
            }
        }
    }
    assert!(cut > 0, "the opening cuts no rock");
}

/// With the landform switch at 0 the opening's chunks are version 2's ground: nothing is cut.
#[test]
fn arch_switch_at_0_equals_version_2() {
    let on = Planet::new(
        7,
        [64, 32],
        Params {
            landform_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    let (a, tile) = first_arch(&on);
    let (lo, hi) = a.bounds();
    let off = Planet::new(7, [64, 32], crate::planet::v2_params()).unwrap();
    let pal = palette();
    let ids = ids_of(&pal);
    for key in keys_over(tile, lo, hi) {
        let chunk = off.chunk(tile, key, &pal);
        for cy in 0..CHUNK {
            for cz in 0..CHUNK {
                for cx in 0..CHUNK {
                    let mx = map_coord(
                        tile[0],
                        i64::from(key.0[0]) * i64::from(CHUNK) + i64::from(cx),
                    );
                    let mz = map_coord(
                        tile[1],
                        i64::from(key.0[2]) * i64::from(CHUNK) + i64::from(cz),
                    );
                    let y = key.0[1] * CHUNK + cy;
                    let col = off.column(mx, mz);
                    assert_eq!(
                        chunk.get([cx, cy, cz]),
                        expected(&off, &ids, mx, mz, &col, y),
                        "column ({mx}, {y}, {mz}) of {key:?}"
                    );
                }
            }
        }
    }
}

/// For the 32 × 32 corner of each tile in `tiles`, which must all be ice cap: the block on the
/// top of each column is snow, whether the top is water (an ice sheet) or ground. Returns how
/// many columns had water and how many had ground on top.
fn snow_on_top(planet: &Planet, tiles: impl Iterator<Item = [i32; 2]>) -> (usize, usize) {
    let pal = palette();
    let snow = ids_of(&pal)["snow"];
    let (mut on_water, mut on_ground) = (0, 0);
    for tile in tiles {
        let mut chunks: HashMap<i32, Chunk> = HashMap::new();
        for lz in 0..CHUNK {
            for lx in 0..CHUNK {
                let col =
                    planet.column(map_coord(tile[0], lx.into()), map_coord(tile[1], lz.into()));
                assert!(
                    col.ice,
                    "column ({lx}, {lz}) of tile {tile:?} is not an ice cap"
                );
                let top = col.height.max(col.water);
                let ky = top.div_euclid(CHUNK);
                let chunk = chunks
                    .entry(ky)
                    .or_insert_with(|| planet.chunk(tile, ChunkKey([0, ky, 0]), &pal));
                assert_eq!(
                    chunk.get([lx, top, lz]),
                    snow,
                    "no snow on top of column ({lx}, {lz}) of tile {tile:?}"
                );
                if col.water > col.height {
                    on_water += 1;
                } else {
                    on_ground += 1;
                }
            }
        }
    }
    (on_water, on_ground)
}

#[test]
fn ice_cap_has_snow_on_top() {
    // Seed 7's north cap (tile row 0, `ice_rows` 3 tiles deep) is all sea: snow on the water.
    let planet = Planet::new(7, [64, 32], crate::planet::v2_params()).unwrap();
    let (on_water, _) = snow_on_top(&planet, (0..64).map(|i| [i, 0]));
    assert!(on_water > 0, "no ice-cap column with water in tile row 0");
    // With the cap over the whole map, land is ice too: snow on the ground.
    let all_ice = Params {
        ice_rows: 1000,
        ..crate::planet::v2_params()
    };
    let planet = Planet::new(7, [64, 32], all_ice).unwrap();
    let (on_water, on_ground) = snow_on_top(
        &planet,
        (0..64)
            .step_by(5)
            .flat_map(|i| (0..32).step_by(4).map(move |j| [i, j])),
    );
    assert!(
        on_water > 0 && on_ground > 0,
        "water {on_water}, ground {on_ground}: need both"
    );
}

/// How long `chunk` takes for 100 surface chunks, in release. Run by hand:
/// `cargo test -p vox-core planet::chunk::tests::timing --release -- --ignored --nocapture`.
#[test]
#[ignore = "timing only; run in release"]
fn timing_surface_chunks() {
    let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
    let pal = palette();
    let tile = [3, 5];
    let mut keys = Vec::new();
    for kz in 0..10 {
        for kx in 0..10 {
            let col = planet.column(
                map_coord(tile[0], i64::from(kx) * 32),
                map_coord(tile[1], i64::from(kz) * 32),
            );
            keys.push(ChunkKey([kx, col.height.div_euclid(CHUNK), kz]));
        }
    }
    let start = std::time::Instant::now();
    let mut solid = 0usize;
    for key in &keys {
        let c = planet.chunk(tile, *key, &pal);
        solid += usize::from(!c.is_empty());
        std::hint::black_box(&c);
    }
    let took = start.elapsed();
    println!(
        "chunk(): {} surface chunks ({solid} with blocks) in {took:?}",
        keys.len()
    );
}

/// The layered path (`generator`, `planet::layers`) and the path before it, side by side.
mod layered {
    use super::*;
    use crate::generator::Generator;

    fn planet_of(generator: u16) -> Planet {
        let params = Params { generator, settlement_permille: 1000, ..Params::default() };
        Planet::new(7, [200, 200], params).unwrap()
    }

    /// The tile and tile-local chunk column of the first site found, scanning tiles in order.
    fn first_site(planet: &Planet) -> ([i32; 2], [i32; 2]) {
        for i in 0..200 {
            for j in 0..200 {
                let (x0, z0) = (i64::from(i) * i64::from(TILE) - 512, i64::from(j) * i64::from(TILE) - 512);
                let found = crate::planet::settlements::write::near(planet, x0, x0 + 1024, z0, z0 + 1024);
                if let Some(n) = found.first() {
                    // the site's footprint is in this window's map frame: tile-local = map - tile * TILE
                    let local = |m: i32, t: i32| (m - t * TILE).div_euclid(CHUNK) + 1;
                    return ([i, j], [local(n.site.min[0], i), local(n.site.min[1], j)]);
                }
            }
        }
        panic!("no settlement on the planet");
    }

    /// Every chunk of a window of tiles is the same through the layers as it was before them,
    /// under both generators, and the window holds ground, a settlement and caves, so the test
    /// has something to disagree about.
    #[test]
    fn layered_chunks_equal_the_direct_path_for_generators_3_and_4() {
        let pal = palette();
        for generator in [3, 4] {
            let planet = planet_of(generator);
            let (mut made, mut footprints) = (0usize, 0usize);
            // a window on the first settlement the planet has, and some plain ground
            let (site_tile, [skx, skz]) = first_site(&planet);
            for (tile, [cx, cz]) in [(site_tile, [skx, skz]), ([39, 154], [0, 0]), ([100, 100], [0, 0]), ([20, 60], [0, 0])] {
                for kz in cz - 3..=cz + 3 {
                    for kx in cx - 3..=cx + 3 {
                        let plan = planet.layers_for(tile, &pal, Detail::Full).plan_column(kx, kz);
                        footprints += plan.footprints.len();
                        for ky in -3..=5 {
                            let key = ChunkKey([kx, ky, kz]);
                            let want = planet.chunk_direct(tile, key, &pal);
                            let got = planet.chunk(tile, key, &pal);
                            assert!(want == got, "generator {generator} tile {tile:?} key {:?}", key.0);
                            made += usize::from(!want.is_empty());
                        }
                    }
                }
            }
            assert!(made > 100, "generator {generator}: only {made} chunks have blocks");
            assert!(footprints > 0, "generator {generator}: no settlement in the window");
        }
    }

    /// `fill_with` through the layers puts the same chunks in a world as the old one, at both
    /// details (the far one skips deep caves).
    #[test]
    fn layered_fill_equals_the_direct_fill_at_both_details() {
        let pal = palette();
        let bounds = Bounds { lo: [-96, -256, -96], hi: [96, 512, 96] };
        for generator in [3, 4] {
            let planet = planet_of(generator);
            for detail in [Detail::Full, Detail::Far] {
                for tile in [[39, 154], [100, 100]] {
                    let mut want = World::new(bounds, 1000);
                    planet.fill_direct(&mut want, tile, &pal, detail);
                    let mut got = World::new(bounds, 1000);
                    planet.fill_with(&mut got, tile, &pal, detail);
                    let (mut a, mut b) = (want.keys(), got.keys());
                    a.sort_by_key(|k| k.0);
                    b.sort_by_key(|k| k.0);
                    assert_eq!(a, b, "generator {generator} {detail:?} {tile:?}: same chunks");
                    for k in a {
                        assert!(want.chunk(k) == got.chunk(k), "generator {generator} {detail:?} {tile:?} {:?}", k.0);
                    }
                }
            }
        }
    }

    #[test]
    fn the_planet_is_a_generator_with_its_layers_in_order() {
        let planet = planet_of(3);
        let pal = palette();
        let g: &dyn Generator = &planet;
        assert_eq!((g.name(), g.version()), ("planet", crate::planet::VERSION));
        assert_eq!(
            g.layers([0, 0], &pal, Detail::Full).names(),
            ["planet-ground", "planet-settlements", "planet-arches", "planet-caves"]
        );
        // the trait's random access gives the same chunk, or None where it is empty
        let key = ChunkKey([0, 0, 0]);
        let direct = planet.chunk([39, 154], key, &pal);
        assert_eq!(g.paint([39, 154], key, &pal), (!direct.is_empty()).then_some(direct));
    }
}

/// Templates on the planet (`planet::sites`): a site's template stands on the ground the planet has
/// there, the ground under it is a flat pad, and chunks away from it are the planet's own.
#[test]
fn a_template_site_stands_on_the_planets_ground_and_changes_nothing_far_from_it() {
    use crate::generator::{Anchor, AnchorKind, Facing, GroundPolicy, Surround, SurroundMode, Template, TemplatePools, TemplateSpec};
    use crate::planet::sites::SiteSpec;
    let mut pal = palette();
    pal.push("stone_bricks".into());
    pal.sort();
    // a 6 × 3 × 6 slab of stone brick, padded flat under itself
    let spec = TemplateSpec {
        name: "slab".into(),
        size: [6, 3, 6],
        palette: vec!["stone_bricks".into()],
        anchors: vec![Anchor { name: "door".into(), kind: AnchorKind::Road, at: [2, 0, 0], facing: Facing::North }],
        tags: vec![],
        ground: GroundPolicy::Pad,
        surround: Surround { radius: 6, mode: SurroundMode::Blend },
        slots: vec![],
    };
    let mut c = Chunk::default();
    for x in 0..6 {
        for z in 0..6 {
            c.set([x, 0, z], 1);
            c.set([x, 2, z], 1);
        }
    }
    let pools = TemplatePools::from_templates([std::sync::Arc::new(Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).unwrap())]);
    let site = |tile: [i32; 2]| Params { sites: vec![SiteSpec { template: "slab".into(), tile, at: [64, 64], seed: 5 }], ..Params::default() };
    // some dry tile takes the site
    let (tile, mut planet) = (0..32)
        .flat_map(|j| (0..64).map(move |i| [i, j]))
        .find_map(|t| {
            let mut p = Planet::new(7, [64, 32], site(t)).unwrap();
            p.set_sites(&pools).is_empty().then_some((t, p))
        })
        .expect("a dry tile");
    assert!(planet.set_sites(&TemplatePools::default()).len() == 1, "no pool: the site is refused, not made");
    assert!(planet.set_sites(&pools).is_empty());
    let plain = Planet::new(7, [64, 32], Params::default()).unwrap();
    let stone = pal.iter().position(|n| n == "stone_bricks").unwrap() as u16 + 1;
    // the site's chunk holds the template's blocks; the planet without it holds none of them
    let key = ChunkKey([64 / 32, 0, 64 / 32]);
    let mut found = false;
    for ky in -6..40 {
        let k = ChunkKey([key.0[0], ky, key.0[2]]);
        let a = planet.chunk(tile, k, &pal);
        let b = plain.chunk(tile, k, &pal);
        let has = |ch: &Chunk| (0..CHUNK).any(|y| (0..CHUNK).any(|z| (0..CHUNK).any(|x| ch.get([x, y, z]) == stone)));
        found |= has(&a) && !has(&b);
    }
    assert!(found, "the template's blocks are in the planet's chunks");
    // far from the site, in this tile, the chunks are the plain planet's
    for k in [ChunkKey([-12, 0, -12]), ChunkKey([10, -1, -10]), ChunkKey([-14, 2, 12])] {
        assert!(planet.chunk(tile, k, &pal) == plain.chunk(tile, k, &pal), "{:?}", k.0);
    }
    // and in another tile
    assert!(planet.chunk([tile[0] ^ 1, tile[1]], ChunkKey([2, 0, 2]), &pal) == plain.chunk([tile[0] ^ 1, tile[1]], ChunkKey([2, 0, 2]), &pal));
}

/// A site whose footprint crosses a tile's east edge is stamped by both tiles, from the same placement.
#[test]
fn a_template_site_across_a_tile_edge_is_stamped_by_both_tiles() {
    use crate::generator::{GroundPolicy, Surround, SurroundMode, Template, TemplatePools, TemplateSpec};
    use crate::planet::sites::SiteSpec;
    let mut pal = palette();
    pal.push("stone_bricks".into());
    pal.sort();
    let spec = TemplateSpec { name: "slab".into(), size: [6, 3, 6], palette: vec!["stone_bricks".into()], anchors: vec![], tags: vec![], ground: GroundPolicy::Pad, surround: Surround { radius: 4, mode: SurroundMode::Blend }, slots: vec![] };
    let mut c = Chunk::default();
    for x in 0..6 {
        for z in 0..6 {
            c.set([x, 0, z], 1);
            c.set([x, 2, z], 1);
        }
    }
    let pools = TemplatePools::from_templates([std::sync::Arc::new(Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).unwrap())]);
    // a quarter turn or not, the 6 × 6 footprint's low corner is 3 blocks short of the east edge
    let site = |tile: [i32; 2]| Params { sites: vec![SiteSpec { template: "slab".into(), tile, at: [509, 64], seed: 5 }], ..Params::default() };
    let (tile, planet) = (0..32)
        .flat_map(|j| (0..60).map(move |i| [i, j]))
        .find_map(|t| {
            let mut p = Planet::new(7, [64, 32], site(t)).unwrap();
            p.set_sites(&pools).is_empty().then_some((t, p))
        })
        .expect("a dry tile");
    let east = [tile[0] + 1, tile[1]];
    let plain = Planet::new(7, [64, 32], Params::default()).unwrap();
    let stone = pal.iter().position(|n| n == "stone_bricks").unwrap() as u16 + 1;
    let count = |p: &Planet, t: [i32; 2], kx: i32| -> usize {
        (-6..40)
            .map(|ky| {
                let ch = p.chunk(t, ChunkKey([kx, ky, 2]), &pal);
                (0..CHUNK).flat_map(|y| (0..CHUNK).flat_map(move |z| (0..CHUNK).map(move |x| [x, y, z]))).filter(|&c| ch.get(c) == stone).count()
            })
            .sum()
    };
    let (home, next) = (count(&planet, tile, 15), count(&planet, east, -16));
    assert_eq!(count(&plain, tile, 15) + count(&plain, east, -16), 0);
    // the slab is 6 × 6 with two layers of brick: 72 blocks in all, 3 columns on each side of the edge
    assert_eq!((home, next), (36, 36), "each tile has its half");
    // and the tile beyond is the plain planet's
    assert!(planet.chunk([tile[0] + 2, tile[1]], ChunkKey([-16, 0, 2]), &pal) == plain.chunk([tile[0] + 2, tile[1]], ChunkKey([-16, 0, 2]), &pal));
}

/// A city on the planet (`planet::sites`, `generator::city`): the ground under it is padded flat at one
/// level, its roads are paved at that level and its buildings stand on it; chunks far away and in
/// other tiles are the plain planet's.
#[test]
fn a_city_on_the_planet_is_padded_flat_paved_and_built_and_changes_nothing_far_from_it() {
    use crate::generator::{CityParams, TemplatePools};
    use crate::planet::sites::CitySite;
    let mut pal = palette();
    for n in ["gravel", "cobblestone", "planks", "log", "bricks", "glass", "lantern"] {
        pal.push(n.into());
    }
    pal.sort();
    pal.dedup();
    let city = CityParams { size: [160, 160], ..Default::default() };
    let site = |t: [i32; 2]| Params { cities: vec![CitySite { tile: t, at: [-80, -80], city: city.clone() }], ..Params::default() };
    let (tile, planet) = (0..32)
        .flat_map(|j| (0..64).map(move |i| [i, j]))
        .find_map(|t| {
            let mut p = Planet::new(7, [64, 32], site(t)).unwrap();
            p.set_sites(&TemplatePools::default()).is_empty().then_some((t, p))
        })
        .expect("a dry tile for a city");
    let plain = Planet::new(7, [64, 32], Params::default()).unwrap();
    let id = |n: &str| pal.iter().position(|x| x == n).unwrap() as u16 + 1;
    let level = i64::from(planet.column(tile[0] * 1024, tile[1] * 1024).height);
    // the plaza is at the city's middle: its paving is at `level`, in the chunk holding the middle
    let ky = level.div_euclid(32) as i32;
    let mid = planet.chunk(tile, ChunkKey([0, ky, 0]), &pal);
    let ly = level.rem_euclid(32) as i32;
    assert_eq!(mid.get([0, ly, 0]), id("cobblestone"), "the plaza is paved at the planet's level");
    assert_eq!(mid.get([0, ly + 1, 1]), 0);
    // buildings: planks or bricks from the walls and roofs somewhere in the city's chunks
    let mut built = false;
    for kz in -3..3 {
        for kx in -3..3 {
            for ky in ky..=ky + 1 {
                let c = planet.chunk(tile, ChunkKey([kx, ky, kz]), &pal);
                built |= (0..32).any(|z| (0..32).any(|y| (0..32).any(|x| c.get([x, y, z]) == id("planks"))));
            }
        }
    }
    assert!(built, "the city's buildings are in the chunks");
    // far chunks and other tiles are the plain planet's
    assert!(planet.chunk(tile, ChunkKey([12, ky, 12]), &pal) == plain.chunk(tile, ChunkKey([12, ky, 12]), &pal));
    assert!(planet.chunk([tile[0] ^ 1, tile[1]], ChunkKey([0, 0, 0]), &pal) == plain.chunk([tile[0] ^ 1, tile[1]], ChunkKey([0, 0, 0]), &pal));
}
