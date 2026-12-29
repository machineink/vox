//! The server's walk against real block shapes (a door, stairs, a fence) and past a planet tile's
//! edge, on the borrowed ground or held at the edge for the next tile.

use super::shown_blob;
use crate::world::walk::Walk;
use crate::world::*;
use std::collections::HashMap;
use std::sync::Arc;
use vox_core::body::Player as BodyPlayer;
use vox_core::movement::{MoveCmd, MoveEnv, MoveState, Tuning, step};
use vox_core::moves::Falling;
use vox_core::planet::{Params, Planet};
use vox_core::shape::{Box16, Facing, Shape};
use vox_core::terrain::{Tile, tile_id};

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
const SHAPES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/shapes.json"));
/// A tick of the fast clock, seconds (25 Hz).
const TICK: f32 = 0.04;

/// The real palette, shape variants and all.
fn config(db: &str) -> Config {
    let mut c = Config::new(db, vox_core::palette_names_with(BLOCKS, SHAPES).unwrap());
    c.blocks_json = Some(BLOCKS.into());
    c.name = "unit".into();
    c.shadow_walk = true;
    c
}

fn id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap_or_else(|| panic!("no {name}")) + 1) as u16
}

/// A world with a flat stone floor round the spawn, and the feet's place on it.
fn flat() -> (WorldState, [f32; 3]) {
    let mut c = config(":memory:");
    c.trust_moves = true;
    let mut s = WorldState::open(c).unwrap();
    let (at, stone) = (s.spawn.map(|v| v.floor() as i32), id(&s, "stone"));
    for x in at[0] - 40..at[0] + 40 {
        for z in at[2] - 40..at[2] + 40 {
            s.world.set([x, at[1] - 1, z], stone);
        }
    }
    (s, [at[0] as f32 + 0.5, at[1] as f32, at[2] as f32 + 0.5])
}

fn join(s: &mut WorldState, account: Option<u64>, at: [f32; 3]) -> mpsc::Receiver<Message> {
    // room for a whole planet tile's chunks, which a join with no view sends at once
    let (tx, rx) = mpsc::channel(1 << 20);
    s.join_as(1, tx, vox_core::wire::PROTOCOL, "P1".into(), vec![], account, Some(at), None, false);
    rx
}

fn walk(s: &WorldState) -> &Walk {
    s.players[&1].walk.as_ref().expect("a walk")
}

fn pos(s: &WorldState) -> [f32; 3] {
    walk(s).state.body.pos
}

/// Sends one command and ticks, so it is stepped; an owned body's player shows themself too.
fn one(s: &mut WorldState, seq: u32, cmd: MoveCmd) {
    s.message(1, ToServer::Input { first: seq, cmds: vec![cmd] });
    if walk(s).owned {
        s.message(1, ToServer::Pose { at: pos(s), blob: shown_blob() });
    }
    s.fast_step(TICK);
    assert!(walk(s).queue.is_empty(), "command {seq} was not stepped");
}

/// `n` copies of `cmd`, one a tick.
fn drive(s: &mut WorldState, cmd: MoveCmd, n: u32) {
    let from = walk(s).acked;
    for seq in from + 1..=from + n {
        one(s, seq, cmd);
    }
}

/// +z
fn forward() -> MoveCmd {
    MoveCmd { dir: [0, 127], flags: 0 }
}

/// +x
fn east() -> MoveCmd {
    MoveCmd { dir: [127, 0], flags: 0 }
}

/// A wall across the way 8 blocks on, with a doorway 4 wide and a door (`open` or `shut`) in each
/// side of it; where the walk ends.
fn through_doors(open: &str) -> (f32, f32) {
    let (mut s, at) = flat();
    let [x, y, z] = at.map(|v| v.floor() as i32);
    let (stone, low, high) = (id(&s, "stone"), id(&s, &format!("planks_door_n_{open}_low")), id(&s, &format!("planks_door_n_{open}_high")));
    for dx in -12..12 {
        for dy in 0..12 {
            let b = match dx {
                -2 if dy < 9 => low,
                1 if dy < 9 => high,
                -1 | 0 if dy < 9 => continue,
                _ => stone,
            };
            s.world.set([x + dx, y + dy, z + 8], b);
        }
    }
    let _rx = join(&mut s, None, at);
    drive(&mut s, forward(), 60);
    (pos(&s)[2], (z + 8) as f32)
}

#[test]
fn walk_shadow_an_open_door_is_walked_through_and_a_shut_one_is_not() {
    let (end, wall) = through_doors("open");
    assert!(end > wall + 4.0, "stopped at {end}, the doors are at {wall}");
    let (end, wall) = through_doors("shut");
    assert!(end < wall, "went through shut doors to {end}, they are at {wall}");
}

#[test]
fn walk_shadow_stairs_are_climbed_step_by_step_as_the_client_does() {
    let (mut s, at) = flat();
    let [x, y, z] = at.map(|v| v.floor() as i32);
    let (stone, stair) = (id(&s, "stone"), id(&s, "planks_stairs_n_bottom"));
    let shape = Shape::stairs(Facing::North, false);
    let mut client: HashMap<[i32; 3], Vec<Box16>> = HashMap::new();
    for dx in -3..=3 {
        for dz in 0..30 {
            // six stairs up, then level ground at their top
            let rise = dz.min(6);
            for dy in 0..rise {
                s.world.set([x + dx, y + dy, z + 4 + dz], stone);
                client.insert([x + dx, y + dy, z + 4 + dz], vec![Box16::FULL]);
            }
            if dz < 6 {
                s.world.set([x + dx, y + rise, z + 4 + dz], stair);
                client.insert([x + dx, y + rise, z + 4 + dz], shape.boxes().to_vec());
            }
        }
    }
    let _rx = join(&mut s, None, at);
    let mut twin = MoveState { body: BodyPlayer::at(vox_core::Scale::Quarter).body(at), vy: 0.0, move_v: [0.0; 2], grounded: true };
    let env = MoveEnv { falling: Falling::default(), biome_gravity: 1.0, speed_factor: 1.0, slow: 1.0, in_water: false, push: [0.0; 2], tuning: Tuning::default(), size: vox_core::BLOCK_M };
    let floor: &[Box16] = &[Box16::FULL];
    let mut halves = 0;
    for seq in 1..=60 {
        step(&mut twin, forward(), &env, |c| if c[1] < y { Some(floor) } else { client.get(&c).map(Vec::as_slice) });
        one(&mut s, seq, forward());
        let p = pos(&s);
        assert!((0..3).all(|i| (p[i] - twin.body.pos[i]).abs() < 1e-3), "command {seq}: server {p:?}, client {:?}", twin.body.pos);
        halves += usize::from((p[1].fract() - 0.5).abs() < 0.01);
    }
    assert!((pos(&s)[1] - (at[1] + 6.0)).abs() < 0.01, "the top is {}, the body {:?}", at[1] + 6.0, pos(&s));
    assert!(halves > 0, "never stood on a stair's lower half");
}

#[test]
fn walk_shadow_a_body_slides_along_a_fence_at_its_posts() {
    let (mut s, at) = flat();
    let [x, y, z] = at.map(|v| v.floor() as i32);
    let fence = id(&s, "planks_fence");
    for dx in -4..30 {
        for dy in 0..3 {
            s.world.set([x + dx, y + dy, z + 4], fence);
        }
    }
    let _rx = join(&mut s, None, at);
    drive(&mut s, MoveCmd { dir: [90, 90], flags: 0 }, 90);
    let p = pos(&s);
    // a post's face is 6 sixteenths into its cell, and half the body is 1.2 blocks
    let stop = (z + 4) as f32 + 6.0 / 16.0 - 1.2;
    assert!((p[2] - stop).abs() < 0.01, "z {}, against the fence is {stop}", p[2]);
    assert!(p[0] > at[0] + 8.0, "did not slide: {p:?} from {at:?}");
    assert_eq!(p[1], at[1], "climbed the fence");
}

/// A tile of a planet with a stone platform high up, ending at its east edge: the world, and a place
/// on the platform near the edge.
fn edge_tile(owned: bool) -> (WorldState, [f32; 3]) {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let tile = Tile::of_planet(&tile_id("earth", [3, 1]), "earth", planet).unwrap();
    let mut c = config(":memory:");
    c.name = tile.id();
    c.tile = Some(tile);
    c.snow = false;
    c.wet = false;
    c.fire = false;
    c.authoritative_moves = owned;
    c.trust_moves = !owned;
    let mut s = WorldState::open(c).unwrap();
    let (hi, stone) = (s.cfg.bounds.hi[0], id(&s, "stone"));
    for x in hi - 32..hi {
        for z in -16..16 {
            s.world.set([x, 1023, z], stone);
        }
    }
    (s, [hi as f32 - 6.0, 1024.0, 0.5])
}

/// The tile's ground past its east edge under the platform's height, as `stream_borrowed` would hold it.
fn borrow_floor(s: &mut WorldState) {
    let (kx, stone) = (s.cfg.bounds.hi[0].div_euclid(32), id(s, "stone"));
    for x in kx..kx + 2 {
        for z in -1..=0 {
            s.borrowed.insert(ChunkKey([x, 31, z]), Some(Chunk::filled(stone)));
            // the body's own height is known air
            s.borrowed.insert(ChunkKey([x, 32, z]), None);
        }
    }
}

#[test]
fn walk_shadow_a_body_past_the_edge_stands_on_borrowed_ground() {
    let (mut s, at) = edge_tile(false);
    borrow_floor(&mut s);
    let _rx = join(&mut s, None, at);
    drive(&mut s, east(), 60);
    let p = pos(&s);
    assert!(p[0] > s.cfg.bounds.hi[0] as f32 + 2.0, "did not cross: {p:?}");
    assert_eq!(p[1], at[1], "not on the borrowed ground");
    // nothing held there: the body has nothing under it
    let (mut s, at) = edge_tile(false);
    let _rx = join(&mut s, None, at);
    drive(&mut s, east(), 60);
    assert!(pos(&s)[1] < at[1] - 1.0, "stood on nothing: {:?}", pos(&s));
}

#[test]
fn authoritative_move_a_body_held_at_an_edge_does_not_fall_where_nothing_is_borrowed() {
    let (mut s, at) = edge_tile(true);
    let _rx = join(&mut s, Some(7), at);
    assert!(walk(&s).owned);
    s.held.push(crate::Held { conn: 1, name: "next".into(), door: "edge:east".into(), sill: at, reach: 24.0, url: "/w/next/ws".into(), arrive: [0.0; 3], motion: vox_core::travel::Motion::still(0.0), frame: vox_core::travel::Frame::SAME, since: Instant::now() });
    drive(&mut s, east(), 60);
    let p = pos(&s);
    assert!(p[0] > s.cfg.bounds.hi[0] as f32 + 2.0, "did not cross: {p:?}");
    assert_eq!(p[1], at[1], "fell while held");
    // and a jump comes back down to the same height
    drive(&mut s, MoveCmd { dir: [0, 0], flags: MoveCmd::JUMP }, 1);
    drive(&mut s, MoveCmd::default(), 90);
    assert!(walk(&s).state.grounded);
    // (a landing rests a hair above the floor)
    assert!((pos(&s)[1] - at[1]).abs() < 0.01, "landed at {:?}", pos(&s));
    // asking again at the top of a jump does not raise the floor
    for _ in 0..3 {
        drive(&mut s, MoveCmd { dir: [0, 0], flags: MoveCmd::JUMP }, 1);
        drive(&mut s, MoveCmd::default(), 14);
        let top = pos(&s);
        assert!(top[1] > at[1] + 1.0, "no jump: {top:?}");
        s.held[0].sill = top;
        drive(&mut s, MoveCmd::default(), 90);
    }
    assert!((pos(&s)[1] - at[1]).abs() < 0.01, "climbed to {:?}", pos(&s));
    // the wait over, it falls as before
    s.held.clear();
    drive(&mut s, MoveCmd::default(), 30);
    assert!(pos(&s)[1] < at[1] - 1.0, "still standing on nothing: {:?}", pos(&s));
}
