//! Generator 5 (`settlements::villages`, `docs/design/world-generators.md` step 8): its ground is
//! generator 3's, and only the settlements differ.

use super::settlements::villages;
use super::*;
use crate::generator::TemplatePools;

/// Home's numbers (seed 7, 200 by 200 tiles) at generator `g`, settlements at full density, with
/// no template pools (the cities build procedural houses).
fn home(g: u16) -> Planet {
    let mut p = Planet::new(
        7,
        [200, 200],
        Params {
            generator: g,
            settlement_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    p.set_sites(&TemplatePools::default());
    p
}

/// Tiles spread over the land rows, 20 by 20.
fn tiles() -> Vec<[i32; 2]> {
    (0..20)
        .flat_map(|b| (0..20).map(move |a| [5 + 10 * a, 10 + 9 * b]))
        .collect()
}

/// A hash of every village the sample tiles plan: tile, role, box and pad level.
fn pin(p: &Planet) -> (usize, u64) {
    let (mut n, mut h) = (0, 0u64);
    for t in tiles() {
        for v in villages::plan(p, t).iter() {
            n += 1;
            for x in [
                t[0],
                t[1],
                v.role as i32,
                v.min[0],
                v.min[1],
                v.max[0],
                v.max[1],
                v.placed.level as i32,
            ] {
                h = mix(h.rotate_left(13) ^ (x as i64 as u64));
            }
        }
    }
    (n, h)
}

#[test]
fn generator_5_without_settlements_is_generator_3() {
    // every pinned hash, the chunks' too: the new planner is the only difference
    let five = golden_with(
        7,
        [64, 32],
        &Params {
            generator: 5,
            ..Params::default()
        },
    );
    assert_eq!(five, golden(7, [64, 32]));
}

#[test]
fn generator_5_plans_villages_and_3_and_4_plan_none() {
    assert!(pin(&home(5)).0 > 0, "no village on the sample tiles");
    assert_eq!(pin(&home(3)).0, 0);
    assert_eq!(pin(&home(4)).0, 0);
}

#[test]
fn villages_stand_on_flat_dry_ground_near_water() {
    let p = home(5);
    let mut seen = 0;
    for t in tiles() {
        for v in villages::plan(&p, t).iter() {
            seen += 1;
            let role = &p.params.vocabulary.places[v.role];
            let lo = [t[0] * TILE - TILE / 2, t[1] * TILE - TILE / 2];
            for a in 0..2 {
                assert!(
                    v.min[a] - 24 >= lo[a] + 32 && v.max[a] + 24 <= lo[a] + TILE - 32,
                    "{t:?}: inside the margin"
                );
            }
            let mid = p.column((v.min[0] + v.max[0]) / 2, (v.min[1] + v.max[1]) / 2);
            assert!(
                (mid.height - v.placed.level as i32).abs() <= role.spread,
                "{t:?}: level near the middle"
            );
            assert!(
                mid.water <= mid.height && !mid.river,
                "{t:?}: the middle is dry"
            );
        }
    }
    assert!(seen > 0);
}

#[test]
fn villages_are_pinned_and_repeatable() {
    let (a, b) = (pin(&home(5)), pin(&home(5)));
    assert_eq!(a, b);
    assert_eq!(a, VILLAGE_PIN);
}

/// Changing the planner means updating this, and only before a planet made with it has been played on.
const VILLAGE_PIN: (usize, u64) = (2, 8051830765542458903);

#[test]
fn tiles_that_may_hold_edits_get_no_village() {
    let mut p = Planet::new(
        7,
        [200, 200],
        Params {
            generator: 5,
            settlement_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    let found: Vec<[i32; 2]> = tiles()
        .into_iter()
        .filter(|&t| {
            !villages::plan(
                &{
                    let mut q = p.clone();
                    q.set_sites(&TemplatePools::default());
                    q
                },
                t,
            )
            .is_empty()
        })
        .collect();
    assert!(!found.is_empty());
    p.set_village_skip(found.clone()).unwrap();
    p.set_sites(&TemplatePools::default());
    for t in found {
        assert!(
            villages::plan(&p, t).is_empty(),
            "{t:?} is listed, so it plans nothing"
        );
    }
}

#[test]
fn a_village_changes_only_its_own_chunks() {
    let (three, five) = (home(3), home(5));
    let palette = golden_palette();
    let t = tiles()
        .into_iter()
        .find(|&t| !villages::plan(&five, t).is_empty())
        .expect("a village");
    let v = villages::plan(&five, t)[0].clone();
    let key = |x: i32, z: i32, p: &Planet| {
        let y = p.column(x, z).height.div_euclid(32);
        let (lo_x, lo_z) = (t[0] * TILE - TILE / 2, t[1] * TILE - TILE / 2);
        ChunkKey([
            (x - lo_x).div_euclid(32) - 16,
            y,
            (z - lo_z).div_euclid(32) - 16,
        ])
    };
    // the middle of the village differs from generator 3's ground there
    let (cx, cz) = ((v.min[0] + v.max[0]) / 2, (v.min[1] + v.max[1]) / 2);
    let k = key(cx, cz, &five);
    assert_ne!(
        five.chunk(t, k, &palette),
        three.chunk(t, k, &palette),
        "the village's chunk"
    );
    // and the tile's far corner, well clear of it, is the same ground
    let (fx, fz) = (t[0] * TILE - TILE / 2 + 8, t[1] * TILE - TILE / 2 + 8);
    let far = key(fx, fz, &five);
    assert_eq!(
        five.chunk(t, far, &palette),
        three.chunk(t, far, &palette),
        "the corner's chunk"
    );
}

#[test]
fn a_village_is_a_rules_zone_with_a_market_plaza() {
    let p = home(5);
    let t = tiles()
        .into_iter()
        .find(|&t| !p.villages_on(t).is_empty())
        .expect("a village");
    let zones = p.village_zones(t);
    assert_eq!(zones.len(), 2 * p.villages_on(t).len());
    let v = &p.villages_on(t)[0];
    // a column in the village is inside its zone, in the tile's own blocks
    let local = [
        i64::from(v.min[0] - t[0] * TILE) + 2,
        0,
        i64::from(v.min[1] - t[1] * TILE) + 2,
    ];
    assert!(zones[0].area.contains(local));
    assert_eq!(zones[0].preset.as_deref(), Some("city"));
    assert_eq!(zones[1].preset.as_deref(), Some("market"));
    assert!(
        crate::rules::Rules::default()
            .with_zones(zones)
            .validate()
            .is_ok()
    );
}

#[test]
fn a_role_that_refuses_a_biome_is_not_set_there() {
    let p = home(5);
    let t = tiles()
        .into_iter()
        .find(|&t| !p.villages_on(t).is_empty())
        .expect("a village");
    let v = &p.villages_on(t)[0];
    let mid = p.column((v.min[0] + v.max[0]) / 2, (v.min[1] + v.max[1]) / 2);
    let name = crate::biome::table().biomes[usize::from(mid.biome)]
        .id
        .clone();
    let mut q = Planet::new(
        7,
        [200, 200],
        Params {
            generator: 5,
            settlement_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    q.params
        .vocabulary
        .places
        .iter_mut()
        .for_each(|r| r.refuse = vec![name.clone()]);
    q.set_sites(&TemplatePools::default());
    // the same spot is no longer chosen (another may be, in another biome)
    assert!(
        q.villages_on(t).iter().all(|w| w.min != v.min),
        "{name} is refused"
    );
}
