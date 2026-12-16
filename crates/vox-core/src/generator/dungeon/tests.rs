use super::plan::*;
use super::*;
use crate::generator::MarkerKind;
use crate::generator::{
    Anchor, AnchorKind, Facing, GroundPolicy, Slot, Surround, SurroundMode, TemplateSpec,
};
use crate::world::{Bounds, World};

fn palette() -> Vec<String> {
    [
        "stone",
        "stone_bricks",
        "polished_stone",
        "lantern",
        "planks",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn params(seed: u64, layout: Layout) -> DungeonParams {
    DungeonParams {
        seed,
        layout,
        rooms: 8,
        size: [128, 128],
        ..DungeonParams::default()
    }
}

fn world_of(d: &Dungeon) -> World {
    let pal = palette();
    let p = d.plan();
    let mut w = World::new(
        Bounds {
            lo: [-32, -32, -32],
            hi: [p.size[0] + 32, p.top + 32, p.size[1] + 32],
        },
        10,
    );
    d.fill(&mut w, [0, 0], &pal, Detail::Full);
    w
}

/// The room-and-corridor map of a plan, one char a cell: `#` rock, `.` air at the lowest floor,
/// digits for the floor above it, `S` spawn and `G` goal.
pub fn ascii(p: &Plan) -> String {
    let [w, d] = p.size;
    let mut rows = vec![vec!['#'; w as usize]; d as usize];
    for b in p.air() {
        for z in b.min[2]..b.max[2] {
            for x in b.min[0]..b.max[0] {
                let up = (b.min[1] - BASE_FLOOR).clamp(0, 9);
                rows[z as usize][x as usize] = if up == 0 {
                    '.'
                } else {
                    char::from(b'0' + up as u8)
                };
            }
        }
    }
    for m in &p.markers {
        let c = match m.kind {
            MarkerKind::Spawn => 'S',
            MarkerKind::Goal => 'G',
            _ => continue,
        };
        rows[m.at[2] as usize][m.at[0] as usize] = c;
    }
    rows.iter()
        .map(|r| r.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_dungeon_is_deterministic_and_the_seed_changes_it() {
    for layout in [Layout::Rooms, Layout::Bsp] {
        let (a, b) = (
            Dungeon::new(&params(7, layout), Default::default()),
            Dungeon::new(&params(7, layout), Default::default()),
        );
        assert_eq!(ascii(a.plan()), ascii(b.plan()));
        let (wa, wb) = (world_of(&a), world_of(&b));
        assert_eq!(wa.keys().len(), wb.keys().len());
        assert!(wa.keys().into_iter().all(|k| wa.chunk(k) == wb.chunk(k)));
        let c = Dungeon::new(&params(8, layout), Default::default());
        assert_ne!(ascii(a.plan()), ascii(c.plan()), "{layout:?}");
        // a chunk on its own is the chunk of the fill
        let pal = palette();
        for k in wa.keys().into_iter().take(12) {
            assert!(
                wa.chunk(k).cloned() == a.paint([0, 0], k, &pal),
                "{:?}",
                k.0
            );
        }
    }
}

#[test]
fn every_seed_is_solvable_in_both_layouts() {
    let (mut fell_back, mut rerolled) = (0, 0);
    for layout in [Layout::Rooms, Layout::Bsp] {
        for seed in 0..120u64 {
            let d = Dungeon::new(&params(seed, layout), Default::default());
            let p = d.plan();
            assert!(
                p.solved && p.walkable(),
                "{layout:?} seed {seed} attempt {}:\n{}",
                p.attempt,
                ascii(p)
            );
            assert!(
                has_room(p, RoomKind::Entrance)
                    && has_room(p, RoomKind::Goal)
                    && p.rooms.len() >= 2
            );
            fell_back += usize::from(p.attempt >= 16);
            rerolled += usize::from(p.attempt > 0);
        }
    }
    // the check does work (some first plans fail) but the line is the rare last resort
    assert!(fell_back <= 12, "{fell_back} of 240 fell back to the line");
    println!("rerolled {rerolled}, line {fell_back} of 240");
}

/// Walks the blocks themselves: from the spawn to the goal over standable cells, a step up one or
/// down three. The plan's own check is on the same rules; this one reads what the chunks made.
fn voxel_walk(w: &World, p: &Plan) -> bool {
    let air = |x: i32, y: i32, z: i32| {
        y >= 0 && x >= 0 && z >= 0 && x < p.size[0] && z < p.size[1] && w.get([x, y, z]) == 0
            || false
    };
    let solid = |x: i32, y: i32, z: i32| w.get([x, y, z]) != 0;
    let stand = |x: i32, y: i32, z: i32| air(x, y, z) && air(x, y + 1, z) && solid(x, y - 1, z);
    let s = p
        .markers
        .iter()
        .find(|m| m.kind == MarkerKind::Spawn)
        .unwrap()
        .at;
    let g = p
        .markers
        .iter()
        .find(|m| m.kind == MarkerKind::Goal)
        .unwrap()
        .at;
    let start = [s[0] as i32, s[1] as i32, s[2] as i32];
    assert!(
        stand(start[0], start[1], start[2]),
        "the spawn is standable"
    );
    let mut seen = std::collections::BTreeSet::from([start]);
    let mut q = std::collections::VecDeque::from([start]);
    while let Some([x, y, z]) = q.pop_front() {
        let goal = p.rooms.iter().find(|r| r.kind == RoomKind::Goal).unwrap();
        if goal.contains([x, z])
            && y == goal.floor
            && (x - g[0] as i32).abs() <= 3
            && (z - g[2] as i32).abs() <= 3
        {
            return true;
        }
        for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            for dy in -3..=1 {
                let n = [x + dx, y + dy, z + dz];
                if stand(n[0], n[1], n[2]) && seen.insert(n) {
                    q.push_back(n);
                }
            }
        }
    }
    if std::env::var("DBG").is_ok() {
        let far = seen.iter().max_by_key(|c| c[0] + c[2]).unwrap();
        eprintln!("reached {} cells, e.g. {:?}", seen.len(), far);
        for c in p.corridors.iter() {
            for (i, q) in c.path.iter().enumerate() {
                let y = c.ys[i];
                if !seen.contains(&[q[0], y, q[1]]) {
                    eprintln!(
                        "corridor {}-{} first unreached at step {i} {:?} y {y}",
                        c.a, c.b, q
                    );
                    break;
                }
            }
        }
    }
    false
}

#[test]
fn the_blocks_can_be_walked_from_spawn_to_goal_and_nothing_leaks() {
    let pal = palette();
    let rock = 1u16;
    for layout in [Layout::Rooms, Layout::Bsp] {
        for seed in 0..30u64 {
            let d = Dungeon::new(&params(seed, layout), Default::default());
            let w = world_of(&d);
            let p = d.plan();
            assert!(voxel_walk(&w, p), "{layout:?} seed {seed}\n{}", ascii(p));
            // nothing is made outside the dungeon's box, and its outer shell is rock all round
            let [sw, sd] = p.size;
            for k in w.keys() {
                let (lo, _) = chunk_box(k);
                assert!(
                    lo[0] >= 0
                        && lo[2] >= 0
                        && lo[0] < sw
                        && lo[2] < sd
                        && lo[1] >= 0
                        && lo[1] < p.top,
                    "{:?}",
                    k.0
                );
            }
            for x in 0..sw {
                for y in 0..p.top {
                    for z in [0, sd - 1] {
                        assert!(w.get([x, y, z]) != 0, "the shell has a hole at {x},{y},{z}");
                    }
                }
            }
            for z in 0..sd {
                for y in 0..p.top {
                    for x in [0, sw - 1] {
                        assert!(w.get([x, y, z]) != 0);
                    }
                }
            }
            // and the world holds the theme: floors, an altar, lights
            let count = |id: u16| {
                (0..sw)
                    .flat_map(|x| (0..sd).flat_map(move |z| (0..p.top).map(move |y| [x, y, z])))
                    .filter(|&c| w.get(c) == id)
                    .count()
            };
            assert!(
                count(2) > 100 && count(3) == 1 && count(4) >= 4,
                "{layout:?} {seed}"
            );
            let _ = (rock, &pal);
        }
    }
}

#[test]
fn markers_are_in_rooms_on_the_floor() {
    for layout in [Layout::Rooms, Layout::Bsp] {
        for seed in 0..40u64 {
            let d = Dungeon::new(&params(seed, layout), Default::default());
            let (p, w) = (d.plan().clone(), world_of(&d));
            let kinds: Vec<_> = p.markers.iter().map(|m| m.kind).collect();
            assert_eq!(kinds.iter().filter(|k| **k == MarkerKind::Spawn).count(), 1);
            assert_eq!(kinds.iter().filter(|k| **k == MarkerKind::Goal).count(), 1);
            for m in &p.markers {
                let r = &p.rooms[m.room as usize];
                let (x, y, z) = (m.at[0] as i32, m.at[1] as i32, m.at[2] as i32);
                assert!(
                    r.contains([x, z]) && y == r.floor,
                    "{:?} {m:?} not on room {}'s floor",
                    layout,
                    r.id
                );
                if !matches!(m.kind, MarkerKind::Light | MarkerKind::Goal) {
                    assert_eq!(w.get([x, y, z]), 0, "{m:?} is in air");
                }
                if m.kind != MarkerKind::Light {
                    assert_ne!(w.get([x, y - 1, z]), 0, "{m:?} stands on something");
                }
            }
            let comps = to_components(&p.markers);
            assert_eq!(comps.len(), 2, "a spawn and an objective");
        }
    }
}

/// A procedural fallback and a template pool: a 9 × 5 × 7 hall with doorways on its east and
/// west sides, in the pool `crypt_room`.
fn hall(tags: &[&str]) -> Arc<Template> {
    let spec = TemplateSpec {
        name: format!("hall_{}", tags.join("_")),
        size: [9, 5, 7],
        palette: vec!["stone_bricks".into(), "planks".into()],
        anchors: vec![
            Anchor {
                name: "west".into(),
                kind: AnchorKind::Corridor,
                at: [0, 1, 3],
                facing: Facing::West,
            },
            Anchor {
                name: "east".into(),
                kind: AnchorKind::Corridor,
                at: [8, 1, 3],
                facing: Facing::East,
            },
            Anchor {
                name: "bed".into(),
                kind: AnchorKind::Spawn,
                at: [4, 1, 3],
                facing: Facing::North,
            },
        ],
        tags: tags.iter().map(|s| s.to_string()).collect(),
        ground: GroundPolicy::Ignore,
        surround: Surround {
            radius: 0,
            mode: SurroundMode::Blend,
        },
        slots: vec![Slot {
            name: "wall".into(),
            block: "stone_bricks".into(),
        }],
    };
    let mut c = Chunk::default();
    for x in 0..9 {
        for z in 0..7 {
            c.set([x, 0, z], 1);
            c.set([x, 4, z], 1);
            if x == 0 || x == 8 || z == 0 || z == 6 {
                for y in 1..4 {
                    // a doorway in the middle of the west and east walls
                    if !(z == 3 && (x == 0 || x == 8) && y < 3) {
                        c.set([x, y, z], 1);
                    }
                }
            }
        }
    }
    Arc::new(Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).unwrap())
}

#[test]
fn rooms_come_from_template_pools_and_fall_back_without_them() {
    // with no pools every room is procedural
    let d = Dungeon::new(&params(3, Layout::Rooms), Default::default());
    assert!(
        d.plan().rooms.iter().all(|r| r.placement.is_none()),
        "empty pools: procedural rooms"
    );
    // with a pool of halls the rooms are halls, their corridors meet their doorways, and it still walks
    let pools =
        TemplatePools::from_templates([hall(&["crypt_room", "crypt_entrance", "crypt_goal"])]);
    let mut with_templates = 0;
    for layout in [Layout::Rooms, Layout::Bsp] {
        for seed in 0..30u64 {
            let d = Dungeon::new(&params(seed, layout), pools.clone());
            let (p, w) = (d.plan(), world_of(&d));
            assert!(p.solved);
            if p.rooms.iter().all(|r| r.placement.is_some()) {
                with_templates += 1;
                assert!(
                    voxel_walk(&w, p),
                    "{layout:?} seed {seed} with halls\n{}",
                    ascii(p)
                );
                // every corridor starts or ends at a doorway: the cell beside the port is air
                for c in &p.corridors {
                    for (room, cell) in [(c.a, c.path[0]), (c.b, *c.path.last().unwrap())] {
                        let port = p.rooms[room].ports.iter().any(|q| q.at == cell);
                        assert!(port, "corridor end {cell:?} is a port of room {room}");
                    }
                }
            }
        }
    }
    assert!(
        with_templates >= 20,
        "{with_templates} of 60 dungeons used only halls"
    );
}

#[test]
fn params_are_clamped_and_round_trip() {
    let wild = DungeonParams {
        rooms: 9999,
        size: [1, 99999],
        height: 0,
        attempts: 0,
        ..Default::default()
    };
    let s = wild.sane();
    assert_eq!(
        (s.rooms, s.size, s.height, s.attempts),
        (64, [48, 512], 4, 1)
    );
    // tiny areas still make a dungeon (the line)
    let tiny = Dungeon::new(
        &DungeonParams {
            size: [48, 48],
            rooms: 30,
            ..Default::default()
        },
        Default::default(),
    );
    assert!(tiny.plan().solved);
    let d = Dungeon::new(
        &DungeonParams {
            rules: "crypt".into(),
            ..Default::default()
        },
        Default::default(),
    );
    assert_eq!(d.rules(), Some("crypt"));
    assert_eq!(
        Dungeon::new(&Default::default(), Default::default()).rules(),
        None
    );
}

/// `VOX_DUNGEON_MAP=<file> cargo test -p vox-core --lib dungeon_map` writes the maps of a few seeds
/// (both layouts), for the design document's picture.
#[test]
fn dungeon_map() {
    let Ok(path) = std::env::var("VOX_DUNGEON_MAP") else {
        return;
    };
    let mut out = String::new();
    for (layout, seed) in [(Layout::Rooms, 1), (Layout::Rooms, 2), (Layout::Bsp, 1), (Layout::Bsp, 2)] {
        let d = Dungeon::new(&params(seed, layout), Default::default());
        out += &format!("== {layout:?} {seed}\n{}\n", ascii(d.plan()));
    }
    std::fs::write(path, out).unwrap();
}

/// A length of corridor, 5 wide and 6 high and `n` long: floor, side walls and ceiling, a core of air.
fn piece(name: &str, n: i32, tags: &[&str]) -> Arc<Template> {
    let spec = TemplateSpec {
        name: name.into(),
        size: [5, 6, n],
        palette: vec!["stone_bricks".into()],
        anchors: Vec::new(),
        tags: tags.iter().map(|s| s.to_string()).collect(),
        ground: GroundPolicy::Ignore,
        surround: Surround { radius: 0, mode: SurroundMode::Blend },
        slots: Vec::new(),
    };
    let mut c = Chunk::default();
    for x in 0..5 {
        for z in 0..n {
            c.set([x, 0, z], 1);
            c.set([x, 5, z], 1);
            if x == 0 || x == 4 {
                for y in 1..5 {
                    c.set([x, y, z], 1);
                }
            }
        }
    }
    Arc::new(Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).unwrap())
}

#[test]
fn corridors_are_dressed_with_pieces_when_the_pool_has_them_and_still_walk() {
    // no pool, no pieces: the dungeon is what it was
    let plain = Dungeon::new(&params(5, Layout::Rooms), Default::default());
    assert!(pieces::pieces(plain.plan(), &[], 5).is_empty());
    // a piece that breaks the contract (a block in the core) is ignored
    let mut bad = piece("bad", 4, &["crypt_corridor"]);
    let mut spec = bad.spec.clone();
    spec.name = "bad".into();
    let mut c = Chunk::default();
    c.set([2, 2, 1], 1);
    bad = Arc::new(Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).unwrap());
    assert!(!pieces::fits(&bad));
    let pools = TemplatePools::from_templates([piece("run4", 4, &["crypt_corridor"]), piece("run3", 3, &["crypt_corridor"]), bad]);
    let (mut dressed, mut total) = (0, 0);
    for layout in [Layout::Rooms, Layout::Bsp] {
        for seed in 0..20u64 {
            let d = Dungeon::new(&params(seed, layout), pools.clone());
            let p = d.plan();
            let laid = pieces::pieces(p, pools.tagged("crypt_corridor"), seed);
            total += laid.len();
            dressed += usize::from(!laid.is_empty());
            // the blocks, with the pieces stamped, still walk from the spawn to the goal
            assert!(voxel_walk(&world_of(&d), p), "{layout:?} seed {seed} with corridor pieces\n{}", ascii(p));
        }
    }
    assert!(dressed >= 10 && total >= 20, "{dressed} dungeons dressed, {total} pieces");
}
