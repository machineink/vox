use super::*;
use serde_json::json;
use std::collections::HashSet;
use std::ops::RangeInclusive;

/// Solid by a hash of the cell, about one cell in `1/odds`, defined everywhere (so far out too).
struct Hashed(u64, u64);

impl NavWorld for Hashed {
    fn solid(&self, c: Cell) -> bool {
        let mut h = self.0 ^ (c[0] as u32 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h = (h ^ (c[1] as u32 as u64)).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        h = (h ^ (c[2] as u32 as u64)).wrapping_mul(0x1656_67B1_9E37_79F9);
        (h ^ (h >> 29)).is_multiple_of(self.1)
    }
}

fn box_agrees(w: &impl NavWorld, size: Size, lo: Cell, n: [i32; 3]) -> usize {
    let got = standable_box(w, size, lo, n).expect("a box");
    let mut standing = 0;
    for y in 0..n[1] {
        for z in 0..n[2] {
            for x in 0..n[0] {
                let c = [lo[0] + x, lo[1] + y, lo[2] + z];
                let want = standable(w, size, c);
                assert_eq!(got[((y * n[2] + z) * n[0] + x) as usize], want, "{size:?} at {c:?}");
                standing += usize::from(want);
            }
        }
    }
    standing
}

#[test]
fn a_box_agrees_with_standable_for_many_sizes_and_places() {
    let sizes = [
        Size::PLAYER,
        Size { half_width: 0.3, height: 1.5 },
        Size { half_width: 0.5, height: 1.0 },
        Size { half_width: 2.0, height: 4.0 },
        Size { half_width: 2.5, height: 9.0 },
        Size { half_width: MAX_HALF_WIDTH, height: MAX_HEIGHT },
    ];
    // near the origin, below it, and far out where f32 coordinates round
    let places = [[0, 0, 0], [-40, -33, -7], [1 << 20, 5, -(1 << 20)], [(1 << 24) - 9, -(1 << 24), 1 << 24]];
    let mut standing = 0;
    for (i, size) in sizes.into_iter().enumerate() {
        for (j, lo) in places.into_iter().enumerate() {
            let w = Hashed(i as u64 * 31 + j as u64, 4);
            standing += box_agrees(&w, size, lo, [24, 20, 16]);
        }
    }
    assert!(standing > 100, "the hashed worlds should have places to stand ({standing})");
}

#[test]
fn a_box_agrees_on_floors_and_ledges() {
    let mut s = HashSet::new();
    fill(&mut s, -20..=40, 0..=0, -20..=40);
    fill(&mut s, 5..=9, 1..=2, 0..=12);
    fill(&mut s, 14..=14, 1..=12, -3..=30);
    fill(&mut s, -6..=2, 9..=9, -6..=2);
    let w = Solid(s);
    let standing = box_agrees(&w, Size::PLAYER, [-8, -2, -8], [32, 24, 32]);
    assert!(standing > 300, "{standing}");
}

#[test]
fn a_box_refuses_what_it_cannot_answer() {
    let w = Hashed(1, 3);
    assert!(standable_box(&w, Size { half_width: 0.0, height: 2.0 }, [0; 3], [4; 3]).is_none());
    assert!(standable_box(&w, Size::PLAYER, [0; 3], [0, 4, 4]).is_none());
    assert!(standable_box(&w, Size::PLAYER, [0; 3], [MAX_BOX_SIDE + 1, 4, 4]).is_none());
    assert!(standable_box(&w, Size::PLAYER, [i32::MAX - 2, 0, 0], [4, 4, 4]).is_none());
    // the lowest row has no cell below it: never standable, as standable says
    let low = standable_box(&w, Size::PLAYER, [0, i32::MIN, 0], [4, 1, 4]).expect("a box");
    assert!(low.iter().all(|s| !s));
    // far out in y a feet row's span is empty while the row under it is still read
    box_agrees(&w, Size::PLAYER, [0, 1 << 30, 0], [1, 4, 1]);
    box_agrees(&w, Size::PLAYER, [-3, (1 << 30) - 2, 5], [8, 8, 8]);
    // the lowest rows: no cell under the first, the rest stand on solid ground at i32::MIN
    struct Bottom;
    impl NavWorld for Bottom {
        fn solid(&self, c: Cell) -> bool {
            c[1] == i32::MIN
        }
    }
    box_agrees(&Bottom, Size::PLAYER, [0, i32::MIN, 0], [4, 4, 4]);
    // far out, where f32 coordinates round by 128 blocks, the box still agrees
    let big = Size { half_width: MAX_HALF_WIDTH, height: MAX_HEIGHT };
    box_agrees(&w, big, [(1 << 30) + 56, 0, (1 << 30) - 4], [16, 8, 16]);
    box_agrees(&w, Size::PLAYER, [i32::MAX - 64, 0, i32::MAX - 40], [32, 8, 16]);
}

struct Solid(HashSet<Cell>);

impl NavWorld for Solid {
    fn solid(&self, c: Cell) -> bool {
        self.0.contains(&c)
    }
}

/// Mark every cell in the inclusive ranges solid.
fn fill(s: &mut HashSet<Cell>, x: RangeInclusive<i32>, y: RangeInclusive<i32>, z: RangeInclusive<i32>) {
    for a in x.clone() {
        for b in y.clone() {
            for c in z.clone() {
                s.insert([a, b, c]);
            }
        }
    }
}

fn world(lay: impl FnOnce(&mut HashSet<Cell>)) -> Solid {
    let mut s = HashSet::new();
    lay(&mut s);
    Solid(s)
}

fn walk(w: &Solid, moves: Moves, at: Cell) -> Vec<(Cell, f32)> {
    let mut out = Vec::new();
    neighbours(w, Size::PLAYER, moves, at, &mut out);
    out
}

fn cost_to(out: &[(Cell, f32)], cell: Cell) -> Option<f32> {
    out.iter().find(|(c, _)| *c == cell).map(|(_, k)| *k)
}

#[test]
fn player_moves_are_the_design_numbers() {
    assert_eq!(Moves::PLAYER, Moves { step: 2, drop: 12, lift: STEP_UP });
}

#[test]
fn flat_floor_gives_eight_neighbours() {
    let w = world(|s| fill(s, -3..=3, -1..=-1, -3..=3));
    let out = walk(&w, Moves::PLAYER, [0, 0, 0]);
    assert_eq!(out.len(), 8);
    assert_eq!(cost_to(&out, [1, 0, 0]), Some(STRAIGHT));
    assert_eq!(cost_to(&out, [1, 0, 1]), Some(DIAGONAL));
}

#[test]
fn two_cell_step_is_taken() {
    // a ledge whose top is two cells above the floor, from x = 2. The player's box is three
    // cells wide, so the cell beside the ledge (x = 1) is only standable on the ledge's top.
    let w = world(|s| {
        fill(s, -3..=5, -1..=-1, -3..=3);
        fill(s, 2..=5, 0..=1, -3..=3);
    });
    assert!(standable(&w, Size::PLAYER, [0, 0, 0]), "the start is standable");
    let out = walk(&w, Moves::PLAYER, [0, 0, 0]);
    assert_eq!(cost_to(&out, [1, 0, 0]), None);
    assert_eq!(cost_to(&out, [1, 2, 0]), Some(STRAIGHT + 2.0 * STEP_COST));
}

#[test]
fn three_cell_wall_is_refused() {
    let w = world(|s| {
        fill(s, -3..=5, -1..=-1, -3..=3);
        fill(s, 2..=2, 0..=2, -3..=3);
    });
    assert!(standable(&w, Size::PLAYER, [0, 0, 0]), "the start is standable");
    let out = walk(&w, Moves::PLAYER, [0, 0, 0]);
    assert!(out.iter().all(|(c, _)| c[0] != 1), "{out:?}");
}

#[test]
fn standing_needs_ground_somewhere_under_the_box() {
    let w = world(|s| fill(s, -3..=0, -1..=-1, -3..=3));
    // the middle over air, the box's edge over the floor's last column: standing, as a body is
    assert!(standable(&w, Size::PLAYER, [1, 0, 0]));
    // nothing under the box at all
    assert!(!standable(&w, Size::PLAYER, [2, 0, 0]));
}

#[test]
fn drop_of_twelve_is_taken_and_eleven_is_refused() {
    // a platform whose last column is x = 0 (its top at y = 12), and lower ground at y = -1
    // from x = 1. From x = 1 (standing on the platform's edge) the next cell has nothing under
    // its box until the lower ground, 12 cells down.
    let w = world(|s| {
        fill(s, -5..=0, 11..=11, -5..=5);
        fill(s, 1..=5, -1..=-1, -5..=5);
    });
    assert!(standable(&w, Size::PLAYER, [1, 12, 0]), "the start is standable");
    let out = walk(&w, Moves::PLAYER, [1, 12, 0]);
    assert_eq!(cost_to(&out, [2, 0, 0]), Some(STRAIGHT + 12.0 * DROP_COST));
    let short = Moves { drop: 11, ..Moves::PLAYER };
    assert_eq!(cost_to(&walk(&w, short, [1, 12, 0]), [2, 0, 0]), None);
}

#[test]
fn diagonal_past_a_corner_is_refused() {
    // no floor under (1, 0, 0)'s whole box, so it is not standable; the diagonal target
    // (1, 0, 1) has floor under its box's far row and is refused only by the corner rule
    let hole = world(|s| {
        fill(s, -3..=3, -1..=-1, -3..=3);
        for x in 0..=2 {
            for z in -1..=1 {
                s.remove(&[x, -1, z]);
            }
        }
    });
    assert!(standable(&hole, Size::PLAYER, [0, 0, 0]), "the start is standable");
    assert!(standable(&hole, Size::PLAYER, [1, 0, 1]), "the target is standable");
    assert!(!standable(&hole, Size::PLAYER, [1, 0, 0]));
    assert_eq!(cost_to(&walk(&hole, Moves::PLAYER, [0, 0, 0]), [1, 0, 1]), None);
    let solid = world(|s| fill(s, -3..=3, -1..=-1, -3..=3));
    assert_eq!(cost_to(&walk(&solid, Moves::PLAYER, [0, 0, 0]), [1, 0, 1]), Some(DIAGONAL));
}

#[test]
fn player_needs_eight_cells_of_air() {
    // a ceiling whose underside is 7 cells above the floor's top is in the body's way;
    // one 8 cells above is not
    let under = |bottom: i32| {
        world(|s| {
            fill(s, -4..=4, -1..=-1, -4..=4);
            fill(s, -4..=4, bottom..=bottom, -4..=4);
        })
    };
    assert!(!standable(&under(7), Size::PLAYER, [0, 0, 0]));
    assert!(standable(&under(8), Size::PLAYER, [0, 0, 0]));
}

#[test]
fn a_step_needs_headroom_for_the_lift() {
    // the step of two_cell_step_is_taken, with a beam 9 cells up over the column behind the
    // start only: both ends are standable, but the body lifted by STEP_UP (2.1) to climb
    // would put its head into the beam, so Body::travel would not take the step
    let w = world(|s| {
        fill(s, -3..=5, -1..=-1, -3..=3);
        fill(s, 2..=5, 0..=1, -3..=3);
        fill(s, -1..=-1, 9..=9, -3..=3);
    });
    assert!(standable(&w, Size::PLAYER, [0, 0, 0]));
    assert!(standable(&w, Size::PLAYER, [1, 2, 0]));
    assert_eq!(cost_to(&walk(&w, Moves::PLAYER, [0, 0, 0]), [1, 2, 0]), None);
}

#[test]
fn a_drop_needs_a_clear_way_off_and_down() {
    // the drop of drop_of_twelve_is_taken_and_eleven_is_refused, with a branch 3 cells above
    // the platform over the target's column only: the landing is standable, but the body
    // walking off at its own height would hit the branch
    let w = world(|s| {
        fill(s, -5..=0, 11..=11, -5..=5);
        fill(s, 1..=5, -1..=-1, -5..=5);
        fill(s, 3..=3, 15..=15, -5..=5);
    });
    assert!(standable(&w, Size::PLAYER, [1, 12, 0]));
    assert!(standable(&w, Size::PLAYER, [2, 0, 0]));
    assert_eq!(cost_to(&walk(&w, Moves::PLAYER, [1, 12, 0]), [2, 0, 0]), None);
}

#[test]
fn sizes_past_the_caps_are_never_standable() {
    let w = world(|s| fill(s, -40..=40, -1..=-1, -40..=40));
    assert!(!standable(&w, Size { half_width: 9.0, height: 7.2 }, [0, 0, 0]));
    assert!(!standable(&w, Size { half_width: 1.2, height: f32::INFINITY }, [0, 0, 0]));
    assert!(!standable(&w, Size { half_width: f32::NAN, height: 7.2 }, [0, 0, 0]));
}

fn search(max_nodes: u32) -> Search {
    Search { max_nodes, heuristic_weight: 1.0 }
}

fn route(w: &Solid, cost: impl Fn(Cell) -> Option<f32>, from: Cell, to: Cell, s: Search) -> Option<PathResult> {
    find_path(w, Size::PLAYER, Moves::PLAYER, cost, from, to, s)
}

fn unit(_: Cell) -> Option<f32> {
    Some(1.0)
}

/// A world that answers standable itself, as a cache would: here only the row z = 0.
struct OneRow(Solid);

impl NavWorld for OneRow {
    fn solid(&self, c: Cell) -> bool {
        self.0.solid(c)
    }
    fn standable(&self, size: Size, feet: Cell) -> bool {
        feet[2] == 0 && standable(&self.0, size, feet)
    }
}

#[test]
fn the_search_asks_the_world_for_standable_cells() {
    let w = OneRow(world(|s| fill(s, -10..=10, -1..=-1, -10..=10)));
    let p = find_path(&w, Size::PLAYER, Moves::PLAYER, unit, [0, 0, 0], [5, 0, 3], search(1000)).unwrap();
    assert!(p.partial, "z = 3 is not standable here");
    assert!(p.cells.iter().all(|c| c[2] == 0), "{:?}", p.cells);
    assert_eq!(p.cells.last(), Some(&[5, 0, 0]));
}

#[test]
fn edge_cases_of_the_search() {
    let w = world(|s| fill(s, -10..=10, -1..=-1, -10..=10));
    let same = route(&w, unit, [0, 0, 0], [0, 0, 0], search(0)).unwrap();
    assert_eq!((same.cells, same.partial), (vec![[0, 0, 0]], false));
    let none = route(&w, unit, [0, 0, 0], [5, 0, 0], search(0)).unwrap();
    assert_eq!((none.cells, none.partial, none.expanded), (vec![[0, 0, 0]], true, 0));
    let huge = Search { max_nodes: u32::MAX, heuristic_weight: f32::NAN };
    assert_eq!((huge.limit(), huge.weight()), (MAX_SEARCH_NODES, 1.0));
    assert_eq!(Search { max_nodes: 1, heuristic_weight: 9.0 }.weight(), 4.0);
    // zero, negative and NaN costs are walls, like None
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let p = route(&w, |c| if c[0] == 3 { Some(bad) } else { Some(1.0) }, [0, 0, 0], [5, 0, 0], search(5000)).unwrap();
        assert!(p.partial, "{bad}");
    }
    // a goal in the air is never reached
    assert!(route(&w, unit, [0, 0, 0], [5, 4, 0], search(5000)).unwrap().partial);
}

#[test]
fn straight_line_on_a_flat_floor() {
    let w = world(|s| fill(s, -10..=10, -1..=-1, -10..=10));
    let p = route(&w, unit, [0, 0, 0], [5, 0, 0], search(1000)).expect("a path");
    assert!(!p.partial);
    assert_eq!(p.cells.first(), Some(&[0, 0, 0]));
    assert_eq!(p.cells.last(), Some(&[5, 0, 0]));
    assert_eq!(p.cells.len(), 6, "{:?}", p.cells);
    assert!(
        p.cells.windows(2).all(|pair| {
            let (a, b) = (pair[0], pair[1]);
            a[1] == b[1] && (a[0] - b[0]).abs() <= 1 && (a[2] - b[2]).abs() <= 1 && a != b
        }),
        "{:?}",
        p.cells
    );
}

#[test]
fn detour_round_a_wall() {
    let w = world(|s| {
        fill(s, -10..=10, -1..=-1, -10..=10);
        fill(s, 2..=2, 0..=2, -3..=3);
    });
    let p = route(&w, unit, [0, 0, 0], [4, 0, 0], search(1000)).expect("a path");
    assert!(!p.partial);
    assert_eq!(p.cells.last(), Some(&[4, 0, 0]));
    assert!(!p.cells.iter().any(|c| c[0] == 2 && (-3..=3).contains(&c[2])), "{:?}", p.cells);
    assert!(p.cells.len() > 5, "{:?}", p.cells);
}

#[test]
fn walled_off_goal_gives_a_partial_path_to_the_nearest_cell() {
    // the player's box is about 2.4 blocks wide, so a wall at x = 2 would also stop x = 1;
    // at x = 3 the last standable cells on this side are x = 1
    let w = world(|s| {
        fill(s, -10..=10, -1..=-1, -10..=10);
        fill(s, 3..=3, 0..=2, -10..=10);
    });
    let p = route(&w, unit, [0, 0, 0], [5, 0, 0], search(MAX_SEARCH_NODES)).expect("a path");
    assert!(p.partial);
    assert_eq!(p.cells.first(), Some(&[0, 0, 0]));
    assert_eq!(p.cells.last(), Some(&[1, 0, 0]), "{:?}", p.cells);
}

#[test]
fn node_cap_gives_a_partial_path_within_the_cap() {
    // the floor runs well past the goal, so a row of straight moves is what the search expands
    let w = world(|s| fill(s, -40..=40, -1..=-1, -40..=40));
    let p = route(&w, unit, [0, 0, 0], [30, 0, 0], search(10)).expect("a path");
    assert!(p.partial);
    assert_eq!(p.expanded, 10);
    assert_eq!(p.cells.first(), Some(&[0, 0, 0]));
    assert_eq!(p.cells.last(), Some(&[9, 0, 0]), "{:?}", p.cells);
}

#[test]
fn same_search_gives_the_same_answer() {
    let w = world(|s| {
        fill(s, -10..=10, -1..=-1, -10..=10);
        fill(s, 2..=2, 0..=2, -3..=3);
    });
    let a = route(&w, unit, [0, 0, 0], [4, 0, 0], search(1000));
    assert_eq!(a, route(&w, unit, [0, 0, 0], [4, 0, 0], search(1000)));
    let b = route(&w, unit, [0, 0, 0], [5, 0, 0], search(20));
    assert_eq!(b, route(&w, unit, [0, 0, 0], [5, 0, 0], search(20)));
}

#[test]
fn a_cost_of_none_forces_the_long_way_round() {
    // a wall at x = 2 with two gaps: z -1..=1 (the short way) and z 7..=9. The short gap's
    // cells cost None, so the path must take the long one.
    let w = world(|s| {
        fill(s, -10..=10, -1..=-1, -10..=10);
        fill(s, 2..=2, 0..=2, -10..=-2);
        fill(s, 2..=2, 0..=2, 2..=6);
        fill(s, 2..=2, 0..=2, 10..=10);
    });
    let blocked = |c: Cell| if c[0] == 2 && (-1..=1).contains(&c[2]) { None } else { Some(1.0) };
    let p = route(&w, blocked, [0, 0, 0], [4, 0, 0], search(MAX_SEARCH_NODES)).expect("a path");
    assert!(!p.partial);
    assert_eq!(p.cells.last(), Some(&[4, 0, 0]));
    assert!(!p.cells.iter().any(|c| c[0] == 2 && (-1..=1).contains(&c[2])), "{:?}", p.cells);
    assert!(p.cells.iter().any(|c| c[0] == 2 && (7..=9).contains(&c[2])), "{:?}", p.cells);
}

#[test]
fn a_start_that_is_not_standable_gives_none() {
    let w = world(|s| fill(s, -10..=10, -1..=-1, -10..=10));
    assert!(route(&w, unit, [0, 5, 0], [4, 0, 0], search(100)).is_none());
}

/// The design's walker example (docs/design/ai-navigation.md section 3).
const WALKER: &str = r#"{ "profile": "walker", "version": 1,
  "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
  "swims": false, "opens_doors": true,
  "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
  "tags": { "burnable": 1.2 },
  "blocks": { "cobblestone": 0.6, "mud": 4.0, "acme-castle:carpet": 0.8 },
  "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
  "smooth": true }"#;

const REAL_BLOCKS: &str = include_str!("../../../../data/blocks.json");

/// The walker with `edit` applied to its JSON, then parsed.
fn edited(edit: impl FnOnce(&mut Value)) -> Result<Profile, String> {
    let mut v: Value = serde_json::from_str(WALKER).unwrap();
    edit(&mut v);
    Profile::parse(&v.to_string())
}

fn walker() -> Profile {
    Profile::parse(WALKER).expect("the walker parses")
}

fn palette(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_design_example_parses() {
    let p = walker();
    assert_eq!(p.id, "walker");
    assert_eq!((p.half_width_m, p.height_m, p.step_m, p.drop_m), (0.3, 1.8, 0.525, 3.0));
    assert!(!p.swims && p.opens_doors && p.smooth);
    assert_eq!(p.flags.get("burning"), Some(&Cost::Never));
    assert_eq!(p.flags.get("slow"), Some(&Cost::Times(2.0)));
    assert_eq!(p.tags.get("burnable"), Some(&Cost::Times(1.2)));
    assert_eq!(p.blocks.get("acme-castle:carpet"), Some(&Cost::Times(0.8)));
    assert_eq!((p.search_radius_m, p.max_nodes, p.heuristic_weight), (64.0, 8192, 1.2));
}

#[test]
fn defaults_fill_the_optional_keys() {
    let p = edited(|v| {
        let top = v.as_object_mut().unwrap();
        for k in ["swims", "opens_doors", "smooth", "flags", "tags", "blocks"] {
            top.remove(k);
        }
        v["search"].as_object_mut().unwrap().remove("heuristic_weight");
    })
    .expect("optional keys may be left out");
    assert!(!p.swims && !p.opens_doors && !p.smooth);
    assert!(p.flags.is_empty() && p.tags.is_empty() && p.blocks.is_empty());
    assert_eq!(p.heuristic_weight, DEFAULT_HEURISTIC_WEIGHT);
}

#[test]
fn each_refusal_holds() {
    let long = format!("{WALKER}{}", " ".repeat(PROFILE_MAX_BYTES));
    assert!(Profile::parse(&long).is_err(), "text over 16 KiB");
    assert!(edited(|v| v["speed"] = json!(1)).is_err(), "unknown top-level key");
    assert!(edited(|v| v["search"]["depth"] = json!(1)).is_err(), "unknown search key");
    assert!(edited(|v| v["version"] = json!(2)).is_err(), "version other than 1");
    assert!(edited(|v| { v.as_object_mut().unwrap().remove("half_width_m"); }).is_err(), "missing key");
    assert!(edited(|v| v["half_width_m"] = json!(2.5)).is_err(), "half_width_m above 2");
    assert!(edited(|v| v["height_m"] = json!(0.1)).is_err(), "height_m below 0.25");
    assert!(edited(|v| v["search"]["max_nodes"] = json!(100_000)).is_err(), "max_nodes above 32768");
    assert!(edited(|v| v["search"]["max_nodes"] = json!(8192.5)).is_err(), "max_nodes not whole");
    assert!(edited(|v| v["search"]["heuristic_weight"] = json!(0.5)).is_err(), "weight below 1");
    assert!(edited(|v| v["flags"]["fire"] = json!("never")).is_err(), "flag name not in the list");
    assert!(edited(|v| v["tags"]["Burn!"] = json!(1.0)).is_err(), "tag name");
    assert!(edited(|v| v["blocks"]["a:b:c"] = json!(1.0)).is_err(), "block name with two colons");
    assert!(edited(|v| v["blocks"]["mud"] = json!(0.0)).is_err(), "cost below 0.1");
    assert!(edited(|v| v["blocks"]["mud"] = json!("always")).is_err(), "cost as other text");
    assert!(edited(|v| v["profile"] = json!("Walker")).is_err(), "profile id in capitals");
    assert!(edited(|v| v["tags"] = Value::Object((0..65).map(|i| (format!("t{i}"), json!(1.0))).collect())).is_err(), "65 entries");
}

#[test]
fn size_moves_and_search_come_from_the_metres() {
    let p = walker();
    assert_eq!(p.size(), Size::PLAYER);
    // 0.525 m is 2.1 blocks: two whole cells of climb, the body's lift, as Moves::PLAYER
    assert_eq!(p.moves(), Moves::PLAYER);
    assert_eq!(Moves::PLAYER.step, 2);
    assert_eq!(p.moves_at(crate::Scale::Half), Moves::player(crate::Scale::Half));
    assert_eq!(Moves::player(crate::Scale::Half).step, 1);
    assert_eq!(Moves::player(crate::Scale::Quarter), Moves::PLAYER);
    assert_eq!(p.size_at(crate::Scale::Quarter), Size::PLAYER);
    assert_eq!(p.search(), Search { max_nodes: 8192, heuristic_weight: 1.2 });
}

#[test]
fn name_beats_tag_beats_flag() {
    let real = |p: &Profile, names: &[&str]| CostTable::from_palette(p, &palette(names), REAL_BLOCKS).unwrap();
    // the walker's blocks entry for cobblestone, against nothing else
    assert_eq!(real(&walker(), &["cobblestone"]).cost(1), Some(0.6));
    // a name beats the planks' burnable tag (1.2)
    let by_name = edited(|v| v["blocks"]["planks"] = json!(0.6)).unwrap();
    assert_eq!(real(&by_name, &["planks"]).cost(1), Some(0.6));
    // the tag beats a block flag: planks has a `burn` key and the walker tags it 1.2
    let flagged = edited(|v| v["flags"]["burn"] = json!(3.0)).unwrap();
    assert_eq!(real(&flagged, &["planks"]).cost(1), Some(1.2));
    // with no tag, the block flag applies
    let flag_only = edited(|v| {
        v["tags"] = json!({});
        v["flags"]["burn"] = json!(3.0);
    })
    .unwrap();
    assert_eq!(real(&flag_only, &["planks"]).cost(1), Some(3.0));
}

#[test]
fn never_gives_none_and_beats_numbers_in_a_tag() {
    let never_tag = edited(|v| v["tags"]["burnable"] = json!("never")).unwrap();
    let t = CostTable::from_palette(&never_tag, &palette(&["planks"]), REAL_BLOCKS).unwrap();
    assert_eq!(t.cost(1), None);
    // two tags on one block: the dearer rule wins, and "never" beats any number
    let two = r#"{"blocks":[{"name":"x","tags":["a","b"]}]}"#;
    let p = edited(|v| v["tags"] = json!({"a": 0.5, "b": 2.0})).unwrap();
    assert_eq!(CostTable::from_palette(&p, &palette(&["x"]), two).unwrap().cost(1), Some(2.0));
    let p = edited(|v| v["tags"] = json!({"a": 0.5, "b": "never"})).unwrap();
    assert_eq!(CostTable::from_palette(&p, &palette(&["x"]), two).unwrap().cost(1), None);
}

#[test]
fn air_and_unknown_ids_cost_one() {
    let t = CostTable::from_palette(&walker(), &palette(&["stone", "not-a-block"]), REAL_BLOCKS).unwrap();
    assert_eq!(t.cost(0), Some(1.0), "air");
    assert_eq!(t.cost(1), Some(1.0), "stone has no rule");
    assert_eq!(t.cost(2), Some(1.0), "a name blocks.json does not know");
    assert_eq!(t.cost(9), Some(1.0), "past the palette");
}

#[test]
fn the_walker_on_real_blocks() {
    let names = palette(&["planks", "cobblestone", "stone"]);
    let t = CostTable::from_palette(&walker(), &names, REAL_BLOCKS).unwrap();
    assert_eq!((t.cost(0), t.cost(1), t.cost(2), t.cost(3)), (Some(1.0), Some(1.2), Some(0.6), Some(1.0)));
}

#[test]
fn a_shaped_variant_takes_its_base_rule() {
    let names = palette(&["planks_slab_bottom", "cobblestone_slab_top", "stone_slab_bottom"]);
    let t = CostTable::from_palette(&walker(), &names, REAL_BLOCKS).unwrap();
    assert_eq!((t.cost(1), t.cost(2), t.cost(3)), (Some(1.2), Some(0.6), Some(1.0)));
}

#[test]
fn a_zero_glow_is_no_glow() {
    let mut p = walker();
    p.flags.insert("glow".into(), Cost::Never);
    let t = CostTable::from_palette(&p, &palette(&["switch_lamp", "stone"]), REAL_BLOCKS).unwrap();
    assert_eq!((t.cost(1), t.cost(2)), (Some(1.0), Some(1.0)));
    // the lantern's glow is 4.0
    let t = CostTable::from_palette(&p, &palette(&["lantern"]), REAL_BLOCKS).unwrap();
    assert_eq!(t.cost(1), None);
}

#[test]
fn a_pack_name_is_accepted_and_costed() {
    let t = CostTable::from_palette(&walker(), &palette(&["acme-castle:carpet"]), REAL_BLOCKS).unwrap();
    assert_eq!(t.cost(1), Some(0.8));
}

#[test]
fn a_palette_too_big_for_u16_is_refused() {
    let names = vec!["stone".to_string(); 65_536];
    assert!(CostTable::from_palette(&walker(), &names, REAL_BLOCKS).is_err());
}

#[test]
fn cell_text_reads_a_cell_and_refuses_the_rest() {
    assert_eq!(super::cell_text("cell:1,-2,30"), Some([1, -2, 30]));
    assert_eq!(super::cell_text("cell:1,2"), None);
    assert_eq!(super::cell_text("garden"), None);
}
