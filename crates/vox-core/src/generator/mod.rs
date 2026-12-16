//! Pluggable world generators (`docs/design/world-generators.md`, build step 1).
//!
//! A world's ground is made, not stored, when its spec names a generator: the planet, a flat
//! plain, nothing at all. A [`Generator`] gives any chunk on demand (random access, so a server
//! and an edge view agree without talking) and is pure: the same spec and key give the same
//! blocks on every machine, in wasm too. Integer arithmetic only; no clocks, threads or I/O.
//!
//! A generator is a stack of [`Layer`]s applied in order to each chunk: a **base** layer makes the
//! ground, **structure** layers set buildings and other works on it, and **dress** layers come
//! last (carving, scatter, wear). Layers share a per-chunk-column [`ColumnPlan`]: the base
//! layer records the ground's surface, any layer may add its [`Footprints`] (the columns it takes)
//! for the layers after it to read, and any layer may keep its own planned data in the plan for
//! its paint step. A column is planned once and shared by every chunk in it.
//!
//! The module is named `generator` and not `gen`: `gen` is a reserved word in Rust 2024.
//!
//! No Bevy, no wall clock: the planet's pipeline runs through here ([`crate::planet::layers`]) and
//! its output is byte-identical to what it was before the layers.

mod flat;
mod registry;

pub use flat::{Flat, Void};
pub use registry::{Args, NAMES, build};

use crate::world::{CHUNK, Chunk, ChunkKey, World};
use std::any::{Any, TypeId};
use std::collections::HashMap;

/// How much of the ground a fill makes. `Full` is what a player's own chunks get. `Far` is what the
/// far field is built from: a layer may leave out what is too deep or too fine to show from afar
/// (the planet skips caves deeper than 24 blocks), and keeps everything else the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Full,
    Far,
}

/// Where a layer sits in the stack. Layers run base, then structure, then dress; those of one kind
/// keep the order they were given in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayerKind {
    /// Makes the ground: height, water, the blocks of each column. Reads nothing.
    Base,
    /// Sets works on the ground (settlements, dungeons, a city): publishes [`Footprints`].
    Structure,
    /// Everything after the structures: carving, scatter, wear. May read the footprints to leave
    /// a building alone.
    Dress,
}

/// A set of map columns, as `[min, max)` rectangles in blocks (x then z): what the layers before
/// have taken. Layers share it through [`ColumnPlan::footprints`]; it is small (a chunk column
/// meets a handful of structures), so it is a list and not a grid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Footprints {
    rects: Vec<([i64; 2], [i64; 2])>,
}

impl Footprints {
    /// Takes the columns `min.x..max.x` by `min.z..max.z`. An empty rectangle takes nothing.
    pub fn add(&mut self, min: [i64; 2], max: [i64; 2]) {
        if min[0] < max[0] && min[1] < max[1] {
            self.rects.push((min, max));
        }
    }

    /// Whether map column `(x, z)` is taken.
    pub fn covers(&self, x: i64, z: i64) -> bool {
        self.rects
            .iter()
            .any(|(lo, hi)| x >= lo[0] && x < hi[0] && z >= lo[1] && z < hi[1])
    }

    /// Whether any taken column lies in `[min, max)`.
    pub fn touches(&self, min: [i64; 2], max: [i64; 2]) -> bool {
        self.rects
            .iter()
            .any(|(lo, hi)| lo[0] < max[0] && hi[0] > min[0] && lo[1] < max[1] && hi[1] > min[1])
    }

    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    pub fn len(&self) -> usize {
        self.rects.len()
    }
}

/// What the layers know about one chunk column `(kx, kz)` before any chunk of it is painted: made
/// once by [`Layers::plan_column`] and shared by every chunk in the column.
pub struct ColumnPlan {
    /// The chunk column, in chunks of the tile.
    pub kx: i32,
    pub kz: i32,
    /// The highest y any layer will put a block at, in the world's blocks (`i64::MIN` for none).
    /// A layer raises it with [`ColumnPlan::raise_top`]; a fill makes no chunk above it.
    pub top: i64,
    /// The ground's top block in each of the column's 32 × 32 columns, `z` major; set by the base
    /// layer, empty when the generator has no ground.
    pub surface: Vec<i64>,
    /// The columns the structure layers have taken so far.
    pub footprints: Footprints,
    kept: HashMap<TypeId, Box<dyn Any>>,
}

impl ColumnPlan {
    pub fn new(kx: i32, kz: i32) -> ColumnPlan {
        ColumnPlan {
            kx,
            kz,
            top: i64::MIN,
            surface: Vec::new(),
            footprints: Footprints::default(),
            kept: HashMap::new(),
        }
    }

    pub fn raise_top(&mut self, y: i64) {
        self.top = self.top.max(y);
    }

    /// Keeps `value` in the plan for the paint step of a layer (its own, or one after it). One
    /// value of each type: a second of the same type replaces the first.
    pub fn keep<T: 'static>(&mut self, value: T) {
        self.kept.insert(TypeId::of::<T>(), Box::new(value));
    }

    /// The kept value of type `T`, if any layer kept one.
    pub fn kept<T: 'static>(&self) -> Option<&T> {
        self.kept
            .get(&TypeId::of::<T>())
            .and_then(|b| b.downcast_ref())
    }
}

/// One step of a generator's pipeline. A layer is built for one tile and one palette (it holds
/// what it needs from them), and is pure: `plan` and `paint` depend on their arguments and the
/// layer's own fields, nothing else.
pub trait Layer {
    fn name(&self) -> &'static str;
    fn kind(&self) -> LayerKind;
    /// Looks at chunk column `plan.kx, plan.kz` once: records what `paint` will need, takes
    /// footprints, raises `plan.top`. Layers plan in stack order, so a later layer sees what an
    /// earlier one kept.
    fn plan(&self, _plan: &mut ColumnPlan) {}
    /// Paints chunk `key` (of the planned column) into `chunk`, which holds what the layers
    /// before made. The base layer replaces it.
    fn paint(&self, key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk);
}

/// A stack of layers: the thing a generator hands out for one tile.
pub struct Layers<'a> {
    stack: Vec<Box<dyn Layer + 'a>>,
}

impl<'a> Layers<'a> {
    /// The stack, base first and dress last; layers of one kind stay in the order given.
    pub fn new(mut stack: Vec<Box<dyn Layer + 'a>>) -> Layers<'a> {
        stack.sort_by_key(|l| l.kind());
        Layers { stack }
    }

    /// The layers' names, in the order they run.
    pub fn names(&self) -> Vec<&'static str> {
        self.stack.iter().map(|l| l.name()).collect()
    }

    pub fn plan_column(&self, kx: i32, kz: i32) -> ColumnPlan {
        let mut plan = ColumnPlan::new(kx, kz);
        for layer in &self.stack {
            layer.plan(&mut plan);
        }
        plan
    }

    /// Chunk `key` of a planned column.
    pub fn paint(&self, plan: &ColumnPlan, key: ChunkKey) -> Chunk {
        let mut chunk = Chunk::default();
        for layer in &self.stack {
            layer.paint(key, plan, &mut chunk);
        }
        chunk
    }

    /// Chunk `key` on its own (its column planned for it alone).
    pub fn chunk(&self, key: ChunkKey) -> Chunk {
        self.paint(&self.plan_column(key.0[0], key.0[2]), key)
    }

    /// Puts the non-empty chunks that overlap `world.bounds` into `world`. Each replaces what the
    /// world had there. A column is planned once for all its chunks, and chunks above its `top`
    /// are not made.
    pub fn fill(&self, world: &mut World) {
        let b = world.bounds;
        let (Some((kx0, kx1)), Some((kz0, kz1)), Some((ky0, _))) = (
            key_span(b.lo[0], b.hi[0]),
            key_span(b.lo[2], b.hi[2]),
            key_span(b.lo[1], b.hi[1]),
        ) else {
            return;
        };
        let top_bound = i64::from(b.hi[1]) - 1;
        for kz in kz0..=kz1 {
            for kx in kx0..=kx1 {
                let plan = self.plan_column(kx, kz);
                let top = plan.top.min(top_bound);
                if top < i64::from(b.lo[1]) {
                    continue;
                }
                let ky1 = top.div_euclid(i64::from(CHUNK)) as i32;
                for ky in ky0..=ky1 {
                    let key = ChunkKey([kx, ky, kz]);
                    let chunk = self.paint(&plan, key);
                    if !chunk.is_empty() {
                        world.put_chunk(key, chunk);
                    }
                }
            }
        }
    }
}

/// The chunk keys along one axis that overlap blocks `lo..hi`, first and last. None when the
/// range is empty.
fn key_span(lo: i32, hi: i32) -> Option<(i32, i32)> {
    if hi <= lo {
        return None;
    }
    let last = (i64::from(hi) - 1).div_euclid(i64::from(CHUNK));
    Some((lo.div_euclid(CHUNK), last as i32))
}

/// What makes a world's ground. Pure and deterministic: the same generator, tile, palette and key
/// give the same chunk on every machine. A generator is shared between threads, so it holds no
/// state that changes.
pub trait Generator: Send + Sync {
    /// The name a world spec uses (`"planet"`, `"flat"`, `"void"`).
    fn name(&self) -> &'static str;
    /// Pins what the generator makes: raised whenever its output changes, so a world made for an
    /// older one is not silently remade (the planet's is [`crate::planet::VERSION`]).
    fn version(&self) -> u32;
    /// The layers for `tile`, with blocks looked up by name in `palette` (a name it lacks is left
    /// out). `detail` is how much of the ground to make.
    fn layers<'a>(&'a self, tile: [i32; 2], palette: &'a [String], detail: Detail) -> Layers<'a>;

    /// Chunk `key` of `tile`, or `None` where it is empty. Random access: needs no other chunk.
    fn paint(&self, tile: [i32; 2], key: ChunkKey, palette: &[String]) -> Option<Chunk> {
        let chunk = self.layers(tile, palette, Detail::Full).chunk(key);
        (!chunk.is_empty()).then_some(chunk)
    }

    /// Puts `tile`'s chunks that overlap `world.bounds` into `world`.
    fn fill(&self, world: &mut World, tile: [i32; 2], palette: &[String], detail: Detail) {
        self.layers(tile, palette, detail).fill(world);
    }
}

#[cfg(test)]
mod tests;
