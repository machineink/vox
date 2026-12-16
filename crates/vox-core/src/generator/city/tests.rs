use super::plan::*;
use super::*;
use crate::generator::{
    Anchor, AnchorKind, Facing, MarkerKind, Placement, Slot, Surround, Template, TemplateSpec,
};
use crate::world::World;

fn palette() -> Vec<String> {
    [
        "grass",
        "gravel",
        "cobblestone",
        "planks",
        "log",
        "bricks",
        "glass",
        "lantern",
        "stone",
        "leaves",
        "water",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn params(seed: u64, layout: CityLayout) -> CityParams {
    CityParams {
        seed,
        layout,
        ..CityParams::default()
    }
}

fn made(p: &CityParams, pools: TemplatePools) -> (City, World) {
    let c = City::new(p, pools);
    let mut w = World::new(c.params().bounds(), 10);
    c.fill(&mut w, [0, 0], &palette(), Detail::Full);
    (c, w)
}

/// One char a cell: `#` road, `=` plaza, lots drawn with their role's letter on the footprint.
pub fn ascii(p: &CityPlan) -> String {
    let [w, d] = p.size;
    let mut rows = vec![vec!['.'; w as usize]; d as usize];
    for z in 0..d {
        for x in 0..w {
            if p.is_road(x, z) {
                rows[z as usize][x as usize] = if p.in_plaza(x, z) { '=' } else { '#' };
            }
        }
    }
    for b in &p.buildings {
        let s = b.transform.size(b.template.spec.size);
        let ch = match b.role {
            Role::House => 'h',
            Role::Shop => 's',
            Role::Hall => 'H',
        };
        for z in b.at[1]..b.at[1] + s[2] {
            for x in b.at[0]..b.at[0] + s[0] {
                rows[z as usize][x as usize] = ch;
            }
        }
        rows[b.front[1] as usize][b.front[0] as usize] = 'o';
    }
    rows.iter()
        .map(|r| r.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

const LAYOUTS: [CityLayout; 3] = [CityLayout::Grid, CityLayout::Radial, CityLayout::Organic];

#[test]
fn a_city_is_deterministic_and_the_seed_changes_it() {
    for layout in LAYOUTS {
        let (a, b) = (
            City::new(&params(5, layout), Default::default()),
            City::new(&params(5, layout), Default::default()),
        );
        assert_eq!(ascii(a.plan()), ascii(b.plan()), "{layout:?}");
        assert_ne!(
            ascii(a.plan()),
            ascii(City::new(&params(6, layout), Default::default()).plan()),
            "{layout:?}"
        );
        let (_, wa) = made(&params(5, layout), Default::default());
        let (_, wb) = made(&params(5, layout), Default::default());
        assert!(
            wa.keys().len() == wb.keys().len()
                && wa.keys().into_iter().all(|k| wa.chunk(k) == wb.chunk(k))
        );
    }
}

#[test]
fn the_plan_is_sound_for_every_pattern_and_many_seeds() {
    let mut fell_back = 0;
    for layout in LAYOUTS {
        for seed in 0..40u64 {
            let c = City::new(&params(seed, layout), Default::default());
            let p = c.plan();
            fell_back += usize::from(p.attempt >= 8);
            assert!(
                p.roads_connected(),
                "{layout:?} {seed}: the roads are one network"
            );
            assert!(
                p.lots.len() >= 8,
                "{layout:?} {seed}: {} lots",
                p.lots.len()
            );
            assert!(
                p.buildings.len() * 10 >= p.lots.len() * 9,
                "{layout:?} {seed}: most lots have a building"
            );
            let mut taken = vec![false; p.road.len()];
            for b in &p.buildings {
                let lot = &p.lots[b.lot];
                let s = b.transform.size(b.template.spec.size);
                let (x0, z0, x1, z1) = (b.at[0], b.at[1], b.at[0] + s[0], b.at[1] + s[2]);
                // inside its lot with a block of margin, on road-free ground, overlapping nothing
                assert!(
                    x0 > lot.rect[0] - 1
                        && z0 > lot.rect[1] - 1
                        && x1 < lot.rect[2] + 1
                        && z1 < lot.rect[3] + 1,
                    "{layout:?} {seed}"
                );
                for z in z0..z1 {
                    for x in x0..x1 {
                        let i = (z * p.size[0] + x) as usize;
                        assert!(
                            !p.road[i] && !taken[i],
                            "{layout:?} {seed}: a building on a road or another building at {x},{z}"
                        );
                        taken[i] = true;
                    }
                }
                // the door faces the street: the cell in front of it is free and beside a road
                let [fx, fz] = b.front;
                assert!(
                    !p.is_road(fx, fz) && !taken[(fz * p.size[0] + fx) as usize],
                    "{layout:?} {seed}: the front is open"
                );
                let beside_road = (-4..=4).any(|dx| (-4..=4).any(|dz| p.is_road(fx + dx, fz + dz)));
                assert!(
                    beside_road,
                    "{layout:?} {seed}: a lot's door front is within four blocks of a road"
                );
                assert_eq!(b.facing, lot.facing);
            }
        }
    }
    assert!(fell_back <= 6, "{fell_back} of 120 fell back to the grid");
}

/// A walker over the made blocks: standable cells, up one or down three a step.
fn reach(w: &World, from: [i32; 3]) -> std::collections::HashSet<[i32; 3]> {
    let free = |c: [i32; 3]| {
        w.get(c) == 0 && w.get([c[0], c[1] + 1, c[2]]) == 0 && w.get([c[0], c[1] - 1, c[2]]) != 0
    };
    let mut seen = std::collections::HashSet::from([from]);
    let mut q = std::collections::VecDeque::from([from]);
    while let Some(c) = q.pop_front() {
        for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            for dy in -3..=1 {
                let n = [c[0] + dx, c[1] + dy, c[2] + dz];
                if free(n) && seen.insert(n) {
                    q.push_back(n);
                }
            }
        }
    }
    seen
}

fn check_walkable(p: &CityParams, pools: TemplatePools, what: &str) {
    let (c, w) = made(p, pools);
    let plan = c.plan();
    let o = c.origin();
    let level = c.params().level;
    let spawn = c
        .markers([0, 0])
        .into_iter()
        .find(|m| m.kind == MarkerKind::Spawn)
        .unwrap()
        .at;
    let spawn = [spawn[0] as i32, spawn[1] as i32, spawn[2] as i32];
    let seen = reach(&w, spawn);
    assert!(seen.contains(&spawn), "{what}: the spawn is standable");
    for b in &plan.buildings {
        let front = [
            o[0] as i32 + b.front[0],
            level + 1,
            o[1] as i32 + b.front[1],
        ];
        assert!(
            seen.contains(&front),
            "{what}: the street reaches the door front of lot {} at {front:?}\n{}",
            b.lot,
            ascii(plan)
        );
        // and through the door: the cell of the door itself, a block up on the floor
        let door = b
            .template
            .spec
            .anchors
            .iter()
            .find(|a| matches!(a.kind, AnchorKind::Door | AnchorKind::Road))
            .unwrap();
        let pl = Placement {
            template: b.template.clone(),
            at: [
                o[0] + i64::from(b.at[0]),
                i64::from(level) + 1,
                o[1] + i64::from(b.at[1]),
            ],
            transform: b.transform,
            swaps: vec![],
        };
        let _ = door;
        let a = pl
            .anchors()
            .into_iter()
            .find(|a| matches!(a.kind, AnchorKind::Door | AnchorKind::Road))
            .unwrap();
        let cell = [a.at[0] as i32, a.at[1] as i32, a.at[2] as i32];
        assert!(
            seen.contains(&cell),
            "{what}: lot {}'s door cell {cell:?} is walked into",
            b.lot
        );
    }
}

#[test]
fn every_building_door_can_be_walked_to_from_the_plaza() {
    for layout in LAYOUTS {
        for seed in [1, 2, 3, 4] {
            check_walkable(
                &params(seed, layout),
                Default::default(),
                &format!("{layout:?} {seed}"),
            );
        }
    }
}

/// A city with a wall, two storeys and trees: the same streets, plus what it asks for.
fn grand(seed: u64) -> CityParams {
    CityParams { storeys: 2, rampart: 5, trees_permille: 300, ..params(seed, CityLayout::Grid) }
}

#[test]
fn a_walled_city_with_two_storeys_and_trees_is_still_walkable_to_every_door() {
    for seed in [1, 2, 3] {
        check_walkable(&grand(seed), Default::default(), &format!("grand {seed}"));
    }
}

#[test]
fn the_wall_has_gates_where_roads_meet_it_and_the_trees_stand_in_yards() {
    let p = grand(2);
    let (c, w) = made(&p, Default::default());
    let (o, level) = (c.origin(), c.params().level);
    let [sw, sd] = c.params().size;
    let at = |x: i32, z: i32, dy: i32| w.get([o[0] as i32 + x, level + dy, o[1] as i32 + z]);
    let id = |n: &str| palette().iter().position(|x| x == n).unwrap() as u16 + 1;
    // the wall stands on the corners, and the middle of a side is a gate with a lintel
    assert_eq!(at(0, 0, 1), id("cobblestone"));
    assert_eq!(at(sw / 2, 0, 1), 0, "a gate is open");
    assert_eq!(at(sw / 2, 0, 3), 0, "three blocks of a gate are open");
    assert_eq!(at(sw / 2, 0, 4), id("cobblestone"), "and the lintel is above");
    assert_eq!(at(0, sd / 2, 2), 0, "a gate on the other side too");
    // trees: trunks of `log` and crowns of leaves, none on a road or inside a building
    let leaves = (0..sd).flat_map(|z| (0..sw).map(move |x| (x, z))).filter(|&(x, z)| at(x, z, 5) == id("leaves")).count();
    assert!(leaves > 0, "a city with trees has crowns");
    for z in 0..sd {
        for x in 0..sw {
            if c.plan().is_road(x, z) {
                assert_ne!(at(x, z, 2), id("log"), "no trunk on the road at {x},{z}");
            }
        }
    }
}

#[test]
fn a_river_is_water_under_bridges_and_no_building_stands_in_it() {
    let mut rivers = 0;
    for seed in 1..=8u64 {
        let p = CityParams { river: 5, ..params(seed, CityLayout::Grid) };
        let (c, w) = made(&p, Default::default());
        let plan = c.plan();
        if plan.river.is_empty() {
            continue;
        }
        rivers += 1;
        assert!(plan.roads_connected(), "seed {seed}: the bridges join the roads");
        let (o, level) = (c.origin(), c.params().level);
        let at = |x: i32, z: i32, y: i32| w.get([o[0] as i32 + x, y, o[1] as i32 + z]);
        let id = |n: &str| palette().iter().position(|x| x == n).unwrap() as u16 + 1;
        let (mut water, mut bridge) = (0, 0);
        for z in 0..plan.size[1] {
            for x in 0..plan.size[0] {
                if !plan.is_river(x, z) {
                    continue;
                }
                assert_eq!(at(x, z, level - 1), id("water"), "seed {seed}: water at {x},{z}");
                water += 1;
                if plan.is_road(x, z) {
                    assert_ne!(at(x, z, level), 0, "a bridge deck at {x},{z}");
                    bridge += 1;
                } else {
                    assert_eq!(at(x, z, level), 0, "open water at {x},{z}");
                }
            }
        }
        assert!(water > 0 && bridge > 0, "seed {seed}: {water} water, {bridge} bridge");
        for b in &plan.buildings {
            let l = &plan.lots[b.lot].rect;
            assert!((l[1]..l[3]).all(|z| (l[0]..l[2]).all(|x| !plan.is_river(x, z))), "seed {seed}: a lot in the river");
        }
    }
    assert!(rivers >= 4, "{rivers} of 8 cities had a river");
    // no river asked for, none made
    assert!(City::new(&params(1, CityLayout::Grid), Default::default()).plan().river.is_empty());
}

#[test]
fn a_city_that_asks_for_nothing_has_no_extras_layer() {
    let c = City::new(&params(1, CityLayout::Grid), Default::default());
    let palette = palette();
    let plain = city_layers(c.plan(), c.params(), c.origin(), [0, 0], 8, &palette).len();
    let grand = city_layers(c.plan(), &grand(1), c.origin(), [0, 0], 8, &palette).len();
    assert_eq!((plain, grand), (3, 4));
}

#[test]
fn the_upper_storey_is_reached_by_stairs() {
    // a procedural house of two storeys: stand on the ground floor and walk up
    let p = CityParams { storeys: 2, ..params(1, CityLayout::Grid) };
    let t = house::building("h", [9, 9], Role::House, &p, 0);
    let mut w = World::new(crate::world::Bounds { lo: [0, 0, 0], hi: [16, 24, 16] }, 10);
    let mut chunk = crate::world::Chunk::default();
    for (key, c) in t.chunks() {
        let _ = key;
        for x in 0..9 {
            for y in 0..14 {
                for z in 0..9 {
                    let id = c.get([x, y, z]);
                    if id != 0 {
                        chunk.set([x, y, z], id);
                    }
                }
            }
        }
    }
    for x in 0..9 {
        for y in 0..14 {
            for z in 0..9 {
                let id = chunk.get([x, y, z]);
                if id != 0 {
                    w.set([x, y + 1, z], id);
                }
            }
        }
    }
    // the door is south (z = 8), middle x = 4; the floor is y = 1; feet at y = 2
    let seen = reach(&w, [4, 2, 7]);
    assert!(seen.iter().any(|c| c[1] >= 7), "the first floor is above the slab: {:?}", seen.iter().map(|c| c[1]).max());
}

#[test]
fn ground_is_flat_under_the_city_and_the_plaza_is_paved() {
    let (c, w) = made(&params(3, CityLayout::Grid), Default::default());
    let (o, lvl) = (c.origin(), c.params().level);
    let p = c.plan();
    let (road, paving) = (2u16, 3u16);
    let (mut roads, mut plaza) = (0, 0);
    for z in 0..p.size[1] {
        for x in 0..p.size[0] {
            let at = [o[0] as i32 + x, lvl, o[1] as i32 + z];
            if p.is_road(x, z) {
                let want = if p.in_plaza(x, z) { paving } else { road };
                assert_eq!(w.get(at), want, "road cell {x},{z}");
                roads += 1;
                plaza += usize::from(p.in_plaza(x, z));
            } else if !p.buildings.iter().any(|b| {
                let s = b.transform.size(b.template.spec.size);
                x >= b.at[0] && x < b.at[0] + s[0] && z >= b.at[1] && z < b.at[1] + s[2]
            }) {
                assert_eq!(w.get(at), 1, "ground at {x},{z}");
            }
            if p.is_road(x, z) && !p.in_plaza(x, z) {
                assert_eq!(
                    w.get([at[0], lvl + 1, at[2]]),
                    0,
                    "nothing stands in the street at {x},{z}"
                );
            }
        }
    }
    assert!(roads > 2000 && plaza == 17 * 17);
}

/// A pool house: 9 × 5 × 7, door on the south side, tagged for the pool.
fn pool_house(tag: &str) -> Arc<Template> {
    let spec = TemplateSpec {
        name: format!("pool_{tag}"),
        size: [9, 5, 7],
        palette: vec!["stone".into(), "bricks".into()],
        anchors: vec![Anchor {
            name: "door".into(),
            kind: AnchorKind::Door,
            at: [4, 1, 6],
            facing: Facing::South,
        }],
        tags: vec![tag.into()],
        ground: GroundPolicy::Pad,
        surround: Surround::none(),
        slots: vec![Slot {
            name: "wall".into(),
            block: "stone".into(),
        }],
    };
    let mut c = Chunk::default();
    for x in 0..9 {
        for z in 0..7 {
            c.set([x, 0, z], 1);
            c.set([x, 4, z], 2);
            if x == 0 || x == 8 || z == 0 || z == 6 {
                for y in 1..4 {
                    if !(z == 6 && x == 4 && y < 3) {
                        c.set([x, y, z], 1);
                    }
                }
            }
        }
    }
    Arc::new(Template::new(spec, [(crate::world::ChunkKey([0, 0, 0]), c)]).unwrap())
}

#[test]
fn buildings_come_from_the_pool_with_their_doors_turned_to_the_street() {
    let pools = TemplatePools::from_templates([pool_house("town_house"), pool_house("town_shop")]);
    let none = City::new(&params(2, CityLayout::Grid), Default::default());
    assert!(
        none.plan().buildings.iter().all(|b| b.procedural),
        "an empty pool leaves them procedural"
    );
    let c = City::new(&params(2, CityLayout::Grid), pools.clone());
    let from_pool = c.plan().buildings.iter().filter(|b| !b.procedural).count();
    assert!(
        from_pool * 2 > c.plan().buildings.len(),
        "{from_pool} of {} from the pool",
        c.plan().buildings.len()
    );
    // the hall has no template in this pool: it is made to fit
    assert!(
        c.plan()
            .buildings
            .iter()
            .filter(|b| b.role == Role::Hall)
            .all(|b| b.procedural)
    );
    for b in c.plan().buildings.iter().filter(|b| !b.procedural) {
        assert_eq!(b.transform.facing(Facing::South), b.facing);
    }
    for layout in LAYOUTS {
        check_walkable(
            &params(2, layout),
            pools.clone(),
            &format!("pool {layout:?}"),
        );
    }
}

#[test]
fn markers_name_the_plaza_the_guards_and_the_shopkeepers() {
    let c = City::new(&params(4, CityLayout::Grid), Default::default());
    let marks = c.markers([0, 0]);
    let count = |tag: &str| marks.iter().filter(|m| m.tag == tag).count();
    assert_eq!(
        marks.iter().filter(|m| m.kind == MarkerKind::Spawn).count(),
        1
    );
    assert_eq!((count("guard"), count("lamp")), (4, 4));
    assert_eq!(
        count("shopkeeper"),
        c.plan()
            .buildings
            .iter()
            .filter(|b| b.role == Role::Shop)
            .count()
    );
    assert_eq!(
        count("mayor"),
        usize::from(c.plan().buildings.iter().any(|b| b.role == Role::Hall))
    );
    assert!(c.markers([1, 0]).is_empty());
    let spawn = marks.iter().find(|m| m.kind == MarkerKind::Spawn).unwrap();
    let o = c.origin();
    assert!(
        c.plan()
            .in_plaza((spawn.at[0] - o[0]) as i32, (spawn.at[2] - o[1]) as i32)
    );
    assert_eq!(c.rules(), None);
    assert_eq!(
        City::new(
            &CityParams {
                rules: "city".into(),
                ..Default::default()
            },
            Default::default()
        )
        .rules(),
        Some("city")
    );
}

#[test]
fn params_are_clamped_and_the_instance_seed_differs() {
    let wild = CityParams {
        size: [1, 99999],
        spacing: 1,
        road: 99,
        plaza: 2,
        lot: [1, 2],
        level: -4,
        ..Default::default()
    };
    let s = wild.sane();
    assert_eq!(
        (s.size, s.spacing, s.road, s.plaza, s.level),
        ([96, 900], 20, 9, 9, 1)
    );
    assert!(s.lot[0] >= LOT_MIN && s.lot[1] > s.lot[0]);
    let tiny = City::new(&wild, Default::default());
    assert!(tiny.plan().roads_connected());
    let p = CityParams::default();
    assert_ne!(p.for_instance("a").seed, p.for_instance("b").seed);
    assert_eq!(p.for_instance("a"), p.for_instance("a"));
}

/// `VOX_CITY_MAP=<file> cargo test -p vox-core --lib city_map` writes the maps of a few cities.
#[test]
fn city_map() {
    let Ok(path) = std::env::var("VOX_CITY_MAP") else {
        return;
    };
    let mut out = String::new();
    for layout in LAYOUTS {
        let c = City::new(&params(1, layout), Default::default());
        out += &format!("== {layout:?}\n{}\n", ascii(c.plan()));
    }
    std::fs::write(path, out).unwrap();
}
