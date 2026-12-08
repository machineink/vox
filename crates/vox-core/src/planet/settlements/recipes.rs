//! Settlement recipes: the blocks of a planned site (`docs/design/planet-settlements.md`, sections
//! 1, 3 and 4). A house, a cabin, a ruin and a well are built in code as `vox-art` recipes at
//! world scale, evaluated against a palette of block names and turned into block cells the way
//! `vox-graph::expand` does for a node. The plan (`settlements`) says where a site stands; this
//! file says what stands there. Nothing is written into a chunk here (D3c does that).
//!
//! Each recipe is laid out facing its door by its own coordinates. The ops take a face and a box,
//! so nothing is rotated. Walls are two blocks thick and set in from the footprint's edge by the
//! eaves. Every block lies inside the footprint and between the pad and 40 blocks above it.
//!
//! Integers only, and the same site and biome give the same cells on every target.

use vox_art::export::level::level_cells;
use vox_art::palette::Palette;
use vox_art::recipe::ops::{box_, cut, openings, roof, trim};
use vox_art::recipe::{Op, RECIPE_VERSION, Recipe, RecipeScale, eval};

use super::{Kind, Site};
use crate::terrain::mix;

/// Blocks the walls stand in from the footprint's edge. The eaves overhang them by this much.
const EAVE: i32 = 2;
/// Wall thickness, in blocks (0.5 m).
const WALL: i32 = 2;
/// Wall height from the foundation's top, one storey (3 m: section 1).
const ONE_STOREY: i32 = 12;
/// Wall height for two storeys. Twenty-four would put a 32-block gable's ridge 41 blocks above the
/// pad, past the 40 this file allows, so the walls stop at 23.
const TWO_STOREYS: i32 = 23;
/// The recipe grid's height: its highest block is 40 above the pad.
const GRID_HEIGHT: u16 = 40;
/// The foundation's block, one high under the whole footprint.
const FOUNDATION: &str = "cobblestone";
/// The door: 4 blocks wide, and 8 high from the foundation's top, so its top block is `DOOR_TOP`.
const DOOR_WIDTH: i32 = 4;
const DOOR_TOP: i32 = 8;
/// A window: 4 by 4, its sill 4 above the floor.
const WINDOW: [u16; 2] = [4, 4];
const WINDOW_SILL: u16 = 4;
/// Blocks from one window to the next along a wall. The site's seed picks one.
const WINDOW_EVERY: [u16; 2] = [8, 10];
/// The well's rim is 3 high, and its water fills the shaft's top two layers over a cobblestone floor.
const WELL_TOP: i32 = 2;
/// The ruin's decay, in percent and in one-in-N. Each wall column keeps `RUIN_WALL_MIN` to
/// `RUIN_WALL_MIN + RUIN_WALL_SPAN - 1` percent of its height. The roof keeps `RUIN_ROOF_KEPT`
/// percent of its blocks (the design's note says 70; the bead says 30, and 30 is used here). One
/// stone block in `RUIN_MOSSY` goes mossy.
const RUIN_WALL_MIN: u64 = 30;
const RUIN_WALL_SPAN: u64 = 61;
const RUIN_ROOF_KEPT: u64 = 30;
const RUIN_MOSSY: u64 = 4;

// The tags of the hash draws, one per use, as in `settlements`.
const T_STOREY: u64 = 21;
const T_WALLS: u64 = 22;
const T_ROOF: u64 = 23;
const T_WINDOWS: u64 = 24;
const T_WALL_COLUMN: u64 = 25;
const T_ROOF_BLOCK: u64 = 26;
const T_MOSS: u64 = 27;

/// Every block name a kind can produce, for any biome. The palette is built from these, and a test
/// checks each one is in `data/worlds/home/world.ron`'s palette.
const NAMES: &[&str] = &[
    "cobblestone",
    "moss_cobblestone",
    "moss_stone_bricks",
    "water",
    "planks",
    "birch_planks",
    "spruce_planks",
    "log",
    "birch_log",
    "spruce_log",
    "stone_bricks",
    "slate",
    "sandstone_bricks",
    "sandstone",
    "acacia_planks",
    "acacia_log",
    "straw_bale",
    "tile",
];

/// The block names a biome's buildings use: the walls, the posts and corners, and the roof.
struct Mats {
    walls: &'static str,
    post: &'static str,
    roof: &'static str,
}

/// A hash of the seed, a tag and a place: the draw for that place. Places are local to the
/// building, so a site builds the same wherever it stands.
fn at(seed: u64, tag: u64, p: [i32; 3]) -> u64 {
    p.iter().fold(mix(seed ^ mix(tag)), |h, &v| mix(h ^ u64::from(v as u32)))
}

/// One of `options`, by the site's draw for `tag`.
fn pick(seed: u64, tag: u64, options: &[&'static str]) -> &'static str {
    options[(at(seed, tag, [0, 0, 0]) % options.len() as u64) as usize]
}

/// The materials of a biome, per section 3, or `None` for a biome that takes no buildings (the
/// sea, beach, ice cap and the rest the plan refuses).
fn mats(biome: &str, seed: u64) -> Option<Mats> {
    Some(match biome {
        "meadow" | "forest" | "swamp" | "jungle" => {
            let (walls, post) = [("planks", "log"), ("birch_planks", "birch_log"), ("spruce_planks", "spruce_log")]
                [(at(seed, T_WALLS, [0, 0, 0]) % 3) as usize];
            Mats { walls, post, roof: pick(seed, T_ROOF, &["straw_bale", "tile"]) }
        }
        "mountain" | "alpine" | "tundra" => {
            Mats { walls: pick(seed, T_WALLS, &["stone_bricks", "cobblestone"]), post: "log", roof: "slate" }
        }
        "desert" => Mats { walls: "sandstone_bricks", post: "sandstone", roof: "sandstone" },
        "savanna" => Mats { walls: "acacia_planks", post: "acacia_log", roof: "straw_bale" },
        _ => return None,
    })
}

/// The palette the recipes are checked and built against: one grey colour per name in `NAMES`.
/// The colours play no part (a world block has one look), only the names do.
fn palette() -> Option<Palette> {
    let materials: Vec<serde_json::Value> = NAMES
        .iter()
        .map(|name| serde_json::json!({ "name": name, "colours": [[128, 128, 128, 255]] }))
        .collect();
    Palette::from_json(&serde_json::json!({ "version": 1, "materials": materials }).to_string()).ok()
}

/// A coordinate as the recipe's `u16`. A value out of range becomes `u16::MAX`, which the recipe
/// then refuses, so no build with a bad corner reaches the cells.
fn at16(v: i32) -> u16 {
    u16::try_from(v).unwrap_or(u16::MAX)
}

fn corner(p: [i32; 3]) -> [u16; 3] {
    [at16(p[0]), at16(p[1]), at16(p[2])]
}

fn six(p: [i32; 6]) -> [u16; 6] {
    [at16(p[0]), at16(p[1]), at16(p[2]), at16(p[3]), at16(p[4]), at16(p[5])]
}

/// A solid box of `mat`, both corners inclusive.
fn block(from: [i32; 3], to: [i32; 3], mat: &str) -> Op {
    Op::Box(box_::Box { from: corner(from), to: corner(to), mat: mat.to_string(), tone: 0, hollow: false })
}

/// Clears a box, both corners inclusive.
fn carve(from: [i32; 3], to: [i32; 3]) -> Op {
    Op::Cut(cut::Cut { from: corner(from), to: corner(to) })
}

/// The walls' rectangle: the footprint's `w` by `d` less the eaves, as `(x0, x1, z0, z1)`, inclusive.
fn walls_rect(w: i32, d: i32) -> (i32, i32, i32, i32) {
    (EAVE, w - EAVE - 1, EAVE, d - EAVE - 1)
}

/// What a walled building is made of, and where its doorway and windows go.
struct Shell<'a> {
    w: i32,
    d: i32,
    /// The top block of the walls, counted from the grid's floor (the foundation is block 0).
    top: i32,
    /// The side the door is on: 0 east, 1 west, 2 south, 3 north.
    door: u8,
    walls: &'a str,
    post: &'a str,
    roof: &'a str,
    /// The sides that get windows, the same numbering as `door`.
    faces: &'a [u8],
    every: u16,
}

/// The windows of one side: the outer and the inner layer of its wall, since an opening cuts one
/// plane only and the walls are two blocks thick.
fn window_rows(side: u8, s: &Shell) -> Vec<Op> {
    let (x0, x1, z0, z1) = walls_rect(s.w, s.d);
    let (face, idx, outer, inner) = match side {
        0 => (openings::Face::PosX, 3, x1, x1 - 1),
        1 => (openings::Face::NegX, 0, x0, x0 + 1),
        2 => (openings::Face::PosZ, 5, z1, z1 - 1),
        _ => (openings::Face::NegZ, 2, z0, z0 + 1),
    };
    [outer, inner]
        .into_iter()
        .map(|plane| {
            let mut of = [x0, 1, z0, x1, s.top, z1];
            of[idx] = plane;
            Op::Openings(openings::Openings {
                face,
                of: six(of),
                every: s.every,
                size: WINDOW,
                sill: WINDOW_SILL,
                mat: None,
                tone: 0,
            })
        })
        .collect()
}

/// The doorway: `DOOR_WIDTH` blocks along the wall, from the foundation's top up to `DOOR_TOP`,
/// through both layers of the wall on the door's side. It is cut last, so a window cannot be
/// cut into it.
fn door_cut(side: u8, w: i32, d: i32) -> Op {
    let (x0, x1, z0, z1) = walls_rect(w, d);
    let (zc, xc) = (d / 2, w / 2);
    let (lo_z, lo_x) = (zc - DOOR_WIDTH / 2, xc - DOOR_WIDTH / 2);
    let (hi_z, hi_x) = (lo_z + DOOR_WIDTH - 1, lo_x + DOOR_WIDTH - 1);
    let (from, to) = match side {
        0 => ([x1 - 1, 1, lo_z], [x1, DOOR_TOP, hi_z]),
        1 => ([x0, 1, lo_z], [x0 + 1, DOOR_TOP, hi_z]),
        2 => ([lo_x, 1, z1 - 1], [hi_x, DOOR_TOP, z1]),
        _ => ([lo_x, 1, z0], [hi_x, DOOR_TOP, z0 + 1]),
    };
    Op::Cut(cut::Cut { from: corner(from), to: corner(to) })
}

/// A walled building: a foundation, the walls with their inside cut out, a gable roof whose eaves
/// reach the footprint's edge, corner posts, the windows and the door.
fn shell(s: &Shell) -> Vec<Op> {
    let (x0, x1, z0, z1) = walls_rect(s.w, s.d);
    let mut ops = vec![
        block([0, 0, 0], [s.w - 1, 0, s.d - 1], FOUNDATION),
        block([x0, 1, z0], [x1, s.top, z1], s.walls),
        carve([x0 + WALL, 1, z0 + WALL], [x1 - WALL, s.top, z1 - WALL]),
        Op::Roof(roof::Roof {
            over: [0, 0, at16(s.w - 1), at16(s.d - 1)],
            at_y: at16(s.top + 1),
            style: roof::RoofStyle::Gable,
            along_x: true,
            mat: s.roof.to_string(),
            tone: 0,
        }),
        Op::Trim(trim::Trim {
            of: six([x0, 1, z0, x1, s.top, z1]),
            edges: trim::Edges::Corners,
            mat: s.post.to_string(),
            tone: 0,
        }),
    ];
    for &side in s.faces {
        ops.extend(window_rows(side, s));
    }
    ops.push(door_cut(s.door, s.w, s.d));
    ops
}

/// A well: a cobblestone ring 3 high, with a 4 by 4 shaft cut in its middle, a cobblestone floor
/// on the shaft's bottom and water in its top two layers. The ring seals the water on its sides.
fn well_ops(w: i32, d: i32) -> Vec<Op> {
    let (sx0, sx1) = (w / 2 - 2, w / 2 + 1);
    let (sz0, sz1) = (d / 2 - 2, d / 2 + 1);
    vec![
        block([0, 0, 0], [w - 1, WELL_TOP, d - 1], FOUNDATION),
        carve([sx0, 1, sz0], [sx1, WELL_TOP, sz1]),
        block([sx0, 1, sz0], [sx1, WELL_TOP, sz1], "water"),
    ]
}

/// The wall top of a house or a ruin: one storey or two, by the site's draw.
fn storey_top(seed: u64) -> i32 {
    if at(seed, T_STOREY, [0, 0, 0]).is_multiple_of(2) { ONE_STOREY } else { TWO_STOREYS }
}

/// The blocks a ruin keeps: its foundation whole, each wall column down to a share of its height,
/// the roof by block, and some stone gone mossy. A block is kept or dropped by its own place's
/// draw, so the decay is the same wherever the ruin stands.
fn decay(cells: Vec<([i32; 3], String)>, seed: u64, top: i32) -> Vec<([i32; 3], String)> {
    cells
        .into_iter()
        .filter_map(|(p, name)| {
            let [x, y, z] = p;
            let kept = if y == 0 {
                true
            } else if y > top {
                at(seed, T_ROOF_BLOCK, p) % 100 < RUIN_ROOF_KEPT
            } else {
                let pct = RUIN_WALL_MIN + at(seed, T_WALL_COLUMN, [x, 0, z]) % RUIN_WALL_SPAN;
                y <= top * pct as i32 / 100
            };
            if !kept {
                return None;
            }
            let name = match name.as_str() {
                "cobblestone" if at(seed, T_MOSS, p).is_multiple_of(RUIN_MOSSY) => "moss_cobblestone".to_string(),
                "stone_bricks" if at(seed, T_MOSS, p).is_multiple_of(RUIN_MOSSY) => "moss_stone_bricks".to_string(),
                _ => name,
            };
            Some((p, name))
        })
        .collect()
}

/// The blocks of a planned site, as `(position, block name)` sorted by position. The footprint is
/// the site's `min..max`; the floor sits on `pad_y` (the first block is at `pad_y + 1`). `biome`
/// is a biome id from `data/biomes.json`.
///
/// Empty when the biome takes no buildings, or when a recipe fails its checks, which the tests
/// rule out for every kind, size, door and biome that has a row.
pub fn build(site: &Site, biome: &str, pad_y: i32) -> Vec<([i32; 3], String)> {
    let Some(mats) = mats(biome, site.seed) else {
        return Vec::new();
    };
    let (w, d) = (site.max[0] - site.min[0], site.max[1] - site.min[1]);
    if w <= 0 || d <= 0 {
        return Vec::new();
    }
    let door = site.door % 4;
    let top = match site.kind {
        Kind::Cabin | Kind::Well => ONE_STOREY,
        Kind::House | Kind::Ruin => storey_top(site.seed),
    };
    let every = WINDOW_EVERY[(at(site.seed, T_WINDOWS, [0, 0, 0]) % 2) as usize];
    let ops = match site.kind {
        Kind::House | Kind::Ruin => shell(&Shell {
            w,
            d,
            top,
            door,
            walls: mats.walls,
            post: mats.post,
            roof: mats.roof,
            faces: &[2, 3],
            every,
        }),
        // A cabin is one room of logs: its windows go on the two sides, not the back.
        Kind::Cabin => shell(&Shell {
            w,
            d,
            top,
            door,
            walls: mats.post,
            post: mats.post,
            roof: mats.roof,
            faces: if door < 2 { &[2, 3] } else { &[0, 1] },
            every,
        }),
        Kind::Well => well_ops(w, d),
    };
    // a recipe that fails is a bug in this file, not a site to skip: debug builds and tests stop on
    // it, release leaves the site empty (vox-core has no log)
    let Some(palette) = palette() else {
        debug_assert!(false, "settlement palette failed");
        return Vec::new();
    };
    let recipe = Recipe {
        version: RECIPE_VERSION,
        scale: RecipeScale::World,
        seed: site.seed,
        size: [at16(w), GRID_HEIGHT, at16(d)],
        ops,
    };
    let built = match eval(&recipe, &palette) {
        Ok(b) => b,
        Err(errors) => {
            debug_assert!(false, "settlement recipe failed: {errors:?}");
            return Vec::new();
        }
    };
    let local = match level_cells(&built, &palette, [0, 0, 0]) {
        Ok(l) => l,
        Err(error) => {
            debug_assert!(false, "settlement cells failed: {error:?}");
            return Vec::new();
        }
    };
    let local = if site.kind == Kind::Ruin { decay(local, site.seed, top) } else { local };
    let origin = [site.min[0], pad_y.saturating_add(1), site.min[1]];
    local
        .into_iter()
        .map(|(p, name)| {
            let place = [
                origin[0].saturating_add(p[0]),
                origin[1].saturating_add(p[1]),
                origin[2].saturating_add(p[2]),
            ];
            (place, name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use vox_art::export::level::MAX_BUILD_CELLS;

    use crate::biome;
    use crate::planet::settlements::{CABIN, WELL};

    /// The biomes that have a row in `mats`, one per family and more.
    const BIOMES: [&str; 9] = ["meadow", "forest", "swamp", "jungle", "mountain", "alpine", "tundra", "desert", "savanna"];
    /// One biome from each family, for the heavier tests.
    const FAMILIES: [&str; 4] = ["meadow", "mountain", "desert", "savanna"];
    const KINDS: [Kind; 4] = [Kind::House, Kind::Cabin, Kind::Ruin, Kind::Well];
    const PAD: i32 = 60;

    /// A site of `kind` with footprint `size` (x, z), standing on pad level `PAD`.
    fn site(kind: Kind, size: [i32; 2], door: u8, seed: u64) -> Site {
        let min = [400, 200];
        Site { kind, tile: [5, 10], min, max: [min[0] + size[0], min[1] + size[1]], pad_y: PAD, door, seed }
    }

    /// The footprints a kind can have: the house's largest and smallest corners, or the fixed size.
    fn sizes(kind: Kind) -> Vec<[i32; 2]> {
        match kind {
            Kind::Cabin => vec![CABIN],
            Kind::Well => vec![WELL],
            Kind::House | Kind::Ruin => vec![[32, 24], [44, 32], [44, 24], [32, 32]],
        }
    }

    /// The cells of a build, keyed by their place inside the site: `(x, y, z)` from the footprint's
    /// low corner and the first block above the pad.
    fn local(s: &Site, cells: &[([i32; 3], String)]) -> BTreeMap<[i32; 3], String> {
        cells
            .iter()
            .map(|(p, name)| ([p[0] - s.min[0], p[1] - (s.pad_y + 1), p[2] - s.min[1]], name.clone()))
            .collect()
    }

    /// The block names the home world's palette lists, read from its `world.ron`.
    fn home_palette() -> Vec<String> {
        let text = include_str!("../../../../../data/worlds/home/world.ron");
        let list = text.split("palette: [").nth(1).and_then(|rest| rest.split(']').next()).unwrap_or("");
        list.split('"').enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, s)| s.to_string()).collect()
    }

    #[test]
    fn every_kind_builds_within_the_cap_and_the_footprint() {
        for kind in KINDS {
            for size in sizes(kind) {
                for seed in [1, 2] {
                    for door in 0..4 {
                        for biome in FAMILIES {
                            let s = site(kind, size, door, seed);
                            let cells = build(&s, biome, PAD);
                            assert!(!cells.is_empty(), "{kind:?} {size:?} {biome} door {door} seed {seed} built nothing");
                            assert!(
                                cells.len() <= MAX_BUILD_CELLS,
                                "{kind:?} {size:?} {biome}: {} cells, over the cap",
                                cells.len()
                            );
                            for (p, _) in &cells {
                                assert!(p[0] >= s.min[0] && p[0] < s.max[0], "{kind:?} x {p:?} outside the footprint");
                                assert!(p[2] >= s.min[1] && p[2] < s.max[1], "{kind:?} z {p:?} outside the footprint");
                                assert!(p[1] > PAD && p[1] <= PAD + 40, "{kind:?} y {p:?} outside pad+1..pad+40");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_build_is_the_same_every_time() {
        for kind in KINDS {
            let s = site(kind, sizes(kind)[0], 1, 9);
            assert_eq!(build(&s, "meadow", PAD), build(&s, "meadow", PAD), "{kind:?} differs between two builds");
        }
    }

    #[test]
    fn the_door_is_eight_high_and_four_wide_on_its_side() {
        for (kind, size) in [(Kind::House, [44, 32]), (Kind::Cabin, CABIN)] {
            for door in 0..4u8 {
                let s = site(kind, size, door, 3);
                let cells = local(&s, &build(&s, "meadow", PAD));
                let (w, d) = (size[0], size[1]);
                let (zc, xc) = (d / 2, w / 2);
                // The two layers of the door's wall, the four columns of the door and the two
                // columns either side of it, as (x, z) for a layer and an offset along the wall.
                let at_side = |layer: i32, along: i32| match door {
                    0 => (w - 4 + layer, along),
                    1 => (2 + layer, along),
                    2 => (along, d - 4 + layer),
                    _ => (along, 2 + layer),
                };
                let (lo, hi) = if door < 2 { (zc - 2, zc + 1) } else { (xc - 2, xc + 1) };
                for layer in 0..2 {
                    for along in lo..=hi {
                        let (x, z) = at_side(layer, along);
                        for y in 1..=DOOR_TOP {
                            assert!(!cells_has(&cells, [x, y, z]), "{kind:?} door {door}: a wall block at {:?}", [x, y, z]);
                        }
                        assert!(cells_has(&cells, [x, DOOR_TOP + 1, z]), "{kind:?} door {door}: no wall above the door");
                    }
                    for along in [lo - 1, hi + 1] {
                        let (x, z) = at_side(layer, along);
                        for y in 1..=4 {
                            assert!(cells_has(&cells, [x, y, z]), "{kind:?} door {door}: no wall beside the door at {:?}", [x, y, z]);
                        }
                    }
                }
            }
        }
    }

    /// Whether a local cell is filled.
    fn cells_has(cells: &BTreeMap<[i32; 3], String>, p: [i32; 3]) -> bool {
        cells.contains_key(&p)
    }

    #[test]
    fn a_house_and_a_cabin_are_open_inside() {
        // the room is air: nothing inside the two-thick walls (set in by the eaves) from the floor
        // up to the wall top
        for (kind, size) in [(Kind::House, [32, 24]), (Kind::Cabin, CABIN)] {
            let s = site(kind, size, 0, 3);
            let cells = build(&s, "meadow", PAD);
            let floor = PAD + 1;
            let inside = |p: &[i32; 3]| {
                let i = EAVE + WALL;
                p[0] >= s.min[0] + i && p[0] < s.max[0] - i && p[2] >= s.min[1] + i && p[2] < s.max[1] - i && p[1] > floor && p[1] <= floor + ONE_STOREY
            };
            let blocked: Vec<_> = cells.iter().filter(|(p, _)| inside(p)).take(3).collect();
            assert!(blocked.is_empty(), "{kind:?} has blocks inside: {blocked:?}");
        }
    }

    #[test]
    fn a_ruin_has_fewer_cells_than_its_house() {
        for seed in 1..=6 {
            let house = build(&site(Kind::House, [44, 32], 0, seed), "meadow", PAD).len();
            let ruin = build(&site(Kind::Ruin, [44, 32], 0, seed), "meadow", PAD).len();
            assert!(ruin < house, "seed {seed}: ruin {ruin} cells, house {house}");
            assert!(ruin > 0, "seed {seed}: the ruin is empty");
        }
    }

    #[test]
    fn every_block_a_kind_can_make_is_in_the_home_palette() {
        let palette = home_palette();
        assert!(palette.len() > 100, "the palette was not read: {} names", palette.len());
        for name in NAMES {
            assert!(palette.iter().any(|p| p == name), "{name} is not in data/worlds/home/world.ron");
        }
        for biome in BIOMES {
            assert!(biome::table().id(biome).is_some(), "{biome} is not in data/biomes.json");
            for kind in KINDS {
                for seed in 1..=3 {
                    let cells = build(&site(kind, sizes(kind)[0], 0, seed), biome, PAD);
                    assert!(!cells.is_empty(), "{kind:?} in {biome} built nothing");
                    for (_, name) in cells {
                        assert!(
                            palette.contains(&name),
                            "{kind:?} in {biome} makes {name}, which the home palette lacks"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_biome_without_a_row_builds_nothing() {
        for biome in ["sea", "beach", "ice_cap", "deep_ocean", "ash_wastes", "space"] {
            assert!(build(&site(Kind::House, [32, 24], 0, 1), biome, PAD).is_empty(), "{biome} built a house");
        }
    }

    #[test]
    fn the_long_walls_have_windows_in_both_layers() {
        // The house's long walls are the ones at z 2 and d - 3 (outer) and z 3 and d - 4 (inner).
        // A window's sill is 4 above the floor, so its blocks are at y 5 to 8, and the wall below
        // them is whole.
        let s = site(Kind::House, [44, 32], 0, 1);
        let cells = local(&s, &build(&s, "meadow", PAD));
        let (w, d) = (44, 32);
        for z in [2, 3, d - 4, d - 3] {
            let holes = (EAVE..=w - EAVE - 1)
                .flat_map(|x| (5..=8).map(move |y| [x, y, z]))
                .filter(|p| !cells_has(&cells, *p))
                .count();
            assert!(holes > 0, "no window cut in the wall at z {z}");
            for x in EAVE..=w - EAVE - 1 {
                assert!(cells_has(&cells, [x, 1, z]), "the wall at z {z} has a hole low down at x {x}");
            }
        }
    }

    #[test]
    fn a_well_has_water_in_the_top_two_layers_of_its_shaft() {
        let s = site(Kind::Well, WELL, 0, 1);
        let cells = local(&s, &build(&s, "meadow", PAD));
        assert_eq!(cells.len(), 432, "the ring is 12 by 12 by 3 with the shaft's 16 by 2 cut out and refilled with water");
        for x in 4..=7 {
            for z in 4..=7 {
                assert_eq!(cells.get(&[x, 0, z]).map(String::as_str), Some("cobblestone"), "the shaft floor at {x},{z}");
                for y in 1..=WELL_TOP {
                    assert_eq!(cells.get(&[x, y, z]).map(String::as_str), Some("water"), "water at {x},{y},{z}");
                }
            }
        }
    }

    #[test]
    #[ignore = "timing; run by hand: cargo test -p vox-core settlements::recipes::tests::build_timing -- --ignored --nocapture"]
    fn build_timing() {
        let mut sites = Vec::new();
        for i in 0..100u64 {
            let kind = KINDS[(i % 4) as usize];
            let size = sizes(kind)[(i as usize) % sizes(kind).len()];
            sites.push((site(kind, size, (i % 4) as u8, i + 1), FAMILIES[(i % 4) as usize]));
        }
        let started = std::time::Instant::now();
        let mut cells = 0;
        for (s, biome) in &sites {
            cells += build(s, biome, PAD).len();
        }
        let each = started.elapsed().as_secs_f64() * 1000.0 / sites.len() as f64;
        println!("settlements::recipes::build: {each:.3} ms a site, {cells} cells in {} sites", sites.len());
    }
}
