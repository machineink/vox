use super::*;
use crate::level::Generator;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use vox_core::generator::{Anchor, AnchorKind, Detail, Facing, GroundPolicy, Placement, Slot, Surround, SurroundMode, Transform};
use vox_core::{Bounds, Chunk, ChunkKey, World, palette_names};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn palette() -> Vec<String> {
    palette_names(&std::fs::read_to_string(data_dir().join("blocks.json")).unwrap()).unwrap()
}

/// The sample shrine, made in code: a stone-brick platform 9 × 9, four pillars, a cobblestone roof
/// and an altar with a lantern. `data/templates/shrine` is this, written by `write_dir`; the test
/// below says so (and rewrites it with `VOX_BLESS=1`).
pub fn shrine() -> Template {
    let spec = TemplateSpec {
        name: "shrine".into(),
        size: [9, 6, 9],
        palette: vec!["stone_bricks".into(), "cobblestone".into(), "polished_stone".into(), "lantern".into()],
        anchors: vec![
            Anchor { name: "steps".into(), kind: AnchorKind::Road, at: [4, 0, 8], facing: Facing::South },
            Anchor { name: "altar".into(), kind: AnchorKind::Spawn, at: [4, 1, 6], facing: Facing::North },
        ],
        tags: vec!["shrine".into(), "small".into()],
        ground: GroundPolicy::Pad,
        surround: Surround { radius: 8, mode: SurroundMode::Thin },
        slots: vec![Slot { name: "pillar".into(), block: "stone_bricks".into() }, Slot { name: "roof".into(), block: "cobblestone".into() }],
    };
    let mut c = Chunk::default();
    for x in 0..9 {
        for z in 0..9 {
            c.set([x, 0, z], 1); // the platform
            c.set([x, 5, z], 2); // the roof
        }
    }
    for (x, z) in [(0, 0), (8, 0), (0, 8), (8, 8)] {
        for y in 1..5 {
            c.set([x, y, z], 1); // the pillars
        }
    }
    c.set([4, 1, 4], 3); // the altar
    c.set([4, 2, 4], 4); // its lantern
    Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).unwrap()
}

/// A crypt room for the dungeon generator's pools: a 11 × 11 hall of stone brick, bare inside, with a
/// doorway in the middle of each end wall. Tagged for entrances and rooms. Nothing stands in it, so no
/// player (2.4 blocks across at the default scale) is held up by a gap between a pillar and a wall, and
/// the generator can set its exit doorway, with room to walk through it, two blocks to one side
/// of the way between the doors, clear of a corridor that leaves by either.
pub fn crypt_hall() -> Template {
    crypt_room("crypt_hall", [11, 6, 11], &["crypt_room", "crypt_entrance"], |_, _| {})
}

/// The goal room: a 13 × 11 vault with an altar of polished stone at its middle, the spawn anchor
/// (where the objective is) in front of it.
pub fn crypt_vault() -> Template {
    crypt_room("crypt_vault", [13, 6, 11], &["crypt_goal"], |c, [w, _, d]| {
        c.set([w / 2, 1, d / 2 - 1], 4);
        c.set([w / 2, 2, d / 2 - 1], 5);
    })
}

/// A walled room with doorways west and east; `furnish` adds what is inside it. Palette: 1 stone brick,
/// 2 moss brick (the walls' every fifth block), 3 cobblestone (pillars), 4 polished stone, 5 lantern.
fn crypt_room(name: &str, size: [i32; 3], tags: &[&str], furnish: impl Fn(&mut Chunk, [i32; 3])) -> Template {
    let [w, h, d] = size;
    let mut anchors = vec![
        Anchor { name: "west".into(), kind: AnchorKind::Corridor, at: [0, 1, d / 2], facing: Facing::West },
        Anchor { name: "east".into(), kind: AnchorKind::Corridor, at: [w - 1, 1, d / 2], facing: Facing::East },
    ];
    if tags.contains(&"crypt_goal") {
        anchors.push(Anchor { name: "altar".into(), kind: AnchorKind::Spawn, at: [w / 2, 1, d / 2 + 1], facing: Facing::North });
    }
    let spec = TemplateSpec {
        name: name.into(),
        size,
        palette: vec!["stone_bricks".into(), "moss_stone_bricks".into(), "cobblestone".into(), "polished_stone".into(), "lantern".into()],
        anchors,
        tags: tags.iter().map(|t| t.to_string()).collect(),
        ground: GroundPolicy::Ignore,
        surround: Surround { radius: 0, mode: SurroundMode::Blend },
        slots: vec![Slot { name: "wall".into(), block: "stone_bricks".into() }],
    };
    let mut c = Chunk::default();
    for x in 0..w {
        for z in 0..d {
            c.set([x, 0, z], 1);
            c.set([x, h - 1, z], 1);
            if x == 0 || x == w - 1 || z == 0 || z == d - 1 {
                for y in 1..h - 1 {
                    // the doorways: three wide and the wall's whole height, four blocks, in the middle of
                    // the end walls, as wide as the corridors that meet them
                    if !((z - d / 2).abs() <= 1 && (x == 0 || x == w - 1)) {
                        c.set([x, y, z], if (x + z + y) % 5 == 0 { 2 } else { 1 });
                    }
                }
            }
        }
    }
    furnish(&mut c, size);
    Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).unwrap()
}

/// A cottage for the town's pool (`town_house`): 9 × 9 × 7 with a stone floor, plank walls, log
/// corners, a door and two windows on its south side, and a brick gable roof. Its door faces south;
/// the city turns it to the street.
pub fn town_cottage() -> Template {
    let (w, d) = (9, 7);
    let spec = TemplateSpec {
        name: "town_cottage".into(),
        size: [w, 9, d],
        palette: vec!["cobblestone".into(), "planks".into(), "log".into(), "glass".into(), "bricks".into()],
        anchors: vec![Anchor { name: "door".into(), kind: AnchorKind::Door, at: [4, 1, d - 1], facing: Facing::South }],
        tags: vec!["town_house".into()],
        ground: GroundPolicy::Pad,
        surround: Surround { radius: 0, mode: SurroundMode::Blend },
        slots: vec![Slot { name: "wall".into(), block: "planks".into() }],
    };
    let mut c = Chunk::default();
    for x in 0..w {
        for z in 0..d {
            c.set([x, 0, z], 1);
        }
    }
    for y in 1..=4 {
        for x in 0..w {
            for z in 0..d {
                if x != 0 && x != w - 1 && z != 0 && z != d - 1 {
                    continue;
                }
                let corner = (x == 0 || x == w - 1) && (z == 0 || z == d - 1);
                let door = z == d - 1 && x == 4 && y <= 2;
                let window = y == 2 && z == d - 1 && (x == 2 || x == 6);
                if door {
                    continue;
                }
                c.set([x, y, z], if corner { 3 } else if window { 4 } else { 2 });
            }
        }
    }
    // a gable roof along x: each layer one block in from the long sides
    for j in 0..4 {
        for x in 0..w {
            for z in j..d - j {
                c.set([x, 5 + j, z], 5);
            }
        }
    }
    Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).unwrap()
}

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Temp {
        let p = std::env::temp_dir().join(format!("vox-template-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        Temp(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_template_folder_round_trips() {
    let dir = Temp::new("round");
    let t = shrine();
    t.write_dir(&dir.0).unwrap();
    assert!(dir.0.join("template.ron").is_file() && dir.0.join("zones/0_0.blocks").is_file());
    let back = Template::read_dir(&dir.0).unwrap();
    assert_eq!(back, t);
    // writing again over the same folder is the same folder
    t.write_dir(&dir.0).unwrap();
    assert_eq!(Template::read_dir(&dir.0).unwrap(), t);
    // geometry is a zone blob, not text
    assert!(std::fs::metadata(dir.0.join("zones/0_0.blocks")).unwrap().len() < 400);
}

#[test]
fn a_bad_folder_is_refused() {
    let dir = Temp::new("bad");
    shrine().write_dir(&dir.0).unwrap();
    // a zone file named for another zone
    std::fs::copy(dir.0.join("zones/0_0.blocks"), dir.0.join("zones/3_3.blocks")).unwrap();
    assert!(Template::read_dir(&dir.0).is_err());
    std::fs::remove_file(dir.0.join("zones/3_3.blocks")).unwrap();
    // a description that does not check (a slot with no palette entry)
    let text = std::fs::read_to_string(dir.0.join("template.ron")).unwrap().replace("\"cobblestone\",\n        ),", "\"nothing\",\n        ),");
    std::fs::write(dir.0.join("template.ron"), text).unwrap();
    assert!(Template::read_dir(&dir.0).is_err());
    // no description at all
    std::fs::remove_file(dir.0.join("template.ron")).unwrap();
    assert!(Template::read_dir(&dir.0).is_err());
}

/// `data/templates/shrine` is the folder the builder above writes. `VOX_BLESS=1 cargo test` rewrites it.
#[test]
fn the_shrine_in_data_is_what_the_builder_makes() {
    let dir = data_dir().join("templates/shrine");
    if std::env::var_os("VOX_BLESS").is_some() {
        shrine().write_dir(&dir).unwrap();
    }
    assert_eq!(Template::read_dir(&dir).unwrap(), shrine(), "run with VOX_BLESS=1 to rewrite data/templates/shrine");
}

#[test]
fn a_spec_places_the_shrine_turned_by_its_seed_with_nothing_growing_inside_it() {
    let pal = palette();
    let shrine = Arc::new(Template::read_dir(&data_dir().join("templates/shrine")).unwrap());
    let grass = pal.iter().position(|n| n == "grass").unwrap() as u16 + 1;
    let bounds = Bounds { lo: [-96, 0, -96], hi: [96, 64, 96] };
    let mut turns_seen = std::collections::BTreeSet::new();
    for seed in 0..24u64 {
        let spec = Generator::Place { template: "shrine".into(), seed, block: "stone".into(), height: 20, scatter: "grass".into(), permille: 600 };
        let g = spec.build(None, Some(shrine.clone()), Default::default()).unwrap();
        assert_eq!(g.name(), "place");
        let mut w = World::new(bounds, pal.len() as u16);
        g.fill(&mut w, [0, 0], &pal, Detail::Full);
        // the placement the generator made: the same transform, centred on the origin
        let t = Transform::from_seed(seed);
        turns_seen.insert((t.turns, t.mirror));
        let p = Placement { template: shrine.clone(), at: [-4, 21, -4], transform: t, swaps: vec![] };
        let (min, max) = p.footprint();
        let at = |x: i64, y: i32, z: i64| w.get([x as i32, y, z as i32]);
        // the platform is where the footprint says, on the plain's top (a pad at 20, so level)
        assert_eq!(at(min[0], 21, min[1]), pal.iter().position(|n| n == "stone_bricks").unwrap() as u16 + 1, "seed {seed}");
        assert_eq!(at(min[0] - 1, 21, min[1]), 0, "seed {seed}: nothing outside the footprint at the platform's height but scatter");
        let (mut inside, mut thin, mut open) = (0, 0, 0);
        for x in -96..96i64 {
            for z in -96..96i64 {
                // grass sits on top of the ground: y 21 outside the footprint (the platform's own layer is y 21 inside)
                let is = at(x, 21, z) == grass;
                let in_fp = x >= min[0] && x < max[0] && z >= min[1] && z < max[1];
                let d = (min[0] - x).max(x - (max[0] - 1)).max(min[1] - z).max(z - (max[1] - 1)).max(0);
                if in_fp {
                    inside += usize::from(is);
                } else if d < 8 {
                    thin += usize::from(is);
                } else {
                    open += usize::from(is);
                }
            }
        }
        assert_eq!(inside, 0, "seed {seed}");
        assert!(open > 4000, "seed {seed}: {open}");
        // thin: some, but fewer per column than open ground
        let skirt_cols = ((max[0] - min[0] + 16) * (max[1] - min[1] + 16) - (max[0] - min[0]) * (max[1] - min[1])) as f64;
        let open_cols = (192.0 * 192.0) - skirt_cols - ((max[0] - min[0]) * (max[1] - min[1])) as f64;
        assert!((thin as f64 / skirt_cols) < (open as f64 / open_cols), "seed {seed}: thin {thin} of {skirt_cols}, open {open} of {open_cols}");
        // the same again, byte for byte
        let mut again = World::new(bounds, pal.len() as u16);
        spec.build(None, Some(shrine.clone()), Default::default()).unwrap().fill(&mut again, [0, 0], &pal, Detail::Full);
        assert!(w.keys().into_iter().all(|k| w.chunk(k) == again.chunk(k)) && w.keys().len() == again.keys().len());
    }
    assert_eq!(turns_seen.len(), 8, "the 24 seeds turned it every way");
    // a place spec with no template is refused
    assert!(Generator::Place { template: "x".into(), seed: 0, block: "stone".into(), height: 0, scatter: String::new(), permille: 0 }.build(None, None, Default::default()).is_err());
}

/// `data/templates/crypt_hall` and `crypt_vault` are the folders the builders above write
/// (`VOX_BLESS=1 cargo test` rewrites them). The generated crypt's dungeon draws on them.
#[test]
fn the_crypt_templates_in_data_are_what_the_builders_make() {
    for (name, t) in [("crypt_hall", crypt_hall()), ("crypt_vault", crypt_vault()), ("town_cottage", town_cottage())] {
        let dir = data_dir().join("templates").join(name);
        if std::env::var_os("VOX_BLESS").is_some() {
            t.write_dir(&dir).unwrap();
        }
        assert_eq!(Template::read_dir(&dir).unwrap(), t, "run with VOX_BLESS=1 to rewrite data/templates/{name}");
    }
}

#[test]
fn the_pools_in_data_make_the_generated_crypt_from_templates() {
    use vox_core::generator::{Dungeon, DungeonParams};
    let pools = load_pools(&data_dir().join("templates"));
    assert!(pools.named("shrine").is_some() && pools.tagged("crypt_goal").len() == 1 && pools.tagged("crypt_room").len() == 1);
    let params = DungeonParams { rules: "crypt".into(), ..Default::default() };
    let mut templated = 0;
    for seed in 0..20 {
        let d = Dungeon::new(&DungeonParams { seed, ..params.clone() }, pools.clone());
        let p = d.plan();
        assert!(p.solved);
        templated += usize::from(p.rooms.iter().all(|r| r.placement.is_some()));
    }
    assert!(templated >= 10, "{templated} of 20 crypts used only templates");
}

/// A walker over the made blocks: standable cells (air, air above, solid below), one step up or
/// three down; true when it reaches within four blocks of the goal marker from the spawn marker.
fn walks_to_goal(w: &World, spawn: [i32; 3], goal: [i32; 3]) -> bool {
    let free = |c: [i32; 3]| w.get(c) == 0 && w.get([c[0], c[1] + 1, c[2]]) == 0 && w.get([c[0], c[1] - 1, c[2]]) != 0;
    let mut seen = std::collections::HashSet::from([spawn]);
    let mut q = std::collections::VecDeque::from([spawn]);
    while let Some(c) = q.pop_front() {
        if (c[0] - goal[0]).abs() <= 3 && (c[2] - goal[2]).abs() <= 3 && c[1] == goal[1] {
            return true;
        }
        for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            for dy in -3..=1 {
                let n = [c[0] + dx, c[1] + dy, c[2] + dz];
                if free(n) && seen.insert(n) {
                    q.push_back(n);
                }
            }
        }
    }
    false
}

#[test]
fn the_crypt_made_from_the_pools_can_be_walked_from_the_entrance_to_the_altar() {
    use vox_core::generator::{Dungeon, DungeonParams, Generator as _, Layout, MarkerKind};
    let pools = load_pools(&data_dir().join("templates"));
    let pal = palette();
    let mut walked = 0;
    for layout in [Layout::Rooms, Layout::Bsp] {
        for seed in 0..12 {
            let d = Dungeon::new(&DungeonParams { seed, layout, ..Default::default() }, pools.clone());
            let mut w = World::new(DungeonParams::default().bounds(), 10);
            d.fill(&mut w, [0, 0], &pal, Detail::Full);
            let at = |k: MarkerKind| {
                let m = d.markers([0, 0]).into_iter().find(|m| m.kind == k).unwrap();
                [m.at[0] as i32, m.at[1] as i32, m.at[2] as i32]
            };
            assert!(walks_to_goal(&w, at(MarkerKind::Spawn), at(MarkerKind::Goal)), "{layout:?} seed {seed}");
            walked += 1;
        }
    }
    assert_eq!(walked, 24);
}

#[test]
fn the_town_in_data_reads_and_its_cottages_come_from_the_pool() {
    use vox_core::generator::{City, CityParams};
    let level = crate::level::Level::read_dir(&data_dir().join("worlds/town")).unwrap();
    let Some(Generator::City(params)) = level.file.generator.clone() else { panic!("the sample names a city") };
    assert_eq!(params.rules, "city");
    let pools = load_pools(&data_dir().join("templates"));
    assert_eq!(pools.tagged("town_house").len(), 1);
    let city = City::new(&params, pools);
    let houses: Vec<_> = city.plan().buildings.iter().filter(|b| b.role == vox_core::generator::city::Role::House).collect();
    assert!(!houses.is_empty() && houses.iter().filter(|b| !b.procedural).count() * 2 > houses.len(), "most houses are cottages");
    let _ = CityParams::default();
    let made = level.file.generator.as_ref().unwrap().build(None, None, load_pools(&data_dir().join("templates"))).unwrap();
    assert_eq!((made.name(), made.rules()), ("city", Some("city")));
}

/// World rules (step 5): a generated world's rules are its preset and the generator's places, a
/// hand-written `rules` in `world.ron` is read and kept, and a typo in a preset is an error.
#[test]
fn a_generated_worlds_rules_are_its_preset_plus_the_generators_zones() {
    use vox_core::rules::{Actor, Area, Effect, Rules, Verb, Zone};
    let pools = load_pools(&data_dir().join("templates"));
    let town = crate::level::Level::read_dir(&data_dir().join("worlds/town")).unwrap();
    let rules = town.world_rules(&pools, None).unwrap();
    assert_eq!(rules.preset.as_deref(), Some("city"));
    let market = rules.zones.iter().find(|z| z.name == "market").expect("the plaza is the market");
    let Area::Rect { min, max } = market.area else { panic!("a rectangle") };
    assert_eq!((max[0] - min[0], max[1] - min[1]), (17, 17), "the plaza's own size");
    let me = Actor::default();
    assert_eq!(rules.check(&me, Verb::Trade, [min[0], 9, min[1]]).effect, Effect::Allow);
    assert!(rules.check(&me, Verb::Trade, [min[0] - 40, 9, min[1]]).blocks());

    let crypt = crate::level::Level::read_dir(&data_dir().join("worlds/dungeons/generated")).unwrap();
    let rules = crypt.world_rules(&pools, None).unwrap();
    assert_eq!(rules.preset.as_deref(), Some("crypt"));
    assert!(!rules.check(&me, Verb::Harm, [3, 3, 3]).blocks(), "the crypt is deadly");

    // a file's own rules are read back, and its preset wins over the generator's
    let mut hand = town.clone();
    let zone = Zone { name: "vault".into(), area: Area::Box { min: [0, 0, 0], max: [4, 4, 4] }, owners: vec![1], preset: Some("sanctuary".into()), laws: vec![] };
    hand.file.rules = Some(Rules { preset: Some("wild".into()), zones: vec![zone] });
    let text = ron::to_string(&hand.file).unwrap();
    let back: crate::level::WorldFile = ron::from_str(&text).unwrap();
    assert_eq!(back.rules, hand.file.rules);
    let rules = hand.world_rules(&pools, None).unwrap();
    assert_eq!(rules.preset.as_deref(), Some("wild"));
    assert_eq!(rules.zones.len(), 2, "the file's zone and the market");

    hand.file.rules = Some(Rules { preset: Some("castle".into()), zones: vec![] });
    assert!(hand.world_rules(&pools, None).unwrap_err().to_string().contains("castle"));
}

#[test]
fn a_generated_world_makes_a_top_down_preview_and_a_hand_made_one_does_not() {
    let pools = load_pools(&data_dir().join("templates"));
    let town = crate::level::Level::read_dir(&data_dir().join("worlds/town")).unwrap();
    let (ppm, [w, d]) = town.preview_ppm(&pools, 4).unwrap();
    assert!(ppm.starts_with(format!("P6\n{w} {d}\n255\n").as_bytes()));
    let header = format!("P6\n{w} {d}\n255\n").len();
    assert_eq!(ppm.len(), header + w * d * 3);
    let colours: std::collections::HashSet<_> = ppm[header..].chunks(3).collect();
    assert!(colours.len() > 6, "roads, paving, grass and roofs differ: {}", colours.len());
    let yard = crate::level::Level::read_dir(&data_dir().join("worlds/yard"));
    if let Ok(yard) = yard {
        assert!(yard.preview_ppm(&pools, 4).is_err());
    }
}
