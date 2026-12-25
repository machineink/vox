//! Rubble on screen: when a block is broken, a few chips of it fly out, bounce on the ground and
//! lie there for a few seconds (`vox_core::rubble` steps them). Drawn on the CPU as small lit
//! cubes of the broken block's colour, one shared mesh, one material for each block kind, so
//! Bevy batches them. Only for show: nothing is sent, and a chip never touches the world.
//!
//! The receive system queues each block a player took away ([`Rubble::note`]); [`draw_rubble`]
//! starts the chips of those near you, steps them against the world as you see it and keeps one
//! entity for each chip. `VOX_RUBBLE=0` turns it off; the Deck and the browser get fewer chips.

use std::collections::HashMap;

use bevy::prelude::*;
use vox_core::rubble::Rubble as Sim;
use vox_core::world::{Cell, ChunkKey};

use crate::blocks::{Blocks, block_colours_from};
use crate::client::WorldClient;
use crate::detail::{Detail, Profile};

/// Bursts started in one frame; the rest wait for the next frames.
const BURSTS_PER_FRAME: usize = 12;
/// The most breaks kept waiting: a bigger queue (a carve or a fill) is thinned to every few-th break,
/// spread over the whole edit, so it throws chips from all over it and not a storm nobody can tell
/// apart.
const WAITING_MAX: usize = BURSTS_PER_FRAME * 4;
/// The most breaks waiting for a frame; a flood beyond it is dropped.
const QUEUE_MAX: usize = 256;
/// A break farther than this from you (metres) throws no chips.
const NEAR_M: f32 = 40.0;

/// The most chips alive, and how many a broken block throws, for a device profile.
pub fn budget(profile: Profile) -> (usize, usize) {
    match profile {
        Profile::Desktop | Profile::High => (768, 10),
        Profile::Deck | Profile::Browser => (256, 6),
        Profile::Mobile => (96, 4),
    }
}

/// What a colour table was made for: the palette's length and the blocks' generation.
type ColourKey = (usize, u32);

/// The chips, the breaks waiting to throw some, and the entities drawing them.
#[derive(Resource)]
pub struct Rubble {
    sim: Sim,
    /// the broken cells and the server's id of the block that was there
    queue: Vec<(Cell, u16)>,
    /// each chip's entity, and the frame number it was last seen in the sim
    ents: HashMap<u32, (Entity, u64)>,
    frame: u64,
    cube: Option<Handle<Mesh>>,
    /// a material for each local block id
    mats: HashMap<u16, Handle<StandardMaterial>>,
    /// the blocks' average colours (top then side for each id), and what they were made for
    colours: Option<(ColourKey, Vec<[f32; 4]>)>,
    /// the world these are for: a new world drops them all
    world: Option<String>,
    on: bool,
}

impl Default for Rubble {
    fn default() -> Self {
        let on = !matches!(std::env::var("VOX_RUBBLE").as_deref(), Ok("0" | "off" | "false"));
        Rubble { sim: Sim::new(budget(Profile::Desktop).0), queue: Vec::new(), ents: HashMap::new(), frame: 0, cube: None, mats: HashMap::new(), colours: None, world: None, on }
    }
}

impl Rubble {
    /// A player took away the block `block` (the server's id) at `cell`.
    pub fn note(&mut self, cell: Cell, block: u16) {
        if self.on && block != 0 && self.queue.len() < QUEUE_MAX {
            self.queue.push((cell, block));
        }
    }

    /// The chips alive.
    pub fn len(&self) -> usize {
        self.sim.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sim.is_empty()
    }
}

/// Keeps `keep` of the breaks in `queue` at most: every few-th one, so what is left is spread over
/// the whole list and its order is kept.
fn thin(queue: &mut Vec<(Cell, u16)>, keep: usize) {
    if keep == 0 || queue.len() <= keep {
        return;
    }
    let stride = queue.len().div_ceil(keep);
    let mut i = 0;
    queue.retain(|_| {
        i += 1;
        (i - 1) % stride == 0
    });
}

/// Every frame: start the chips of the queued breaks near you, step the chips, and put one cube
/// where each is.
#[allow(clippy::too_many_arguments)]
pub fn draw_rubble(
    mut rubble: ResMut<Rubble>,
    time: Res<Time>,
    w: Option<Res<WorldClient>>,
    blocks: Option<Res<Blocks>>,
    detail: Option<Res<Detail>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut transforms: Query<&mut Transform>,
    mut commands: Commands,
) {
    let r = &mut *rubble;
    let (Some(w), Some(pal)) = (w.as_deref(), blocks.as_deref().and_then(|b| b.palette.as_ref().map(|p| (b, p)))) else {
        r.queue.clear();
        return;
    };
    let (blocks, pal) = pal;
    // a new world: nothing of the old one is left
    if r.world.as_deref() != Some(w.world.as_str()) {
        r.world = Some(w.world.clone());
        r.queue.clear();
        r.sim.clear();
    }
    if !r.on {
        r.queue.clear();
    }
    let (max, per) = budget(detail.as_deref().map_or(Profile::Desktop, |d| d.profile));
    r.sim.set_max(max);
    let size = pal.size;
    let near = vox_core::in_blocks(NEAR_M);
    let me = w.body.pos;
    thin(&mut r.queue, WAITING_MAX);
    let now = r.queue.len().min(BURSTS_PER_FRAME);
    let queued: Vec<(Cell, u16)> = r.queue.drain(..now).collect();
    for (cell, id) in queued {
        let d2: f32 = (0..3).map(|i| (cell[i] as f32 + 0.5 - me[i]).powi(2)).sum();
        let local = w.local_id(id);
        // water and the like throw nothing
        if d2 > near * near || local == 0 || pal.def(local).is_none_or(|d| d.liquid || d.flame) {
            continue;
        }
        r.sim.burst(cell, local, per);
    }
    // a chip stops on a block you see there, and on a chunk not here yet (it would fall for ever)
    let solid = |c: Cell| {
        let id = w.view.get(c);
        if id != 0 {
            return w.water_level(id) == 0;
        }
        w.view.confirmed.chunk(ChunkKey::of(c)).is_none()
    };
    r.sim.step(time.delta_secs(), &solid);
    r.frame = r.frame.wrapping_add(1);
    let frame = r.frame;
    if r.sim.is_empty() && r.ents.is_empty() {
        return;
    }
    // the colours, made once for the palette
    let key = (pal.defs.len(), blocks.generation);
    if r.colours.as_ref().is_none_or(|(k, _)| *k != key) {
        r.colours = Some((key, block_colours_from(pal, &blocks.sources)));
        r.mats.clear();
    }
    let cube = r.cube.get_or_insert_with(|| meshes.add(Cuboid::new(1.0, 1.0, 1.0))).clone();
    let Rubble { sim, ents, mats: made, colours, .. } = r;
    let table = colours.as_ref().map(|(_, c)| c.as_slice()).unwrap_or(&[]);
    let edge = 2.0 * vox_core::rubble::Chip::half() * size;
    for c in sim.chips() {
        let at = Vec3::from_array(c.pos) * size;
        let scale = Vec3::splat(edge * c.scale().max(0.05));
        let turn = Quat::from_euler(EulerRot::YXZ, c.turn[0], c.turn[1], 0.0);
        match ents.get_mut(&c.id) {
            Some((e, seen)) => {
                *seen = frame;
                if let Ok(mut tf) = transforms.get_mut(*e) {
                    *tf = Transform { translation: at, rotation: turn, scale };
                }
            }
            None => {
                let m = made
                    .entry(c.block)
                    .or_insert_with(|| {
                        let [r, g, b, _] = table.get(2 * usize::from(c.block)).copied().unwrap_or([0.5, 0.5, 0.5, 1.0]);
                        mats.add(StandardMaterial { base_color: Color::linear_rgb(r, g, b), perceptual_roughness: 0.95, ..default() })
                    })
                    .clone();
                let e = commands
                    .spawn((Mesh3d(cube.clone()), MeshMaterial3d(m), Transform { translation: at, rotation: turn, scale }, crate::NoBevel, Name::new("rubble")))
                    .id();
                ents.insert(c.id, (e, frame));
            }
        }
    }
    ents.retain(|_, (e, seen)| {
        let keep = *seen == frame;
        if !keep {
            commands.entity(*e).try_despawn();
        }
        keep
    });
}

pub struct RubblePlugin;

impl Plugin for RubblePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Rubble>().add_systems(Update, draw_rubble);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handhelds_and_phones_get_fewer_chips() {
        let (desktop, _) = budget(Profile::Desktop);
        for p in [Profile::Deck, Profile::Browser, Profile::Mobile] {
            assert!(budget(p).0 < desktop, "{p:?}");
        }
        assert!(budget(Profile::Mobile).0 < budget(Profile::Deck).0);
    }

    #[test]
    fn a_big_queue_is_thinned_evenly_and_a_small_one_is_left() {
        let mut q: Vec<(Cell, u16)> = (0..300).map(|i| ([i, 0, 0], 1)).collect();
        thin(&mut q, 48);
        assert!(q.len() <= 48 && q.len() >= 40, "{}", q.len());
        assert_eq!(q[0].0[0], 0);
        assert!(q.last().is_some_and(|c| c.0[0] > 250), "reaches the far end of the edit");
        let mut small: Vec<(Cell, u16)> = (0..10).map(|i| ([i, 0, 0], 1)).collect();
        thin(&mut small, 48);
        assert_eq!(small.len(), 10);
    }

    #[test]
    fn the_queue_is_capped_and_air_throws_nothing() {
        let mut r = Rubble { on: true, ..Rubble::default() };
        r.note([0; 3], 0);
        assert!(r.queue.is_empty(), "air was not a block");
        for i in 0..QUEUE_MAX + 50 {
            r.note([i as i32, 0, 0], 3);
        }
        assert_eq!(r.queue.len(), QUEUE_MAX);
        let mut off = Rubble { on: false, ..Rubble::default() };
        off.note([0; 3], 3);
        assert!(off.queue.is_empty());
    }
}
