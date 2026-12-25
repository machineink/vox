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

/// FNV-1a over every cell of the dungeon's box, so one number stands for the whole output.
fn blocks_hash(d: &Dungeon) -> u64 {
    let (w, p) = (world_of(d), d.plan());
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for y in 0..p.top {
        for z in 0..p.size[1] {
            for x in 0..p.size[0] {
                h = (h ^ u64::from(w.get([x, y, z]))).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    h
}

/// `blocks_hash` of seed 7 as the generator made it before `open_top` and `exit` existed.
const PINNED_ROOMS_7: u64 = 4906004507502317536;
const PINNED_BSP_7: u64 = 5541552126512334434;

#[test]
fn dungeon_output_with_open_top_off_is_what_it_was() {
    // pinned before `open_top` and `exit` existed: a seed's blocks must not move when both are off
    let d = Dungeon::new(&params(7, Layout::Rooms), Default::default());
    assert_eq!(blocks_hash(&d), PINNED_ROOMS_7, "the default output changed: bump DUNGEON_VERSION on purpose");
    let d = Dungeon::new(&params(7, Layout::Bsp), Default::default());
    assert_eq!(blocks_hash(&d), PINNED_BSP_7, "the default output changed: bump DUNGEON_VERSION on purpose");
    assert!(!DungeonParams::default().open_top && DungeonParams::default().exit.is_none());
    // and no exit marker or entity comes of it
    assert!(d.markers([0, 0]).iter().all(|m| m.kind != MarkerKind::Exit));
    assert_eq!(entities(&d).len(), 2, "a spawn and an objective");
}

#[test]
fn dungeon_open_top_opens_every_room_and_corridor_to_the_sky() {
    for layout in [Layout::Rooms, Layout::Bsp] {
        for seed in 0..20u64 {
            let closed = Dungeon::new(&params(seed, layout), Default::default());
            let d = Dungeon::new(&DungeonParams { open_top: true, ..params(seed, layout) }, Default::default());
            let (p, w) = (d.plan().clone(), world_of(&d));
            // the plan does not depend on it
            assert_eq!(p.markers, closed.plan().markers, "{layout:?} seed {seed}");
            assert_eq!(p.air(), closed.plan().air());
            assert!(p.solved && p.walkable(), "{layout:?} seed {seed}");
            assert!(voxel_walk(&w, &p), "{layout:?} seed {seed}\n{}", ascii(&p));
            // every air cell of a room has air above it, up to the top of the rock
            for r in &p.rooms {
                for z in r.min[1]..r.max()[1] {
                    for x in r.min[0]..r.max()[0] {
                        for y in r.floor..r.floor + r.height {
                            if w.get([x, y, z]) != 0 {
                                continue;
                            }
                            for up in y..p.top {
                                assert_eq!(w.get([x, up, z]), 0, "{layout:?} seed {seed}: room {} at {x},{y},{z} is roofed at {up}", r.id);
                            }
                        }
                    }
                }
            }
            // the walls stay: round every room and corridor the rock stands over the floor, higher
            // than a jump off an altar and no higher than the walls of a floor beside it
            let [sw, sd] = p.size;
            let air = p.air();
            let inside = |x: i32, z: i32| air.iter().any(|b| (b.min[0]..b.max[0]).contains(&x) && (b.min[2]..b.max[2]).contains(&z));
            let jump = 1.0 + crate::in_blocks(crate::movement::JUMP_HEIGHT);
            for b in &air {
                for x in b.min[0] - 1..=b.max[0] {
                    for z in b.min[2] - 1..=b.max[2] {
                        if inside(x, z) {
                            continue;
                        }
                        let high = (b.min[1]..p.top).take_while(|y| w.get([x, *y, z]) != 0).count() as i32;
                        assert!(high as f32 > jump, "{layout:?} seed {seed}: a wall {high} high at {x},{z}");
                        let near = |lo: i32, hi: i32, v: i32| (lo - OPEN_RING..hi + OPEN_RING).contains(&v);
                        let beside = air.iter().filter(|o| near(o.min[0], o.max[0], x) && near(o.min[2], o.max[2], z)).map(|o| o.min[1]).max().unwrap();
                        assert_eq!(b.min[1] + high, beside + OPEN_WALL, "{layout:?} seed {seed}: the wall at {x},{z}");
                    }
                }
            }
            // the outer shell is rock all round, and the floors are laid
            for y in 0..plan::BASE_FLOOR + OPEN_WALL {
                for i in 0..sw.max(sd) {
                    for [x, z] in [[i.min(sw - 1), 0], [i.min(sw - 1), sd - 1], [0, i.min(sd - 1)], [sw - 1, i.min(sd - 1)]] {
                        assert_ne!(w.get([x, y, z]), 0, "{layout:?} seed {seed}: the shell has a hole at {x},{y},{z}");
                    }
                }
            }
            // more air than closed, and nothing else changed below the roofs
            let wc = world_of(&closed);
            for y in 0..p.top {
                for z in 0..sd {
                    for x in 0..sw {
                        if wc.get([x, y, z]) == 0 {
                            assert_eq!(w.get([x, y, z]), 0, "{layout:?} seed {seed}: open top filled {x},{y},{z}");
                        }
                    }
                }
            }
        }
    }
}

/// [`OPEN_WALL`] and [`OPEN_RING`] against the movement's own numbers: a jump off a lantern on an altar
/// is lower than the walls, and past the ring a running jump off the highest floor comes down below the
/// rock round the lowest.
#[test]
fn dungeon_rock_is_out_of_a_running_jumps_reach() {
    use crate::movement::{JUMP_HEIGHT, RUN};
    assert!(OPEN_WALL as f32 > 2.0 + crate::in_blocks(JUMP_HEIGHT));
    let g = crate::moves::GRAVITY;
    let up = (2.0 * g * JUMP_HEIGHT).sqrt();
    let t = (OPEN_RING as f32 - 2.0 * crate::body::PLAYER_HALF.ceil()) * crate::BLOCK_M / RUN;
    let lands = plan::MAX_RISE as f32 + crate::in_blocks(up * t - 0.5 * g * t * t);
    assert!(lands < OPEN_WALL as f32, "a jump lands {lands} over the lowest floor");
}

fn with_exit(seed: u64, layout: Layout) -> Dungeon {
    let exit = Some(ExitSpec { url: "/w/atlas-home-39-154/ws".into(), arrive: [200.0, 20.0, 4.0], level: String::new() });
    Dungeon::new(&DungeonParams { exit, ..params(seed, layout) }, Default::default())
}

/// The exit's doorway as the cells its box takes: three across, four up, one along.
fn exit_cells(p: &crate::entity::Portal) -> Vec<[i32; 3]> {
    let across = if p.axis == crate::entity::Axis::X { [0, 1] } else { [1, 0] };
    let (cx, cz) = (p.at[0].floor() as i32, p.at[2].floor() as i32);
    let mut cells = Vec::new();
    for w in -1..=1 {
        for h in 0..p.size[1] as i32 {
            cells.push([cx + across[0] * w, p.at[1] as i32 + h, cz + across[1] * w]);
        }
    }
    assert_eq!(p.size, [3.0, 4.0]);
    cells
}

#[test]
fn dungeon_exit_stands_ahead_of_the_spawn_in_clear_air() {
    let clear = crate::body::PLAYER_HALF.ceil() as i32;
    let (mut with, mut without) = (0, 0);
    for layout in [Layout::Rooms, Layout::Bsp] {
        for open_top in [false, true] {
            for seed in 0..20u64 {
                let mut d = with_exit(seed, layout);
                if open_top {
                    d = Dungeon::new(&DungeonParams { open_top, ..d.params().clone() }, Default::default());
                }
                let w = world_of(&d);
                let spawn = d.plan().markers.iter().find(|m| m.kind == MarkerKind::Spawn).unwrap().clone();
                let comps = entities(&d);
                let portals: Vec<_> = comps
                    .iter()
                    .filter_map(|c| if let crate::entity::Component::Portal(p) = c { Some(p) } else { None })
                    .collect();
                // a room too small for a doorway with room to walk through it gets none
                if portals.is_empty() {
                    without += 1;
                    assert_eq!(comps.len(), 2, "a spawn and an objective");
                    continue;
                }
                with += 1;
                assert_eq!(portals.len(), 1, "{layout:?} seed {seed}");
                let p = portals[0];
                assert_eq!(p.name, "exit");
                assert_eq!(p.level, "");
                assert_eq!(comps.len(), 3, "a spawn, an objective and the exit");
                assert_eq!(comps.iter().filter(|c| c.validate().is_ok()).count(), 3);
                assert_eq!(p.travel(), Some((Some("/w/atlas-home-39-154/ws".to_string()), [200.0, 20.0, 4.0])));
                // all air, and not where the player arrives
                let cells = exit_cells(p);
                for c in &cells {
                    assert_eq!(w.get(*c), 0, "{layout:?} seed {seed}: the exit is in rock at {c:?}\n{}", ascii(d.plan()));
                }
                let feet = [spawn.at[0] as i32, spawn.at[1] as i32, spawn.at[2] as i32];
                assert!(!cells.contains(&feet), "{layout:?} seed {seed}: the exit holds the spawn");
                // the spawn stands in front of it, 2 to 4 blocks from its plane, and outside its opening:
                // no latch holds you at build, and walking on from the spawn can cross it
                let door = crate::portal::Door::from_portal(p, None, [0.0; 3]);
                let at = [spawn.at[0] as f32 + 0.5, spawn.at[1] as f32, spawn.at[2] as f32 + 0.5];
                assert!(!door.within(at), "{layout:?} seed {seed}: you would arrive in the doorway");
                assert!((2.0..=4.0).contains(&door.side_of(at).abs()), "{layout:?} seed {seed}: the spawn is {} from the exit's plane", door.side_of(at));
                // a body crosses it: its middle reaches the plane with half its width either side, so
                // the cells `clear` before and past the plane, across its width and up to its height, are air too
                let walk = if p.axis == crate::entity::Axis::X { [1, 0] } else { [0, 1] };
                for c in &cells {
                    for t in (-clear..=clear).filter(|t| *t != 0) {
                        let n = [c[0] + walk[0] * t, c[1], c[2] + walk[1] * t];
                        assert_eq!(w.get(n), 0, "{layout:?} seed {seed}: the way through the exit is blocked at {n:?}");
                    }
                }
                // in the entrance room
                let room = &d.plan().rooms[spawn.room as usize];
                assert!(cells.iter().all(|c| room.contains([c[0], c[2]])));
                // and not on the way out: every cell of a corridor that leaves the room is on the spawn's side
                // of the exit's plane, or too far across from its opening for a body to be in it
                let across = if p.axis == crate::entity::Axis::X { [0.0, 1.0] } else { [1.0, 0.0] };
                for q in room_ways(d.plan(), room).0 {
                    let pt = [q[0] as f32 + 0.5, spawn.at[1] as f32, q[1] as f32 + 0.5];
                    let off = ((pt[0] - p.at[0]) * across[0] + (pt[2] - p.at[2]) * across[1]).abs();
                    assert!(
                        door.side_of(pt) * door.side_of(at) > 0.0 || off >= 1.5 + crate::body::PLAYER_HALF - 1e-3,
                        "{layout:?} seed {seed}: the way out at {q:?} runs through the exit ({off} across)\n{}",
                        ascii(d.plan())
                    );
                }
            }
        }
    }
    println!("exit made {with}, left out {without}");
    assert!(with >= 60, "the exit fits in {with} of {} dungeons only", with + without);
}

#[test]
fn dungeon_exit_is_off_by_default_and_dropped_when_it_cannot_be_a_doorway() {
    let d = Dungeon::new(&params(3, Layout::Rooms), Default::default());
    assert!(d.exit_marker().is_none());
    for (url, arrive) in [("", [0.0; 3]), ("/w/a b/ws", [0.0; 3]), ("/w/a/ws", [f32::NAN, 0.0, 0.0])] {
        let spec = Some(ExitSpec { url: url.into(), arrive, level: String::new() });
        let d = Dungeon::new(&DungeonParams { exit: spec, ..params(3, Layout::Rooms) }, Default::default());
        assert!(d.params().exit.is_none() && d.exit_marker().is_none(), "{url:?}");
    }
    // the same seed and spec put it in the same place
    assert_eq!(with_exit(5, Layout::Bsp).exit_marker(), with_exit(5, Layout::Bsp).exit_marker());
}
