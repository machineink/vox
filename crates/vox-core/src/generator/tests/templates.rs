//! Templates, placements, the ground policies, scatter and the place generator.

use super::super::*;
use crate::world::{Bounds, CHUNK, World};
use std::sync::Arc;

fn palette() -> Vec<String> {
    ["stone", "planks", "cobblestone", "log", "grass"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// A 6 × 4 × 5 cabin: a cobblestone floor, planks walls, a log at one corner (so a turn shows),
/// a door anchor on its north side and a spawn inside.
fn cabin(ground: GroundPolicy, surround: Surround) -> Template {
    let spec = TemplateSpec {
        name: "cabin".into(),
        size: [6, 4, 5],
        palette: vec!["cobblestone".into(), "planks".into(), "log".into()],
        anchors: vec![
            Anchor {
                name: "door".into(),
                kind: AnchorKind::Door,
                at: [2, 0, 0],
                facing: Facing::North,
            },
            Anchor {
                name: "bed".into(),
                kind: AnchorKind::Spawn,
                at: [4, 1, 3],
                facing: Facing::East,
            },
        ],
        tags: vec!["cabin".into()],
        ground,
        surround,
        slots: vec![
            Slot {
                name: "wall".into(),
                block: "planks".into(),
            },
            Slot {
                name: "stilt".into(),
                block: "log".into(),
            },
        ],
    };
    let mut chunk = Chunk::default();
    for x in 0..6 {
        for z in 0..5 {
            chunk.set([x, 0, z], 1); // floor
            if x == 0 || x == 5 || z == 0 || z == 4 {
                for y in 1..4 {
                    chunk.set([x, y, z], 2); // walls
                }
            }
        }
    }
    chunk.set([2, 1, 0], 0);
    chunk.set([2, 2, 0], 0); // the doorway
    chunk.set([0, 3, 0], 3); // a log at the north-west corner's top
    Template::new(spec, [(ChunkKey([0, 0, 0]), chunk)]).unwrap()
}

fn clear(radius: i32) -> Surround {
    Surround {
        radius,
        mode: SurroundMode::Clear,
    }
}

#[test]
fn a_template_is_checked() {
    let mut t = cabin(GroundPolicy::Pad, clear(4)).spec.clone();
    assert!(Template::new(t.clone(), []).is_ok());
    t.size = [0, 4, 4];
    assert!(Template::new(t.clone(), []).is_err(), "a side of 0");
    t.size = [6, 4, 5];
    t.anchors[0].at = [9, 0, 0];
    assert!(Template::new(t.clone(), []).is_err(), "an anchor outside");
    t = cabin(GroundPolicy::Pad, clear(4)).spec.clone();
    t.slots[0].block = "gold_block".into();
    assert!(
        Template::new(t.clone(), []).is_err(),
        "a slot with no palette entry"
    );
    t = cabin(GroundPolicy::Stilts, clear(4)).spec.clone();
    t.slots.retain(|s| s.name != "stilt");
    assert!(
        Template::new(t.clone(), []).is_err(),
        "stilts without a stilt slot"
    );
    let mut stray = Chunk::default();
    stray.set([20, 0, 0], 1);
    let ok = cabin(GroundPolicy::Pad, clear(4)).spec.clone();
    assert!(
        Template::new(ok.clone(), [(ChunkKey([0, 0, 0]), stray)]).is_err(),
        "a block outside the box"
    );
    let mut past = Chunk::default();
    past.set([1, 1, 1], 9);
    assert!(
        Template::new(ok, [(ChunkKey([0, 0, 0]), past)]).is_err(),
        "an id past the palette"
    );
}

#[test]
fn all_eight_transforms_are_bijections_that_carry_the_anchors_and_facings() {
    let t = Arc::new(cabin(GroundPolicy::Pad, clear(4)));
    let cells = t.cells();
    let mut seen_sizes = std::collections::BTreeSet::new();
    let mut seen_corner = std::collections::BTreeSet::new();
    for turns in 0..4 {
        for mirror in [false, true] {
            let p = Placement {
                template: t.clone(),
                at: [100, 20, -50],
                transform: Transform { turns, mirror },
                swaps: vec![],
            };
            let size = p.size();
            seen_sizes.insert(size);
            // every cell lands in the transformed box, and no two share one
            let mut spots = std::collections::BTreeSet::new();
            for &(c, id) in &cells {
                let w = p.world_cell(c);
                assert!(
                    (0..3).all(|i| w[i] >= p.at[i] && w[i] < p.at[i] + i64::from(size[i])),
                    "{turns} {mirror} {c:?}"
                );
                assert!(spots.insert(w), "two cells on {w:?}");
                if id == 3 {
                    seen_corner.insert((size, [w[0] - p.at[0], w[1] - p.at[1], w[2] - p.at[2]])); // the marker log, in its box
                }
            }
            let (min, max) = p.footprint();
            assert_eq!(
                [max[0] - min[0], max[1] - min[1]],
                [i64::from(size[0]), i64::from(size[2])]
            );
            // the door is still on the footprint's edge, facing out of it
            let door = p.anchors().into_iter().find(|a| a.name == "door").unwrap();
            let (dx, dz) = (door.at[0], door.at[2]);
            let on_edge = match door.facing {
                Facing::North => dz == min[1],
                Facing::South => dz == max[1] - 1,
                Facing::West => dx == min[0],
                Facing::East => dx == max[0] - 1,
            };
            assert!(
                on_edge,
                "turns {turns} mirror {mirror}: door {door:?} not on its facing's edge of {min:?}..{max:?}"
            );
        }
    }
    assert_eq!(seen_sizes.len(), 2, "a quarter turn swaps x and z");
    assert_eq!(
        seen_corner.len(),
        8,
        "the marker lands somewhere different under each transform"
    );
    // four turns are the identity
    let c = [1, 2, 3];
    assert_eq!(
        Transform {
            turns: 4 % 4,
            mirror: false
        }
        .cell(c, [6, 4, 5]),
        c
    );
    let mut f = Facing::North;
    for _ in 0..4 {
        f = f.turned();
    }
    assert_eq!(f, Facing::North);
    // the seed picks every transform, and the same one each time
    let all: std::collections::BTreeSet<_> = (0..200u64)
        .map(|s| {
            (
                Transform::from_seed(s).turns,
                Transform::from_seed(s).mirror,
            )
        })
        .collect();
    assert_eq!(all.len(), 8);
    assert_eq!(Transform::from_seed(42), Transform::from_seed(42));
}

#[test]
fn slot_swaps_change_the_block_and_unknown_names_leave_it_out() {
    let t = Arc::new(cabin(GroundPolicy::Pad, clear(4)));
    let pal = palette();
    let plain = Placement {
        template: t.clone(),
        at: [0, 0, 0],
        transform: Transform::default(),
        swaps: vec![],
    };
    assert_eq!(plain.ids(&pal), [3, 2, 4]);
    let swapped = Placement {
        swaps: vec![("wall".into(), "stone".into())],
        ..plain.clone()
    };
    assert_eq!(swapped.ids(&pal), [3, 1, 4]);
    let lost = Placement {
        swaps: vec![("wall".into(), "lava".into())],
        ..plain
    };
    assert_eq!(
        lost.ids(&pal),
        [3, 0, 4],
        "a block the world lacks is left out"
    );
}

/// A plain of stone to 10, the cabin on it at `y`, and nothing else.
fn world_with(t: Template, y: i64, scatter: bool) -> (World, Placement) {
    let pal = palette();
    let flat = Flat {
        block: "stone".into(),
        height: 10,
    };
    let p = Placement {
        template: Arc::new(t),
        at: [10, y, 10],
        transform: Transform::default(),
        swaps: vec![],
    };
    let mut stack = vec![
        flat.ground_layer(&pal),
        Box::new(TemplatePlacements::new(&[p.clone()], &pal, [0, 0])) as Box<dyn Layer>,
    ];
    if scatter {
        stack.push(Box::new(Scatter::new(&pal, "grass", 700, 5)));
    }
    let mut w = World::new(
        Bounds {
            lo: [-32, 0, -32],
            hi: [96, 64, 96],
        },
        10,
    );
    Layers::new(stack).fill(&mut w);
    (w, p)
}

fn top_of(w: &World, x: i32, z: i32) -> i32 {
    (0..64).rev().find(|&y| w.get([x, y, z]) == 1).unwrap_or(-1)
}

#[test]
fn a_pad_levels_the_ground_under_the_template_and_eases_out_over_the_skirt() {
    // the cabin's floor is at y 14, so the pad's ground top is 13: 3 above the plain
    let (w, p) = world_with(
        cabin(
            GroundPolicy::Pad,
            Surround {
                radius: 8,
                mode: SurroundMode::Blend,
            },
        ),
        14,
        false,
    );
    let (min, max) = p.footprint();
    assert_eq!(
        top_of(&w, min[0] as i32 + 1, min[1] as i32 + 1),
        13,
        "stone to the pad level"
    );
    assert_eq!(
        w.get([min[0] as i32 + 1, 14, min[1] as i32 + 1]),
        3,
        "the floor rests on it (cobblestone)"
    );
    assert_eq!(top_of(&w, 80, 80), 10, "far ground is untouched");
    // east of the footprint the ground comes down, never up, and reaches 10 within the skirt
    let z = (min[1] + 2) as i32;
    let heights: Vec<i32> = (0..=9)
        .map(|d| top_of(&w, max[0] as i32 - 1 + d, z))
        .collect();
    assert!(heights.windows(2).all(|p| p[0] >= p[1]), "{heights:?}");
    assert_eq!(heights[0], 13);
    assert_eq!(*heights.last().unwrap(), 10, "{heights:?}");
}

#[test]
fn a_terrace_comes_down_in_steps_and_stilts_leave_the_ground_and_stand_on_pillars() {
    let (w, p) = world_with(
        cabin(
            GroundPolicy::Terrace,
            Surround {
                radius: 12,
                mode: SurroundMode::Blend,
            },
        ),
        22,
        false,
    );
    let (min, max) = p.footprint();
    let z = (min[1] + 2) as i32;
    let steps: Vec<i32> = (0..=12)
        .map(|d| top_of(&w, max[0] as i32 - 1 + d, z))
        .collect();
    assert_eq!(steps[0], 21);
    assert!(
        steps.windows(2).all(|p| p[0] >= p[1])
            && steps.iter().all(|h| (21 - h) % 4 == 0 || *h == 10),
        "{steps:?}"
    );

    let (w, p) = world_with(cabin(GroundPolicy::Stilts, clear(4)), 16, false);
    let (min, max) = p.footprint();
    assert_eq!(
        top_of(&w, min[0] as i32 + 1, min[1] as i32 + 1),
        10,
        "the ground is left alone"
    );
    // a pillar of log (the stilt slot) at the corner, from the ground to the floor; none mid-span
    for y in 11..16 {
        assert_eq!(
            w.get([min[0] as i32, y, min[1] as i32]),
            4,
            "pillar at y {y}"
        );
    }
    assert_eq!(
        w.get([min[0] as i32 + 1, 12, min[1] as i32 + 1]),
        0,
        "no pillar off the grid"
    );
    assert_eq!(
        w.get([max[0] as i32 - 1, 12, max[1] as i32 - 1]),
        4,
        "a pillar on the far corner"
    );
}

#[test]
fn scatter_never_writes_in_a_footprint_and_obeys_the_skirt_mode() {
    for (mode, radius) in [
        (SurroundMode::Clear, 6),
        (SurroundMode::Thin, 8),
        (SurroundMode::Blend, 6),
    ] {
        let (w, p) = world_with(
            cabin(GroundPolicy::Pad, Surround { radius, mode }),
            11,
            true,
        );
        let (min, max) = p.footprint();
        let (mut inside, mut skirt, mut far) = (0, 0, 0);
        for x in -32..96 {
            for z in -32..96 {
                // the plain is at 10 (the pad level 10 here), so a plant is the block at y 11
                let grass = w.get([x, 11, z]) == 5;
                let in_fp = i64::from(x) >= min[0]
                    && i64::from(x) < max[0]
                    && i64::from(z) >= min[1]
                    && i64::from(z) < max[1];
                let d = (min[0] - i64::from(x))
                    .max(i64::from(x) - (max[0] - 1))
                    .max(min[1] - i64::from(z))
                    .max(i64::from(z) - (max[1] - 1))
                    .max(0);
                if in_fp {
                    inside += usize::from(grass);
                } else if d < i64::from(radius) {
                    skirt += usize::from(grass);
                } else {
                    far += usize::from(grass);
                }
            }
        }
        assert_eq!(inside, 0, "{mode:?}: nothing grows in the footprint");
        match mode {
            SurroundMode::Clear => assert_eq!(skirt, 0, "clear skirt"),
            SurroundMode::Thin => assert!(skirt > 0, "a thin skirt has some"),
            SurroundMode::Blend => assert!(skirt > 0),
        }
        assert!(far > 5000, "{mode:?}: open ground is dressed ({far})");
    }
}

fn place(seed: u64, swaps: Vec<(String, String)>) -> PlaceTemplate {
    PlaceTemplate {
        template: Arc::new(cabin(GroundPolicy::Pad, clear(5))),
        seed,
        swaps,
        base: Flat {
            block: "stone".into(),
            height: 10,
        },
        scatter_block: "grass".into(),
        scatter_permille: 400,
    }
}

#[test]
fn the_place_generator_is_deterministic_and_fill_equals_paint() {
    let pal = palette();
    let g = place(7, vec![]);
    let bounds = Bounds {
        lo: [-64, 0, -64],
        hi: [64, 64, 64],
    };
    let (mut a, mut b) = (World::new(bounds, 10), World::new(bounds, 10));
    g.fill(&mut a, [0, 0], &pal, Detail::Full);
    place(7, vec![]).fill(&mut b, [0, 0], &pal, Detail::Full);
    let mut keys = a.keys();
    keys.sort_by_key(|k| k.0);
    let mut kb = b.keys();
    kb.sort_by_key(|k| k.0);
    assert_eq!(keys, kb);
    for k in keys {
        assert!(a.chunk(k) == b.chunk(k), "{:?}", k.0);
        assert!(
            a.chunk(k).cloned() == g.paint([0, 0], k, &pal),
            "paint of {:?}",
            k.0
        );
    }
    // the template is there: its floor (cobblestone, id 3) is at y 11 under the origin
    assert!(
        (-3..=3).any(|x| (-3..=3).any(|z| a.get([x, 11, z]) == 3)),
        "the floor"
    );
    // another tile is the plain alone; another seed turns it differently
    assert!(g.paint([5, 5], ChunkKey([0, 0, 0]), &pal).is_some());
    assert!(
        g.paint([5, 5], ChunkKey([0, 0, 0]), &pal) != g.paint([0, 0], ChunkKey([0, 0, 0]), &pal)
    );
    let other = (1..64u64)
        .find(|s| Transform::from_seed(*s) != Transform::from_seed(7))
        .unwrap();
    let mut c = World::new(bounds, 10);
    place(other, vec![]).fill(&mut c, [0, 0], &pal, Detail::Full);
    assert!(keys_differ(&a, &c));
    // a slot swap changes the walls (planks, id 2, becomes stone, id 1)
    let mut d = World::new(bounds, 10);
    place(7, vec![("wall".into(), "stone".into())]).fill(&mut d, [0, 0], &pal, Detail::Full);
    let planks = |w: &World| {
        (-8..8)
            .flat_map(|x| (-8..8).flat_map(move |z| (11..16).map(move |y| [x, y, z])))
            .filter(|&c| w.get(c) == 2)
            .count()
    };
    assert!(planks(&a) > 0 && planks(&d) == 0);
    let _ = CHUNK;
}

fn keys_differ(a: &World, b: &World) -> bool {
    a.keys().into_iter().any(|k| a.chunk(k) != b.chunk(k))
}
