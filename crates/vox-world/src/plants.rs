//! Grown vegetation in the world (`docs/design/biomes.md`, *Vegetation*): the trees, shrubs,
//! cacti, kelp and crystals the biome map roots round you, grown by `vox_art::grow` at a
//! quarter of a block (6.25 cm), so a branch is thinner than a trunk and a crown has gaps.
//!
//! Which plant stands in which 4 m cell comes from the world's seed and the biome there
//! (`vox_core::biome::plant`), so every client grows the same forest and nothing is sent.
//! Generated ground (an atlas) grows plants, and so does a painted biome anywhere; elsewhere a
//! hand-built world gets its biome's look but no trees its owner didn't ask for. A plant
//! roots on the top solid block of its column, and only on its biome's natural ground (a placed
//! block, water or air stops it), so building over a spot clears it.
//!
//! Trunks are solid, and crowns and ground cover slow you (`PlantCells`; the walk is in
//! `client/controls.rs`). Only plants drawn at plant size have cells: far ones are seen, not touched.
//! To keep the cost down, each species grows a few shared variants and every plant of that
//! species uses one of them; plants near you are drawn at plant size, those further off at
//! block size (about a tenth of the mesh), those further still as alpha-cutout leaf cards (a
//! hundredth), and none beyond the draw radius (`foliage::lod`, per `Detail::foliage`). Meshes are
//! built a few a frame, nearest first. Ground cover is `cover.rs`.

use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::VisibilityRange,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use vox_art::grow::{Mat, Plant, Species, VOXEL_M};
use vox_core::body::Occupancy;
use vox_core::biome;
use vox_core::plants::{self as shared, Part, Placed};
use vox_core::state::Kind;
use vox_core::world::Cell;

use crate::client::WorldClient;
use crate::detail::Detail;
use crate::foliage::{self, FoliageMaterial, FoliageMats, FoliagePlugin, Lod, Lods, cards, wind};

/// New meshes built per frame, at most.
const BUILD_PER_FRAME: usize = 4;
/// Root checks per frame, at most (each scans a column of loaded blocks).
const ROOTS_PER_FRAME: usize = 120;
/// Shown plants whose ground is looked at again per frame, in turn: a plant whose block is dug
/// out, built over or regrown to another biome's ground goes, so none is left floating.
const RECHECKS_PER_FRAME: usize = 40;
/// Plant cells shown per frame, about: each costs a map entry and set inserts, and a big crown is
/// thousands of them. Once a frame has shown this many, the rest wait for the next frame (the
/// plant that goes over the line is still shown whole).
const CELLS_PER_FRAME: usize = 4000;
/// Cached offsets before the cache starts over: a few hundred keys, each a whole plant's cells.
const OFFSETS_MAX: usize = 256;

/// Whether a plant of `species` casts a shadow. Trees, cacti and the like do; the grass, flowers,
/// shrubs and water plants do not, at any size, so they cost no cascade a draw (their shadows are too small to
/// see, and there are thousands of them).
fn casts_shadow(species: Species) -> bool {
    // (every species is named, so a new one must be decided here)
    match species {
        Species::Oak
        | Species::Birch
        | Species::Acacia
        | Species::SwampTree
        | Species::AutumnMaple
        | Species::Pine
        | Species::SnowPine
        | Species::Cactus
        | Species::Snag
        | Species::Palm
        | Species::CrystalSpire => true,
        Species::Shrub
        | Species::GrassTuft
        | Species::Flower
        | Species::Fern
        | Species::BeachGrass
        | Species::Kelp
        | Species::Coral
        | Species::Seagrass
        | Species::GlowBulb => false,
    }
}

/// The visibility range of one size's mesh, from the foliage table (`foliage::Lods::range`).
/// Each size's end margin is the next size's start margin, so the two crossfade (Bevy's
/// `VisibilityRange` docs). Bevy needs it on each mesh entity, not on a plant's root when the
/// meshes are its children, so it goes on the entities that carry a mesh.
fn range_of(lods: &Lods, lod: Lod, cards: bool) -> VisibilityRange {
    let (start, end) = lods.range(lod, cards);
    VisibilityRange { start_margin: start, end_margin: end, use_aabb: false }
}

/// The distances, m, a plant in cell `c` can be at from the camera's cell `centre`. A cell is
/// counted from the centre cell, but the camera and the plant each sit anywhere in their own
/// cell, so the true distance can differ by a cell's diagonal either way.
fn cell_band(c: [i32; 2], centre: [i32; 2], cell_m: f32) -> (f32, f32) {
    let d = (((c[0] - centre[0]).pow(2) + (c[1] - centre[1]).pow(2)) as f32).sqrt() * cell_m;
    let slack = cell_m * std::f32::consts::SQRT_2;
    ((d - slack).max(0.0), d + slack)
}

/// A cell's shown plant: the root and look it was drawn with, whether it has a Card size
/// (`foliage::cards`), and the entity of each size. Neighbouring sizes are both held while the
/// plant is in the margin between them.
#[derive(Clone, Copy)]
struct Shown {
    root: [i32; 3],
    look: Look,
    cards: bool,
    near: Option<Entity>,
    mid: Option<Entity>,
    card: Option<Entity>,
}

impl Shown {
    fn new(root: [i32; 3], look: Look, cards: bool) -> Shown {
        Shown { root, look, cards, near: None, mid: None, card: None }
    }

    fn slot(&mut self, lod: Lod) -> &mut Option<Entity> {
        match lod {
            Lod::Near => &mut self.near,
            Lod::Mid => &mut self.mid,
            Lod::Card => &mut self.card,
        }
    }

    fn entities(&self) -> impl Iterator<Item = Entity> {
        self.near.into_iter().chain(self.mid).chain(self.card)
    }
}

/// Despawns the sizes of cell `c`'s plant that its distance no longer wants (`Lods::wanted`), and
/// the cell's record once none is left. Its plant cells go with the near size.
fn drop_unwanted(shown: &mut HashMap<[i32; 2], Shown>, c: [i32; 2], band: (f32, f32), lods: &Lods, commands: &mut Commands, plant_cells: &mut PlantCells) {
    let Some(s) = shown.get_mut(&c) else { return };
    let cards = s.cards;
    for lod in [Lod::Near, Lod::Mid, Lod::Card] {
        if let Some(e) = s.slot(lod).take_if(|_| !lods.wanted(lod, band.0, cards)) {
            commands.entity(e).try_despawn();
            if lod == Lod::Near {
                plant_cells.forget(c);
            }
        }
    }
    if s.entities().next().is_none() {
        shown.remove(&c);
    }
}

/// One plant's colours (linear), by material.
pub(crate) fn colour(m: Mat) -> [u8; 3] {
    match m {
        Mat::Bark => [88, 62, 44],
        Mat::BirchBark => [226, 222, 208],
        Mat::BirchMark => [44, 40, 38],
        Mat::Leaf => [74, 124, 48],
        Mat::LeafLight => [112, 158, 60],
        Mat::LeafDark => [48, 88, 38],
        Mat::LeafOlive => [104, 120, 50],
        Mat::LeafAutumn => [204, 92, 32],
        Mat::Needle => [42, 90, 60],
        Mat::NeedleDark => [28, 64, 44],
        Mat::Snow => [238, 242, 248],
        Mat::Cactus => [82, 134, 72],
        Mat::CactusRib => [58, 106, 56],
        Mat::Blossom => [236, 96, 128],
        Mat::DeadWood => [108, 96, 84],
        Mat::Char => [38, 34, 32],
        Mat::Grass => [92, 152, 58],
        Mat::GrassDry => [184, 168, 98],
        Mat::Petal => [246, 206, 66],
        Mat::SwampLeaf => [86, 108, 52],
        Mat::Moss => [124, 136, 70],
        Mat::Fern => [60, 120, 52],
        Mat::PalmBark => [150, 118, 82],
        Mat::PalmRing => [112, 86, 60],
        Mat::Frond => [70, 150, 62],
        Mat::FrondDark => [46, 112, 50],
        Mat::Coconut => [96, 70, 40],
        Mat::Kelp => [128, 136, 56],
        Mat::KelpBladder => [150, 140, 60],
        Mat::Seagrass => [58, 128, 82],
        Mat::CoralPink => [236, 110, 140],
        Mat::CoralOrange => [244, 140, 60],
        Mat::CoralPurple => [150, 90, 190],
        Mat::Crystal => [120, 90, 210],
        Mat::CrystalLight => [200, 170, 255],
        Mat::Glow => [120, 255, 220],
        Mat::GlowStem => [60, 70, 96],
    }
}

/// A plant at block size: a block is filled where any of its voxels is, with the most common
/// material (what far plants are drawn as).
pub fn coarse(plant: &Plant, k: i32) -> Plant {
    let mut counts: std::collections::BTreeMap<[i32; 3], std::collections::BTreeMap<Mat, u32>> = Default::default();
    for (p, m) in &plant.voxels {
        // leaves weigh three: a crown is a thin shell of them round branch wood, and the plain
        // majority would turn it brown at block size
        let w = if shared::part_of(*m) == Some(Part::Crown) { 3 } else { 1 };
        *counts.entry([p[0].div_euclid(k), p[1].div_euclid(k), p[2].div_euclid(k)]).or_default().entry(*m).or_default() += w;
    }
    let mut out = Plant::default();
    for (b, ms) in counts {
        if let Some((m, _)) = ms.into_iter().max_by_key(|(m, n)| (*n, *m)) {
            out.voxels.insert(b, m);
        }
    }
    out
}

/// How a plant is drawn: as it grew, with snow on its crown, or burnt. Each look has its own
/// meshes ([`Plants::meshes`]), and a shown plant is drawn again when its look changes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Look {
    Plain,
    Snowy,
    Charred,
}

impl Look {
    fn apply(self, grown: &Plant) -> Plant {
        match self {
            Look::Plain => grown.clone(),
            Look::Snowy => snowy(grown),
            Look::Charred => charred(grown),
        }
    }
}

/// The look of a plant rooted at `root`. Its state sits on the ground under the root
/// (`docs/design/block-state.md`, section 2): `PlantChar` burns it, `Snow` whitens it.
fn look_at(w: &WorldClient, root: [i32; 3]) -> Look {
    let ground = [root[0], root[1] - 1, root[2]];
    if w.view.state(ground, Kind::PlantChar) > 0 {
        Look::Charred
    } else if w.view.state(ground, Kind::Snow) > 0 {
        Look::Snowy
    } else {
        Look::Plain
    }
}

/// The plant `p` grows into, with its `look`, grown on the first call and kept in `slot` for the
/// rest of the cell's builds.
fn grown_of<'a>(slot: &'a mut Option<Plant>, p: &Placed, look: Look) -> &'a Plant {
    slot.get_or_insert_with(|| look.apply(&shared::grow(p)))
}

/// A plant as it looks burnt: its wood is char, its crown is gone, and its ground cover is
/// only the lowest layer, as flat char stubs.
pub fn charred(plant: &Plant) -> Plant {
    let low = plant.voxels.iter().filter(|(_, m)| shared::part_of(**m) == Some(Part::Cover)).map(|(p, _)| p[1]).min();
    let mut out = Plant::default();
    for (p, m) in &plant.voxels {
        match shared::part_of(*m) {
            Some(Part::Trunk) => {
                out.voxels.insert(*p, Mat::Char);
            }
            Some(Part::Cover) if Some(p[1]) == low => {
                out.voxels.insert(*p, Mat::Char);
            }
            _ => {}
        }
    }
    out
}

/// A plant with snow on its crown: each leaf-like voxel with nothing above it is snow. Voxels
/// with something above keep their colour, as snow does not reach under the crown.
pub fn snowy(plant: &Plant) -> Plant {
    const LEAFY: [Mat; 12] = [
        Mat::Leaf,
        Mat::LeafLight,
        Mat::LeafDark,
        Mat::LeafAutumn,
        Mat::LeafOlive,
        Mat::SwampLeaf,
        Mat::Needle,
        Mat::NeedleDark,
        Mat::Moss,
        Mat::Fern,
        Mat::Frond,
        Mat::FrondDark,
    ];
    let mut out = plant.clone();
    for (p, m) in &plant.voxels {
        if LEAFY.contains(m) && !plant.voxels.contains_key(&[p[0], p[1] + 1, p[2]]) {
            out.voxels.insert(*p, Mat::Snow);
        }
    }
    out
}

/// One mesh's vertices as built: positions (metres), normals, colours (linear, alpha the wind's
/// bend weight, `foliage::wind`) and triangle indices.
#[derive(Default)]
pub struct Buffers {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}

impl Buffers {
    /// The mesh these make, or none when they are empty.
    pub fn into_mesh(self) -> Option<Mesh> {
        (!self.idx.is_empty()).then(|| {
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
                .with_inserted_indices(Indices::U32(self.idx))
        })
    }
}

/// A plant's quads: one per visible voxel face, coloured per voxel (a slight shade by a hash, so
/// a crown isn't flat), glowing voxels apart from the rest. Positions in metres, the root's voxel
/// centred on the origin. The colour's alpha is the vertex's wind weight (`foliage::wind::weight`).
pub fn faces(plant: &Plant, size: f32) -> (Buffers, Buffers) {
    // how tall the plant is, for how far each voxel may sway
    let height_m = plant.voxels.keys().map(|p| p[1] + 1).max().unwrap_or(0) as f32 * size;
    faces_in(plant, size, height_m)
}

/// [`faces`] for a plant whose whole height is `height_m`, when `plant` is only a part of it (the
/// trunk of a tree's cards): the wind weights are those of the whole.
pub fn faces_in(plant: &Plant, size: f32, height_m: f32) -> (Buffers, Buffers) {
    const DIRS: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
    let corners = |d: [i32; 3]| -> [[f32; 3]; 4] {
        match d {
            [1, 0, 0] => [[1., 0., 0.], [1., 1., 0.], [1., 1., 1.], [1., 0., 1.]],
            [-1, 0, 0] => [[0., 0., 0.], [0., 0., 1.], [0., 1., 1.], [0., 1., 0.]],
            [0, 1, 0] => [[0., 1., 0.], [0., 1., 1.], [1., 1., 1.], [1., 1., 0.]],
            [0, -1, 0] => [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]],
            [0, 0, 1] => [[0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]],
            _ => [[0., 0., 0.], [0., 1., 0.], [1., 1., 0.], [1., 0., 0.]],
        }
    };
    let set: HashSet<[i32; 3]> = plant.voxels.keys().copied().collect();
    let (mut solid, mut glow) = (Buffers::default(), Buffers::default());
    let off = Vec3::new(-0.5, 0.0, -0.5);
    for (p, m) in &plant.voxels {
        let h = (p[0] as i64 as u64).wrapping_mul(73_856_093) ^ (p[1] as i64 as u64).wrapping_mul(19_349_663) ^ (p[2] as i64 as u64).wrapping_mul(83_492_791);
        let shade = 0.92 + 0.16 * ((h >> 7) & 255) as f32 / 255.0;
        let c = colour(*m);
        let l = Color::srgb_u8(c[0], c[1], c[2]).to_linear();
        let sway = wind::weight(*m, (p[1] as f32 + 0.5) * size, height_m);
        let col = [l.red * shade, l.green * shade, l.blue * shade, sway];
        let part = if m.glows() { &mut glow } else { &mut solid };
        for d in DIRS {
            if set.contains(&[p[0] + d[0], p[1] + d[1], p[2] + d[2]]) {
                continue;
            }
            let base = part.pos.len() as u32;
            for k in corners(d) {
                let v = (Vec3::new(p[0] as f32 + k[0], p[1] as f32 + k[1], p[2] as f32 + k[2]) + off) * size;
                part.pos.push(v.to_array());
                part.nrm.push([d[0] as f32, d[1] as f32, d[2] as f32]);
                part.col.push(col);
            }
            part.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    (solid, glow)
}

/// Meshes a plant (`faces`): its ordinary voxels, and the ones that glow.
pub fn mesh(plant: &Plant, size: f32) -> (Option<Mesh>, Option<Mesh>) {
    let (solid, glow) = faces(plant, size);
    (solid.into_mesh(), glow.into_mesh())
}

/// A variant's meshes: its ordinary voxels, and the ones that glow.
type Meshes = (Option<Handle<Mesh>>, Option<Handle<Mesh>>);

/// The meshes of one species, variant and look, each built the first time its size is wanted:
/// the plant's voxels (Near), the same at block size (Mid), and its leaf cards (Card). `card` is
/// `Some(None)` once it is known the plant has no crown to make cards of.
#[derive(Default)]
struct Set {
    near: Option<Meshes>,
    mid: Option<Meshes>,
    card: Option<Option<Handle<Mesh>>>,
}

/// The block cells of the plants on screen (`docs/design/block-state.md`, section 1). Trunks
/// block like props; crowns and cover only slow you. Only plants drawn at plant size have cells:
/// far plants are drawn at block size, and nobody walks there.
#[derive(Resource, Default)]
pub struct PlantCells {
    /// trunk cells: solid, beside the blocks and props (`client/controls.rs`)
    pub trunks: Occupancy,
    /// crown and cover cells, each with its part (where plants touch, the crown counts)
    pub soft: BTreeMap<Cell, Part>,
    /// the cells each plant on screen holds, by its root's 4 m cell
    held: HashMap<[i32; 2], Vec<(Cell, Part)>>,
    /// the parts of every plant holding each cell (plants can touch)
    parts: HashMap<Cell, Vec<Part>>,
}

impl PlantCells {
    /// The plant rooted in 4 m cell `cell`, at block `root`, holds these cells now. `offsets` are
    /// its cells relative to the root block (see [`offsets_of`]).
    fn show(&mut self, cell: [i32; 2], root: [i32; 3], offsets: &[(Cell, Part)]) {
        // a plant shown again in the same cell replaces the one it held
        self.forget(cell);
        let mut mine = Vec::with_capacity(offsets.len());
        for &(o, part) in offsets {
            let Some(c) = offset(root, o) else { continue };
            mine.push((c, part));
            self.parts.entry(c).or_default().push(part);
            self.settle(c);
        }
        self.held.insert(cell, mine);
    }

    /// The plant in 4 m cell `cell` is gone (despawned, out of range, or drawn at block size):
    /// its cells go, except those another plant still holds.
    fn forget(&mut self, cell: [i32; 2]) {
        let Some(mine) = self.held.remove(&cell) else { return };
        for (c, part) in mine {
            let empty = match self.parts.get_mut(&c) {
                Some(list) => {
                    if let Some(i) = list.iter().position(|p| *p == part) {
                        list.swap_remove(i);
                    }
                    list.is_empty()
                }
                None => false,
            };
            if empty {
                self.parts.remove(&c);
            }
            self.settle(c);
        }
    }

    /// Makes `trunks` and `soft` agree with the parts that hold cell `c`.
    fn settle(&mut self, c: Cell) {
        let parts: &[Part] = match self.parts.get(&c) {
            Some(v) => v.as_slice(),
            None => &[],
        };
        if parts.contains(&Part::Trunk) {
            self.trunks.extend([c]);
        } else {
            self.trunks.remove_all([c]);
        }
        match parts.iter().filter(|p| **p != Part::Trunk).min() {
            Some(p) => {
                self.soft.insert(c, *p);
            }
            None => {
                self.soft.remove(&c);
            }
        }
    }

    /// The speed factor of cell `c` (`Part::slow`): a crown's or cover's share, 1 on open ground.
    pub fn slow_at(&self, c: Cell) -> f32 {
        self.soft.get(&c).map_or(1.0, |p| p.slow())
    }
}

/// `o` added to `root` (the block a plant roots at), or `None` past the range of a block coordinate.
fn offset(root: [i32; 3], o: Cell) -> Option<Cell> {
    Some([root[0].checked_add(o[0])?, root[1].checked_add(o[1])?, root[2].checked_add(o[2])?])
}

/// A plant's cells relative to its root block, by species, variant and turn ([`offsets_of`]).
type Offsets = HashMap<(u8, u64, u8), Vec<(Cell, Part)>>;

/// A plant's cells relative to its root block, for its species, variant and turn. Grown once per
/// key, so a plant that comes back into range costs a lookup.
fn offsets_of<'a>(cache: &'a mut Offsets, p: &Placed) -> &'a [(Cell, Part)] {
    // the cache is only a saving: over the limit it starts again, which keeps its memory bounded
    if cache.len() > OFFSETS_MAX {
        cache.clear();
    }
    cache.entry((p.species as u8, p.variant, p.turn)).or_insert_with(|| {
        // grown at the origin: `cells` only shifts with the root, so these are offsets
        let origin = Placed { root: [0, 0, 0], ..*p };
        shared::cells(&origin, &shared::grow(&origin)).into_iter().collect()
    })
}

/// The plants round you, their shared meshes, and what's waiting to be built.
#[derive(Resource, Default)]
pub struct Plants {
    /// for each world, so a new world starts clean
    world: Option<String>,
    /// the biomes the plants were placed by: painting starts them over
    biomes: Option<biome::Lookup>,
    /// the distances these plants were placed by: a change of foliage level starts them over
    lods: Option<Lods>,
    /// (species, variant, look) -> its meshes, built once ([`Set`])
    sets: HashMap<(u8, u64, Look), Set>,
    /// cell -> the plant shown there ([`Shown`])
    shown: HashMap<[i32; 2], Shown>,
    /// shown cells still to be looked at again this round ([`RECHECKS_PER_FRAME`])
    recheck: Vec<[i32; 2]>,
    /// cells looked at and found empty (no plant, or nothing to root on), and when
    empty: HashMap<[i32; 2], f32>,
    /// the camera's cell when the wanted set was last worked out
    centre: Option<[i32; 2]>,
    /// cells to look at, nearest first
    todo: Vec<[i32; 2]>,
    /// each species' variant's cells relative to its root, by turn ([`offsets_of`])
    offsets: Offsets,
}

impl Plants {
    /// Where each plant shown now roots (blocks), for the minimap's crowns.
    pub fn roots(&self) -> impl Iterator<Item = [i32; 3]> + '_ {
        self.shown.values().map(|s| s.root)
    }
}

/// The height a plant roots at in column `(x, z)`: the block above the top solid, non-liquid
/// block there, if that block is natural ground for `biome` (the column's own biome). The whole
/// height of the world is looked down, so a plant far below you (seen from a hill, or from the
/// air) still finds its ground. `None` where the column isn't loaded or isn't natural ground.
fn top_root(w: &WorldClient, x: i32, z: i32, biome: biome::BiomeId) -> Option<i32> {
    shared::natural_root(
        &|c| w.view.get(c),
        &|c| w.view.may_hold(c),
        &|b| w.is_liquid(b),
        &|b| w.block_name(b).to_string(),
        w.view.confirmed.bounds,
        [x, z],
        biome,
    )
}

/// The plant that roots in 4 m cell `cell` now, if there is one (`vox_core::plants::place_cell`,
/// with the ground from [`top_root`]).
fn placed_at(w: &WorldClient, src: &biome::Lookup, seed: u64, cell: [i32; 2]) -> Option<Placed> {
    shared::place_cell(src, seed, cell, &|x: i32, z: i32, b: biome::BiomeId| top_root(w, x, z, b))
}

/// Every frame in a world: work out which cells want a plant, grow and mesh a few, show them
/// at the right size, and drop those out of range.
#[allow(clippy::too_many_arguments)]
pub fn update(
    mut plants: ResMut<Plants>,
    w: Res<WorldClient>,
    time: Res<Time>,
    cams: Query<&Transform, With<crate::WorldCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<FoliageMats>,
    detail: Option<Res<Detail>>,
    mut plant_cells: ResMut<PlantCells>,
    mut commands: Commands,
) {
    let plants = &mut *plants;
    let lods = foliage::lods(detail.as_deref());
    // a new world, or a new foliage level: clear everything (the meshes are per species, so they
    // stay, except the cards, which depend on the level's cluster size)
    let here = (w.active() && w.ready).then(|| w.world.clone());
    if plants.world != here || plants.biomes.as_ref() != Some(&w.biomes) || plants.lods != Some(lods) {
        if plants.lods != Some(lods) {
            plants.sets.clear();
        }
        plants.lods = Some(lods);
        for (_, s) in plants.shown.drain() {
            for e in s.entities() {
                commands.entity(e).try_despawn();
            }
        }
        *plant_cells = PlantCells::default();
        plants.empty.clear();
        plants.todo.clear();
        plants.centre = None;
        plants.world = here;
        plants.biomes = Some(w.biomes.clone());
    }
    // generated ground grows plants, and so does a painted biome anywhere: a hand-built
    // world's grass is someone's lawn, and where trees go there is the owner's to say
    let src = w.biomes.clone();
    let Some(seed) = shared::placement_seed(&src, &w.world) else { return };
    if plants.world.is_none() {
        return;
    }
    let Ok(cam) = cams.single() else { return };
    let size = w.block_size();
    let me = cam.translation / size;
    let cell_m = biome::CELL as f32 * size;
    let centre = [(me.x / biome::CELL as f32).floor() as i32, (me.z / biome::CELL as f32).floor() as i32];
    // a cell is in reach while the nearest a plant in it can be is within the far reach, so one
    // that leaves the set is already out of its fade (`cell_band`)
    let slack = cell_m * std::f32::consts::SQRT_2;
    let reach = ((lods.far_m + slack) / cell_m).ceil() as i32;
    // the cells in range, nearest first, whenever you cross into a new cell
    if plants.centre != Some(centre) {
        plants.centre = Some(centre);
        let mut cells = Vec::new();
        for i in -reach..=reach {
            for j in -reach..=reach {
                let c = [centre[0] + i, centre[1] + j];
                if cell_band(c, centre, cell_m).0 <= lods.far_m {
                    cells.push(c);
                }
            }
        }
        cells.sort_by_key(|c| (c[0] - centre[0]).pow(2) + (c[1] - centre[1]).pow(2));
        // drop plants out of range
        let keep: HashSet<[i32; 2]> = cells.iter().copied().collect();
        plants.shown.retain(|c, s| {
            let k = keep.contains(c);
            if !k {
                for e in s.entities() {
                    commands.entity(e).try_despawn();
                }
                plant_cells.forget(*c);
            }
            k
        });
        // a size the camera has moved out of the margin for goes now, while the rest stay
        for c in &cells {
            drop_unwanted(&mut plants.shown, *c, cell_band(*c, centre, cell_m), &lods, &mut commands, &mut plant_cells);
        }
        plants.empty.retain(|c, _| keep.contains(c));
        plants.todo = cells;
    }
    let now = time.elapsed_secs();
    // the ground under plants already shown: blocks change (an edit, a build, a regrow)
    if plants.recheck.is_empty() {
        plants.recheck = plants.shown.keys().copied().collect();
    }
    for _ in 0..RECHECKS_PER_FRAME {
        let Some(c) = plants.recheck.pop() else { break };
        let Some(s) = plants.shown.get(&c).copied() else { continue };
        let moved = placed_at(&w, &src, seed, c).map(|p| p.root) != Some(s.root);
        // a plant whose ground was burnt or snowed over is drawn again: the normal path builds it
        // with its new look (it is not "empty", as it is still the same plant)
        if moved || look_at(&w, s.root) != s.look {
            for e in s.entities() {
                commands.entity(e).try_despawn();
            }
            plants.shown.remove(&c);
            plant_cells.forget(c);
            if moved {
                // looked at again soon: its ground may have been made good for another plant
                plants.empty.insert(c, now);
            }
        }
    }
    let mut built = 0;
    let mut looked = 0;
    let mut cells = 0;
    let todo = std::mem::take(&mut plants.todo);
    for c in &todo {
        if looked >= ROOTS_PER_FRAME || built >= BUILD_PER_FRAME || cells >= CELLS_PER_FRAME {
            break;
        }
        let band = cell_band(*c, centre, cell_m);
        let held = plants.shown.get(c).copied();
        // nothing to show or add for this cell (a size no longer wanted is dropped by `drop_unwanted`)
        if let Some(s) = held {
            let mut missing = s;
            if [Lod::Near, Lod::Mid, Lod::Card].into_iter().all(|lod| !lods.wanted(lod, band.0, s.cards) || missing.slot(lod).is_some()) {
                continue;
            }
        }
        // an empty cell is looked at again now and then (its chunk may have arrived since)
        if plants.empty.get(c).is_some_and(|t| now - t < 3.0) {
            continue;
        }
        looked += 1;
        // which plant, if any, roots in this cell: the biome, the species, the ground and the
        // sea's depth are decided by vox_core::plants, so every client agrees
        let missing = std::cell::Cell::new(false);
        let ground = |x: i32, z: i32, b: biome::BiomeId| {
            let y = top_root(&w, x, z, b);
            missing.set(y.is_none());
            y
        };
        let Some(p) = shared::place_cell(&src, seed, *c, &ground) else {
            // no ground loaded there yet: looked at again soon; otherwise there is no plant here
            plants.empty.insert(*c, if missing.get() { now } else { f32::INFINITY });
            continue;
        };
        let look = look_at(&w, p.root);
        // the plant's meshes; its cards are built first, since whether it has any (a crown to
        // make them of) decides which sizes it is drawn at
        let key = (p.species as u8, p.variant, look);
        let mut grown: Option<Plant> = None;
        let set = plants.sets.entry(key).or_default();
        let card_mesh = set
            .card
            .get_or_insert_with(|| {
                built += 1;
                cards::build(grown_of(&mut grown, &p, look), lods.card_cell_vox).map(|b| meshes.add(b.into_mesh()))
            })
            .clone();
        let cards = card_mesh.is_some();
        // a plant that is not the one held here (its ground changed) is replaced whole
        let mut s = match held {
            Some(s) if s.root == p.root && s.look == look => s,
            Some(old) => {
                for e in old.entities() {
                    commands.entity(e).try_despawn();
                }
                plant_cells.forget(*c);
                Shown::new(p.root, look, cards)
            }
            None => Shown::new(p.root, look, cards),
        };
        // turned by the seed, so a stand of one variant doesn't all face the same way
        let [x, y, z] = p.root;
        let at = Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5) * size;
        let rot = Quat::from_rotation_y(p.turn as f32 * std::f32::consts::FRAC_PI_2);
        for lod in [Lod::Near, Lod::Mid, Lod::Card] {
            if !lods.wanted(lod, band.0, cards) || s.slot(lod).is_some() {
                continue;
            }
            let range = range_of(&lods, lod, cards);
            let e = match lod {
                Lod::Card => spawn_card(&mut commands, at, rot, card_mesh.clone().expect("a card size is only wanted with cards"), &mats, range),
                Lod::Near | Lod::Mid => {
                    let slot = if lod == Lod::Near { &mut set.near } else { &mut set.mid };
                    let (ms, mg) = slot
                        .get_or_insert_with(|| {
                            built += 1;
                            let m = match lod {
                                Lod::Near => mesh(grown_of(&mut grown, &p, look), VOXEL_M),
                                _ => mesh(&coarse(grown_of(&mut grown, &p, look), (BLOCK_M / VOXEL_M).round() as i32), BLOCK_M),
                            };
                            (m.0.map(|m| meshes.add(m)), m.1.map(|m| meshes.add(m)))
                        })
                        .clone();
                    spawn_voxels(&mut commands, at, rot, (ms, mg), &mats, range, casts_shadow(p.species), "plant")
                }
            };
            if lod == Lod::Near {
                // only a plant drawn at plant size has cells to walk against
                plant_cells.forget(*c);
                let offs = offsets_of(&mut plants.offsets, &p);
                // a burnt plant holds its trunk only: its crown and cover are gone (`charred`)
                let trunk: Vec<(Cell, Part)> = if look == Look::Charred { offs.iter().copied().filter(|(_, part)| *part == Part::Trunk).collect() } else { Vec::new() };
                let offs: &[(Cell, Part)] = if look == Look::Charred { &trunk } else { offs };
                cells += offs.len();
                plant_cells.show(*c, p.root, offs);
            }
            *s.slot(lod) = Some(e);
        }
        plants.shown.insert(*c, s);
    }
    plants.todo = todo;
}

/// A plant at one of its voxel sizes: its mesh on the root's own entity, or on children when it
/// has a glowing part too (a second material). The range goes on each entity that has a mesh, and
/// so does `NotShadowCaster` when the plant casts no shadow ([`casts_shadow`]). The root is named
/// (`plant` or `cover`): a measurement run counts the plants by it.
#[allow(clippy::too_many_arguments)] // the parts of one entity, from two callers
pub(crate) fn spawn_voxels(commands: &mut Commands, at: Vec3, rot: Quat, (solid, glow): Meshes, mats: &FoliageMats, range: VisibilityRange, shadow: bool, name: &'static str) -> Entity {
    let t = Transform::from_translation(at).with_rotation(rot);
    let part = |commands: &mut Commands, e: Entity, mesh: Handle<Mesh>, mat: &Handle<FoliageMaterial>| {
        let mut e = commands.entity(e);
        e.insert((Mesh3d(mesh), MeshMaterial3d(mat.clone()), crate::NoBevel, range.clone()));
        if !shadow {
            e.insert(NotShadowCaster);
        }
    };
    let root = commands.spawn((t, Visibility::Visible, Name::new(name))).id();
    match (solid, glow) {
        (Some(m), None) => part(commands, root, m, &mats.solid),
        (None, Some(m)) => part(commands, root, m, &mats.glow),
        (solid, glow) => {
            for (mesh, mat) in [(solid, &mats.solid), (glow, &mats.glow)] {
                if let Some(m) = mesh {
                    let child = commands.spawn(ChildOf(root)).id();
                    part(commands, child, m, mat);
                }
            }
        }
    }
    root
}

/// A plant as leaf cards (`foliage::cards`): one entity, one mesh, no shadow.
fn spawn_card(commands: &mut Commands, at: Vec3, rot: Quat, mesh: Handle<Mesh>, mats: &FoliageMats, range: VisibilityRange) -> Entity {
    commands.spawn((Transform::from_translation(at).with_rotation(rot), Visibility::Visible, Mesh3d(mesh), MeshMaterial3d(mats.card.clone()), crate::NoBevel, NotShadowCaster, range, Name::new("plant"))).id()
}

/// A block's edge in metres, as plants are drawn far off (`vox_core::BLOCK_M`).
const BLOCK_M: f32 = vox_core::BLOCK_M;

pub struct PlantsPlugin;

impl Plugin for PlantsPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<FoliagePlugin>() {
            app.add_plugins(FoliagePlugin);
        }
        app.init_resource::<Plants>().init_resource::<PlantCells>().add_systems(Update, update);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crown_stays_green_at_block_size() {
        let mut p = Plant::default();
        // a block of 5 branch voxels and 2 leaves: leaves, since they weigh three
        for i in 0..5 {
            p.voxels.insert([i % 4, 0, i / 4], Mat::Bark);
        }
        p.voxels.insert([0, 1, 0], Mat::Leaf);
        p.voxels.insert([1, 1, 0], Mat::Leaf);
        let c = coarse(&p, 4);
        assert_eq!(c.voxels.get(&[0, 0, 0]), Some(&Mat::Leaf));
    }
    use vox_art::grow::Species;
    use vox_core::body::{Body, PLAYER_HALF, PLAYER_HEIGHT};
    use vox_core::plants::{COVER_SLOW, CROWN_SLOW};

    #[test]
    fn every_species_a_biome_names_can_grow() {
        for b in &biome::table().biomes {
            for (name, _) in b.plants.iter().chain(&b.cover) {
                assert!(shared::species(name).is_some(), "{}: no species {name}", b.id);
            }
        }
    }

    /// The shared growing is the one the client always drew (the same seed fold), so the
    /// meshes and the cells agree with what was there before.
    #[test]
    fn the_shared_grow_is_the_one_drawn() {
        for sp in Species::ALL.iter().copied().step_by(4) {
            for variant in 0..shared::VARIANTS {
                let p = Placed { cell: [0, 0], species: sp, root: [0, 0, 0], variant, turn: 0 };
                let drawn = sp.grow(variant.wrapping_mul(0x9E37_79B9) ^ sp as u64);
                assert_eq!(shared::grow(&p).voxels, drawn.voxels, "{sp:?} variant {variant}");
            }
        }
    }

    /// An oak's cells relative to its root block (what a shown oak holds).
    fn oak_offsets() -> Vec<(Cell, Part)> {
        let p = Placed { cell: [0, 0], species: Species::Oak, root: [0, 0, 0], variant: 0, turn: 0 };
        shared::cells(&p, &shared::grow(&p)).into_iter().collect()
    }

    #[test]
    fn a_shown_plant_holds_its_trunk_until_it_is_forgotten() {
        let root = [100, 100, 100];
        let offsets = oak_offsets();
        let trunks: Vec<Cell> = offsets.iter().filter(|(_, p)| *p == Part::Trunk).map(|(c, _)| [c[0] + 100, c[1] + 100, c[2] + 100]).collect();
        assert!(!trunks.is_empty());
        let mut pc = PlantCells::default();
        pc.show([6, 6], root, &offsets);
        assert!(trunks.iter().all(|c| pc.trunks.contains(*c)));
        assert!(!pc.soft.is_empty());
        pc.forget([6, 6]);
        assert!(pc.trunks.is_empty());
        assert!(pc.soft.is_empty());
    }

    /// Two plants that hold the same cells: forgetting one keeps the cells the other still holds.
    #[test]
    fn a_cell_stays_while_another_plant_holds_it() {
        let offsets = oak_offsets();
        let mut pc = PlantCells::default();
        pc.show([6, 6], [100, 100, 100], &offsets);
        pc.show([7, 6], [100, 100, 100], &offsets);
        let before = pc.trunks.len();
        assert!(before > 0);
        pc.forget([6, 6]);
        assert_eq!(pc.trunks.len(), before);
        pc.forget([7, 6]);
        assert!(pc.trunks.is_empty() && pc.soft.is_empty());
    }

    #[test]
    fn a_crown_slows_more_than_cover_and_open_ground_not_at_all() {
        let mut pc = PlantCells::default();
        pc.show([0, 0], [0, 0, 0], &[([5, 10, 5], Part::Crown), ([9, 10, 9], Part::Cover)]);
        assert_eq!(pc.slow_at([5, 10, 5]), CROWN_SLOW);
        assert_eq!(pc.slow_at([9, 10, 9]), COVER_SLOW);
        assert_eq!(pc.slow_at([0, 10, 0]), 1.0);
        let body = Body { pos: [5.5, 10.0, 5.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        assert_eq!(body.slow(|c| pc.slow_at(c)), CROWN_SLOW);
        let away = Body { pos: [30.0, 10.0, 30.0], ..body };
        assert_eq!(away.slow(|c| pc.slow_at(c)), 1.0);
    }

    /// The offsets cache starts over past its limit, so it cannot grow without end.
    #[test]
    fn the_offsets_cache_is_bounded() {
        let mut cache = Offsets::new();
        for variant in 0..(OFFSETS_MAX as u64 + 20) {
            let p = Placed { cell: [0, 0], species: Species::Shrub, root: [0; 3], variant, turn: 0 };
            let _ = offsets_of(&mut cache, &p);
            assert!(cache.len() <= OFFSETS_MAX + 1, "{}", cache.len());
        }
    }

    /// A cell's band spans its diagonal either side of its count: the camera's own cell can hold
    /// a plant at no distance at all.
    #[test]
    fn a_cell_band_spans_a_cell_diagonal() {
        let cell_m = 4.0;
        let (lo, hi) = cell_band([3, 0], [0, 0], cell_m);
        assert!((lo - (12.0 - cell_m * std::f32::consts::SQRT_2)).abs() < 1e-4);
        assert!((hi - (12.0 + cell_m * std::f32::consts::SQRT_2)).abs() < 1e-4);
        assert_eq!(cell_band([0, 0], [0, 0], cell_m).0, 0.0);
    }

    #[test]
    fn trees_cast_shadows_and_small_plants_do_not() {
        use bevy::ecs::world::CommandQueue;
        assert!(casts_shadow(Species::Oak) && casts_shadow(Species::Cactus));
        assert!(!casts_shadow(Species::GrassTuft) && !casts_shadow(Species::Flower) && !casts_shadow(Species::Kelp));
        let mats = FoliageMats { solid: Handle::default(), glow: Handle::default(), card: Handle::default() };
        let range = VisibilityRange { start_margin: 0.0..0.0, end_margin: 10.0..12.0, use_aabb: false };
        let (one, two): (Meshes, Meshes) = ((Some(Handle::default()), None), (Some(Handle::default()), Some(Handle::default())));
        for (meshes, parts) in [(one, 1), (two, 2)] {
            for shadow in [true, false] {
                let mut world = World::new();
                let mut queue = CommandQueue::default();
                spawn_voxels(&mut Commands::new(&mut queue, &world), Vec3::ZERO, Quat::IDENTITY, meshes.clone(), &mats, range.clone(), shadow, "plant");
                queue.apply(&mut world);
                let casts: Vec<bool> = world.query::<(&Mesh3d, Has<NotShadowCaster>)>().iter(&world).map(|(_, no)| !no).collect();
                assert_eq!(casts, vec![shadow; parts]);
                assert_eq!(world.query::<&Name>().iter(&world).filter(|n| n.as_str() == "plant").count(), 1, "one root per size, by name");
            }
        }
    }

    #[test]
    fn far_plants_are_much_lighter() {
        let oak = Species::Oak.grow(1);
        let (near, _) = mesh(&oak, VOXEL_M);
        let (far, _) = mesh(&coarse(&oak, 4), BLOCK_M);
        let n = |m: &Option<Mesh>| m.as_ref().map_or(0, |m| m.count_vertices());
        assert!(n(&far) * 8 < n(&near), "far {} near {}", n(&far), n(&near));
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;

    fn plant(voxels: &[([i32; 3], Mat)]) -> Plant {
        Plant { voxels: voxels.iter().copied().collect() }
    }

    #[test]
    fn a_burnt_tree_keeps_its_trunk_as_char_and_loses_its_crown() {
        // a trunk of two, its leaves above, and cover at the root and one layer up
        let grown = plant(&[
            ([0, 0, 0], Mat::Bark),
            ([0, 1, 0], Mat::Bark),
            ([0, 2, 0], Mat::Leaf),
            ([0, 0, 1], Mat::Grass),
            ([1, 1, 0], Mat::Grass),
        ]);
        let out = charred(&grown);
        let want = plant(&[([0, 0, 0], Mat::Char), ([0, 1, 0], Mat::Char), ([0, 0, 1], Mat::Char)]);
        assert_eq!(out.voxels, want.voxels);
    }

    #[test]
    fn snow_lies_on_the_tops_of_leaves_only() {
        let grown = plant(&[([0, 0, 0], Mat::Bark), ([0, 1, 0], Mat::Leaf), ([0, 2, 0], Mat::Leaf), ([1, 1, 0], Mat::Leaf)]);
        let out = snowy(&grown);
        assert_eq!(out.voxels.get(&[0, 0, 0]), Some(&Mat::Bark), "wood keeps its colour");
        assert_eq!(out.voxels.get(&[0, 1, 0]), Some(&Mat::Leaf), "leaves with a leaf above keep theirs");
        assert_eq!(out.voxels.get(&[0, 2, 0]), Some(&Mat::Snow), "the top leaf is snow");
        assert_eq!(out.voxels.get(&[1, 1, 0]), Some(&Mat::Snow), "a leaf with nothing above is snow");
        assert_eq!(out.voxels.len(), grown.voxels.len());
    }
}
