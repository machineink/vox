//! Building blocks with real textures, and levels built from them.
//!
//! - **Blocks** (`data/blocks.json`): grass, dirt, stone, cobblestone, bricks, planks, log, sand,
//!   gravel, snow, leaves, glass, concrete, metal, tile and lamp. Each names a texture tile for
//!   its top, sides and bottom, plus how rough or metallic it is, how deep its bumps are, and
//!   whether it's see-through (glass) or glows (lamp).
//! - **Tiles** (`assets/blocks/tiles/`): a 128 x 128 colour PNG per tile, a `.height.png` for its
//!   bumps and, for lamps, a `.glow.png`. `tools/assets/build_blocks.py` draws the built-in ones; any
//!   tile can be repainted (keep it wrapping). At start the ones a face still names (glass, water
//!   and fire) are packed into one atlas, with the bumps turned into a normal map and the roughness
//!   into a roughness map. A face named as a material (`data/materials.json`) is drawn from the
//!   material arrays and needs no tile.
//! - **Levels** (`data/levels/<name>.json`, or `levels/` in your files folder): boxes of blocks.
//!   A level is a set like the built-in ones: `set:yard`.
//!
//! The mesh draws only faces that can be seen, shades the corners where blocks meet (like light
//! that can't get into a corner), and keeps glass in its own see-through mesh.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::EntityCommands,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
};
use serde::Deserialize;

use crate::materials::MaterialIndex;

/// Tile size in pixels, and the wrapped border around each tile in the atlas (so mipmaps and
/// filtering don't pick up the neighbouring tile).
pub const TILE: usize = 128;
pub const PAD: usize = 8;
const CELL: usize = TILE + 2 * PAD;
const COLS: usize = 8;
/// mip levels: down to 8 x 8 per tile, where the border is still half a pixel
const MIPS: u32 = 5;

/// A variant of a working block (`with_variants`): the base it is a variant of, its family, and the
/// sound a toggle into it plays (`works_sound.rs`).
#[derive(Clone, Debug)]
pub struct Work {
    /// the base block's name in data/blocks.json
    pub base: String,
    /// the family: door, trapdoor, gate, lever, button or plate
    pub family: String,
    /// under assets/; None for a state that is silent (a button or plate coming back up)
    pub sound: Option<&'static str>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct BlockDef {
    pub name: String,
    pub top: String,
    #[serde(default)]
    pub side: Option<String>,
    #[serde(default)]
    pub bottom: Option<String>,
    /// the sides when another block sits on top (grass under grass shows dirt, not a second
    /// grass edge)
    #[serde(default)]
    pub side_covered: Option<String>,
    #[serde(default = "rough")]
    pub roughness: f32,
    #[serde(default)]
    pub metallic: f32,
    /// how deep the bumps look, 1 = normal
    #[serde(default = "one")]
    pub bump: f32,
    #[serde(default)]
    pub glass: bool,
    /// water: see-through, walked through, drawn with the moving water shader
    #[serde(default)]
    pub liquid: bool,
    /// flowing water: how many eighths of a block it holds (1 to 8, `water_1` to `water_8`). None
    /// for a source and for every other block (`vox_core::flow`, docs/design/water.md section 3)
    #[serde(default)]
    pub level: Option<u8>,
    /// fire: no block, just flames (drawn by the flame shader); walked through
    #[serde(default)]
    pub flame: bool,
    /// light given off where the tile's glow map is white
    #[serde(default)]
    pub glow: f32,
    /// how far its top dips, 0 (flat: built things) to 1 (the deepest dip,
    /// `vox_core::relief::MAX_DIP`), where the world has relief (`docs/design/ground-relief.md`)
    #[serde(default)]
    pub relief: f32,
    /// how much rain it drinks, 0-1: what it doesn't stands in puddles in its dips
    #[serde(default)]
    pub soak: f32,
    /// the material's name in the material index (`materials::MaterialIndex`): the slot of every
    /// face whose own name (`top`, `side`, ...) is not itself a material
    #[serde(default)]
    pub material: Option<String>,
    /// a colour (rgb) multiplied into the material's colour, so one photo can serve several
    /// blocks; nothing reads it yet
    #[serde(default)]
    pub tint: Option<[f32; 3]>,
    /// labels the server's rules read (`sim::Rules::tags`); a variant has its base's
    #[serde(default)]
    pub tags: Vec<String>,
    /// the block wheel's group (`natural`, `stone`, `wood`, ...): its pages hold only blocks of
    /// one group, and a block without one comes first
    #[serde(default)]
    pub group: Option<String>,
    /// not on the block wheel (`wheel::all_pages`): a block the rules make and a player does not
    /// pick, such as the wet dirt a reaction turns a dirt top into. It can still be placed by id.
    #[serde(default)]
    pub hidden: bool,
    /// a shape variant's shape (`vox_core::shape`); None for a base block, and for a variant the
    /// built-in shapes do not give one (gate). Not in the file: `Palette::load` sets it.
    #[serde(skip)]
    pub shape: Option<vox_core::shape::Shape>,
    /// the connecting family of a variant (fence, wall, pane, stairs), whose shape depends on its
    /// four neighbours (`vox_core::shape::connect`); None for everything else. Not in the file:
    /// `with_variants` sets it.
    #[serde(skip)]
    pub connect: Option<vox_core::shape::Connect>,
    /// a gate (a door in a fence): fences beside it reach out to it, though its own shape does not
    /// change. Not in the file: `with_variants` sets it
    #[serde(skip)]
    pub gate: bool,
    /// a block a player can use (`ToServer::Use`): a door, trapdoor or gate variant, or a name
    /// `data/works.json` lists as a toggle. Not in the file: `with_variants` and `Palette::load`
    /// set it.
    #[serde(skip)]
    pub usable: bool,
    /// a working block's variant: its base and family, and the sound a toggle into it plays. None
    /// for other blocks. Not in the file: `with_variants` sets it.
    #[serde(skip)]
    pub work: Option<Work>,
}

/// Appends the shape variants to the bases, in the order `vox_core::palette_names_with` gives
/// them: each is a copy of its base's definition under the variant's name, with its shape. The
/// base names are the ones `vox_core` checks the file against, so the ids agree with the server's.
fn with_variants(bases: Vec<BlockDef>, shapes: &str) -> Result<Vec<BlockDef>, String> {
    let names: Vec<String> = bases.iter().map(|d| d.name.clone()).collect();
    let families = vox_core::shape::Families::parse(shapes, &names)?;
    let all = vox_core::shape::expand(&names, &families);
    let mut defs = bases;
    for name in all.iter().skip(names.len()) {
        let v = vox_core::shape::variant_of(name, &families, &names).ok_or_else(|| format!("{name}: not a variant"))?;
        // a base's index in `names` is its index in `defs`: both are in data/blocks.json order
        let at = names.iter().position(|n| n == v.base).ok_or_else(|| format!("{name}: no base {}", v.base))?;
        let mut def = defs[at].clone();
        def.name = name.clone();
        def.shape = vox_core::shape::shape_of_variant(v.family, &v.key);
        def.connect = vox_core::shape::Connect::of_variant(v.family, &v.key);
        def.gate = v.family == "gate";
        // reset from the base, which is never usable itself
        def.usable = v.family == "door" || v.family == "trapdoor" || v.family == "gate";
        // a toggle into a door, gate, trapdoor or lever is heard on either state; a button or plate
        // only when it goes down, not when it comes back up
        let family = v.family.to_string();
        let sound = match family.as_str() {
            "door" | "trapdoor" | "gate" => Some("sounds/door_creak.wav"),
            "lever" => Some("sounds/lever_click.wav"),
            "button" => v.key.ends_with("pressed").then_some("sounds/button_click.wav"),
            "plate" => v.key.ends_with("pressed").then_some("sounds/thud.wav"),
            _ => None,
        };
        def.work = Some(Work { base: v.base.to_string(), family, sound });
        defs.push(def);
    }
    Ok(defs)
}

/// Marks the blocks `data/works.json` lists as toggles usable. The file is
/// `{"version":1,"toggles":[["a","b"]]}`: each pair is the two states of one block. A name the
/// palette lacks is an error, so the two files cannot drift apart without saying so.
fn mark_toggles(defs: &mut [BlockDef], text: &str) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Works {
        toggles: Vec<[String; 2]>,
    }
    let w: Works = serde_json::from_str(text).map_err(|e| format!("works.json: {e}"))?;
    for name in w.toggles.iter().flatten() {
        let d = defs.iter_mut().find(|d| &d.name == name).ok_or_else(|| format!("works.json: {name} is not a block"))?;
        d.usable = true;
    }
    Ok(())
}

fn rough() -> f32 {
    0.85
}
fn one() -> f32 {
    1.0
}

impl BlockDef {
    pub fn side(&self) -> &str {
        self.side.as_deref().unwrap_or(&self.top)
    }
    pub fn bottom(&self) -> &str {
        self.bottom.as_deref().unwrap_or(&self.top)
    }
}

#[derive(Deserialize)]
struct BlocksFile {
    block_size: f32,
    blocks: Vec<BlockDef>,
}

/// The tile a missing block draws, and the name of that block: not a file, and neither is a
/// valid base or pack name, so nothing authored can take them.
pub const MISSING_TILE: &str = "(missing)";
pub const MISSING_NAME: &str = "(missing)";

/// A def that draws the missing block's tile on every face.
fn missing_def(name: &str) -> BlockDef {
    // through serde, so every other field takes the default a block file gives it
    let mut def: BlockDef = serde_json::from_value(serde_json::json!({ "name": "", "top": MISSING_TILE })).expect("a name and a top make a block");
    def.name = name.to_string();
    def
}

/// The block types, by index (0 is "air").
pub struct Palette {
    pub size: f32,
    pub defs: Vec<BlockDef>,
}

impl Palette {
    pub fn load(path: &Path) -> Result<Palette, String> {
        let text = crate::files::read_string(path).ok_or_else(|| format!("{}: can't read it", path.display()))?;
        // data/shapes.json and data/works.json beside blocks.json, when they are there
        let shapes = crate::files::read_string(&path.with_file_name("shapes.json"));
        let works = crate::files::read_string(&path.with_file_name("works.json"));
        Palette::from_texts(&text, shapes.as_deref(), works.as_deref()).map_err(|e| format!("{}: {e}", path.display()))
    }
    /// The palette from the texts of `blocks.json`, and of `shapes.json` (the variants after the
    /// bases) and `works.json` (the toggles) when given: what [`Palette::load`] reads from the files
    /// beside `blocks.json`.
    pub fn from_texts(text: &str, shapes: Option<&str>, works: Option<&str>) -> Result<Palette, String> {
        let f: BlocksFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        // every size measured in blocks is worked out for vox_core::BLOCK_M
        let size = vox_core::block_size(text)?;
        debug_assert_eq!(size, f.block_size);
        let mut defs = f.blocks;
        if let Some(shapes) = shapes {
            defs = with_variants(defs, shapes)?;
        }
        if let Some(works) = works {
            mark_toggles(&mut defs, works)?;
        }
        Ok(Palette { size, defs })
    }
    /// The palette of a world's merged blocks (`vox_core::pack::merge`): one def for every id, so
    /// a def's index is its id. A base name (the expanded palette, bases and shape variants) takes
    /// its def from [`Palette::load`] of `data/blocks.json` beside the game's files, so a variant
    /// keeps its shape, toggle and work as the client's own palette has them. A hole (a `""` name:
    /// an id in no required pack's range) becomes a def that draws the missing block. A pack's block
    /// reads its own entry, and its tiles are named `<pack>:<tile>` here, so two packs (or a pack and
    /// the base) can each have a `brick`. A merged list that has a hole or a pack block also gets
    /// one last def, [`MISSING_NAME`], which [`Palette::missing`] finds; a base-only list stays
    /// exactly the base palette.
    pub fn merged(merged: &vox_core::pack::Merged) -> Result<Palette, String> {
        let size = vox_core::block_size(&merged.blocks_json)?;
        let base = Palette::load(&crate::files::base().join("data/blocks.json"))?;
        let mut by_name: HashMap<&str, &BlockDef> = HashMap::with_capacity(base.defs.len());
        for d in &base.defs {
            by_name.entry(d.name.as_str()).or_insert(d);
        }
        let top: serde_json::Value = serde_json::from_str(&merged.blocks_json).map_err(|e| format!("the merged blocks: {e}"))?;
        let list = top.get("blocks").and_then(|b| b.as_array()).ok_or("the merged blocks have no blocks array")?;
        let mut defs = Vec::with_capacity(list.len() + 1);
        for (i, entry) in list.iter().enumerate() {
            // the names and the entries are in id order (`merged.names[i]` is id `i + 1`)
            if let Some(d) = merged.names.get(i).and_then(|n| by_name.get(n.as_str())) {
                defs.push((*d).clone());
                continue;
            }
            let mut def: BlockDef = serde_json::from_value(entry.clone()).or_else(|e| {
                // a hole is `{ "name": "" }`: no tiles to name
                if entry.get("name").and_then(|n| n.as_str()) == Some("") { Ok(missing_def("")) } else { Err(format!("the merged blocks: {e}")) }
            })?;
            if let Some((pack, _)) = def.name.split_once(':') {
                let q = |t: &str| format!("{pack}:{t}");
                let top = q(&def.top);
                def.top = top;
                def.side = def.side.as_deref().map(q);
                def.bottom = def.bottom.as_deref().map(q);
                def.side_covered = def.side_covered.as_deref().map(q);
            }
            defs.push(def);
        }
        if merged.names.iter().any(|n| n.is_empty() || n.contains(':')) {
            defs.push(missing_def(MISSING_NAME));
        }
        Ok(Palette { size, defs })
    }
    /// The id that draws as the missing block, in a palette made by [`Palette::merged`] from a
    /// list with holes or pack blocks.
    pub fn missing(&self) -> Option<u16> {
        self.id(MISSING_NAME)
    }
    pub fn id(&self, name: &str) -> Option<u16> {
        self.defs.iter().position(|d| d.name == name).map(|i| i as u16 + 1)
    }
    /// Every name's id, for a caller that looks up many: [`Palette::id`] scans all defs. A name
    /// given twice keeps its first id, as `id` does.
    pub fn index(&self) -> HashMap<&str, u16> {
        let mut out = HashMap::with_capacity(self.defs.len());
        for (i, d) in self.defs.iter().enumerate() {
            out.entry(d.name.as_str()).or_insert(i as u16 + 1);
        }
        out
    }
    pub fn def(&self, id: u16) -> Option<&BlockDef> {
        self.defs.get((id as usize).checked_sub(1)?)
    }
    /// The shape of a variant. None for a base block, and for a variant with no shape (see
    /// [`BlockDef::shape`]).
    pub fn shape(&self, id: u16) -> Option<&vox_core::shape::Shape> {
        self.def(id)?.shape.as_ref()
    }
    /// The connecting kind of a variant (see [`BlockDef::connect`]); None for other blocks.
    pub fn connect(&self, id: u16) -> Option<vox_core::shape::Connect> {
        self.def(id)?.connect
    }
    /// What a block counts as beside a connecting one (`vox_core::shape::Neighbour`): a connecting
    /// block, a full solid cube, or None for air, see-through and liquid blocks, and any other
    /// shape. A glass pane is a connecting block, so it is checked before the see-through test.
    pub fn neighbour(&self, id: u16) -> Option<vox_core::shape::Neighbour> {
        let d = self.def(id)?;
        if let Some(c) = d.connect {
            return Some(vox_core::shape::Neighbour::Block(c));
        }
        // a fence reaches a gate as it reaches another fence (a gate is a door in a fence)
        if d.gate {
            return Some(vox_core::shape::Neighbour::Block(vox_core::shape::Connect::Fence));
        }
        if d.glass || d.liquid || d.flame {
            return None;
        }
        match &d.shape {
            Some(s) if !s.is_full() => None,
            _ => Some(vox_core::shape::Neighbour::Cube),
        }
    }
    /// The shape of block `id` in a cell whose four horizontal neighbours have the ids `around`
    /// (north, east, south, west: `vox_core::shape::Facing::ALL`). A connecting block takes its arms
    /// and corners from them; any other block has its own shape ([`Palette::shape`]). `around` is
    /// only called for a connecting block, so the caller reads the world only where it must.
    pub fn shape_around(&self, id: u16, around: impl FnOnce() -> [u16; 4]) -> Option<&vox_core::shape::Shape> {
        match self.connect(id) {
            Some(kind) => {
                let nb = around().map(|n| self.neighbour(n));
                Some(vox_core::shape::connect(kind, nb))
            }
            None => self.shape(id),
        }
    }
    /// Every tile name used, in a fixed order.
    pub fn tiles(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for d in &self.defs {
            for t in [d.top.as_str(), d.side(), d.bottom()].into_iter().chain(d.side_covered.as_deref()) {
                if !out.iter().any(|o| o == t) {
                    out.push(t.to_string());
                }
            }
        }
        out
    }
}

// ------------------------------------------------------------------------------------------
// The atlas
// ------------------------------------------------------------------------------------------

/// One tile's pixels: colour (RGBA 0-255), height (0-1) and glow (0-1).
pub struct TilePixels {
    pub rgba: Vec<[u8; 4]>,
    pub height: Vec<f32>,
    pub glow: Vec<f32>,
}

fn read_png(path: &Path) -> Option<(usize, usize, Vec<[u8; 4]>)> {
    let bytes = crate::files::read(path)?;
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut r = d.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let px: Vec<[u8; 4]> = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect(),
        png::ColorType::GrayscaleAlpha => buf[..info.buffer_size()].chunks(2).map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        _ => return None,
    };
    Some((info.width as usize, info.height as usize, px))
}

/// A tile from disk; a missing height map is taken from the colour's brightness.
pub fn load_tile(dir: &Path, name: &str) -> Result<TilePixels, String> {
    let (w, h, rgba) = read_png(&dir.join(format!("{name}.png"))).ok_or_else(|| format!("tile {name}: can't read {name}.png"))?;
    if w != TILE || h != TILE {
        return Err(format!("tile {name}: {w} x {h}, should be {TILE} x {TILE}"));
    }
    let grey = |p: &[u8; 4]| (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) / 255.0;
    let height = match read_png(&dir.join(format!("{name}.height.png"))) {
        Some((TILE, TILE, px)) => px.iter().map(grey).collect(),
        _ => rgba.iter().map(grey).collect(),
    };
    let glow = match read_png(&dir.join(format!("{name}.glow.png"))) {
        Some((TILE, TILE, px)) => px.iter().map(grey).collect(),
        _ => vec![0.0; TILE * TILE],
    };
    Ok(TilePixels { rgba, height, glow })
}

/// The missing block's tile, drawn in code (no file): a loud magenta and black checker of 16-pixel
/// squares, flat so it has no bumps. It must not look like anything a world builds with.
pub fn missing_tile() -> TilePixels {
    const SQUARE: usize = 16;
    let rgba = (0..TILE * TILE)
        .map(|i| {
            let (x, y) = (i % TILE, i / TILE);
            if (x / SQUARE + y / SQUARE).is_multiple_of(2) { [255, 0, 255, 255] } else { [0, 0, 0, 255] }
        })
        .collect();
    TilePixels { rgba, height: vec![0.5; TILE * TILE], glow: vec![0.0; TILE * TILE] }
}

/// Where a world's tiles are read from: the base's folder, and each required pack's tiles folder
/// (`blocks/tiles` in the pack) by pack id. A tile named `<pack>:<name>` is `<name>` in that
/// pack's folder.
#[derive(Clone, Debug, Default)]
pub struct TileSources {
    pub base: PathBuf,
    pub packs: Vec<(String, PathBuf)>,
}

impl TileSources {
    /// The built-in tiles alone.
    pub fn base_only() -> Self {
        TileSources { base: crate::files::base().join("assets/blocks/tiles"), packs: vec![] }
    }

    /// One tile. A base tile that can't be read is an error. A pack's is the missing block's
    /// tile, noted: one bad file in a pack must not leave a whole world without its atlas.
    pub fn load(&self, tile: &str) -> Result<TilePixels, String> {
        if tile == MISSING_TILE {
            return Ok(missing_tile());
        }
        let Some((pack, name)) = tile.split_once(':') else {
            return load_tile(&self.base, tile);
        };
        // The pack check refuses these names, but a pack's files come from a server: a name
        // that could leave the folder (`../x`, `/x`) must never reach `join`.
        if !vox_core::pack::valid_tile_name(name) {
            crate::note!("[blocks] pack {pack}: tile name {name:?} is not allowed");
            return Ok(missing_tile());
        }
        match self.packs.iter().find(|(id, _)| id == pack) {
            Some((_, dir)) => Ok(load_tile(dir, name).unwrap_or_else(|e| {
                crate::note!("[blocks] pack {pack}: {e}");
                missing_tile()
            })),
            None => {
                crate::note!("[blocks] tile {tile}: no folder for pack {pack}");
                Ok(missing_tile())
            }
        }
    }
}

/// The most tiles one atlas holds: 32 rows of 8, 4,608 px high. Five images of that, with mips,
/// come to about 140 MB; more would also pass what a browser's GPU takes.
pub const MAX_TILES: usize = 256;

/// A palette's atlas from its tile sources, tiles in `Palette::tiles` order. A face that names a
/// material (`materials`) is drawn from the material arrays and has no tile here.
pub fn atlas_of(pal: &Palette, sources: &TileSources, materials: &MaterialIndex) -> Result<Atlas, String> {
    let names: Vec<String> = pal.tiles().into_iter().filter(|t| materials.slot(t).is_none()).collect();
    if names.len() > MAX_TILES {
        return Err(format!("{} tiles; the atlas holds at most {MAX_TILES}", names.len()));
    }
    let tiles = names.into_iter().map(|t| sources.load(&t).map(|px| (t, px))).collect::<Result<Vec<_>, _>>()?;
    Ok(build_atlas(pal, &tiles))
}

/// What a world's blocks are made of before any GPU asset: the palette and its atlas.
pub struct Built {
    pub palette: Palette,
    pub atlas: Atlas,
}

/// Builds a world's palette and atlas from its merged names and blocks (the Welcome's base names
/// and each required pack's at its offset) and the tile folders. This is the part of
/// [`Blocks::rebuild`] that needs no GPU, and what its tests feed.
pub fn build_world(merged: &vox_core::pack::Merged, sources: &TileSources, materials: &MaterialIndex) -> Result<Built, String> {
    let palette = Palette::merged(merged)?;
    let atlas = atlas_of(&palette, sources, materials)?;
    Ok(Built { palette, atlas })
}

/// The packed atlas: four RGBA8 images with all mip levels (colour, normals, roughness and
/// metal, glow), and where each tile sits.
pub struct Atlas {
    pub width: usize,
    pub height: usize,
    pub colour: Vec<u8>,
    pub normal: Vec<u8>,
    pub rough: Vec<u8>,
    pub glow: Vec<u8>,
    /// the tiles' height maps (in red), for the world's parallax shader
    pub heights: Vec<u8>,
    /// tile name -> its rectangle in UV (u0, v0, u1, v1), inset half a pixel
    pub rects: HashMap<String, [f32; 4]>,
}

/// Which block a tile belongs to first (for its roughness, metal and bump depth).
fn owner<'a>(pal: &'a Palette, tile: &str) -> Option<&'a BlockDef> {
    pal.defs.iter().find(|d| d.top == tile || d.side() == tile || d.bottom() == tile)
}

/// The material index, from `data/materials.json` under `base`. Empty (and noted) when the file is
/// missing or does not read: the material arrays then fall back to one dummy layer.
pub fn read_index(base: &Path) -> MaterialIndex {
    match crate::files::read_string(&base.join("data/materials.json")) {
        Some(text) => MaterialIndex::parse(&text).unwrap_or_else(|e| {
            crate::note!("[blocks] {e}");
            MaterialIndex::empty()
        }),
        None => MaterialIndex::empty(),
    }
}

/// The palette and its atlas, from `base`, as `setup` builds them. A tile is read only when its name
/// is not a material: a material's face is drawn from the material arrays, so it needs no tile.
/// What is left (glass, water and fire, and any legacy name) goes into the atlas.
pub fn load_palette_atlas(base: &Path, index: &MaterialIndex) -> Result<(Palette, Atlas), String> {
    let pal = Palette::load(&base.join("data/blocks.json"))?;
    let dir = base.join("assets/blocks/tiles");
    let tiles = pal
        .tiles()
        .into_iter()
        .filter(|t| index.slot(t).is_none())
        .map(|t| load_tile(&dir, &t).map(|px| (t, px)))
        .collect::<Result<Vec<_>, _>>()?;
    let atlas = build_atlas(&pal, &tiles);
    Ok((pal, atlas))
}

pub fn build_atlas(pal: &Palette, tiles: &[(String, TilePixels)]) -> Atlas {
    let rows = tiles.len().div_ceil(COLS).max(1);
    let (w, h) = (COLS * CELL, rows * CELL);
    let mut colour = vec![[0.0f32; 4]; w * h];
    let mut normal = vec![[0.5f32, 0.5, 1.0, 1.0]; w * h];
    let mut mr = vec![[0.0f32, 0.9, 0.0, 1.0]; w * h];
    let mut glow = vec![[0.0f32; 4]; w * h];
    let mut height = vec![[1.0f32, 0.0, 0.0, 1.0]; w * h];
    let mut rects = HashMap::new();
    for (i, (name, t)) in tiles.iter().enumerate() {
        let def = owner(pal, name);
        let bump = def.map(|d| d.bump).unwrap_or(1.0);
        // relief belongs to tops: the block whose top this tile is
        let top_of = pal.defs.iter().find(|d| d.top == *name);
        let relief = top_of.map_or(0.0, |d| d.relief.clamp(0.0, 1.0));
        // what doesn't drink the rain stands in puddles (built things: all of it)
        let soak = top_of.map_or(0.0, |d| d.soak.clamp(0.0, 1.0));
        let (rough, metal) = def.map(|d| (d.roughness, d.metallic)).unwrap_or((0.85, 0.0));
        let (cx, cy) = ((i % COLS) * CELL, (i / COLS) * CELL);
        let at = |x: isize, y: isize| -> usize { (y.rem_euclid(TILE as isize) as usize) * TILE + x.rem_euclid(TILE as isize) as usize };
        // bump strength: a height step of 1 across 2 pixels tilts the normal this much
        let k = 2.2 * bump;
        for y in -(PAD as isize)..(TILE + PAD) as isize {
            for x in -(PAD as isize)..(TILE + PAD) as isize {
                let s = at(x, y);
                let o = (cy as isize + PAD as isize + y) as usize * w + (cx as isize + PAD as isize + x) as usize;
                let p = t.rgba[s];
                // colour in linear light, so the mips average what the eye sees
                let lin = |c: u8| (c as f32 / 255.0).powf(2.2);
                colour[o] = [lin(p[0]), lin(p[1]), lin(p[2]), p[3] as f32 / 255.0];
                // the normal leans away from rising ground; +x is +u, +y is +v (down the image)
                let dx = (t.height[at(x + 1, y)] - t.height[at(x - 1, y)]) * k;
                let dy = (t.height[at(x, y + 1)] - t.height[at(x, y - 1)]) * k;
                let n = Vec3::new(-dx, -dy, 1.0).normalize();
                normal[o] = [n.x * 0.5 + 0.5, n.y * 0.5 + 0.5, n.z * 0.5 + 0.5, 1.0];
                // crevices are rougher than the tops
                let r = (rough * (0.85 + 0.3 * (1.0 - t.height[s]))).clamp(0.04, 1.0);
                mr[o] = [0.0, r, metal, 1.0];
                let g = t.glow[s];
                glow[o] = [lin(p[0]) * g, lin(p[1]) * g, lin(p[2]) * g, 1.0];
                // green: how deep this tile's parallax goes (its bump, capped); blue: how far the
                // ground dips where this is a block's top (its relief); alpha: how much rain it
                // drinks (its soak)
                height[o] = [t.height[s], (bump / 1.5).clamp(0.0, 1.0), relief, soak];
            }
        }
        let (u0, v0) = ((cx + PAD) as f32 + 0.5, (cy + PAD) as f32 + 0.5);
        rects.insert(name.clone(), [u0 / w as f32, v0 / h as f32, (u0 + TILE as f32 - 1.0) / w as f32, (v0 + TILE as f32 - 1.0) / h as f32]);
    }
    let srgb = |v: f32| ((v.max(0.0).powf(1.0 / 2.2)) * 255.0 + 0.5).min(255.0) as u8;
    let unorm = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    Atlas {
        width: w,
        height: h,
        colour: mips(colour, w, h, |p| [srgb(p[0]), srgb(p[1]), srgb(p[2]), unorm(p[3])], false),
        normal: mips(normal, w, h, |p| [unorm(p[0]), unorm(p[1]), unorm(p[2]), 255], true),
        rough: mips(mr, w, h, |p| [0, unorm(p[1]), unorm(p[2]), 255], false),
        glow: mips(glow, w, h, |p| [srgb(p[0]), srgb(p[1]), srgb(p[2]), 255], false),
        heights: mips(height, w, h, |p| [unorm(p[0]), unorm(p[1]), unorm(p[2]), unorm(p[3])], false),
        rects,
    }
}

/// All mip levels, box-filtered; normals are renormalised at each level.
fn mips(mut level: Vec<[f32; 4]>, mut w: usize, mut h: usize, enc: impl Fn([f32; 4]) -> [u8; 4], normal: bool) -> Vec<u8> {
    let mut out = vec![];
    for m in 0..MIPS {
        out.extend(level.iter().flat_map(|p| enc(*p)));
        if m + 1 == MIPS {
            break;
        }
        let (nw, nh) = (w / 2, h / 2);
        let mut next = vec![[0.0f32; 4]; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let mut s = [0.0f32; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = level[(y * 2 + dy) * w + x * 2 + dx];
                    for c in 0..4 {
                        s[c] += p[c] * 0.25;
                    }
                }
                if normal {
                    let n = Vec3::new(s[0] * 2.0 - 1.0, s[1] * 2.0 - 1.0, s[2] * 2.0 - 1.0).normalize_or(Vec3::Z);
                    s = [n.x * 0.5 + 0.5, n.y * 0.5 + 0.5, n.z * 0.5 + 0.5, 1.0];
                }
                next[y * nw + x] = s;
            }
        }
        level = next;
        w = nw;
        h = nh;
    }
    out
}

/// A tile's average colour in linear light (rgb, 0-1). The exact sRGB curve, so a mid grey (128)
/// is about 0.2159. Alpha is left out: the far field's colour table has no use for it.
pub fn tile_average(px: &TilePixels) -> [f32; 3] {
    let lin = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let mut sum = [0.0f64; 3];
    for p in &px.rgba {
        for (s, &c) in sum.iter_mut().zip(p[..3].iter()) {
            *s += f64::from(lin(c));
        }
    }
    let n = px.rgba.len().max(1) as f64;
    [(sum[0] / n) as f32, (sum[1] / n) as f32, (sum[2] / n) as f32]
}

/// The far field's colour table, indexed by this palette's id: `[2 * id]` is the block's top
/// colour, `[2 * id + 1]` its side colour (linear rgb). Alpha is the glow: the block's own `glow`
/// strength (the near meshes' emissive is `glow` times the glow map). Id 0 (air) is zero.
///
/// A face named as a material takes the material's `average` from the index (the faces the arrays
/// draw). A name that is not a material is a legacy tile (glass, water and fire, whose meshes still
/// draw the atlas): its tile's average, from its PNG. A tile that can't be read is zero (its error
/// is noted). This reads the index from the game's data; `block_colours_with` takes it as given.
pub fn block_colours(pal: &Palette, dir: &Path) -> Vec<[f32; 4]> {
    block_colours_from(pal, &TileSources { base: dir.to_path_buf(), packs: vec![] })
}

/// [`block_colours`] with a world's pack tile folders too. A hole's id, and ids past the palette,
/// have the missing tile's colours or none; the far field never draws a hole by name.
pub fn block_colours_from(pal: &Palette, sources: &TileSources) -> Vec<[f32; 4]> {
    block_colours_with(pal, sources, &read_index(&crate::files::base()))
}

/// [`block_colours_from`] with the material index given.
pub fn block_colours_with(pal: &Palette, sources: &TileSources, materials: &MaterialIndex) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0f32; 4]; 2 * (pal.defs.len() + 1)];
    let mut seen: HashMap<String, Option<[f32; 3]>> = HashMap::new();
    let mut colour = |name: &str| -> Option<[f32; 3]> {
        if let Some(row) = materials.slot(name).and_then(|s| materials.row(s)) {
            return Some(row.average);
        }
        if let Some(c) = seen.get(name) {
            return *c;
        }
        let c = match sources.load(name) {
            Ok(px) => Some(tile_average(&px)),
            Err(e) => {
                crate::note!("[blocks] far colour: {e}");
                None
            }
        };
        seen.insert(name.to_string(), c);
        c
    };
    for (i, d) in pal.defs.iter().enumerate() {
        let glow = d.glow.max(0.0);
        if let Some(c) = colour(&d.top) {
            out[2 * (i + 1)] = [c[0], c[1], c[2], glow];
        }
        if let Some(c) = colour(d.side()) {
            out[2 * (i + 1) + 1] = [c[0], c[1], c[2], glow];
        }
    }
    out
}

/// One tile as a plain picture (colour only, no mips), for a HUD icon of a block whose tile is not
/// in the app's assets folder (a pack's).
pub fn tile_icon(t: &TilePixels) -> Image {
    let data: Vec<u8> = t.rgba.iter().flatten().copied().collect();
    Image::new(
        Extent3d { width: TILE as u32, height: TILE as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn image(bytes: Vec<u8>, w: usize, h: usize, format: TextureFormat) -> Image {
    let mut img = Image::new_uninit(Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 }, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
    img.data = Some(bytes);
    img.texture_descriptor.mip_level_count = MIPS;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    img
}

// ------------------------------------------------------------------------------------------
// Levels
// ------------------------------------------------------------------------------------------

/// A level's blocks: position (in blocks; block (x, y, z) spans x..x+1 times the block size)
/// -> block id. Later boxes overwrite earlier ones; "air" removes. (The rules are
/// vox-core's, so a world server reads levels the same way.)
pub fn load_level(text: &str, pal: &Palette) -> Result<HashMap<IVec3, u16>, String> {
    let names: Vec<String> = pal.defs.iter().map(|d| d.name.clone()).collect();
    Ok(vox_core::level::load(text, &names)?.into_iter().map(|(c, b)| (IVec3::from(c), b)).collect())
}

/// A level's blocks inside `within` (or all of them), held as chunks rather than a map of
/// every block: at quarter-metre blocks a whole level can be tens of millions of blocks
/// (docs/design/chunk-streaming.md). Later boxes overwrite earlier ones; "air" removes.
pub fn load_level_world(text: &str, pal: &Palette, within: Option<vox_core::Bounds>) -> Result<vox_core::World, String> {
    let names: Vec<String> = pal.defs.iter().map(|d| d.name.clone()).collect();
    let region = within.unwrap_or_else(vox_core::level::everywhere);
    let mut world = vox_core::World::new(region, names.len() as u16);
    vox_core::level::apply(text, &names, region, |c, b| {
        world.set(c, b);
    })?;
    Ok(world)
}

/// Where a level's file is: your own levels folder first, then the built-in ones.
pub fn level_path(name: &str) -> Option<PathBuf> {
    // a dungeon's level (what a portal into one shows) is in its own folder; nothing else may
    // name a folder
    let (folder, rest) = match name.strip_prefix("dungeons/") {
        Some(rest) => ("dungeons/", rest),
        None => ("", name),
    };
    let safe: String = rest.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    if safe.is_empty() || safe != rest {
        return None;
    }
    [crate::files::user_dir().join("levels"), crate::files::base().join("data/levels")]
        .into_iter()
        .map(|d| d.join(format!("{folder}{safe}.json")))
        .find(|p| crate::files::exists(p))
}

// ------------------------------------------------------------------------------------------
// Meshing
// ------------------------------------------------------------------------------------------

/// The six faces: outward normal, the direction of +u on the texture, and of +v (down the
/// image). Sides stand upright (texture up = +y).
const FACES: [(IVec3, Vec3, Vec3); 6] = [
    (IVec3::X, Vec3::NEG_Z, Vec3::NEG_Y),
    (IVec3::NEG_X, Vec3::Z, Vec3::NEG_Y),
    (IVec3::Z, Vec3::X, Vec3::NEG_Y),
    (IVec3::NEG_Z, Vec3::NEG_X, Vec3::NEG_Y),
    (IVec3::Y, Vec3::X, Vec3::Z),
    (IVec3::NEG_Y, Vec3::X, Vec3::NEG_Z),
];

/// World chunks' packed vertex (20 bytes, and 24 with [`ATTRIBUTE_BLOCK_LIGHT`], instead of 64): the position as usual (shadows and
/// culling use it), the face's material slot (its row in the material index, see
/// `materials::MaterialIndex`; the shader reads the row's array layer from the table) as one u32,
/// and one number holding the face (which of the six, so
/// the shader can rebuild the normal and tangent), the corner's shading, and where the vertex is
/// across the face (in blocks, or in sixteenths of a block on a shaped face: bit 5 of
/// `ATTRIBUTE_BLOCK_FACE`; a merged face spans several blocks). See `shaders/block_vertex.wesl` and
/// `shaders/block.wesl`. Its own id, so a mesh built the old way (`BlockUv`) never binds here.
pub const ATTRIBUTE_BLOCK_SLOT: bevy::mesh::MeshVertexAttribute =
    bevy::mesh::MeshVertexAttribute::new("BlockSlot", 0x766f_7803, bevy::mesh::VertexFormat::Uint32);
/// Bits 0-2: the face (the order of `FACES`); bits 3-4: the wet level (0 dry, 1 to 3); bits
/// 8-15: shading, 255 = full light; bits 16-21 and 22-27: the vertex's place across the face
/// along u and v, in blocks, or in sixteenths when bit 5 is set; bit 5: set for a shaped block's
/// face, whose place is in sixteenths of a block; bit 6: charged (a lit face, [`CHARGED_BIT`]); bits
/// 28-31: the mood ([`with_mood`]): the char level in 28-29, a sky-exposed top in 30, snow in 31.
pub const ATTRIBUTE_BLOCK_FACE: bevy::mesh::MeshVertexAttribute =
    bevy::mesh::MeshVertexAttribute::new("BlockFace", 0x766f_7802, bevy::mesh::VertexFormat::Uint32);
/// World chunks' light, a third u32 per vertex (the fallback route of docs/design/light.md section
/// 2.7): bits 0-7 are the cell's light byte, sky in the high nibble and block in the low, as
/// `vox_core::light` stores it; bits 8-31 are zero. The shader reads it at location 3 (`block_vertex.wesl`,
/// bead vox-lo1.21) and applies it only where `BlockExt::params` z says the cells carry light. Its own id,
/// so a mesh without it never binds here.
pub const ATTRIBUTE_BLOCK_LIGHT: bevy::mesh::MeshVertexAttribute =
    bevy::mesh::MeshVertexAttribute::new("BlockLight", 0x766f_7804, bevy::mesh::VertexFormat::Uint32);

/// Which of `FACES` a face normal is.
fn face_index(n: [f32; 3]) -> u32 {
    match (n[0].round() as i32, n[1].round() as i32, n[2].round() as i32) {
        (1, 0, 0) => 0,
        (-1, 0, 0) => 1,
        (0, 0, 1) => 2,
        (0, 0, -1) => 3,
        (0, 1, 0) => 4,
        _ => 5,
    }
}

/// A face's packed number: its face and its shading.
pub fn pack_face(normal: [f32; 3], shade: f32) -> u32 {
    face_index(normal) | ((shade.clamp(0.0, 1.0) * 255.0).round() as u32) << 8
}

/// The face bits that hold the wet level (see [`with_mood`]).
const WET_BITS: u32 = 0b11 << 3;

/// The face bit that means "charged": a lit face (`block.wesl` adds the glow). Bit 5 is the
/// shaped flag, bits 6-7 are free; bit 6 is the one used.
pub const CHARGED_BIT: u32 = 1 << 6;

/// `face` (from [`pack_face`]) with its mood set. The mood is seven bits: bits 0-3 go to bits
/// 28-31 (char in 0-1, a sky-exposed top in 2, snow in 3), bits 4-5 (the wet level, 0 to 3) to
/// face bits 3-4, and bit 6 (charged) to face bit 6. Bit 7 is ignored. The rest of the word is
/// left alone.
pub fn with_mood(face: u32, mood: u8) -> u32 {
    (face & 0x0FFF_FFFF & !WET_BITS & !CHARGED_BIT)
        | u32::from(mood & 15) << 28
        | u32::from((mood >> 4) & 3) << 3
        | u32::from((mood >> 6) & 1) << 6
}

/// The part of a cell's light that a merge may join faces on: the top 2 bits of each nibble (bits
/// 6-7 and 2-3 of the light byte), the key the measurement in docs/design/light.md section 2.8
/// settled on. A face still carries all eight bits (`ATTRIBUTE_BLOCK_LIGHT`).
pub fn light_key(light: u8) -> u8 {
    light & 0b1100_1100
}

#[derive(Default)]
pub struct MeshData {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub tan: Vec<[f32; 4]>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
    /// for the packed form: where the vertex is across the face, in blocks (0 to 32: a merged
    /// face spans several), and the face's material slot (see [`ATTRIBUTE_BLOCK_SLOT`])
    pub local: Vec<[u8; 2]>,
    pub slot: Vec<u32>,
    /// for the packed form: whether the vertex's face is a shaped block's ([`Place::Cells`]), so
    /// its `local` is in sixteenths of a block, not blocks
    pub sub: Vec<bool>,
    /// for the packed form: the mood bits of each vertex's face (six bits, see [`with_mood`]);
    /// glass and water keep 0
    pub mood: Vec<u8>,
    /// for the packed form: each vertex's cell light byte (see [`ATTRIBUTE_BLOCK_LIGHT`]); a merged
    /// face carries the light of the cell it was started from
    pub light: Vec<u8>,
}

impl MeshData {
    pub fn faces(&self) -> usize {
        self.idx.len() / 6
    }
    pub fn into_mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tan)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }

    /// [`MeshData::into_mesh`] for the GPU only: the main world keeps no copy, so the caller
    /// must set the mesh's bounds (see [`MeshData::bounds`]). Glass and flames.
    pub fn into_gpu_mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tan)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }

    /// Water, for the GPU only (see [`MeshData::into_gpu_mesh`]), without tangents: its
    /// material has no normal map, so nothing reads them (`VERTEX_TANGENTS` is off), and
    /// the vertex is 48 bytes, not 64. The local and tile lists are dropped here too.
    pub fn into_water_mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }

    /// The packed form for the world's solid blocks ([`ATTRIBUTE_BLOCK_SLOT`],
    /// [`ATTRIBUTE_BLOCK_FACE`]), drawn with [`BlockMaterial`]. Only for axis-aligned block faces.
    pub fn into_packed_mesh(self) -> Mesh {
        debug_assert_eq!(self.mood.len(), self.nrm.len(), "every face quad sets its mood");
        let face: Vec<u32> = self
            .nrm
            .iter()
            .zip(&self.col)
            .zip(&self.local)
            .enumerate()
            .map(|(i, ((n, c), l))| {
                let sub = u32::from(self.sub.get(i).copied().unwrap_or(false));
                let face = pack_face(*n, c[0]) | (l[0].min(63) as u32) << 16 | (l[1].min(63) as u32) << 22 | sub << 5;
                with_mood(face, self.mood.get(i).copied().unwrap_or(0))
            })
            .collect();
        let light: Vec<u32> = (0..self.pos.len()).map(|i| u32::from(self.light.get(i).copied().unwrap_or(0))).collect();
        // the GPU's copy is the only one: nothing reads a chunk's mesh back (the caller sets
        // its bounds, see `bounds`)
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(ATTRIBUTE_BLOCK_SLOT, bevy::mesh::VertexAttributeValues::Uint32(self.slot))
            .with_inserted_attribute(ATTRIBUTE_BLOCK_FACE, face)
            .with_inserted_attribute(ATTRIBUTE_BLOCK_LIGHT, bevy::mesh::VertexAttributeValues::Uint32(light))
            .with_inserted_indices(Indices::U32(self.idx))
    }

    /// The box round every vertex (for culling a mesh whose data lives only on the GPU).
    pub fn bounds(&self) -> Option<bevy::camera::primitives::Aabb> {
        let mut it = self.pos.iter().map(|p| Vec3::from(*p));
        let first = it.next()?;
        let (lo, hi) = it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        Some(bevy::camera::primitives::Aabb::from_min_max(lo, hi))
    }
}

/// The level as two meshes: solid blocks, and glass. Only faces that can be seen are drawn; a
/// corner where blocks meet is shaded darker.
/// Two crossed quads through a block, each both ways round, a block and a half tall; uv runs
/// 0-1 across and 0 (bottom) to 1 (top); the colour's red is a random seed per fire.
pub(crate) fn flame_quads(out: &mut MeshData, p: IVec3, s: f32) {
    let seed = {
        let h = (p.x as u32).wrapping_mul(73856093) ^ (p.y as u32).wrapping_mul(19349663) ^ (p.z as u32).wrapping_mul(83492791);
        (h % 1000) as f32 / 1000.0
    };
    let o = p.as_vec3() * s;
    let (y0, y1) = (o.y, o.y + 1.45 * s);
    for (a, b) in [(Vec2::new(0.1, 0.1), Vec2::new(0.9, 0.9)), (Vec2::new(0.1, 0.9), Vec2::new(0.9, 0.1))] {
        let (a, b) = (Vec3::new(o.x + a.x * s, 0.0, o.z + a.y * s), Vec3::new(o.x + b.x * s, 0.0, o.z + b.y * s));
        let along = (b - a).normalize();
        let nrm = along.cross(Vec3::Y);
        for flip in [false, true] {
            let base = out.pos.len() as u32;
            for (x, y, u, v) in [(a, y0, 0.0, 0.0), (b, y0, 1.0, 0.0), (b, y1, 1.0, 1.0), (a, y1, 0.0, 1.0)] {
                out.pos.push([x.x, y, x.z]);
                out.nrm.push(if flip { (-nrm).to_array() } else { nrm.to_array() });
                out.uv.push([u, v]);
                out.tan.push([along.x, along.y, along.z, 1.0]);
                out.col.push([seed, 1.0, 1.0, 1.0]);
            }
            if flip {
                out.idx.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
            } else {
                out.idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }
}

/// The most blocks a merged flame spans across (and along): a bigger patch of fire is several.
const FLAME_MERGE_MAX: i32 = 8;

/// Flames over some fire cells, neighbours merged: a patch of fire cells side by side on one level is
/// cut into rectangles (at most [`FLAME_MERGE_MAX`] a side), and each rectangle burns as one flame,
/// its quads running unbroken from one edge to the other, so the fire has no gap where two blocks
/// meet. A lone cell is the crossed pair [`flame_quads`] draws. The cut depends only on the set of
/// cells, not on their order.
pub(crate) fn flame_patches(out: &mut MeshData, cells: &[IVec3], s: f32) {
    let mut left: Vec<IVec3> = cells.to_vec();
    left.sort_by_key(|c| (c.y, c.x, c.z));
    left.dedup();
    let set: HashSet<IVec3> = left.iter().copied().collect();
    let mut taken: HashSet<IVec3> = HashSet::new();
    for &c in &left {
        if taken.contains(&c) {
            continue;
        }
        let free = |p: IVec3| set.contains(&p) && !taken.contains(&p);
        // grow along x, then out along z while the whole row is free
        let mut w = 1;
        while w < FLAME_MERGE_MAX && free(c + IVec3::X * w) {
            w += 1;
        }
        let mut d = 1;
        while d < FLAME_MERGE_MAX && (0..w).all(|i| free(c + IVec3::new(i, 0, d))) {
            d += 1;
        }
        for i in 0..w {
            for k in 0..d {
                taken.insert(c + IVec3::new(i, 0, k));
            }
        }
        if w == 1 && d == 1 {
            flame_quads(out, c, s);
        } else {
            flame_rect(out, c, w, d, s);
        }
    }
}

/// One flame over a `w` x `d` rectangle of cells whose lowest corner cell is `p`: a plane along x
/// through the middle of each row of cells, and one along z through each column, so the fire stands
/// over the whole patch. The colour's green is how many blocks a plane
/// spans (`shaders/flame.wesl` draws a wall of fire, tongues along its top, for more than one); a
/// bigger patch burns a little higher.
fn flame_rect(out: &mut MeshData, p: IVec3, w: i32, d: i32, s: f32) {
    let seed = {
        let h = (p.x as u32).wrapping_mul(73856093) ^ (p.y as u32).wrapping_mul(19349663) ^ (p.z as u32).wrapping_mul(83492791);
        (h % 1000) as f32 / 1000.0
    };
    let o = p.as_vec3() * s;
    let grow = 1.0 + 0.12 * (((w * d) as f32).sqrt() - 1.0);
    let (y0, y1) = (o.y, o.y + 1.45 * grow * s);
    let inset = 0.1;
    // (start, end) of each plane, in world units, and the blocks it spans: one along x through the
    // middle of each row of cells, one along z through each column
    let mut planes = Vec::new();
    for k in 0..d {
        let z = o.z + (k as f32 + 0.5) * s;
        planes.push((Vec3::new(o.x + inset * s, 0.0, z), Vec3::new(o.x + (w as f32 - inset) * s, 0.0, z), w as f32));
    }
    for i in 0..w {
        let x = o.x + (i as f32 + 0.5) * s;
        planes.push((Vec3::new(x, 0.0, o.z + inset * s), Vec3::new(x, 0.0, o.z + (d as f32 - inset) * s), d as f32));
    }
    for (a, b, span) in planes {
        let along = (b - a).normalize();
        let nrm = along.cross(Vec3::Y);
        for flip in [false, true] {
            let base = out.pos.len() as u32;
            for (x, y, u, v) in [(a, y0, 0.0, 0.0), (b, y0, 1.0, 0.0), (b, y1, 1.0, 1.0), (a, y1, 0.0, 1.0)] {
                out.pos.push([x.x, y, x.z]);
                out.nrm.push(if flip { (-nrm).to_array() } else { nrm.to_array() });
                out.uv.push([u, v]);
                out.tan.push([along.x, along.y, along.z, 1.0]);
                out.col.push([seed, span, 1.0, 1.0]);
            }
            if flip {
                out.idx.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
            } else {
                out.idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }
}

/// A block mesh in four parts: solid blocks, glass, water and flames.
#[derive(Default)]
pub struct Meshes {
    pub opaque: MeshData,
    pub glass: MeshData,
    pub water: MeshData,
    /// crossed quads for flames
    pub flame: MeshData,
}

/// One part of a block mesh, as [`insert_part`] puts it on an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshPart {
    Solid,
    Glass,
    Water,
    Flame,
}

/// The materials the parts are drawn with, taken from [`Blocks`]. Plain handles rather than
/// `&Blocks`, because `Blocks` has no `Default` and a test could not build one.
pub struct PartMaterials {
    pub solid: Handle<BlockMaterial>,
    pub glass: Handle<StandardMaterial>,
    pub water: Handle<WaterMaterial>,
    pub flame: Handle<FlameMaterial>,
}

impl PartMaterials {
    pub fn of(blocks: &Blocks) -> PartMaterials {
        PartMaterials {
            solid: blocks.world_solid.clone(),
            glass: blocks.glass.clone(),
            water: blocks.water.clone(),
            flame: blocks.flame.clone(),
        }
    }
}

/// Puts one part of a block mesh on `e`: its mesh (GPU only, so the bounds are taken from the
/// data first), its material, [`crate::NoBevel`], and the `Aabb` when the part has vertices.
/// Water is not a shadow caster. The caller spawns the entity and decides whether the part has
/// faces, so each caller keeps its own entity structure.
pub fn insert_part(e: &mut EntityCommands, mats: &PartMaterials, meshes: &mut Assets<Mesh>, part: MeshPart, data: MeshData) {
    let aabb = data.bounds();
    match part {
        MeshPart::Solid => {
            e.insert((Mesh3d(meshes.add(data.into_packed_mesh())), MeshMaterial3d(mats.solid.clone()), crate::NoBevel));
        }
        MeshPart::Glass => {
            e.insert((Mesh3d(meshes.add(data.into_gpu_mesh())), MeshMaterial3d(mats.glass.clone()), crate::NoBevel));
        }
        MeshPart::Water => {
            e.insert((
                Mesh3d(meshes.add(data.into_water_mesh())),
                MeshMaterial3d(mats.water.clone()),
                bevy::light::NotShadowCaster,
                crate::NoBevel,
            ));
        }
        MeshPart::Flame => {
            e.insert((Mesh3d(meshes.add(data.into_gpu_mesh())), MeshMaterial3d(mats.flame.clone()), crate::NoBevel));
        }
    }
    if let Some(b) = aabb {
        e.insert(b);
    }
}

#[cfg(test)]
mod part_tests {
    use super::*;
    use bevy::camera::primitives::Aabb;
    use bevy::light::NotShadowCaster;

    /// One quad with every list filled as the mesher fills it, so the packed form has its data.
    fn quad() -> MeshData {
        let mut out = MeshData::default();
        for p in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]] {
            out.pos.push(p);
            out.nrm.push([0.0, 0.0, 1.0]);
            out.uv.push([0.0, 0.0]);
            out.tan.push([1.0, 0.0, 0.0, 1.0]);
            out.col.push([1.0, 1.0, 1.0, 1.0]);
            out.local.push([0, 0]);
            out.slot.push(0);
            out.sub.push(false);
            out.mood.push(0);
        }
        out.idx.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        out
    }

    fn spawn_part(world: &mut World, meshes: &mut Assets<Mesh>, mats: &PartMaterials, part: MeshPart, data: MeshData) -> Entity {
        let id = {
            let mut commands = world.commands();
            let mut e = commands.spawn_empty();
            insert_part(&mut e, mats, meshes, part, data);
            e.id()
        };
        world.flush();
        id
    }

    #[test]
    fn each_part_gets_its_mesh_material_and_no_bevel() {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mats = PartMaterials {
            solid: Handle::default(),
            glass: Handle::default(),
            water: Handle::default(),
            flame: Handle::default(),
        };
        for part in [MeshPart::Solid, MeshPart::Glass, MeshPart::Water, MeshPart::Flame] {
            let id = spawn_part(&mut world, &mut meshes, &mats, part, quad());
            let mesh = world.get::<Mesh3d>(id).unwrap_or_else(|| panic!("{part:?}: no mesh"));
            assert!(meshes.get(&mesh.0).is_some(), "{part:?}: the mesh is in the assets");
            assert!(world.get::<crate::NoBevel>(id).is_some(), "{part:?}: NoBevel");
            assert!(world.get::<Aabb>(id).is_some(), "{part:?}: the bounds come from the faces");
            assert_eq!(world.get::<NotShadowCaster>(id).is_some(), part == MeshPart::Water, "{part:?}: shadow caster");
            let has_material = match part {
                MeshPart::Solid => world.get::<MeshMaterial3d<BlockMaterial>>(id).is_some(),
                MeshPart::Glass => world.get::<MeshMaterial3d<StandardMaterial>>(id).is_some(),
                MeshPart::Water => world.get::<MeshMaterial3d<WaterMaterial>>(id).is_some(),
                MeshPart::Flame => world.get::<MeshMaterial3d<FlameMaterial>>(id).is_some(),
            };
            assert!(has_material, "{part:?}: its material");
        }
    }

    #[test]
    fn no_bounds_without_vertices() {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mats = PartMaterials {
            solid: Handle::default(),
            glass: Handle::default(),
            water: Handle::default(),
            flame: Handle::default(),
        };
        let id = spawn_part(&mut world, &mut meshes, &mats, MeshPart::Solid, MeshData::default());
        assert!(world.get::<Aabb>(id).is_none(), "an empty part has no bounds");
    }
}

pub fn mesh_level(cells: &HashMap<IVec3, u16>, pal: &Palette, rects: &HashMap<String, [f32; 4]>, materials: &MaterialIndex) -> Meshes {
    let mut keys: Vec<(IVec3, u16)> = cells.iter().map(|(p, b)| (*p, *b)).collect();
    keys.sort_by_key(|(p, _)| (p.y, p.z, p.x));
    mesh_cells(keys, |p| cells.get(&p).copied().unwrap_or(0), |_| 0, pal, rects, materials, false)
}

/// [`mesh_level`] for a level held as chunks ([`load_level_world`]). Faces come chunk by chunk
/// (each in y, z, x order), not in one order over the whole level as `mesh_level`'s do: the
/// same faces, listed differently. Every cell of a non-empty chunk is looked at, which costs
/// more than a map of solid blocks for a thin level, but holds no map.
pub fn mesh_world(world: &vox_core::World, pal: &Palette, rects: &HashMap<String, [f32; 4]>, materials: &MaterialIndex) -> Meshes {
    let mut keys = world.keys();
    keys.sort_by_key(|k| (k.0[1], k.0[2], k.0[0]));
    let n = vox_core::CHUNK;
    let cells = keys.into_iter().filter_map(|k| world.chunk(k).filter(|c| !c.is_empty()).map(|c| (k.origin(), c))).flat_map(move |(o, c)| {
        (0..n).flat_map(move |y| (0..n).flat_map(move |z| (0..n).map(move |x| [o[0] + x, o[1] + y, o[2] + z])))
            .filter_map(move |p| match c.get(p) {
                0 => None,
                id => Some((IVec3::from(p), id)),
            })
    });
    mesh_cells(cells, |p| world.get(p.to_array()), |_| 0, pal, rects, materials, false)
}

/// [`mesh_level`] for some of a bigger world's blocks (a chunk): `cells` are the blocks to
/// draw, `get` reads any block (0 = air), so faces and corner shading at the edges see the
/// neighbours. With `merge`, neighbouring solid faces with the same tile and even light
/// become one bigger face (for [`MeshData::into_packed_mesh`] and [`BlockMaterial`], which draws
/// the slot's layer across it); without, every face is its own (for the standard material).
pub fn mesh_cells(
    cells: impl IntoIterator<Item = (IVec3, u16)>,
    get: impl Fn(IVec3) -> u16,
    // the mood of a block in the low byte (its char, snow, wet and charged levels, see `with_mood`),
    // and its light in the high byte (sky high nibble, block low; `ATTRIBUTE_BLOCK_LIGHT`). Only opaque
    // faces read the mood; a top face also gets its sky-exposure bit here, from `get`.
    mood: impl Fn(IVec3) -> u16,
    pal: &Palette,
    rects: &HashMap<String, [f32; 4]>,
    materials: &MaterialIndex,
    merge: bool,
) -> Meshes {
    mesh_cells_with_tables(cells, get, mood, &MeshTables::new(pal, rects, materials), merge)
}

/// [`mesh_cells`] with the palette's tables already built (see [`MeshTables`]): the same faces,
/// without building the tables on every call. Keep one `MeshTables` per palette and atlas.
pub fn mesh_cells_with_tables(
    cells: impl IntoIterator<Item = (IVec3, u16)>,
    get: impl Fn(IVec3) -> u16,
    mood: impl Fn(IVec3) -> u16,
    tables: &MeshTables,
    merge: bool,
) -> Meshes {
    mesh_cells_roofs(cells, get, mood, |_| [0.0; 2], tables, merge, true)
}

/// [`mesh_cells_with_tables`] for a chunk whose water may run with a planet's river: `flow_hint`
/// gives the flow at a block (its unit direction times the speed, `[0, 0]` for none), and where it
/// is `[0, 0]` the flow comes from the water's own levels (docs/design/water.md section 8).
pub fn mesh_cells_with_flow(
    cells: impl IntoIterator<Item = (IVec3, u16)>,
    get: impl Fn(IVec3) -> u16,
    mood: impl Fn(IVec3) -> u16,
    flow_hint: impl Fn(IVec3) -> [f32; 2],
    tables: &MeshTables,
    merge: bool,
) -> Meshes {
    mesh_cells_roofs(cells, get, mood, flow_hint, tables, merge, true)
}

/// [`mesh_cells_roofs`] from a palette and an atlas, building the tables (the reference test's
/// form).
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn mesh_cells_with(
    cells: impl IntoIterator<Item = (IVec3, u16)>,
    get: impl Fn(IVec3) -> u16,
    mood: impl Fn(IVec3) -> u16,
    pal: &Palette,
    rects: &HashMap<String, [f32; 4]>,
    materials: &MaterialIndex,
    merge: bool,
    roofs: bool,
) -> Meshes {
    mesh_cells_roofs(cells, get, mood, |_| [0.0; 2], &MeshTables::new(pal, rects, materials), merge, roofs)
}

/// [`mesh_cells_with_tables`], with `roofs` saying whether top faces get their sky-exposure bit.
/// Without it the bit stays 0, which is what the reference mesher (with no such bit) is compared
/// against.
fn mesh_cells_roofs(
    cells: impl IntoIterator<Item = (IVec3, u16)>,
    get: impl Fn(IVec3) -> u16,
    mood: impl Fn(IVec3) -> u16,
    flow_hint: impl Fn(IVec3) -> [f32; 2],
    tables: &MeshTables,
    merge: bool,
    roofs: bool,
) -> Meshes {
    // the neighbour checks read one byte a block (`flags`); the tiles are read per drawn face
    let (flags, tiles, shapes) = (&tables.flags, &tables.tiles, &tables.shapes);
    let (connects, nbs, levels, flowing) = (&tables.connects, &tables.nbs, &tables.levels, &tables.flowing);
    let water_scan = tables.water_scan;
    let flag = |id: u16, bit: u8| flags.get(id as usize).is_some_and(|f| f & bit != 0);
    // see-through: glass and water
    let clear = |id: u16| flag(id, CLEAR);
    let liquid = |id: u16| flag(id, LIQUID);
    // a side is covered when the block's shape covers it (`Shape::covers`); an id with no shape
    // is a full cube, which covers all six
    // a connecting block's shape depends on its neighbours, which this check does not read, so it
    // covers no side here: its faces are still drawn box by box, and a neighbour's face it hides is
    // drawn too (a stair's corner can leave its back open)
    let covers = |id: u16, side: vox_core::shape::Side| {
        if connects.get(id as usize).is_some_and(Option::is_some) {
            return false;
        }
        shapes.get(id as usize).and_then(Option::as_ref).is_none_or(|s| s.covers(side))
    };
    let solid_at = |p: IVec3| {
        let b = get(p);
        b != 0 && !clear(b)
    };
    // a top is sheltered when a solid block is in the 24 blocks above it (6 m)
    let sky = |p: IVec3| !(1..=SHELTER_UP).any(|k| solid_at(p + IVec3::Y * k));
    let mut m = Meshes::default();
    let mut flames: Vec<IVec3> = Vec::new();
    let s = tables.size;
    // a water cell's flow (section 8): a planet's river flow when it has one, else the way its
    // levels fall. A source has none of the second: it runs only where a river takes it.
    let flow_of = |p: IVec3, id: u16| -> [f32; 2] {
        // a ring's water has no flow: its cells are scaled, and there is nothing to scan
        if !water_scan {
            return [0.0; 2];
        }
        let hinted = flow_hint(p);
        if hinted != [0.0; 2] || !flowing.get(id as usize).copied().unwrap_or(false) {
            return hinted;
        }
        let lv = f32::from(levels.get(id as usize).copied().unwrap_or(0));
        let (mut fx, mut fz) = (0.0f32, 0.0f32);
        for d in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            let nb = get(p + d);
            // a wall (stone, glass) holds the water and pulls it nowhere; air pulls with this
            // cell's whole level, and a water neighbour with the difference, so it runs downhill
            let pull = if liquid(nb) {
                lv - f32::from(levels.get(nb as usize).copied().unwrap_or(0))
            } else if nb == 0 {
                lv
            } else {
                continue;
            };
            fx += d.x as f32 * pull;
            fz += d.z as f32 * pull;
        }
        let mag = fx.hypot(fz);
        if mag == 0.0 {
            return [0.0; 2];
        }
        let speed = (mag / FLOW_FULL).min(1.0);
        [fx / mag * speed, fz / mag * speed]
    };
    // a water vertex's depth in metres (section 8): the water straight down from the corner's
    // column, averaged over the four columns that meet at the corner. Each column is counted
    // once, since four faces share it.
    let depths: std::cell::RefCell<HashMap<IVec3, u32>> = Default::default();
    let depth_at = |gx: i32, y: i32, gz: i32| -> f32 {
        let mut sum = 0;
        for x in [gx - 1, gx] {
            for z in [gz - 1, gz] {
                let c = IVec3::new(x, y, z);
                let known = depths.borrow().get(&c).copied();
                sum += match known {
                    Some(n) => n,
                    None => {
                        let n = (0..MAX_DEPTH).take_while(|&k| liquid(get(c - IVec3::Y * k))).count() as u32;
                        depths.borrow_mut().insert(c, n);
                        n
                    }
                };
            }
        }
        sum as f32 / 4.0 * s
    };
    // faces waiting to be merged, by their face, slice and place across it
    let mut patches = Patches::default();
    for (p, id) in cells {
        // (air, and ids the palette does not define, have no flags)
        let f = flags.get(id as usize).copied().unwrap_or(0);
        if f & DEF == 0 {
            continue;
        }
        if f & FLAME != 0 {
            flames.push(p);
            continue;
        }
        let t = tiles[id as usize];
        // the cell's mood (low byte) and light (high byte). The mood is the cell's own; the light
        // is **the cell in front of each face**, worked out in the face loop below: light stops at
        // a block that blocks it, so a wall's own cell is dark and a face lit from its own cell
        // would draw black in a lamplit room (docs/design/light.md 2.7).
        let lm = mood(p);
        let own_light = (lm >> 8) as u8;
        let water = f & LIQUID != 0;
        let above_water = water && liquid(get(p + IVec3::Y));
        // the flow is read only when a face of this cell is drawn: a cell inside a lake draws none,
        // and the planet's lookup is not free (`flow_hint`)
        let mut cell_flow: Option<[f32; 2]> = None;
        // a connecting block's shape is built from its four horizontal neighbours, read once here
        let shape = match connects.get(id as usize).copied().flatten() {
            Some(kind) => {
                let around = [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X].map(|d| nbs.get(get(p + d) as usize).copied().flatten());
                Some(vox_core::shape::connect(kind, around))
            }
            None => shapes.get(id as usize).and_then(Option::as_ref),
        };
        for (fi, (dir, udir, vdir)) in FACES.into_iter().enumerate() {
            let n = p + dir;
            // hidden behind a solid block that covers the side facing this one (the opposite face
            // of `FACES` is `fi ^ 1`, and `Side::ALL` is in the same order), or glass next to the
            // same glass. A shaped block's own faces are checked box by box, below.
            // water against water (docs/design/water.md section 8): no top under water, no bottom
            // on water, and a side only from an open cell toward a full neighbour (one with water
            // above), drawn up from this cell's surface to that neighbour's top
            let hidden = match get(n) {
                0 => false,
                nb if water && liquid(nb) => dir.y != 0 || above_water || !liquid(get(n + IVec3::Y)),
                nb if !clear(nb) => covers(nb, vox_core::shape::Side::ALL[fi ^ 1]),
                nb => nb == id,
            };
            if hidden && shape.is_none() {
                continue;
            }
            // the light of the air this face looks into; a face buried against another block (a
            // shaped block's own side) keeps the cell's own light
            let light = if get(n) == 0 { (mood(n) >> 8) as u8 } else { own_light };
            // a side that stands against a full neighbour of water: its foot rises to the corner's surface
            let strip = water && dir.y == 0 && liquid(get(n));
            let tile = match dir {
                IVec3::Y => t.top,
                IVec3::NEG_Y => t.bottom,
                _ => match t.covered {
                    Some(c) if solid_at(p + IVec3::Y) => c,
                    _ => t.side,
                },
            };
            let Some(r) = tile else { continue };
            let nrm = dir.as_vec3();
            // corner shading: the blocks in front of the face around each corner
            let mut ao = [0.0f32; 4];
            for (k, (cu, cv)) in CORNERS.into_iter().enumerate() {
                let side1 = n + (udir * cu).round().as_ivec3();
                let side2 = n + (vdir * cv).round().as_ivec3();
                let diag = n + (udir * cu + vdir * cv).round().as_ivec3();
                let (a, b, c) = (solid_at(side1), solid_at(side2), solid_at(diag));
                let occ = if a && b { 3 } else { a as u8 + b as u8 + c as u8 };
                ao[k] = [1.0, 0.82, 0.68, 0.55][occ as usize];
            }
            let plain = f & (LIQUID | GLASS) == 0;
            // an opaque face's mood: the caller's, and whether a top face is open to the sky
            // (glass and water have none)
            let mut md = if !plain {
                0
            } else {
                let open = dir == IVec3::Y && roofs && sky(p);
                ((lm as u8) & 0b111_1011) | if open { 0b100 } else { 0 }
            };
            // only a top is wet (the shader darkens tops alone): a side keeps no wet level, so
            // sides of wet and dry blocks still merge
            if dir != IVec3::Y {
                md &= !0b11_0000;
            }
            let out = if f & LIQUID != 0 {
                &mut m.water
            } else if f & GLASS != 0 {
                &mut m.glass
            } else {
                &mut m.opaque
            };
            if let Some(shape) = shape {
                // a shaped block's faces never merge (they are few): each box gives its face toward
                // `dir`, unless the face lies on this cell's edge and the neighbour covers that side.
                // The corner shading is the full face's, from the cell in front (`ao`).
                let origin = Vec3::from_array(std::array::from_fn(|a| if udir[a] < 0.0 || vdir[a] < 0.0 { 1.0 } else { 0.0 }));
                let positive = dir.element_sum() > 0;
                for b in shape.boxes() {
                    let lo = Vec3::from_array(b.min().map(|v| f32::from(v) / 16.0));
                    let hi = Vec3::from_array(b.max().map(|v| f32::from(v) / 16.0));
                    let on_edge = if positive { nrm.dot(hi) == 1.0 } else { nrm.dot(lo) == 0.0 };
                    if on_edge && hidden {
                        continue;
                    }
                    let local = CORNERS.map(|c| box_corner(lo, hi, dir, udir, vdir, c));
                    // each corner's place across the face, in sixteenths from the origin corner
                    let place = local.map(|c| {
                        let d = c - origin;
                        [(d.dot(udir) * 16.0).round().clamp(0.0, 16.0) as u8, (d.dot(vdir) * 16.0).round().clamp(0.0, 16.0) as u8]
                    });
                    let corners = local.map(|c| (p.as_vec3() + c) * s);
                    quad(out, corners, (dir, udir, vdir), r, Place::Cells(place), ao, (md, light));
                }
                continue;
            }
            if merge && plain && ao.iter().all(|a| *a == ao[0]) {
                // a candidate for merging: by its slice, and where it is across the face
                let (u, v) = (p.as_vec3().dot(udir).round() as i32, p.as_vec3().dot(vdir).round() as i32);
                patches.set(fi, p.as_vec3().dot(nrm).round() as i32, u, v, (r, ao[0], md, light));
                continue;
            }
            let top = (p.y as f32 + 1.0) * s;
            let centre = (p.as_vec3() + Vec3::splat(0.5) + nrm * 0.5) * s;
            let corners = CORNERS.map(|(cu, cv)| {
                let mut c = centre + (udir * cu + vdir * cv) * (s * 0.5);
                if water {
                    // an open top, and a side against air, stop at the corner's mean surface; a
                    // full cell keeps its top at the block's top
                    let cb = c / s;
                    let grid = || (cb.x.round() as i32, cb.z.round() as i32);
                    if (c.y - top).abs() < 1e-4 && !above_water && !strip {
                        let (gx, gz) = grid();
                        c.y = water_corner(&get, levels, p.y, gx, gz) * s;
                    }
                    if strip && (c.y - p.y as f32 * s).abs() < 1e-4 {
                        let (gx, gz) = grid();
                        c.y = water_corner(&get, levels, p.y, gx, gz) * s;
                    }
                }
                c
            });
            let at = out.col.len();
            quad(out, corners, (dir, udir, vdir), r, Place::Blocks([1, 1]), ao, (md, light));
            if water {
                // the water's colour (section 8): the depth in metres at each corner, the cell's flow,
                // and the bits (1 open top, 2 side, 4 falling, 8 foot), the same on the whole face.
                // A bottom face is neither a top nor a side, so it has no bits and no flow scroll.
                // (a ring's water has no foot and no fall: those need the neighbours it does not scan)
                let bits: u8 = match dir {
                    IVec3::Y => {
                        let foot = water_scan && [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z].into_iter().any(|d| liquid(get(p + d + IVec3::Y)));
                        1 | if foot { 8 } else { 0 }
                    }
                    IVec3::NEG_Y => 0,
                    _ => 2 | if water_scan && get(n) == 0 && liquid(get(p + IVec3::Y)) { 4 } else { 0 },
                };
                let fl = *cell_flow.get_or_insert_with(|| flow_of(p, id));
                for (k, c) in corners.iter().enumerate() {
                    let cb = *c / s;
                    let depth = if water_scan { depth_at(cb.x.round() as i32, p.y, cb.z.round() as i32) } else { RING_DEPTH };
                    out.col[at + k] = [depth, fl[0], fl[1], f32::from(bits)];
                }
            }
        }
    }
    // merge: the greedy way, row by row, each face as wide and then as tall as it can go. The
    // faces are walked by face, then slice, then row (v) and column (u): the order the greedy
    // way needs, the same on every run.
    let mut order = std::mem::take(&mut patches.order);
    order.sort_unstable_by_key(|&(fi, slice, u, v)| (fi, slice, v, u));
    for (fi, slice, u0, v0) in order {
        let Some((r, shade, md, light)) = patches.get(fi, slice, u0, v0) else { continue };
        let (dir, udir, vdir) = FACES[fi];
        let nrm = dir.as_vec3();
        // faces merge only when slot, atlas rectangle, shade, mood (char, sky, snow, wet) and the
        // light's merge key (`light_key`) all match: the rectangle decides the UVs of the standard
        // mesh (the avatar's `into_mesh`, and glass), which stay on the atlas until P4.7, so a slot
        // alone would join faces that draw differently
        let same = |u: i32, v: i32| {
            patches.get(fi, slice, u, v).is_some_and(|(r2, s2, m2, l2)| r2 == r && s2 == shade && m2 == md && light_key(l2) == light_key(light))
        };
        let mut w = 1;
        while w < 32 && same(u0 + w, v0) {
            w += 1;
        }
        let mut h = 1;
        'grow: while h < 32 {
            for du in 0..w {
                if !same(u0 + du, v0 + h) {
                    break 'grow;
                }
            }
            h += 1;
        }
        for dv in 0..h {
            for du in 0..w {
                patches.remove(fi, slice, u0 + du, v0 + dv);
            }
        }
        // the block at (u, v) in this slice, and a corner of it
        let block = |u: i32, v: i32| nrm * slice as f32 + udir * u as f32 + vdir * v as f32;
        let corner = |b: Vec3, cu: f32, cv: f32| (b + Vec3::splat(0.5) + nrm * 0.5 + (udir * cu + vdir * cv) * 0.5) * s;
        let (u1, v1) = (u0 + w - 1, v0 + h - 1);
        let corners = [
            corner(block(u0, v0), -1.0, -1.0),
            corner(block(u1, v0), 1.0, -1.0),
            corner(block(u1, v1), 1.0, 1.0),
            corner(block(u0, v1), -1.0, 1.0),
        ];
        quad(&mut m.opaque, corners, (dir, udir, vdir), r, Place::Blocks([w as u8, h as u8]), [shade; 4], (md, light));
    }
    flame_patches(&mut m.flame, &flames, s);
    m
}

/// The corner of a box's face in cell units (0 to 1 on each axis) for `(cu, cv)` in [`CORNERS`]:
/// along the normal it is the face's plane, across it the box's low or high end.
fn box_corner(lo: Vec3, hi: Vec3, dir: IVec3, udir: Vec3, vdir: Vec3, (cu, cv): (f32, f32)) -> Vec3 {
    let w = udir * cu + vdir * cv;
    Vec3::from_array(std::array::from_fn(|a| {
        if dir[a] > 0 {
            hi[a]
        } else if dir[a] < 0 || w[a] < 0.0 {
            lo[a]
        } else {
            hi[a]
        }
    }))
}

/// A face's corners, as (u, v) signs: they go round the face in this order.
const CORNERS: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

/// Where a face's four vertices sit across it, for the packed mesh (see [`MeshData::local`]).
#[derive(Clone, Copy)]
enum Place {
    /// a face `size` blocks across along u and v, from its low corner (a merged face spans several)
    Blocks([u8; 2]),
    /// a shaped block's face: each corner's place in sixteenths of a block, from the origin corner
    /// of the face's texture (a whole block's corner, so every vertex agrees on it)
    Cells([[u8; 2]; 4]),
}

/// One face (`place` across along u and v) into `out`: its corners in [`CORNERS`] order,
/// counter-clockwise seen from outside, split along the brighter diagonal.
fn quad(out: &mut MeshData, corners: [Vec3; 4], (dir, udir, vdir): (IVec3, Vec3, Vec3), r: Tile, place: Place, ao: [f32; 4], (mood, light): (u8, u8)) {
    let nrm = dir.as_vec3();
    let base = out.pos.len() as u32;
    let w = if nrm.cross(udir).dot(vdir) >= 0.0 { 1.0 } else { -1.0 };
    for (k, (cu, cv)) in CORNERS.into_iter().enumerate() {
        out.pos.push(corners[k].to_array());
        out.nrm.push(nrm.to_array());
        out.tan.push([udir.x, udir.y, udir.z, w]);
        out.uv.push([if cu < 0.0 { r.rect[0] } else { r.rect[2] }, if cv < 0.0 { r.rect[1] } else { r.rect[3] }]);
        out.col.push([ao[k], ao[k], ao[k], 1.0]);
        let local = match place {
            Place::Blocks(size) => [if cu < 0.0 { 0 } else { size[0] }, if cv < 0.0 { 0 } else { size[1] }],
            Place::Cells(c) => c[k],
        };
        out.local.push(local);
        out.sub.push(matches!(place, Place::Cells(_)));
        out.slot.push(r.slot);
        out.mood.push(mood);
        out.light.push(light);
    }
    // split the square along the brighter diagonal, so the shading doesn't zigzag
    if ao[0] + ao[2] >= ao[1] + ao[3] {
        out.idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    } else {
        out.idx.extend_from_slice(&[base + 1, base + 2, base + 3, base + 1, base + 3, base]);
    }
    // counter-clockwise seen from outside
    let (a, b, c) = (corners[0], corners[1], corners[2]);
    if (b - a).cross(c - a).dot(nrm) < 0.0 {
        let l = out.idx.len();
        out.idx[l - 6..].chunks_mut(3).for_each(|t| t.swap(1, 2));
    }
}

/// Faces are merged within a patch of this many blocks a side: a merged face spans at most 32.
const PATCH: i32 = 32;

/// Bits of [`flags`]: the palette defines the block (air, and ids it does not, do not), it is
/// see-through (glass, water or flame), liquid, glass, flame.
const DEF: u8 = 1;
const CLEAR: u8 = 2;
const LIQUID: u8 = 4;
const GLASS: u8 = 8;
const FLAME: u8 = 16;

/// The bits above for every id, read once per palette (see [`MeshTables`]): index `id` is
/// `pal.def(id)`, index 0 is air.
fn flags(pal: &Palette) -> Vec<u8> {
    let mut out = vec![0];
    for d in &pal.defs {
        let mut f = DEF;
        if d.glass || d.liquid || d.flame {
            f |= CLEAR;
        }
        if d.liquid {
            f |= LIQUID;
        }
        if d.glass {
            f |= GLASS;
        }
        if d.flame {
            f |= FLAME;
        }
        out.push(f);
    }
    out
}

/// A block's water level (docs/design/water.md section 3): 1 to 8 for a flowing id, 8 for the
/// source `water` (no `level`), and 0 for anything that is not a liquid. The client's table
/// (`WorldClient::water_level`) reads the same.
pub fn water_level(def: &BlockDef) -> u8 {
    if def.liquid { def.level.unwrap_or(8) } else { 0 }
}

/// How many blocks of water a water vertex's depth counts straight down: 16, so 4 m at most.
pub(crate) const MAX_DEPTH: i32 = 16;

/// How many blocks above a top face its shelter test looks (`mesh_cells`' sky test): 24, 6 m.
pub(crate) const SHELTER_UP: i32 = 24;

/// The depth a ring's water vertex carries (docs/design/water.md section 8): the deepest a scan
/// counts, 4 m. A ring has no neighbours to scan, so its water is flat and deep.
pub(crate) const RING_DEPTH: f32 = MAX_DEPTH as f32 * vox_core::BLOCK_M;

/// A level difference (in eighths) at which a flowing cell runs at full speed. A starting point,
/// tuned by eye (docs/design/water.md section 8).
const FLOW_FULL: f32 = 16.0;

/// The height of a water cell's surface, in blocks above its foot, at level `level`: `0.88 * n / 8`,
/// so a source (level 8) dips 0.12 as lakes always have, and a one-eighth film is shallow.
fn water_surface(level: u8) -> f32 {
    0.88 * f32::from(level) / 8.0
}

/// The height, in blocks, of an open water top at grid point (`gx`, `gz`) in row `y`: the mean
/// surface of the open water cells around that point (the four cells that share it), so a slope
/// is a ramp and two cells that meet at a point share its height (docs/design/water.md section 8).
/// Cells with water above them are full and left out. `levels` is [`MeshTables::levels`].
fn water_corner(get: &impl Fn(IVec3) -> u16, levels: &[u8], y: i32, gx: i32, gz: i32) -> f32 {
    let level = |p: IVec3| levels.get(get(p) as usize).copied().unwrap_or(0);
    let (mut sum, mut n) = (0.0, 0u32);
    for x in [gx - 1, gx] {
        for z in [gz - 1, gz] {
            let p = IVec3::new(x, y, z);
            let lv = level(p);
            if lv > 0 && level(p + IVec3::Y) == 0 {
                sum += y as f32 + water_surface(lv);
                n += 1;
            }
        }
    }
    // the caller's cell is one of the four and open, so n is at least 1; this only guards the division
    if n == 0 { y as f32 + 1.0 } else { sum / n as f32 }
}

/// What [`mesh_cells`] reads from a palette, its atlas and its material index: each id's flags
/// and tiles, and the block size. Building them looks up names for every block definition, so a
/// caller that meshes many chunks builds them once (the app's [`Blocks`] holds them) and calls
/// [`mesh_cells_with_tables`].
pub struct MeshTables {
    size: f32,
    /// the bits of [`flags`], by id
    flags: Vec<u8>,
    /// the [`tiles`], by id
    tiles: Vec<Tiles>,
    /// each id's shape ([`Palette::shape`]); None is a full cube, and air has none
    shapes: Vec<Option<vox_core::shape::Shape>>,
    /// each id's connecting kind ([`Palette::connect`]); a connecting block's shape is built from
    /// its neighbours in the mesher, not read from `shapes`
    connects: Vec<Option<vox_core::shape::Connect>>,
    /// each id as a neighbour of a connecting block ([`Palette::neighbour`])
    nbs: Vec<Option<vox_core::shape::Neighbour>>,
    /// each id's water level ([`water_level`]): 0 for not water, 1 to 8 for water
    levels: Vec<u8>,
    /// each id that flows (a liquid with a `level`); the source `water` does not
    flowing: Vec<bool>,
    /// whether a water cell reads its neighbours for its depth, flow and foot bit (section 8).
    /// False for ring meshes: they have no neighbours to scan, and their cells are scaled.
    water_scan: bool,
}

impl MeshTables {
    pub fn new(pal: &Palette, rects: &HashMap<String, [f32; 4]>, materials: &MaterialIndex) -> MeshTables {
        let shapes = std::iter::once(None).chain((1..=pal.defs.len()).map(|id| pal.shape(id as u16).cloned())).collect();
        let connects = std::iter::once(None).chain((1..=pal.defs.len()).map(|id| pal.connect(id as u16))).collect();
        let nbs = std::iter::once(None).chain((1..=pal.defs.len()).map(|id| pal.neighbour(id as u16))).collect();
        let levels = std::iter::once(0).chain(pal.defs.iter().map(water_level)).collect();
        let flowing = std::iter::once(false).chain(pal.defs.iter().map(|d| d.liquid && d.level.is_some())).collect();
        MeshTables { size: pal.size, flags: flags(pal), tiles: tiles(pal, rects, materials), shapes, connects, nbs, levels, flowing, water_scan: true }
    }

    /// Whether a block of `id` hides every face of each neighbour that touches it and draws no face
    /// against a neighbour that does the same: a defined, opaque full cube (no glass, water or flame,
    /// no shape, not a connecting block). A chunk of such blocks with such blocks all round it has no
    /// face at all, so it need not be meshed. Ids the palette does not define say false (careful).
    pub fn seals(&self, id: u16) -> bool {
        let i = id as usize;
        let f = self.flags.get(i).copied().unwrap_or(0);
        f & DEF != 0 && f & CLEAR == 0 && self.shapes.get(i).is_some_and(Option::is_none) && self.connects.get(i).is_some_and(Option::is_none)
    }

    /// The tables for a far ring's palette (see [`MeshTables::water_scan`]): the same as
    /// [`MeshTables::new`], with its water flat and deep ([`RING_DEPTH`], no flow, no foot).
    pub fn for_rings(pal: &Palette, rects: &HashMap<String, [f32; 4]>, materials: &MaterialIndex) -> MeshTables {
        MeshTables { water_scan: false, ..MeshTables::new(pal, rects, materials) }
    }
}

/// One face's tile: its material slot (its row in the material index, which the packed mesh draws) and its rectangle
/// in the atlas. The rectangle stays because the glass, water and flame meshes are still drawn
/// with the atlas (their UVs are its corners).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Tile {
    slot: u32,
    rect: [f32; 4],
}

/// The [`Tile`]s of one block (see [`tiles`]).
#[derive(Clone, Copy, Default)]
struct Tiles {
    /// `None` where the atlas has no such tile (the face is not drawn)
    top: Option<Tile>,
    bottom: Option<Tile>,
    side: Option<Tile>,
    /// the sides under a solid block (`side_covered`); `None` when the block has none
    covered: Option<Option<Tile>>,
}

/// The [`Tiles`] of every id, in the same index as [`flags`]: air's are empty. A face takes the
/// slot of its face name when that name is a material in the index (grass: a grass top, dirt
/// sides); otherwise the block's `material` slot; otherwise slot 0. A face is drawn when the
/// atlas has its tile or its name is a material; a material with no atlas tile has a zero rect.
/// The glass, water and flame meshes read the rect (they are drawn from the atlas). The solid
/// meshes are packed for [`BlockMaterial`] and read only the slot, so a material's zero rect never
/// reaches them. `setup` builds the atlas from the face names that are not materials, so glass,
/// water and fire, which keep their tiles, never meet a zero rect; a hand-built `rects` could.
fn tiles(pal: &Palette, rects: &HashMap<String, [f32; 4]>, materials: &MaterialIndex) -> Vec<Tiles> {
    let mut out = vec![Tiles::default()];
    for d in &pal.defs {
        let block_slot = d.material.as_deref().and_then(|m| materials.slot(m)).unwrap_or(0);
        let tile = |t: &str| {
            let named = materials.slot(t);
            let slot = named.unwrap_or(block_slot);
            match (rects.get(t), named) {
                (Some(&rect), _) => Some(Tile { slot, rect }),
                (None, Some(_)) => Some(Tile { slot, rect: [0.0; 4] }),
                (None, None) => None,
            }
        };
        out.push(Tiles {
            top: tile(d.top.as_str()),
            bottom: tile(d.bottom()),
            side: tile(d.side()),
            covered: d.side_covered.as_deref().map(tile),
        });
    }
    out
}

/// The faces waiting to be merged: per (face, slice, patch of u and v) a dense grid of (tile,
/// shade, mood), `None` where there is no face. Patches exist only where faces do, so an
/// unbounded level (`mesh_level`) costs what its faces cost.
#[derive(Default)]
struct Patches {
    /// (face, slice, u / 32, v / 32) -> the patch's place in `grids`
    at: HashMap<PatchKey, usize>,
    grids: Vec<Box<[Option<Face>]>>,
    /// each face's (face, slice, u, v), once
    order: Vec<(usize, i32, i32, i32)>,
    /// each cell that was set, once, as (grid, cell): what `Drop` clears
    touched: Vec<(usize, usize)>,
}

type PatchKey = (usize, i32, i32, i32);
/// A face waiting to be merged: its tile, its shade, its mood and its cell's light.
type Face = (Tile, f32, u8, u8);

impl Patches {
    /// The key of the patch holding (u, v), and the cell within it.
    fn place(fi: usize, slice: i32, u: i32, v: i32) -> (PatchKey, usize) {
        let key = (fi, slice, u.div_euclid(PATCH), v.div_euclid(PATCH));
        (key, (v.rem_euclid(PATCH) * PATCH + u.rem_euclid(PATCH)) as usize)
    }
    fn set(&mut self, fi: usize, slice: i32, u: i32, v: i32, face: Face) {
        let Patches { at, grids, order, touched } = self;
        let (key, cell) = Self::place(fi, slice, u, v);
        let g = *at.entry(key).or_insert_with(|| {
            grids.push(new_grid());
            grids.len() - 1
        });
        if grids[g][cell].is_none() {
            order.push((fi, slice, u, v));
            touched.push((g, cell));
        }
        grids[g][cell] = Some(face);
    }
    fn get(&self, fi: usize, slice: i32, u: i32, v: i32) -> Option<Face> {
        let (key, cell) = Self::place(fi, slice, u, v);
        self.grids[*self.at.get(&key)?][cell]
    }
    fn remove(&mut self, fi: usize, slice: i32, u: i32, v: i32) {
        let (key, cell) = Self::place(fi, slice, u, v);
        if let Some(&g) = self.at.get(&key) {
            self.grids[g][cell] = None;
        }
    }
}

/// How many empty grids a thread keeps for its next mesh (64 is 1.5 MB). A mesh of a dense chunk
/// needs a grid for most of its faces' slices, so reusing them saves a 24 KB allocation and fill
/// for each.
const SPARE_GRIDS: usize = 64;

thread_local! {
    /// Empty patch grids (every cell `None`) left by finished meshes; see [`Patches`]'s `Drop`.
    static SPARE: std::cell::RefCell<Vec<Box<[Option<Face>]>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// An empty patch grid: a spare one if this thread has any, else a new one.
fn new_grid() -> Box<[Option<Face>]> {
    SPARE
        .try_with(|s| s.borrow_mut().pop())
        .ok()
        .flatten()
        .unwrap_or_else(|| vec![None; (PATCH * PATCH) as usize].into_boxed_slice())
}

impl Drop for Patches {
    /// Clears the cells that were set (only those, so a grid costs what its faces cost) and keeps
    /// the grids for the next mesh. Every grid goes back empty, mesh finished or not.
    fn drop(&mut self) {
        for &(g, cell) in &self.touched {
            self.grids[g][cell] = None;
        }
        let grids = std::mem::take(&mut self.grids);
        // (`try_with`: a thread that is exiting may have lost its pool; then the grids just go)
        let _ = SPARE.try_with(|s| {
            let mut s = s.borrow_mut();
            for g in grids {
                if s.len() < SPARE_GRIDS {
                    s.push(g);
                }
            }
        });
    }
}

// ------------------------------------------------------------------------------------------
// In the app
// ------------------------------------------------------------------------------------------

/// The blocks, their atlas and materials: built at start from the base set, and again by
/// [`Blocks::rebuild`] for a world that requires packs, before its first chunk is meshed.
#[derive(Resource)]
pub struct Blocks {
    pub palette: Option<Palette>,
    pub rects: HashMap<String, [f32; 4]>,
    /// the material index (`data/materials.json`; empty when it is missing), which names each
    /// block's slot
    pub materials: MaterialIndex,
    /// the material arrays every rebuild draws with (built once at start from the index)
    pub arrays: Arrays,
    /// the [`MeshTables`] of `palette`, `rects` and `materials`, built with them (`rebuild`
    /// rebuilds them)
    pub tables: Option<std::sync::Arc<MeshTables>>,
    pub solid: Handle<StandardMaterial>,
    pub glass: Handle<StandardMaterial>,
    /// the world's blocks: the same textures with parallax (crevices that look deep)
    pub world_solid: Handle<BlockMaterial>,
    pub water: Handle<WaterMaterial>,
    pub flame: Handle<FlameMaterial>,
    pub status: String,
    /// where `palette`'s tiles come from, for the far field's colours (`block_colours_from`)
    pub sources: TileSources,
    /// counts the rebuilds, so a cache of what was read from the tiles knows to refill
    pub generation: u32,
}

/// The handles one set of blocks draws with.
struct Drawing {
    solid: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    world_solid: Handle<BlockMaterial>,
    water: Handle<WaterMaterial>,
}

/// The material arrays the world's blocks draw with (`BlockExt`), made once at start.
#[derive(Clone, Default)]
pub struct Arrays {
    pub colour: Handle<Image>,
    pub normal: Handle<Image>,
    pub data: Handle<Image>,
    pub table: Handle<Image>,
}

/// The GPU images of an atlas, and the materials that use them and the material arrays.
fn draw_with(
    pal: &Palette,
    a: Atlas,
    arrays: &Arrays,
    images: &mut Assets<Image>,
    mats: &mut Assets<StandardMaterial>,
    block_mats: &mut Assets<BlockMaterial>,
    water_mats: &mut Assets<WaterMaterial>,
) -> (Drawing, HashMap<String, [f32; 4]>) {
    let (w, h) = (a.width, a.height);
    let colour = images.add(image(a.colour, w, h, TextureFormat::Rgba8UnormSrgb));
    let normal = images.add(image(a.normal, w, h, TextureFormat::Rgba8Unorm));
    let rough = images.add(image(a.rough, w, h, TextureFormat::Rgba8Unorm));
    let glow = images.add(image(a.glow, w, h, TextureFormat::Rgba8UnormSrgb));
    let glow_k = pal.defs.iter().map(|d| d.glow).fold(0.0, f32::max).max(1.0);
    let solid = mats.add(StandardMaterial {
        base_color_texture: Some(colour.clone()),
        normal_map_texture: Some(normal.clone()),
        metallic_roughness_texture: Some(rough.clone()),
        perceptual_roughness: 1.0,
        metallic: 1.0,
        emissive_texture: Some(glow),
        emissive: LinearRgba::rgb(glow_k, glow_k, glow_k),
        ..default()
    });
    // no textures in the standard material: the arrays (`BlockExt`) carry them, and a texture
    // here would be sampled with the world UVs by Bevy's own path. block.wesl's arrays path takes
    // each block's glow from the table (texel (1, slot), alpha) and ignores the emissive below,
    // which is only the palette's largest glow.
    let world_solid = block_mats.add(BlockMaterial {
        base: StandardMaterial {
            perceptual_roughness: 1.0,
            metallic: 1.0,
            emissive: LinearRgba::rgb(glow_k, glow_k, glow_k),
            ..default()
        },
        extension: BlockExt {
            // crevices up to 7% of a block deep, 12 steps
            params: Vec4::new(0.09, 14.0, TILE as f32, 0.0),
            // none until a world asks for it (`outdoors::relief_to_blocks`)
            relief: Vec4::new(0.0, pal.size, f32::INFINITY, 0.0),
            relief_at: UVec4::ZERO,
            water: Vec4::ZERO,
            snow: Vec4::ZERO,
            colour_array: arrays.colour.clone(),
            normal_array: arrays.normal.clone(),
            data_array: arrays.data.clone(),
            table: arrays.table.clone(),
        },
    });
    let (shallow, deep) = water_colours(WATER_TINT);
    let water = water_mats.add(WaterMaterial {
        base: StandardMaterial {
            // the water tile is not read: the shader's colours (`WaterExt`) replace it
            base_color_texture: None,
            base_color: Color::srgba(WATER_TINT[0], WATER_TINT[1], WATER_TINT[2], 1.0),
            perceptual_roughness: 0.04,
            reflectance: 0.5,
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            ..default()
        },
        extension: WaterExt {
            waves: Vec4::new(1.0, 1.0, 0.0, 0.0),
            swell: Vec4::new(0.0, 1.0, 0.0, pal.size),
            swell_fade: Vec2::ZERO,
            shallow,
            deep,
            // `outdoors::update` sets the app's own level each frame; this is the default's
            numbers: water_numbers(WATER_OPACITY, crate::detail::Detail::default().water),
        },
    });
    let glass = mats.add(StandardMaterial {
        base_color_texture: Some(colour),
        normal_map_texture: Some(normal),
        metallic_roughness_texture: Some(rough),
        perceptual_roughness: 1.0,
        metallic: 1.0,
        alpha_mode: AlphaMode::Blend,
        reflectance: 0.6,
        ..default()
    });
    (Drawing { solid, glass, world_solid, water }, a.rects)
}

impl Blocks {
    /// Replaces the palette, atlas, images, materials and mesh tables with those of a world's
    /// merged blocks (`vox_core::pack::merge`) and its pack tile folders. Call it when `Packs`
    /// has been handled and before the world's first chunk is meshed (docs/design/content-packs.md,
    /// g); chunks meshed earlier hold the old atlas's rectangles. Pass the merged blocks of the
    /// base alone to go back to the base set when you leave a world with packs. On an error
    /// nothing changes. The caller then gives the client the names: `WorldClient::use_merged_names`
    /// with [`Blocks::palette`].
    pub fn rebuild(
        &mut self,
        merged: &vox_core::pack::Merged,
        sources: TileSources,
        images: &mut Assets<Image>,
        mats: &mut Assets<StandardMaterial>,
        block_mats: &mut Assets<BlockMaterial>,
        water_mats: &mut Assets<WaterMaterial>,
    ) -> Result<(), String> {
        let Built { palette, atlas } = build_world(merged, &sources, &self.materials)?;
        let (d, rects) = draw_with(&palette, atlas, &self.arrays, images, mats, block_mats, water_mats);
        self.tables = Some(std::sync::Arc::new(MeshTables::new(&palette, &rects, &self.materials)));
        self.status = format!("{} blocks", merged.names.iter().filter(|n| !n.is_empty()).count());
        self.palette = Some(palette);
        self.rects = rects;
        (self.solid, self.glass, self.world_solid, self.water) = (d.solid, d.glass, d.world_solid, d.water);
        self.sources = sources;
        self.generation = self.generation.wrapping_add(1);
        Ok(())
    }
}

/// The asset stores a rebuild of [`Blocks`] fills (`WorldClient`'s load of a world's packs).
#[derive(bevy::ecs::system::SystemParam)]
pub struct BlockAssets<'w> {
    pub images: ResMut<'w, Assets<Image>>,
    pub mats: ResMut<'w, Assets<StandardMaterial>>,
    pub block_mats: ResMut<'w, Assets<BlockMaterial>>,
    pub water_mats: ResMut<'w, Assets<WaterMaterial>>,
}

/// A level standing in as the set.
#[derive(Component)]
pub struct LevelRoot(pub String);

pub fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut block_mats: ResMut<Assets<BlockMaterial>>,
    mut water_mats: ResMut<Assets<WaterMaterial>>,
    mut flame_mats: ResMut<Assets<FlameMaterial>>,
) {
    let base = crate::files::base();
    let sources = TileSources::base_only();
    // the material index, read first: a face may name a material instead of an atlas tile
    // (block-catalogue.md P4), and such a face needs no tile PNG
    let index = read_index(&base);
    // the material arrays from the fallback PNGs (P2). Without the index or a PNG: one dummy
    // layer, and a note says why. They stay for every rebuild: a world's packs add atlas tiles.
    let built = crate::materials::build_fallback_arrays(&index, &base.join("assets/blocks/materials")).unwrap_or_else(|e| {
        crate::note!("[blocks] {e}");
        crate::materials::dummy_arrays()
    });
    let arrays = Arrays {
        colour: images.add(built.colour),
        normal: images.add(built.normal),
        data: images.add(built.data),
        table: images.add(built.table),
    };
    let made = load_palette_atlas(&base, &index);
    let (palette, rects, solid, glass, world_solid, water, status, materials) = match made {
        Ok((pal, a)) => {
            let (d, rects) = draw_with(&pal, a, &arrays, &mut images, &mut mats, &mut block_mats, &mut water_mats);
            let n = pal.defs.len();
            (Some(pal), rects, d.solid, d.glass, d.world_solid, d.water, format!("{n} blocks"), index)
        }
        Err(e) => {
            crate::note!("[blocks] {e}");
            (
                None,
                HashMap::new(),
                Handle::default(),
                Handle::default(),
                Handle::default(),
                Handle::default(),
                format!("Blocks unavailable: {e}"),
                MaterialIndex::empty(),
            )
        }
    };
    let flame = flame_mats.add(FlameMaterial { params: Vec4::new(3.2, 0.0, 0.0, 0.0) });
    let tables = palette.as_ref().map(|p| std::sync::Arc::new(MeshTables::new(p, &rects, &materials)));
    commands.insert_resource(Blocks { palette, rects, materials, arrays, tables, solid, glass, world_solid, water, flame, status, sources, generation: 0 });
}

// ------------------------------------------------------------------------------------------
// Shaders for the world's blocks and water
// ------------------------------------------------------------------------------------------

/// Block faces with parallax occlusion mapping: the texture is shifted along the view by its
/// height map, so mortar, cracks and planks' gaps look sunken (`shaders/block.wesl`).
pub type BlockMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, BlockExt>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct BlockExt {
    /// depth (fraction of a block face), steps; z the tile size (not read by the shader); w 1 when
    /// the cells carry light (`ATTRIBUTE_BLOCK_LIGHT`), 0 (the default) for the look without it. The
    /// avatar keeps 0: it passes no light, so zero light must not darken its blocks.
    #[uniform(100)]
    pub params: Vec4,
    /// ground relief (`vox_core::relief`): x the deepest dip in blocks (0: none in this world),
    /// y the block size in metres; z the editor's layer slice in metres, faces above it cut away
    /// (`f32::INFINITY` when off, the default; set by `editor::slice::apply_slice`); w the daylight,
    /// 0 (night) to 1 (day), from the sky (`outdoors::relief_to_blocks`). The slice and the daylight
    /// ride here because WebGPU allows 12 uniform buffers a stage and the material uses them all.
    #[uniform(104)]
    pub relief: Vec4,
    /// ground relief: the world's seed, its origin on the map (x, z blocks, as two's-complement
    /// bits) and the function's version
    #[uniform(105)]
    pub relief_at: UVec4,
    /// water on the ground where you are: how full the dips are, how wet the ground is, 1 when
    /// frozen, the rain falling (mm/h)
    #[uniform(106)]
    pub water: Vec4,
    /// x: snow cover where you are, 0 (bare) to 1; y: the cloud shadows (0 off; whole part the cover
    /// in 250ths, fraction the storm); z, w: the clouds' drift (km). Set by `outdoors::relief_to_blocks`
    #[uniform(107)]
    pub snow: Vec4,
    /// the material arrays (P2, `materials::build_fallback_arrays`): one layer per base material,
    /// colour (sRGB), normal (RG) and data (R height, G roughness, B glow). One sampler (109) serves
    /// the normal and data arrays too: WebGPU allows 16 samplers a stage.
    #[texture(108, dimension = "2d_array")]
    #[sampler(109)]
    pub colour_array: Handle<Image>,
    #[texture(110, dimension = "2d_array")]
    pub normal_array: Handle<Image>,
    #[texture(111, dimension = "2d_array")]
    pub data_array: Handle<Image>,
    /// the material table (`materials::table_texels`), read with `textureLoad`, so no sampler
    #[texture(112, sample_type = "float", filterable = false)]
    pub table: Handle<Image>,
}

impl bevy::pbr::MaterialExtension for BlockExt {
    fn vertex_shader() -> bevy::shader::ShaderRef {
        "shaders/block_vertex.wesl".into()
    }

    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/block.wesl".into()
    }

    /// The main pass reads the packed vertex and tells the fragment shader it has normals,
    /// tangents, coordinates and colours (rebuilt by the vertex shader). Shadows and other
    /// prepasses keep the standard layout: they only need the position.
    fn specialize(
        _pipeline: &bevy::pbr::MaterialExtensionPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialExtensionKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        let prepass = descriptor.vertex.shader_defs.iter().any(|d| *d == "PREPASS_PIPELINE".into());
        if prepass || !layout.0.contains(ATTRIBUTE_BLOCK_FACE) {
            return Ok(());
        }
        let vertex = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            ATTRIBUTE_BLOCK_SLOT.at_shader_location(1),
            ATTRIBUTE_BLOCK_FACE.at_shader_location(2),
            ATTRIBUTE_BLOCK_LIGHT.at_shader_location(3),
        ])?;
        descriptor.vertex.buffers = vec![vertex];
        for def in ["VERTEX_NORMALS", "VERTEX_UVS", "VERTEX_UVS_A", "VERTEX_UVS_B", "VERTEX_TANGENTS", "VERTEX_COLORS"] {
            let d: bevy::shader::ShaderDefVal = def.into();
            if !descriptor.vertex.shader_defs.contains(&d) {
                descriptor.vertex.shader_defs.push(d.clone());
            }
            if let Some(f) = descriptor.fragment.as_mut() {
                if !f.shader_defs.contains(&d) {
                    f.shader_defs.push(d);
                }
            }
        }
        Ok(())
    }
}

/// Water: moving waves on the surface, more mirror-like the flatter you look across it, and
/// the sky and sun in it (`shaders/water.wesl`); and, where a world asks for it, a swell that
/// lifts and drops the surface itself, with pale crests.
pub type WaterMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, WaterExt>;

/// Flames: rising, flickering noise shaped into tongues of fire, white-yellow at the root
/// to red at the tips, added onto what's behind (`shaders/flame.wesl`).
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct FlameMaterial {
    /// x: brightness
    #[uniform(0)]
    pub params: Vec4,
}

impl Material for FlameMaterial {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/flame.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct WaterExt {
    /// wave height, wave speed, the wind's direction (x, z)
    #[uniform(100)]
    pub waves: Vec4,
    /// the swell's height in metres (0: none), how pale its crests go, the tide (m below high
    /// water, 0 or less; docs/design/moons.md), the block size (m)
    #[uniform(101)]
    pub swell: Vec4,
    /// where the swell fades out, as metres from the camera: x starts, y is gone (`outdoors`,
    /// `swell_fade_for`); y <= x: no fade
    #[uniform(102)]
    pub swell_fade: Vec2,
    /// the colour water is at no depth (the world's tint), and the colour it turns to deep down
    /// (`water_colours`)
    #[uniform(103)]
    pub shallow: Vec4,
    #[uniform(104)]
    pub deep: Vec4,
    /// x, y: how much water hides what's under it and how fast it turns deep, per metre of
    /// depth; z: the width of shore foam (m); w: the water level, 2 full, 1 lite, 0 flat
    /// (`water_numbers`)
    #[uniform(105)]
    pub numbers: Vec4,
}

/// The colour water has at no depth unless a world says otherwise (sRGB). The shader uses it as
/// it is, not multiplied with a tile.
pub const WATER_TINT: [f32; 3] = [0.75, 0.9, 1.0];
/// How much water hides what's under it at 1 m deep, unless a world says otherwise (0-1).
pub const WATER_OPACITY: f32 = 0.55;
/// The deep colour is the tint times this: water goes blue-dark down (docs/design/water.md
/// section 8).
const WATER_DEEP_TINT: [f32; 3] = [0.35, 0.6, 0.8];
/// How fast water takes on its deep colour, per metre (section 8).
const WATER_DEEP_PER_M: f32 = 0.35;
/// How wide shore foam is, in metres (section 8).
const WATER_FOAM_M: f32 = 0.5;

/// The colours water is at no depth and deep down, for a world's tint (`WATER_TINT` unless the
/// world says otherwise). The tint is sRGB, as the world writes it; both colours come out linear,
/// because the shader mixes them as Bevy's base colours are mixed (linear light). The deep
/// multiplier is applied to the linear value.
pub fn water_colours(tint: [f32; 3]) -> (Vec4, Vec4) {
    let lin = Color::srgb(tint[0], tint[1], tint[2]).to_linear();
    let deep = Vec4::new(lin.red * WATER_DEEP_TINT[0], lin.green * WATER_DEEP_TINT[1], lin.blue * WATER_DEEP_TINT[2], 1.0);
    (Vec4::new(lin.red, lin.green, lin.blue, 1.0), deep)
}

/// The water shader's numbers for a world's opacity: `opacity` is how much water hides what's
/// under it at 1 m (0-1), so the rate per metre is `-ln(1 - o)` (docs/design/water.md section 8).
/// `o` is kept off 0 and 1, where the rate is 0 or infinite. The last number is the water level
/// (`Detail::water`: 2 full, 1 lite, 0 flat), which the shader reads as its table's row.
pub fn water_numbers(opacity: f32, level: u8) -> Vec4 {
    let o = opacity.clamp(0.02, 0.98);
    Vec4::new(-(1.0 - o).ln(), WATER_DEEP_PER_M, WATER_FOAM_M, f32::from(level.min(crate::detail::WATER_MAX)))
}

impl bevy::pbr::MaterialExtension for WaterExt {
    fn vertex_shader() -> bevy::shader::ShaderRef {
        "shaders/water.wesl".into()
    }

    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/water.wesl".into()
    }
}

pub fn sky_mesh() -> Mesh {
    let (w, h) = (90.0f32, 40.0f32);
    let top = [0.32, 0.56, 0.92, 1.0];
    let low = [0.78, 0.88, 0.98, 1.0];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[-w, -h * 0.3, 0.0], [w, -h * 0.3, 0.0], [w, h, 0.0], [-w, h, 0.0]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![low, low, top, top])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

/// The palette, the material index and the atlas as `setup` builds them, from the repo's data
/// (tests only). A test that meshes real faces needs the index too: a face named as a material has
/// no tile, so meshing with an empty index draws nothing for it.
#[cfg(test)]
pub(crate) fn test_tables() -> (Palette, MaterialIndex, Atlas) {
    let base = crate::files::base();
    let index = read_index(&base);
    let (pal, atlas) = load_palette_atlas(&base, &index).expect("data/blocks.json and its tiles");
    (pal, index, atlas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_def_reads_material_tint_and_tags() {
        let f: BlocksFile = serde_json::from_str(include_str!("../../../data/blocks.json")).expect("data/blocks.json parses");
        assert!(f.blocks.iter().any(|b| b.name == "grass"));
        let b: BlockDef = serde_json::from_str(
            r#"{"name": "cloth_red", "top": "cloth", "material": "cloth", "tint": [0.5, 0.25, 1.0], "tags": ["metal"]}"#,
        )
        .expect("parses");
        assert_eq!(b.material.as_deref(), Some("cloth"));
        assert_eq!(b.tint, Some([0.5, 0.25, 1.0]));
        assert_eq!(b.tags, vec!["metal".to_string()]);
        let plain: BlockDef = serde_json::from_str(r#"{"name": "x", "top": "x"}"#).expect("parses");
        assert!(plain.material.is_none() && plain.tint.is_none() && plain.tags.is_empty());
    }

    #[test]
    fn block_def_hidden_flag_and_sodden_dirt_looks_like_mud() {
        let f: BlocksFile = serde_json::from_str(include_str!("../../../data/blocks.json")).expect("data/blocks.json parses");
        let find = |n: &str| f.blocks.iter().find(|b| b.name == n).expect("block in blocks.json");
        let (sodden, mud) = (find("sodden_dirt"), find("mud"));
        assert!(sodden.hidden, "sodden_dirt is not on the wheel");
        assert!(!mud.hidden && !find("dirt").hidden, "mud and dirt stay on the wheel");
        assert_eq!(sodden.material, mud.material);
        assert_eq!((sodden.roughness, sodden.bump, sodden.relief), (mud.roughness, mud.bump, mud.relief));
        assert!(sodden.group.is_none() && sodden.tags.is_empty());
        let plain: BlockDef = serde_json::from_str(r#"{"name": "x", "top": "x"}"#).expect("parses");
        assert!(!plain.hidden);
    }

    /// The eight flowing levels resolve to ids of their own, each a hidden liquid of its level in
    /// the palette the client loads; `water` stays the level-less source.
    #[test]
    fn water_blocks_resolve() {
        let pal = palette();
        for n in 1..=8u8 {
            let name = format!("water_{n}");
            let id = pal.id(&name).unwrap_or_else(|| panic!("{name} is in the palette"));
            let def = pal.def(id).expect("a def for every id");
            assert!(def.liquid && def.hidden, "{name} is a hidden liquid");
            assert_eq!(def.level, Some(n), "{name} holds {n} eighths");
            assert_eq!(def.top, "water", "{name} has the source's tile");
        }
        let source = pal.def(pal.id("water").expect("water")).expect("water def");
        assert!(source.liquid && source.level.is_none(), "water is the source");
    }

    #[test]
    fn tile_average_is_linear_light() {
        let flat = |c: [u8; 4]| TilePixels { rgba: vec![c; TILE * TILE], height: vec![0.0; TILE * TILE], glow: vec![0.0; TILE * TILE] };
        let grey = tile_average(&flat([128, 128, 128, 255]));
        assert!(grey.iter().all(|&c| (c - 0.2159).abs() < 0.001), "{grey:?}");
        assert_eq!(tile_average(&flat([0, 0, 0, 255])), [0.0; 3]);
        assert_eq!(tile_average(&flat([255, 255, 255, 0])), [1.0; 3], "alpha is not averaged in");
        let red = tile_average(&flat([255, 0, 0, 255]));
        assert!((red[0] - 1.0).abs() < 1e-6 && red[1] == 0.0 && red[2] == 0.0);
    }

    #[test]
    fn block_colours_follow_the_palette() {
        let pal = palette();
        let dir = crate::files::base().join("assets/blocks/tiles");
        let cols = block_colours(&pal, &dir);
        assert_eq!(cols.len(), 2 * (pal.defs.len() + 1));
        assert_eq!(cols[0], [0.0; 4], "air");
        assert_eq!(cols[1], [0.0; 4], "air's side");
        let stone = pal.id("stone").unwrap() as usize;
        assert!(cols[2 * stone][..3].iter().any(|&c| c > 0.0), "stone is not black");
        assert_eq!(cols[2 * stone][3], 0.0, "stone does not glow");
        let lamp = pal.id("lamp").unwrap() as usize;
        assert!(cols[2 * lamp][3] > 0.0, "a lamp glows");
        let glow_k = pal.defs.iter().map(|d| d.glow).fold(0.0, f32::max);
        assert!(cols[2 * lamp][3] <= glow_k, "the glow is the block's own strength, as the near emissive uses it");
        // grass: its top and its side are different materials
        let grass = pal.id("grass").unwrap() as usize;
        assert_ne!(cols[2 * grass], cols[2 * grass + 1]);
        // a material's colour is its index average; glass, a legacy tile, is its PNG's average
        let index = read_index(&crate::files::base());
        let avg = |n: &str| index.row(index.slot(n).unwrap()).unwrap().average;
        assert_eq!(cols[2 * grass][..3], avg("grass_meadow")[..]);
        assert_eq!(cols[2 * grass + 1][..3], avg("dirt_earth")[..]);
        let glass = pal.id("glass").unwrap() as usize;
        assert!(cols[2 * glass][..3].iter().any(|&c| c > 0.0), "glass has a colour from its tile");
    }

    fn palette() -> Palette {
        Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json")
    }

    /// A door and a trapdoor are usable, stone is not.
    #[test]
    fn use_block_doors_are_usable_and_stone_is_not() {
        let pal = palette();
        let door = pal.defs.iter().find(|d| d.name.starts_with("planks_door_")).expect("a planks door");
        assert!(door.usable);
        let trap = pal.defs.iter().find(|d| d.name.starts_with("planks_trapdoor_")).expect("a planks trapdoor");
        assert!(trap.usable);
        assert!(!pal.def(pal.id("stone").unwrap()).unwrap().usable);
    }

    /// The toggles in works.json are usable; a name the palette lacks is an error.
    #[test]
    fn use_block_toggles_come_from_works_json() {
        let def = |name: &str| -> BlockDef { serde_json::from_str(&format!(r#"{{"name":"{name}","top":"stone"}}"#)).expect("block def") };
        let mut defs = vec![def("lever_off"), def("lever_on"), def("stone")];
        mark_toggles(&mut defs, r#"{"version":1,"toggles":[["lever_off","lever_on"]]}"#).expect("two names");
        assert!(defs[0].usable && defs[1].usable);
        assert!(!defs[2].usable, "a block not listed stays as it was");
        assert!(mark_toggles(&mut defs, r#"{"version":1,"toggles":[["lever_off","nope"]]}"#).is_err());
    }

    /// A fence beside a gate reaches out to it, as to another fence.
    #[test]
    fn a_gate_is_a_fence_to_its_fence_neighbours() {
        let pal = palette();
        let gate = pal.id("planks_gate_n_shut").expect("a planks gate");
        assert_eq!(pal.neighbour(gate), Some(vox_core::shape::Neighbour::Block(vox_core::shape::Connect::Fence)));
        let stone = pal.id("stone").expect("stone");
        assert_eq!(pal.neighbour(stone), Some(vox_core::shape::Neighbour::Cube));
    }

    /// The palette's names are the expanded palette the server and the host use, id for id.
    #[test]
    fn palette_names_are_the_expanded_palette() {
        const BLOCKS: &str = include_str!("../../../data/blocks.json");
        const SHAPES: &str = include_str!("../../../data/shapes.json");
        let want = vox_core::palette_names_with(BLOCKS, SHAPES).expect("the palette");
        let pal = palette();
        let got: Vec<String> = pal.defs.iter().map(|d| d.name.clone()).collect();
        assert_eq!(got, want);
        assert!(pal.defs.len() > 13, "the variants come after the bases");
    }

    /// A planks stair is a planks block in every way but its name and its shape.
    #[test]
    fn palette_planks_stair_has_planks_material_and_a_stairs_shape() {
        let pal = palette();
        let planks = pal.def(pal.id("planks").unwrap()).unwrap();
        let id = pal.id("planks_stairs_n_bottom").expect("a planks stair");
        let stair = pal.def(id).unwrap();
        assert_eq!(stair.name, "planks_stairs_n_bottom");
        assert_eq!(stair.material, planks.material);
        assert_eq!(stair.top, planks.top);
        assert_eq!(pal.shape(id), Some(&vox_core::shape::Shape::stairs(vox_core::shape::Facing::North, false)));
        assert_eq!(pal.shape(pal.id("planks").unwrap()), None, "a base block has no shape");
    }

    // ---- a world's merged palette (content packs) ----

    const BASE: &str = include_str!("../../../data/blocks.json");
    const SHAPES: &str = include_str!("../../../data/shapes.json");

    /// The base palette's names as a world has them: the bases, then every shape variant. Packs
    /// take ids from `2048` on (`vox_core::pack`).
    fn expanded() -> Vec<String> {
        vox_core::palette_names_with(BASE, SHAPES).expect("the expanded palette")
    }

    /// A folder with the tiles a pack carries: flat red `rock` and flat blue `vein`.
    fn pack_tiles(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vox-blocks-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (tile, rgb) in [("rock", [255u8, 0, 0]), ("vein", [0, 0, 255])] {
            let mut enc = png::Encoder::new(std::fs::File::create(dir.join(format!("{tile}.png"))).unwrap(), TILE as u32, TILE as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let data: Vec<u8> = (0..TILE * TILE).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect();
            enc.write_header().unwrap().write_image_data(&data).unwrap();
        }
        dir
    }

    /// The base plus pack `cave-stone` (two blocks) in its range at id 2048.
    fn merged_with_pack() -> vox_core::pack::Merged {
        use vox_core::pack::{PackBlocks, RangeTable, merge};
        let table = RangeTable::default().with_required(&["cave-stone"]).unwrap();
        let pack = PackBlocks::parse("cave-stone", r#"{"blocks":[{"name":"rock","top":"rock"},{"name":"vein","top":"rock","side":"vein"}]}"#).unwrap();
        merge(BASE, &expanded(), &table, &[pack]).unwrap()
    }

    fn sources(dir: &Path) -> TileSources {
        TileSources { packs: vec![("cave-stone".into(), dir.to_path_buf())], ..TileSources::base_only() }
    }

    #[test]
    fn a_base_only_merge_builds_exactly_the_base_set() {
        let merged = vox_core::pack::merge(BASE, &expanded(), &vox_core::pack::RangeTable::default(), &[]).unwrap();
        let built = build_world(&merged, &TileSources::base_only(), &read_index(&crate::files::base())).unwrap();
        let today = palette();
        assert_eq!(built.palette.defs.iter().map(|d| &d.name).collect::<Vec<_>>(), today.defs.iter().map(|d| &d.name).collect::<Vec<_>>());
        assert_eq!(built.palette.tiles(), today.tiles(), "the same tiles in the same order");
        assert_eq!(built.palette.missing(), None, "no missing block in the base set");
        let dir = crate::files::base().join("assets/blocks/tiles");
        // a material's face comes from the material arrays, so it is no tile file (as `atlas_of` does)
        let index = read_index(&crate::files::base());
        let tiles: Vec<_> = today.tiles().into_iter().filter(|t| index.slot(t).is_none()).map(|t| (t.clone(), load_tile(&dir, &t).unwrap())).collect();
        let a = build_atlas(&today, &tiles);
        assert_eq!((built.atlas.width, built.atlas.height), (a.width, a.height), "the same atlas size");
        assert_eq!(built.atlas.rects, a.rects, "every tile in the same place");
        assert_eq!(built.atlas.colour, a.colour);
    }

    #[test]
    fn rebuilding_with_a_pack_folder_adds_its_tiles() {
        let dir = pack_tiles("adds");
        let built = build_world(&merged_with_pack(), &sources(&dir), &read_index(&crate::files::base())).unwrap();
        let (pal, a) = (&built.palette, &built.atlas);
        let base = palette();
        assert_eq!(&pal.tiles()[..base.tiles().len()], &base.tiles()[..], "the base's tiles keep their places");
        for t in ["cave-stone:rock", "cave-stone:vein", MISSING_TILE] {
            assert!(a.rects.contains_key(t), "{t}");
        }
        assert_eq!(pal.id("cave-stone:rock"), Some(2048), "a pack's block is at its range's start");
        assert_eq!(pal.id("cave-stone:vein"), Some(2049));
        assert_eq!(pal.def(2049).unwrap().side(), "cave-stone:vein");
        assert_eq!(pal.tiles().len(), base.tiles().len() + 3, "the pack's two tiles and the missing one");
        // the far field's colours read the pack's folder too: a red top, a blue side, a hole's magenta
        let hole = expanded().len() + 1; // the first id past the base is a hole
        let cols = block_colours_from(pal, &sources(&dir));
        assert!(cols[2 * 2048][0] > 0.9 && cols[2 * 2048][1] == 0.0 && cols[2 * 2048][2] == 0.0, "{:?}", cols[2 * 2048]);
        assert!(cols[2 * 2049 + 1][2] > 0.9, "the vein side is blue: {:?}", cols[2 * 2049 + 1]);
        assert!(cols[2 * hole][0] > 0.4 && cols[2 * hole][1] == 0.0 && cols[2 * hole][2] > 0.4, "a hole is magenta and black");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_hole_and_an_unknown_id_draw_the_missing_tile() {
        let dir = pack_tiles("missing");
        let built = build_world(&merged_with_pack(), &sources(&dir), &read_index(&crate::files::base())).unwrap();
        let (pal, rects) = (&built.palette, &built.atlas.rects);
        let missing = pal.missing().expect("a world with packs has a missing block");
        assert_eq!(missing as usize, pal.defs.len(), "it is the last def");
        let at = tiles(pal, rects, &read_index(&crate::files::base()));
        let want = Some(Tile { slot: 0, rect: rects[MISSING_TILE] });
        // the first id past the base is a hole (no pack's range, and past the expanded base)
        let hole = (expanded().len() + 1) as u16;
        for id in [hole, missing] {
            let t = at[id as usize];
            assert_eq!((t.top, t.side, t.bottom), (want, want, want), "id {id}");
        }
        assert_ne!(at[2048].top, want, "a pack's block keeps its own tile");
        let one = HashMap::from([(IVec3::ZERO, 100u16)]);
        assert_eq!(mesh_level(&one, pal, rects, &read_index(&crate::files::base())).opaque.faces(), 6, "a hole is drawn, not skipped");
        let tile = missing_tile();
        assert_eq!(tile.rgba[0], [255, 0, 255, 255]);
        assert_eq!(tile.rgba[16], [0, 0, 0, 255]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_pack_tile_that_will_not_read_is_the_missing_tile() {
        use vox_core::pack::{PackBlocks, RangeTable, merge};
        let dir = pack_tiles("badtile");
        let table = RangeTable::default().with_required(&["cave-stone"]).unwrap();
        let pack = PackBlocks::parse("cave-stone", r#"{"blocks":[{"name":"gone","top":"nothing_here"}]}"#).unwrap();
        let built = build_world(&merge(BASE, &expanded(), &table, &[pack]).unwrap(), &sources(&dir), &read_index(&crate::files::base())).unwrap();
        assert!(built.atlas.rects.contains_key("cave-stone:nothing_here"), "the tile has a place, drawn as the missing tile");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_pack_tile_name_cannot_leave_its_folder() {
        let (dir, sibling) = (pack_tiles("inside"), pack_tiles("outside"));
        let s = sources(&dir);
        let red = |t: &TilePixels| t.rgba[0] == [255, 0, 0, 255];
        assert!(red(&s.load("cave-stone:rock").unwrap()), "a plain name reads");
        let up = format!("cave-stone:../{}/rock", sibling.file_name().unwrap().to_str().unwrap());
        assert!(dir.join("..").join(sibling.file_name().unwrap()).join("rock.png").exists(), "the escape would have found a file");
        for bad in [up.as_str(), "cave-stone:/etc/x", "cave-stone:a\\b", "cave-stone:"] {
            assert_eq!(s.load(bad).unwrap().rgba[0], [255, 0, 255, 255], "{bad} is the missing tile");
        }
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(sibling);
    }

    #[test]
    fn too_many_tiles_are_refused() {
        let def = |i: usize| BlockDef { top: format!("t{i}"), ..missing_def(&format!("b{i}")) };
        let big = Palette { size: 0.25, defs: (0..=MAX_TILES).map(def).collect() };
        assert!(atlas_of(&big, &TileSources::base_only(), &MaterialIndex::empty()).err().is_some_and(|e| e.contains("at most")));
    }

    #[test]
    fn the_index_agrees_with_id() {
        let pal = palette();
        let index = pal.index();
        for d in &pal.defs {
            assert_eq!(index.get(d.name.as_str()).copied(), pal.id(&d.name), "{}", d.name);
        }
        assert_eq!(index.get("no such block"), None);
    }

    #[test]
    fn rebuild_replaces_the_blocks_resource() {
        let dir = pack_tiles("rebuild");
        let mut blocks = Blocks {
            palette: None,
            rects: HashMap::new(),
            materials: read_index(&crate::files::base()),
            arrays: Arrays::default(),
            tables: None,
            solid: Handle::default(),
            glass: Handle::default(),
            world_solid: Handle::default(),
            water: Handle::default(),
            flame: Handle::default(),
            status: String::new(),
            sources: TileSources::base_only(),
            generation: 0,
        };
        let (mut images, mut mats, mut block_mats, mut water_mats) = (Assets::<Image>::default(), Assets::default(), Assets::default(), Assets::default());
        blocks.rebuild(&merged_with_pack(), sources(&dir), &mut images, &mut mats, &mut block_mats, &mut water_mats).unwrap();
        assert_eq!(blocks.generation, 1);
        assert!(blocks.tables.is_some());
        assert!(blocks.rects.contains_key("cave-stone:rock"));
        assert_eq!(blocks.palette.as_ref().unwrap().id("cave-stone:rock"), Some(2048));
        assert_eq!(blocks.status, format!("{} blocks", expanded().len() + 2), "the expanded base and the pack's two, not the holes");
        assert_eq!(images.len(), 4, "the atlas's four images (colour, normal, roughness, glow; heights are in the material arrays)");
        // and back to the base set
        let base = vox_core::pack::merge(BASE, &expanded(), &vox_core::pack::RangeTable::default(), &[]).unwrap();
        blocks.rebuild(&base, TileSources::base_only(), &mut images, &mut mats, &mut block_mats, &mut water_mats).unwrap();
        assert_eq!(blocks.generation, 2);
        assert_eq!(blocks.palette.as_ref().unwrap().missing(), None);
        assert!(!blocks.rects.contains_key("cave-stone:rock"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn every_block_has_its_tiles() {
        let pal = palette();
        assert!(pal.defs.len() >= 16);
        let index = read_index(&crate::files::base());
        let dir = crate::files::base().join("assets/blocks/tiles");
        for t in pal.tiles() {
            // a material is drawn from the arrays, so it has no tile to read here
            if index.slot(&t).is_some() {
                continue;
            }
            let px = load_tile(&dir, &t).unwrap();
            assert_eq!(px.rgba.len(), TILE * TILE);
            let hmin = px.height.iter().copied().fold(1.0, f32::min);
            let hmax = px.height.iter().copied().fold(0.0, f32::max);
            assert!(hmax - hmin > 0.05, "{t} has no bumps");
        }
        assert!(pal.def(pal.id("glass").unwrap()).unwrap().glass);
        assert!(pal.def(pal.id("lamp").unwrap()).unwrap().glow > 0.0);
        assert_eq!(pal.def(pal.id("grass").unwrap()).unwrap().bottom(), "dirt_earth");
        assert_eq!(pal.def(pal.id("grass").unwrap()).unwrap().side_covered.as_deref(), Some("dirt_earth"));
        // only the glass-like blocks' legacy tiles (glass, the tinted glass and ice, water, fire) still
        // name atlas tiles; every other face is a material
        let mut legacy: Vec<String> = pal.tiles().into_iter().filter(|t| index.slot(t).is_none()).collect();
        legacy.sort();
        assert_eq!(legacy, vec!["fire", "glass", "glass_black", "glass_blue", "glass_brown", "glass_cyan", "glass_green", "glass_grey", "glass_light_blue", "glass_light_grey", "glass_lime", "glass_magenta", "glass_orange", "glass_pink", "glass_purple", "glass_red", "glass_white", "glass_yellow", "ice", "water"]);
    }

    #[test]
    fn atlas_layout() {
        let (_, _, a) = test_tables();
        // the atlas holds only the tiles of face names that are not materials
        let mut names: Vec<String> = a.rects.keys().cloned().collect();
        names.sort();
        assert_eq!(names, vec!["fire", "glass", "glass_black", "glass_blue", "glass_brown", "glass_cyan", "glass_green", "glass_grey", "glass_light_blue", "glass_light_grey", "glass_lime", "glass_magenta", "glass_orange", "glass_pink", "glass_purple", "glass_red", "glass_white", "glass_yellow", "ice", "water"]);
        let bytes: usize = (0..MIPS).map(|m| (a.width >> m) * (a.height >> m) * 4).sum();
        assert_eq!(a.colour.len(), bytes);
        assert_eq!(a.normal.len(), bytes);
        assert!(a.width % (1 << (MIPS - 1)) == 0 && a.height % (1 << (MIPS - 1)) == 0, "mips divide evenly");
        for r in a.rects.values() {
            assert!(r[0] > 0.0 && r[2] < 1.0 && r[0] < r[2] && r[1] < r[3]);
        }
        // the border repeats the tile (wraps), so filtering at the edge sees the other side
        let (x0, y0) = (PAD, PAD);
        let px = |x: usize, y: usize| &a.colour[(y * a.width + x) * 4..(y * a.width + x) * 4 + 4];
        assert_eq!(px(x0 - 1, y0 + 5), px(x0 + TILE - 1, y0 + 5));
        // normals point out of the surface everywhere
        assert!(a.normal.chunks(4).take(a.width * a.height).all(|p| p[2] > 128));
    }

    #[test]
    fn levels_and_meshes() {
        let pal = palette();
        let lvl = r#"{"boxes":[{"block":"stone","from":[0,0,0],"to":[2,0,0]},{"block":"air","from":[1,0,0],"to":[1,0,0]}],
                      "blocks":[[5,0,0,"glass"],[6,0,0,"glass"],[7,0,0,"stone"]]}"#;
        let cells = load_level(lvl, &pal).unwrap();
        assert_eq!(cells.len(), 5, "air took one out");
        assert!(load_level(r#"{"boxes":[{"block":"unobtainium","from":[0,0,0],"to":[0,0,0]}]}"#, &pal).is_err());
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        // a lone block: six faces; two touching: ten
        let one: HashMap<_, _> = [(IVec3::ZERO, pal.id("bricks").unwrap())].into();
        assert_eq!(mesh_level(&one, &pal, &rects, &mats).opaque.faces(), 6);
        let two: HashMap<_, _> = [(IVec3::ZERO, 2), (IVec3::X, 2)].into();
        assert_eq!(mesh_level(&two, &pal, &rects, &mats).opaque.faces(), 10);
        // glass, glass, stone in a row: the glass pane shows no inner face, stone shows the face behind the glass
        let Meshes { opaque: o, glass: g, .. } = mesh_level(&cells, &pal, &rects, &mats);
        assert_eq!(g.faces(), 9, "two panes: 12 faces, less the 2 between them and the 1 against the stone");
        assert!(o.faces() >= 6 + 6 + 6);
        // every face: tangent square to the normal, counter-clockwise outward, uv inside its tile
        for m in [&o, &g] {
            for t in m.idx.chunks(3) {
                let (a, b, c) = (Vec3::from(m.pos[t[0] as usize]), Vec3::from(m.pos[t[1] as usize]), Vec3::from(m.pos[t[2] as usize]));
                assert!((b - a).cross(c - a).dot(Vec3::from(m.nrm[t[0] as usize])) > 0.0);
            }
            for (n, tg) in m.nrm.iter().zip(&m.tan) {
                assert!(Vec3::from(*n).dot(Vec3::new(tg[0], tg[1], tg[2])).abs() < 1e-6);
            }
        }
        // grass under grass: the lower block's sides are its side_covered material, the top one's are
        // its side material. The data names dirt_earth for both, so sand stands in for the covered
        // sides here, to see which of the two is drawn.
        let mut pal = pal;
        let g = pal.id("grass").unwrap();
        pal.defs[g as usize - 1].side_covered = Some("sand_beach".to_string());
        let stack: HashMap<_, _> = [(IVec3::ZERO, g), (IVec3::Y, g)].into();
        let m = mesh_level(&stack, &pal, &rects, &mats).opaque;
        let slot = |name: &str| mats.slot(name).expect("a material");
        // positions are in metres: look near the foot of the lower block and of the upper one
        let b = vox_core::BLOCK_M;
        let side_slots = |y: f32, s: u32| m.pos.iter().zip(&m.slot).zip(&m.nrm).filter(|((p, sl), n)| n[1] == 0.0 && (p[1] - y).abs() < 0.6 * b && **sl == s).count();
        assert!(side_slots(0.25 * b, slot("sand_beach")) > 0 && side_slots(0.25 * b, slot("dirt_earth")) == 0, "lower block: covered sides");
        assert!(side_slots(1.25 * b, slot("dirt_earth")) > 0, "upper block: side");
        // corner shading: a block on a floor is darker where it meets the floor
        let mut floor: HashMap<IVec3, u16> = HashMap::new();
        for x in -1..=1 {
            for z in -1..=1 {
                floor.insert(IVec3::new(x, 0, z), 2);
            }
        }
        floor.insert(IVec3::new(0, 1, 0), 2);
        let m = mesh_level(&floor, &pal, &rects, &mats).opaque;
        let dark = m.col.iter().filter(|c| c[0] < 1.0).count();
        assert!(dark >= 8, "the floor darkens round the block's foot");
    }

    #[test]
    fn fire_is_flames() {
        let pal = palette();
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let fire = pal.id("fire").unwrap();
        assert!(pal.def(fire).unwrap().flame);
        // a fire beside a stone: the fire is four quads (two crossed, each both ways round) and
        // hides none of the stone's faces
        let cells: HashMap<_, _> = [(IVec3::ZERO, fire), (IVec3::X, pal.id("stone").unwrap())].into();
        let m = mesh_level(&cells, &pal, &rects, &mats);
        assert_eq!(m.flame.faces(), 4);
        assert_eq!(m.opaque.faces(), 6);
        assert!(m.flame.uv.iter().all(|uv| (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1])));
        // water: its surface sits below the block's top, and the stone beside it shows its face
        let water = pal.id("water").unwrap();
        let cells: HashMap<_, _> = [(IVec3::ZERO, water), (IVec3::X, pal.id("stone").unwrap())].into();
        let m = mesh_level(&cells, &pal, &rects, &mats);
        assert_eq!(m.opaque.faces(), 6);
        assert_eq!(m.water.faces(), 5, "no face against the stone");
        let top = m.water.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!(top < pal.size * 0.95 && top > pal.size * 0.8);
    }

    #[test]
    fn a_lake_keeps_one_face_per_side_and_its_bounds_cover_it() {
        let pal = palette();
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let (water, stone) = (pal.id("water").unwrap(), pal.id("stone").unwrap());
        // a 24 x 4 x 24 lake on a stone floor: water is not merged (its uv is one atlas tile per
        // face), so the count is the faces it shows: 24 x 24 tops and 4 x 4 x 24 sides
        let mut cells = HashMap::new();
        for x in 0..24 {
            for z in 0..24 {
                cells.insert(IVec3::new(x, -1, z), stone);
                for y in 0..4 {
                    cells.insert(IVec3::new(x, y, z), water);
                }
            }
        }
        let m = mesh_level(&cells, &pal, &rects, &mats);
        assert_eq!(m.water.faces(), 24 * 24 + 4 * 4 * 24);
        // the bounds box every vertex, the top of the pool included (it sits below the block's top)
        let aabb = m.water.bounds().expect("a lake has vertices");
        let (lo, hi) = (Vec3::from(aabb.min()), Vec3::from(aabb.max()));
        for p in &m.water.pos {
            let p = Vec3::from(*p);
            assert!(p.cmpge(lo).all() && p.cmple(hi).all(), "{p:?} outside {lo:?}..{hi:?}");
        }
        assert!(hi.y < 4.0 * pal.size && hi.y > 3.8 * pal.size, "surface at {}", hi.y);
        // the GPU-only water mesh: no main-world copy, no tangents, and the same vertices
        let mesh = m.water.into_water_mesh();
        assert_eq!(mesh.asset_usage, RenderAssetUsages::RENDER_WORLD);
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none());
        assert_eq!(mesh.count_vertices(), 4 * (24 * 24 + 4 * 4 * 24));
    }

    #[test]
    fn a_flowing_cell_stands_at_its_level() {
        let pal = palette();
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let s = pal.size;
        // one water_3 cell in air: its top is 0.88 * 3 / 8 of a block up, and it is drawn on all six
        // sides (the air below it too)
        let cells: HashMap<_, _> = [(IVec3::ZERO, pal.id("water_3").unwrap())].into();
        let m = mesh_level(&cells, &pal, &rects, &mats).water;
        assert_eq!(m.faces(), 6);
        let top = m.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!((top - 0.88 * 3.0 / 8.0 * s).abs() < 1e-5, "level 3 stands at {top}");
    }

    #[test]
    fn a_shore_is_shallow_and_a_corner_in_the_water_is_a_block_deep() {
        let pal = palette();
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let s = pal.size;
        let (source, stone) = (pal.id("water").unwrap(), pal.id("stone").unwrap());
        // a stone floor one block down; sources at x 0 to 2, dry air at x -1
        let mut cells = HashMap::new();
        for x in -2..=3 {
            for z in -1..=1 {
                cells.insert(IVec3::new(x, -1, z), stone);
            }
        }
        for x in 0..=2 {
            for z in -1..=1 {
                cells.insert(IVec3::new(x, 0, z), source);
            }
        }
        let m = mesh_level(&cells, &pal, &rects, &mats).water;
        // the depth (colour x) of the open tops at a grid point (x, z), in metres
        let depth_at = |x: f32, z: f32| -> Vec<f32> {
            m.pos
                .iter()
                .zip(&m.nrm)
                .zip(&m.col)
                .filter(|((p, n), _)| n[1] == 1.0 && (p[0] - x * s).abs() < 1e-5 && (p[2] - z * s).abs() < 1e-5)
                .map(|(_, c)| c[0])
                .collect()
        };
        // at the shore's corner two of the four columns are dry: half a block of water under it
        let shore = depth_at(0.0, 0.0);
        assert!(!shore.is_empty());
        assert!(shore.iter().all(|d| (d - 0.5 * s).abs() < 1e-5), "shore {shore:?}");
        // a corner inside the water: four columns, each a block deep
        let inside = depth_at(1.0, 1.0);
        assert!(!inside.is_empty());
        assert!(inside.iter().all(|d| (d - s).abs() < 1e-5), "inside {inside:?}");
    }

    #[test]
    fn a_fall_marks_its_side_and_the_foot_it_lands_on() {
        let pal = palette();
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let s = pal.size;
        let source = pal.id("water").unwrap();
        // a fall: sources at (0, 0, 0) and (0, 1, 0), air beside them at x -1
        let fall: HashMap<_, _> = [(IVec3::ZERO, source), (IVec3::Y, source)].into();
        let m = mesh_level(&fall, &pal, &rects, &mats).water;
        // the lower cell's west face has water above it: a falling face (2 + 4); the upper cell's
        // has none (2)
        let west: Vec<(f32, f32)> = m
            .pos
            .iter()
            .zip(&m.nrm)
            .zip(&m.col)
            .filter(|((p, n), _)| **n == [-1.0, 0.0, 0.0] && p[0].abs() < 1e-5)
            .map(|((p, _), c)| (p[1], c[3]))
            .collect();
        assert!(west.iter().any(|(y, _)| *y < 0.5 * s), "the lower face is drawn");
        for (y, bits) in &west {
            if *y < 0.5 * s {
                assert_eq!(*bits, 6.0, "lower west face at {y}");
            } else if *y > 1.2 * s {
                assert_eq!(*bits, 2.0, "upper west face at {y}");
            }
        }
        // a top with water beside it one block up: a source at (0, 0, 0) with water at (1, 0, 0) and
        // (1, 1, 0) lands its foot on the top of (0, 0, 0) (1 + 8); the top of (1, 1, 0) has none (1)
        let step: HashMap<_, _> = [(IVec3::ZERO, source), (IVec3::X, source), (IVec3::new(1, 1, 0), source)].into();
        let m = mesh_level(&step, &pal, &rects, &mats).water;
        let tops = |x: f32, z: f32| -> Vec<f32> {
            m.pos
                .iter()
                .zip(&m.nrm)
                .zip(&m.col)
                .filter(|((p, n), _)| n[1] == 1.0 && (p[0] - x * s).abs() < 1e-5 && (p[2] - z * s).abs() < 1e-5)
                .map(|(_, c)| c[3])
                .collect()
        };
        let foot = tops(0.0, 0.0);
        assert!(!foot.is_empty() && foot.iter().all(|b| *b == 9.0), "foot {foot:?}");
        let landing = tops(2.0, 0.0);
        assert!(!landing.is_empty() && landing.iter().all(|b| *b == 1.0), "top of the fall {landing:?}");
    }

    #[test]
    fn flow_runs_downhill_and_a_lone_source_does_not_flow() {
        let pal = palette();
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let s = pal.size;
        let (source, low, high) = (pal.id("water").unwrap(), pal.id("water_3").unwrap(), pal.id("water_8").unwrap());
        // a level-3 cell with a flowing level-8 cell east of it: the surface falls to the west,
        // at half speed (a difference of 8 eighths of the 16 that run at full speed)
        let step: HashMap<_, _> = [(IVec3::ZERO, low), (IVec3::X, high)].into();
        let m = mesh_level(&step, &pal, &rects, &mats).water;
        let flow = |x: f32, z: f32| -> Vec<[f32; 2]> {
            m.pos
                .iter()
                .zip(&m.nrm)
                .zip(&m.col)
                .filter(|((p, n), _)| n[1] == 1.0 && (p[0] - x * s).abs() < 1e-5 && (p[2] - z * s).abs() < 1e-5)
                .map(|(_, c)| [c[1], c[2]])
                .collect()
        };
        let f = flow(0.0, 0.0);
        assert!(!f.is_empty() && f.iter().all(|v| (v[0] + 0.5).abs() < 1e-5 && v[1].abs() < 1e-5), "downhill {f:?}");
        // a source has no level to fall from: a lone one, with air all round, is still
        let lone: HashMap<_, _> = [(IVec3::ZERO, source)].into();
        let m = mesh_level(&lone, &pal, &rects, &mats).water;
        assert!(m.col.iter().all(|c| c[1] == 0.0 && c[2] == 0.0), "a source flows");
    }

    #[test]
    fn a_river_takes_the_flow_it_is_given() {
        let pal = palette();
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let source = pal.id("water").unwrap();
        let cells: HashMap<_, _> = [(IVec3::ZERO, source)].into();
        let tables = MeshTables::new(&pal, &rects, &mats);
        let get = |p: IVec3| cells.get(&p).copied().unwrap_or(0);
        let m = mesh_cells_with_flow(cells.iter().map(|(p, b)| (*p, *b)), get, |_| 0, |_| [0.5, -0.5], &tables, false).water;
        assert!(m.col.iter().all(|c| c[1] == 0.5 && c[2] == -0.5), "the planet's flow is kept");
    }

    #[test]
    fn a_slope_of_tops_is_a_ramp_and_shares_its_edge() {
        let pal = palette();
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let s = pal.size;
        let (source, low, stone) = (pal.id("water").unwrap(), pal.id("water_3").unwrap(), pal.id("stone").unwrap());
        // a source at x 0 and a water_3 at x 1 on a stone floor: the top corners at x 0, 1 and 2 are
        // the mean surface of the open cells that meet there (0.88, the mean of 0.88 and 0.33, 0.33)
        let mut cells = HashMap::new();
        for x in -1..=3 {
            for z in -1..=1 {
                cells.insert(IVec3::new(x, -1, z), stone);
            }
        }
        cells.insert(IVec3::ZERO, source);
        cells.insert(IVec3::new(1, 0, 0), low);
        let m = mesh_level(&cells, &pal, &rects, &mats).water;
        let tops: Vec<[f32; 3]> = m.pos.chunks(4).zip(m.nrm.chunks(4)).filter(|(_, ns)| ns[0] == [0.0, 1.0, 0.0]).flat_map(|(ps, _)| ps.to_vec()).collect();
        assert!(!tops.is_empty());
        for p in tops {
            let want = match p[0] {
                x if x.abs() < 1e-6 => 0.88,
                x if (x - s).abs() < 1e-6 => 0.605,
                x if (x - 2.0 * s).abs() < 1e-6 => 0.33,
                x => panic!("a top corner at x {x}"),
            };
            assert!((p[1] - want * s).abs() < 1e-5, "top corner at x {} stands at {} not {}", p[0], p[1], want * s);
        }
    }

    #[test]
    fn a_wall_rises_from_a_low_top_to_a_full_neighbour() {
        let pal = palette();
        let (_, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let s = pal.size;
        let (source, low, stone) = (pal.id("water").unwrap(), pal.id("water_3").unwrap(), pal.id("stone").unwrap());
        // a source with water over it (full, its top at the block's top) beside a water_3 open at its
        // surface: the water_3 draws the wall between them, from its surface (0.33) up to the full top
        let mut cells = HashMap::new();
        for x in -1..=3 {
            for z in -1..=1 {
                cells.insert(IVec3::new(x, -1, z), stone);
            }
        }
        cells.insert(IVec3::ZERO, source);
        cells.insert(IVec3::Y, source);
        cells.insert(IVec3::new(1, 0, 0), low);
        let m = mesh_level(&cells, &pal, &rects, &mats).water;
        let wall: Vec<f32> = m
            .pos
            .chunks(4)
            .zip(m.nrm.chunks(4))
            .filter(|(ps, ns)| ns[0] == [-1.0, 0.0, 0.0] && ps.iter().all(|p| (p[0] - s).abs() < 1e-6))
            .flat_map(|(ps, _)| ps.iter().map(|p| p[1]))
            .collect();
        let (lo, hi) = (wall.iter().copied().fold(f32::MAX, f32::min), wall.iter().copied().fold(f32::MIN, f32::max));
        assert!((lo - 0.33 * s).abs() < 1e-5 && (hi - s).abs() < 1e-5, "the wall runs {lo} to {hi}");
        // the full source's top is not drawn (water over it): the only top below the block's top is
        // the low cell's
        let low_tops = m.pos.chunks(4).zip(m.nrm.chunks(4)).filter(|(ps, ns)| ns[0] == [0.0, 1.0, 0.0] && ps.iter().all(|p| p[1] < s)).count();
        assert_eq!(low_tops, 1, "one top under the block's top: the low cell's");
    }

    #[test]
    fn a_level_held_as_chunks_meshes_as_the_map_does() {
        let pal = palette();
        let rects = HashMap::from([("stone".to_string(), [0.0, 0.0, 1.0, 1.0]), ("glass".to_string(), [0.0, 0.0, 1.0, 1.0])]);
        // the real index: stone's top is the material stone_grey, drawn from the arrays
        let mats = read_index(&crate::files::base());
        let level = r#"{"boxes": [
            {"block": "stone", "from": [-40, -1, -3], "to": [40, -1, 3]},
            {"block": "stone", "from": [28, 0, -2], "to": [36, 6, 2], "hollow": true},
            {"block": "glass", "from": [30, 2, -1], "to": [31, 3, -1]}
        ]}"#;
        let map = load_level(level, &pal).unwrap();
        let world = load_level_world(level, &pal, None).unwrap();
        assert_eq!(world.count(), map.len());
        let (a, b) = (mesh_level(&map, &pal, &rects, &mats), mesh_world(&world, &pal, &rects, &mats));
        assert_eq!((a.opaque.faces(), a.glass.faces()), (b.opaque.faces(), b.glass.faces()));
        assert!(a.opaque.faces() > 0);
        // only a region: the floor's middle, nothing of the hut at x = 28 and beyond
        let part = load_level_world(level, &pal, Some(vox_core::Bounds { lo: [-8, -64, -8], hi: [8, 64, 8] })).unwrap();
        assert_eq!(part.count(), 16 * 7);
    }

    #[test]
    fn built_in_levels_load() {
        let pal = palette();
        // every level file, in subfolders too (dungeon templates live in levels/dungeons/)
        let mut files = Vec::new();
        let mut dirs = vec![crate::files::base().join("data/levels")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                // a level's own folders (`<stem>.scripts/`, `<stem>.agents/`) hold no levels
                if p.is_dir() {
                    if !p.extension().is_some_and(|x| x == "scripts" || x == "agents") {
                        dirs.push(p);
                    }
                } else if p.extension().is_some_and(|x| x == "json") {
                    files.push(p);
                }
            }
        }
        assert!(files.len() > 5, "{files:?}");
        for path in files {
            let t = std::fs::read_to_string(&path).unwrap();
            let cells = load_level(&t, &pal).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
            // Limbo is only its endless floor (the "floor" setting, drawn by the shader);
            // `settings` gives compact JSON, so the key reads without spaces
            let empty_by_design = vox_core::level::settings(&t).contains("\"limbo\":true");
            assert!(cells.len() > 100 || empty_by_design, "{}", path.display());
            // the stage is clear: nothing where the character stands
            for y in 0..4 {
                assert!(!cells.contains_key(&IVec3::new(0, y, 0)), "{}", path.display());
            }
        }
        assert!(level_path("yard").is_some());
        assert!(level_path("dungeons/crypt").is_some());
        for bad in ["../etc", "dungeons/../yard", "dungeons/", "levels/yard", "dungeons/dungeons/crypt"] {
            assert!(level_path(bad).is_none(), "{bad}");
        }
    }
}

#[cfg(test)]
mod packed_tests {
    use super::*;

    #[test]
    fn faces_and_shading_pack_into_one_number() {
        // the order the shader's tables follow: +X, -X, +Z, -Z, +Y, -Y
        for (i, (dir, udir, vdir)) in FACES.iter().enumerate() {
            let n = dir.as_vec3().to_array();
            assert_eq!(pack_face(n, 1.0) & 7, i as u32);
            // and every face's tangent is +u with handedness -1, as block_vertex.wesl has it
            assert!(dir.as_vec3().cross(*udir).dot(*vdir) < 0.0, "face {i}");
        }
        assert_eq!(pack_face([0.0, 1.0, 0.0], 0.55) >> 8, 140);
        assert_eq!(pack_face([0.0, -1.0, 0.0], 2.0) >> 8, 255, "clamped");
    }

    #[test]
    fn the_packed_mesh_has_four_attributes_and_nothing_else() {
        // a face three blocks wide and two high, of material slot 5
        let m = MeshData {
            pos: vec![[0.0; 3]; 4],
            nrm: vec![[1.0, 0.0, 0.0]; 4],
            uv: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.25, 0.5]],
            tan: vec![[0.0, 0.0, -1.0, -1.0]; 4],
            col: vec![[0.82, 0.82, 0.82, 1.0]; 4],
            idx: vec![0, 1, 2, 0, 2, 3],
            local: vec![[0, 0], [3, 0], [3, 2], [0, 2]],
            slot: vec![5; 4],
            mood: vec![0; 4],
            ..Default::default()
        };
        let mesh = m.into_packed_mesh();
        let ids: Vec<_> = mesh.attributes().map(|(a, _)| a.id).collect();
        assert_eq!(ids.len(), 4, "position, slot, face and light");
        assert!(mesh.attribute(ATTRIBUTE_BLOCK_LIGHT).is_some());
        assert!(mesh.attribute(Mesh::ATTRIBUTE_POSITION).is_some());
        let Some(bevy::mesh::VertexAttributeValues::Uint32(slot)) = mesh.attribute(ATTRIBUTE_BLOCK_SLOT) else { panic!("slot") };
        assert_eq!(slot[2], 5);
        let Some(bevy::mesh::VertexAttributeValues::Uint32(f)) = mesh.attribute(ATTRIBUTE_BLOCK_FACE) else { panic!("face") };
        // +X face, shading 209, 3 blocks along u and 2 along v at the far corner
        assert_eq!(f[2], 209 << 8 | 3 << 16 | 2 << 22);
        // 12 + 4 + 4 + 4 bytes a vertex
        assert_eq!(mesh.get_vertex_size(), 24);
    }

    fn palette() -> Palette {
        Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json")
    }

    /// The top faces of a packed opaque mesh, as (char, sky-exposed, area in blocks).
    fn top_faces(mesh: &Mesh) -> Vec<(u32, u32, u32)> {
        let Some(bevy::mesh::VertexAttributeValues::Uint32(f)) = mesh.attribute(ATTRIBUTE_BLOCK_FACE) else { panic!("face") };
        // a quad's four vertices come together, and the largest place across it is its size
        f.chunks(4)
            .filter(|q| q[0] & 7 == 4)
            .map(|q| {
                let w = q.iter().map(|v| (*v >> 16) & 63).max().unwrap_or(0);
                let h = q.iter().map(|v| (*v >> 22) & 63).max().unwrap_or(0);
                ((q[0] >> 28) & 3, (q[0] >> 30) & 1, w * h)
            })
            .collect()
    }

    /// The atlas's rectangles and the material index, as `setup` builds them.
    fn index_and_rects() -> (HashMap<String, [f32; 4]>, MaterialIndex) {
        let (_, mats, atlas) = test_tables();
        (atlas.rects, mats)
    }

    /// A one-block level with a block made from `json` (a `BlockDef`), meshed without merging.
    fn lone_block_mesh(json: &str, rects: &HashMap<String, [f32; 4]>, materials: &MaterialIndex) -> MeshData {
        let def: BlockDef = serde_json::from_str(json).expect("block def");
        let pal = Palette { size: 0.25, defs: vec![def] };
        let cells: HashMap<IVec3, u16> = [(IVec3::ZERO, 1)].into();
        mesh_level(&cells, &pal, rects, materials).opaque
    }

    /// The slot of every vertex whose normal is `n` (four per face).
    fn slot_of_normal(m: &MeshData, n: [f32; 3]) -> Vec<u32> {
        m.nrm.iter().zip(&m.slot).filter(|(nn, _)| **nn == n).map(|(_, s)| *s).collect()
    }

    #[test]
    fn face_names_pick_their_material_slot() {
        let mats = MaterialIndex::parse(r#"{"version": 1, "materials": [{"name": "mat_a", "layer": 0}, {"name": "mat_b", "layer": 1}, {"name": "mat_c", "layer": 2}]}"#).expect("index");
        // the top names mat_a and the sides mat_b; the block's own material (mat_c) is the fallback
        let m = lone_block_mesh(r#"{"name": "turf", "top": "mat_a", "side": "mat_b", "material": "mat_c"}"#, &HashMap::new(), &mats);
        assert_eq!(m.faces(), 6, "every face is named as a material");
        assert!(slot_of_normal(&m, [0.0, 1.0, 0.0]).iter().all(|s| *s == 0), "top: mat_a");
        for n in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]] {
            let s = slot_of_normal(&m, n);
            assert_eq!(s.len(), 4, "a side is one face");
            assert!(s.iter().all(|s| *s == 1), "side: mat_b");
        }
    }

    #[test]
    fn a_block_with_only_a_material_takes_it_on_every_face() {
        let mats = MaterialIndex::parse(r#"{"version": 1, "materials": [{"name": "mat_c", "layer": 0}]}"#).expect("index");
        let rects = HashMap::from([("stone".to_string(), [0.0, 0.0, 1.0, 1.0])]);
        let m = lone_block_mesh(r#"{"name": "rock", "top": "stone", "material": "mat_c"}"#, &rects, &mats);
        assert_eq!(m.faces(), 6);
        assert!(m.slot.iter().all(|s| *s == 0), "the face names are not materials, so every face takes mat_c");
    }

    #[test]
    fn a_face_named_neither_in_the_atlas_nor_the_index_is_not_drawn() {
        let m = lone_block_mesh(r#"{"name": "ghost", "top": "nothing_here"}"#, &HashMap::new(), &MaterialIndex::empty());
        assert_eq!(m.faces(), 0);
    }

    #[test]
    fn mood_packs_into_the_top_bits_and_leaves_the_rest() {
        let base = pack_face([0.0, 1.0, 0.0], 1.0) | 63 << 16 | 63 << 22;
        for mood in 0..=255u8 {
            let f = with_mood(base, mood);
            assert_eq!(f >> 28, u32::from(mood & 15), "mood {mood}");
            assert_eq!(f & 0x0FFF_FFFF & !WET_BITS & !CHARGED_BIT, base, "mood {mood}: the face, shade and place are untouched");
            assert_eq!((f >> 3) & 3, u32::from((mood >> 4) & 3), "mood {mood}: the wet level");
        }
        // char in bits 28-29, the sky-exposed top in 30, snow in 31
        let charred = with_mood(0, 0b1011);
        assert_eq!((charred >> 28) & 3, 3);
        assert_eq!((charred >> 30) & 1, 0);
        assert_eq!(charred >> 31, 1);
        assert_eq!((with_mood(0, 0b0100) >> 30) & 1, 1);
        // wet level 3 in bits 4-5 of the mood: face bits 3-4, nothing else
        assert_eq!(with_mood(0, 0b11_0000), 0b11 << 3);
    }

    #[test]
    fn wet_bits_pack_beside_the_face_shade_place_and_mood() {
        // every face, a few shades and places, every mood: each field reads back as written
        let normals = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0]];
        for (fi, n) in normals.into_iter().enumerate() {
            for shade in [0.0f32, 0.55, 1.0] {
                for (u, v) in [(0u32, 0u32), (1, 2), (63, 63)] {
                    let base = pack_face(n, shade) | u << 16 | v << 22;
                    for mood in 0..64u8 {
                        let f = with_mood(base, mood);
                        assert_eq!(f & 7, fi as u32, "face");
                        assert_eq!((f >> 8) & 255, (shade * 255.0).round() as u32, "shade");
                        assert_eq!((f >> 16) & 63, u, "place along u");
                        assert_eq!((f >> 22) & 63, v, "place along v");
                        assert_eq!((f >> 28) & 3, u32::from(mood & 3), "char");
                        assert_eq!((f >> 30) & 1, u32::from((mood >> 2) & 1), "sky");
                        assert_eq!(f >> 31, u32::from((mood >> 3) & 1), "snow");
                        assert_eq!((f >> 3) & 3, u32::from((mood >> 4) & 3), "wet");
                        assert_eq!((f >> 5) & 7, 0, "bits 5-7 are not used");
                    }
                }
            }
        }
    }

    #[test]
    fn the_charged_bit_is_face_bit_6_and_with_mood_sets_and_clears_it() {
        let base = pack_face([0.0, 1.0, 0.0], 0.5) | 3 << 16 | 2 << 22;
        assert_eq!(CHARGED_BIT, 1 << 6, "bit 6 is free (5 is the shaped flag, 7 is unused)");
        let lit = with_mood(base, 0b100_0000);
        assert_eq!(lit & CHARGED_BIT, CHARGED_BIT, "a charged mood sets the bit");
        assert_eq!(with_mood(0, 0b100_0000), CHARGED_BIT, "and nothing else");
        // the other moods keep it out, and a later mood that is charged sets it again
        assert_eq!(with_mood(lit, 0) & CHARGED_BIT, 0, "a mood without charge clears it");
        assert_eq!(with_mood(lit, 0b100_1011) & CHARGED_BIT, CHARGED_BIT, "it survives a mood that keeps it");
        assert_eq!(with_mood(lit, 0b100_1011), with_mood(base, 0b100_1011), "the same mood gives the same word, whatever was set before");
        assert_eq!(with_mood(0, 0x80), 0, "bit 7 of the mood is not used");
    }

    #[test]
    fn a_charged_block_sets_its_faces_bit_and_only_its_faces() {
        let pal = palette();
        let (rects, mats) = index_and_rects();
        let stone = pal.id("stone").unwrap();
        // a 3 x 3 floor, its middle block charged (mood bit 6): its top and bottom are lit, its
        // sides are hidden by the floor's other blocks, and no other block's face is
        let at = |p: IVec3| if (0..3).contains(&p.x) && (0..3).contains(&p.z) && p.y == 0 { stone } else { 0 };
        let cells: Vec<_> = (0..3).flat_map(|z| (0..3).map(move |x| (IVec3::new(x, 0, z), stone))).collect();
        let mood = |p: IVec3| if p == IVec3::new(1, 0, 1) { 0b100_0000 } else { 0 };
        let mesh = mesh_cells(cells, at, mood, &pal, &rects, &mats, true).opaque.into_packed_mesh();
        let Some(bevy::mesh::VertexAttributeValues::Uint32(f)) = mesh.attribute(ATTRIBUTE_BLOCK_FACE) else { panic!("face") };
        let quads: Vec<&[u32]> = f.chunks(4).collect();
        let lit: Vec<_> = quads.iter().filter(|q| q[0] & CHARGED_BIT != 0).collect();
        assert!(lit.iter().all(|q| q.iter().all(|v| v & CHARGED_BIT != 0)), "a quad's four vertices agree");
        let lit_tops = lit.iter().filter(|q| q[0] & 7 == 4).count();
        assert_eq!(lit_tops, 1, "the charged block's top is lit");
        assert!(lit.len() < quads.len(), "and most faces are not");
    }

    #[test]
    fn a_charred_top_does_not_merge_and_the_mood_is_packed() {
        let pal = palette();
        let (rects, mats) = index_and_rects();
        let stone = pal.id("stone").unwrap();
        // a 3 x 3 floor, its middle block charred (char 3 is the mood's bits 0-1)
        let at = |p: IVec3| if (0..3).contains(&p.x) && (0..3).contains(&p.z) && p.y == 0 { stone } else { 0 };
        let cells: Vec<_> = (0..3).flat_map(|z| (0..3).map(move |x| (IVec3::new(x, 0, z), stone))).collect();
        let mood = |p: IVec3| if p == IVec3::new(1, 0, 1) { 3 } else { 0 };
        let mesh = mesh_cells(cells, at, mood, &pal, &rects, &mats, true).opaque.into_packed_mesh();
        let tops = top_faces(&mesh);
        let charred: Vec<_> = tops.iter().filter(|t| t.0 == 3).collect();
        assert_eq!(charred.len(), 1, "the charred block's top is its own face");
        assert_eq!(*charred[0], (3, 1, 1), "one block, open to the sky");
        let plain: Vec<_> = tops.iter().filter(|t| t.0 == 0).collect();
        assert_eq!(plain.iter().map(|t| t.2).sum::<u32>(), 8, "the other eight blocks' tops");
        assert!(plain.len() < 8, "and they still merge: {} faces", plain.len());
        assert!(tops.iter().all(|t| t.1 == 1), "every top on an open floor is open to the sky");
    }

    #[test]
    fn a_wet_top_does_not_merge_with_dry_ones_but_a_level_does_merge() {
        let pal = palette();
        let (rects, mats) = index_and_rects();
        let stone = pal.id("stone").unwrap();
        let at = |p: IVec3| if (0..3).contains(&p.x) && (0..3).contains(&p.z) && p.y == 0 { stone } else { 0 };
        let cells = || (0..3).flat_map(|z| (0..3).map(move |x| (IVec3::new(x, 0, z), stone)));
        // the top faces as (wet level, area in blocks), smallest first
        let wet_tops = |mesh: &Mesh| {
            let Some(bevy::mesh::VertexAttributeValues::Uint32(f)) = mesh.attribute(ATTRIBUTE_BLOCK_FACE) else { panic!("face") };
            let mut out: Vec<(u32, u32)> = f
                .chunks(4)
                .filter(|q| q[0] & 7 == 4)
                .map(|q| {
                    let w = q.iter().map(|v| (*v >> 16) & 63).max().unwrap_or(0);
                    let h = q.iter().map(|v| (*v >> 22) & 63).max().unwrap_or(0);
                    ((q[0] >> 3) & 3, w * h)
                })
                .collect();
            out.sort();
            out
        };
        // the middle block wet to level 3 and the corner to level 1: each is its own face, and
        // the seven dry tops merge into fewer faces than blocks
        let mood = |p: IVec3| match p.to_array() {
            [1, 0, 1] => 3 << 4,
            [0, 0, 0] => 1 << 4,
            _ => 0,
        };
        let mesh = mesh_cells(cells(), at, mood, &pal, &rects, &mats, true).opaque.into_packed_mesh();
        let tops = wet_tops(&mesh);
        assert!(tops.contains(&(3, 1)), "the level 3 top is one block: {tops:?}");
        assert!(tops.contains(&(1, 1)), "the level 1 top is one block: {tops:?}");
        let dry: Vec<_> = tops.iter().filter(|t| t.0 == 0).collect();
        assert_eq!(dry.iter().map(|t| t.1).sum::<u32>(), 7, "the dry tops");
        assert!(dry.len() < 7, "and they still merge: {} faces", dry.len());
        // the same level everywhere: one top over the whole floor
        let same = |_: IVec3| 2 << 4;
        let tops = wet_tops(&mesh_cells(cells(), at, same, &pal, &rects, &mats, true).opaque.into_packed_mesh());
        assert_eq!(tops, vec![(2, 9)], "one face for a level");
        // and the sides of the wet blocks carry no wet level (the first vertex of each quad)
        let Some(bevy::mesh::VertexAttributeValues::Uint32(f)) = mesh.attribute(ATTRIBUTE_BLOCK_FACE) else { panic!("face") };
        let wet_sides = f.chunks(4).filter(|q| q[0] & 7 != 4 && (q[0] >> 3) & 3 != 0).count();
        assert_eq!(wet_sides, 0, "a side face carries a wet level");
    }

    /// The light word of every vertex of a packed mesh (`ATTRIBUTE_BLOCK_LIGHT`).
    fn light_words(mesh: &Mesh) -> Vec<u32> {
        let Some(bevy::mesh::VertexAttributeValues::Uint32(l)) = mesh.attribute(ATTRIBUTE_BLOCK_LIGHT) else { panic!("light") };
        l.clone()
    }

    /// A face carries the light of the **air in front of it**, not of its own block. Light stops at
    /// a block that blocks it, so a block's own cell is dark: a face lit from it draws black in a
    /// lamplit room, which is exactly what the first build of the light field did
    /// (docs/design/light.md 2.7).
    #[test]
    fn a_face_carries_the_light_of_the_air_in_front_of_it() {
        let pal = palette();
        let (rects, mats) = index_and_rects();
        let stone = pal.id("stone").unwrap();
        // a 3 x 3 floor. The air cell over the middle block is lit (sky 15, block 0: the byte is
        // 0xF0); every block cell, as in a real world, is dark.
        let at = |p: IVec3| if (0..3).contains(&p.x) && (0..3).contains(&p.z) && p.y == 0 { stone } else { 0 };
        let cells: Vec<_> = (0..3).flat_map(|z| (0..3).map(move |x| (IVec3::new(x, 0, z), stone))).collect();
        let light = |p: IVec3| if p == IVec3::new(1, 1, 1) { 0xF0 << 8 } else { 0 };
        let mesh = mesh_cells(cells, at, light, &pal, &rects, &mats, true).opaque.into_packed_mesh();
        let words = light_words(&mesh);
        assert_eq!(words.len(), mesh.count_vertices(), "one light word a vertex");
        // only the top of the middle block looks into that cell: four vertices, not eight (its
        // bottom looks into the dark cell underneath)
        assert_eq!(words.iter().filter(|w| **w == 0xF0).count(), 4, "the top under the lit air");
        assert!(words.iter().all(|w| *w == 0 || *w == 0xF0), "and nothing else: {words:?}");
    }

    #[test]
    fn faces_merge_only_when_their_lights_share_a_bucket() {
        let pal = palette();
        let (rects, mats) = index_and_rects();
        let stone = pal.id("stone").unwrap();
        let at = |p: IVec3| if (0..3).contains(&p.x) && (0..3).contains(&p.z) && p.y == 0 { stone } else { 0 };
        let cells = || (0..3).flat_map(|z| (0..3).map(move |x| (IVec3::new(x, 0, z), stone)));
        // only the first column (x = 0) has this light; the other six blocks have none
        let column = |light: u8| move |p: IVec3| if p.x == 0 { u16::from(light) << 8 } else { 0 };
        let tops = |light: u8| top_faces(&mesh_cells(cells(), at, column(light), &pal, &rects, &mats, true).opaque.into_packed_mesh()).len();
        assert_eq!(tops(0), 1, "no light at all: the floor's nine tops are one face");
        // 0x03 has the top two bits of each nibble at 0, as 0 has: the column merges
        assert_eq!(tops(0x03), 1, "light in the same bucket still merges");
        // 0x04 has bit 2 set (the block nibble's top two bits are 01): the column is a face of its own,
        // and the other six blocks a second
        assert_eq!(tops(0x04), 2, "light in another bucket does not merge");
        // the sky nibble's top bits are the byte's bits 6-7: 0x40 is sky 4, another bucket
        assert_eq!(tops(0x40), 2, "and neither does sky light");
    }

    #[test]
    fn zero_light_adds_no_faces_and_is_carried_as_zero() {
        let pal = palette();
        let (rects, mats) = index_and_rects();
        let stone = pal.id("stone").unwrap();
        let at = |p: IVec3| if (0..3).contains(&p.x) && (0..3).contains(&p.z) && p.y == 0 { stone } else { 0 };
        let cells = || (0..3).flat_map(|z| (0..3).map(move |x| (IVec3::new(x, 0, z), stone)));
        // what the avatar passes (`|_| 0`): every light word is 0
        let zero = mesh_cells(cells(), at, |_| 0, &pal, &rects, &mats, true).opaque.into_packed_mesh();
        assert!(light_words(&zero).iter().all(|w| *w == 0));
        // light whose key is all zero (0x03) gives the same faces: the light word is the only difference
        let dim = mesh_cells(cells(), at, |_| 0x03 << 8, &pal, &rects, &mats, true).opaque.into_packed_mesh();
        let face_words = |m: &Mesh| {
            let Some(bevy::mesh::VertexAttributeValues::Uint32(f)) = m.attribute(ATTRIBUTE_BLOCK_FACE) else { panic!("face") };
            f.clone()
        };
        assert_eq!(face_words(&zero), face_words(&dim), "the same faces, face word for face word");
        assert_eq!(zero.count_vertices(), dim.count_vertices());
    }

    #[test]
    fn a_top_under_a_roof_is_not_open_to_the_sky() {
        let pal = palette();
        let (rects, mats) = index_and_rects();
        let stone = pal.id("stone").unwrap();
        let mut cells: Vec<(IVec3, u16)> = (0..3).flat_map(|z| (0..3).map(move |x| (IVec3::new(x, 0, z), stone))).collect();
        // a roof over the middle block only, five blocks up
        cells.push((IVec3::new(1, 5, 1), stone));
        let solid = cells.clone();
        let at = move |p: IVec3| if solid.iter().any(|(q, _)| *q == p) { stone } else { 0 };
        let mesh = mesh_cells(cells, at, |_| 0, &pal, &rects, &mats, true).opaque.into_packed_mesh();
        let tops = top_faces(&mesh);
        let under: u32 = tops.iter().filter(|t| t.1 == 0).map(|t| t.2).sum();
        let open: u32 = tops.iter().filter(|t| t.1 == 1).map(|t| t.2).sum();
        // the floor under the roof; the other eight floor tops and the roof's own top
        assert_eq!((under, open), (1, 9));
    }
}

#[cfg(test)]
mod merge_tests {
    use super::*;

    fn level(name: &str) -> (Palette, MaterialIndex, HashMap<String, [f32; 4]>, HashMap<IVec3, u16>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (pal, mats, atlas) = test_tables();
        let text = std::fs::read_to_string(root.join(format!("data/levels/{name}.json"))).unwrap();
        let cells = load_level(&text, &pal).unwrap();
        (pal, mats, atlas.rects, cells)
    }

    #[test]
    fn merging_draws_the_same_surface_with_far_fewer_faces() {
        // the yard is flat and built (most faces merge); the islands are crags, where shaded
        // corners keep faces apart so the shading stays right
        for (name, at_least) in [("yard", 0.6), ("islands", 0.2)] {
            let (pal, mats, rects, cells) = level(name);
            let mut keys: Vec<(IVec3, u16)> = cells.iter().map(|(p, b)| (*p, *b)).collect();
            keys.sort_by_key(|(p, _)| (p.y, p.z, p.x));
            let get = |p: IVec3| cells.get(&p).copied().unwrap_or(0);
            let each = mesh_cells(keys.clone(), get, |_| 0, &pal, &rects, &mats, false);
            let merged = mesh_cells(keys, get, |_| 0, &pal, &rects, &mats, true);
            // the same area of solid surface, in blocks
            let area = |m: &MeshData| -> f32 {
                m.idx.chunks(3).map(|t| {
                    let p = |i: u32| Vec3::from(m.pos[i as usize]);
                    (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length() / 2.0
                }).sum::<f32>() / (pal.size * pal.size)
            };
            let (a, b) = (area(&each.opaque), area(&merged.opaque));
            assert!((a - b).abs() < 0.5, "{name}: {a} vs {b}");
            // glass and water are untouched
            assert_eq!(each.glass.faces(), merged.glass.faces());
            assert_eq!(each.water.faces(), merged.water.faces());
            println!("{name}: {} faces each, {} merged ({:.0}% fewer)", each.opaque.faces(), merged.opaque.faces(),
                100.0 * (1.0 - merged.opaque.faces() as f32 / each.opaque.faces() as f32));
            assert!((merged.opaque.faces() as f32) < each.opaque.faces() as f32 * (1.0 - at_least), "{name}");
            // every merged face's place across it stays within what the vertex can hold
            assert!(merged.opaque.local.iter().all(|l| l[0] <= 32 && l[1] <= 32));
        }
    }
}

/// Shaped blocks in the mesher: their boxes' faces, the covered-side culls and the packed place.
#[cfg(test)]
mod shape_mesh_tests {
    use super::*;
    use vox_core::shape::{Facing, Shape};

    /// Cube (id 1), bottom slab (id 2) and north stairs (id 3), all with the material `mat_a`.
    fn palette() -> (Palette, HashMap<String, [f32; 4]>, MaterialIndex) {
        let mats = MaterialIndex::parse(r#"{"version": 1, "materials": [{"name": "mat_a", "layer": 0}]}"#).expect("index");
        let def = |shape: Option<Shape>| {
            let mut d: BlockDef = serde_json::from_str(r#"{"name": "b", "top": "mat_a", "side": "mat_a", "bottom": "mat_a", "material": "mat_a"}"#).expect("block def");
            d.shape = shape;
            d
        };
        let defs = vec![def(None), def(Some(Shape::slab(false))), def(Some(Shape::stairs(Facing::North, false)))];
        (Palette { size: 0.25, defs }, HashMap::new(), mats)
    }

    /// The opaque mesh of `cells`, merged or not.
    fn mesh(cells: &[(IVec3, u16)], merge: bool) -> MeshData {
        let (pal, rects, mats) = palette();
        let map: HashMap<IVec3, u16> = cells.iter().copied().collect();
        mesh_cells(cells.iter().copied(), |p| map.get(&p).copied().unwrap_or(0), |_| 0, &pal, &rects, &mats, merge).opaque
    }

    /// The quads whose normal is `n`, and whose four corners all sit at height `y` (metres) when given.
    fn quads(m: &MeshData, n: [f32; 3], y: Option<f32>) -> usize {
        m.nrm.chunks(4).zip(m.pos.chunks(4)).filter(|(ns, ps)| ns[0] == n && y.is_none_or(|y| ps.iter().all(|p| p[1] == y))).count()
    }

    const UP: [f32; 3] = [0.0, 1.0, 0.0];
    const DOWN: [f32; 3] = [0.0, -1.0, 0.0];

    #[test]
    fn a_cube_above_a_bottom_slab_keeps_its_bottom_and_the_slab_keeps_its_top() {
        let m = mesh(&[(IVec3::ZERO, 2), (IVec3::Y, 1)], false);
        assert_eq!(m.faces(), 12, "six faces for the slab and six for the cube: none is hidden");
        assert_eq!(quads(&m, DOWN, Some(0.25)), 1, "the cube's bottom faces the slab's top, which the slab does not cover");
        assert_eq!(quads(&m, UP, Some(0.125)), 1, "the slab's top is drawn");
    }

    #[test]
    fn a_slab_under_a_slab_keeps_its_top() {
        let m = mesh(&[(IVec3::ZERO, 2), (IVec3::Y, 2)], false);
        assert_eq!(m.faces(), 12);
        assert_eq!(quads(&m, UP, Some(0.125)), 1, "the lower slab's top is 8 sixteenths up, inside its cell: drawn");
        assert_eq!(quads(&m, DOWN, Some(0.25)), 1, "the upper slab's bottom is on the lower cell's edge, and a slab covers only its own bottom");
    }

    #[test]
    fn two_slabs_side_by_side_do_not_merge() {
        let m = mesh(&[(IVec3::ZERO, 2), (IVec3::X, 2)], true);
        assert_eq!(quads(&m, UP, Some(0.125)), 2, "two tops, one per slab");
        // the control: two cubes side by side make one merged top
        let c = mesh(&[(IVec3::ZERO, 1), (IVec3::X, 1)], true);
        assert_eq!(quads(&c, UP, None), 1);
    }

    #[test]
    fn stairs_draw_both_boxes_faces() {
        let (pal, _, _) = palette();
        assert_eq!(pal.shape(3).expect("stairs").boxes().len(), 2);
        assert_eq!(mesh(&[(IVec3::ZERO, 3)], false).faces(), 12, "six faces for each of the two boxes");
    }

    /// The palette of [`palette`] plus a fence (id 4) and a glass pane (id 5), which connect.
    fn connecting_palette() -> (Palette, HashMap<String, [f32; 4]>, MaterialIndex) {
        let (mut pal, rects, mats) = palette();
        let block = |json: &str| -> BlockDef { serde_json::from_str(json).expect("block def") };
        let mut fence = block(r#"{"name": "fence", "top": "mat_a", "side": "mat_a", "bottom": "mat_a", "material": "mat_a"}"#);
        fence.shape = Some(Shape::fence_post());
        fence.connect = Some(vox_core::shape::Connect::Fence);
        let mut pane = block(r#"{"name": "pane", "top": "mat_a", "side": "mat_a", "bottom": "mat_a", "material": "mat_a", "glass": true}"#);
        pane.shape = Some(Shape::pane_center());
        pane.connect = Some(vox_core::shape::Connect::Pane);
        pal.defs.push(fence);
        pal.defs.push(pane);
        (pal, rects, mats)
    }

    /// The quads of `m` whose four corners all lie in the plane x = `x` (metres).
    fn quads_in_plane_x(m: &MeshData, x: f32) -> usize {
        m.pos.chunks(4).filter(|ps| ps.iter().all(|p| (p[0] - x).abs() < 1e-6)).count()
    }

    #[test]
    fn a_fence_row_meshes_rails_across_the_seam_and_a_lone_fence_none() {
        let (pal, rects, mats) = connecting_palette();
        let seam = pal.size; // the edge between cell 0 and cell 1 along x
        let cells = [(IVec3::ZERO, 4), (IVec3::X, 4)];
        let map: HashMap<IVec3, u16> = cells.iter().copied().collect();
        let row = mesh_cells(cells.iter().copied(), |p| map.get(&p).copied().unwrap_or(0), |_| 0, &pal, &rects, &mats, false).opaque;
        // two rails (heights 6 to 9 and 12 to 15) end at the seam on each fence: four end faces
        assert_eq!(quads_in_plane_x(&row, seam), 4, "the rails of both fences meet at the seam");
        let lone = mesh_cells([(IVec3::ZERO, 4)], |p| if p == IVec3::ZERO { 4 } else { 0 }, |_| 0, &pal, &rects, &mats, false).opaque;
        assert_eq!(quads_in_plane_x(&lone, seam), 0, "a lone fence is a post with no rails");
        assert!(!lone.pos.is_empty(), "the post is drawn");
    }

    #[test]
    fn a_glass_pane_meshes_into_the_glass_mesh() {
        let (pal, rects, mats) = connecting_palette();
        let m = mesh_cells([(IVec3::ZERO, 5)], |p| if p == IVec3::ZERO { 5 } else { 0 }, |_| 0, &pal, &rects, &mats, false);
        assert!(!m.glass.pos.is_empty(), "the pane is drawn with the glass");
        assert!(m.opaque.pos.is_empty(), "and not with the opaque blocks");
    }

    /// A full cube's mesh does not depend on the shape table: the same cells with every shape
    /// cleared are identical, field for field, merged and not.
    #[test]
    fn full_cubes_mesh_the_same_with_or_without_shapes() {
        let (pal, rects, mats) = palette();
        let cells: Vec<(IVec3, u16)> = (0..3).flat_map(|x| (0..2).flat_map(move |y| (0..3).map(move |z| (IVec3::new(x, y, z), 1)))).collect();
        let map: HashMap<IVec3, u16> = cells.iter().copied().collect();
        let get = |p: IVec3| map.get(&p).copied().unwrap_or(0);
        let with = MeshTables::new(&pal, &rects, &mats);
        let mut without = MeshTables::new(&pal, &rects, &mats);
        without.shapes = vec![None; without.shapes.len()];
        for merge in [false, true] {
            let a = mesh_cells_with_tables(cells.iter().copied(), get, |_| 0, &with, merge).opaque;
            let b = mesh_cells_with_tables(cells.iter().copied(), get, |_| 0, &without, merge).opaque;
            assert!(a.faces() > 0);
            assert_eq!(a.pos, b.pos, "merge {merge}: pos");
            assert_eq!(a.nrm, b.nrm, "merge {merge}: nrm");
            assert_eq!(a.uv, b.uv, "merge {merge}: uv");
            assert_eq!(a.tan, b.tan, "merge {merge}: tan");
            assert_eq!(a.col, b.col, "merge {merge}: col");
            assert_eq!(a.idx, b.idx, "merge {merge}: idx");
            assert_eq!(a.local, b.local, "merge {merge}: local");
            assert_eq!(a.slot, b.slot, "merge {merge}: slot");
            assert_eq!(a.mood, b.mood, "merge {merge}: mood");
            assert!(a.sub.iter().all(|s| !s), "merge {merge}: no cube is a shaped face");
        }
    }

    /// A slab on a block edge that crosses a metre (block 3 runs 0.75 to 1.0 m): every vertex of
    /// its top gives the same origin in the shader's terms (`pos - place`), so the texture is
    /// continuous across the face.
    #[test]
    fn a_shaped_face_places_its_vertices_from_one_whole_block_corner() {
        let m = mesh(&[(IVec3::new(3, 0, 0), 2)], false);
        let tops: Vec<usize> = m.nrm.iter().enumerate().filter(|(_, n)| **n == UP).map(|(i, _)| i).collect();
        assert_eq!(tops.len(), 4);
        for &i in &tops {
            assert!(m.sub[i], "a shaped face is flagged");
            // the shader's `place * BLOCK_M / 16`, subtracted from the position
            let origin_x = m.pos[i][0] - f32::from(m.local[i][0]) * 0.25 / 16.0;
            let origin_z = m.pos[i][2] - f32::from(m.local[i][1]) * 0.25 / 16.0;
            assert_eq!(origin_x, 0.75, "vertex {i}");
            assert_eq!(origin_z, 0.0, "vertex {i}");
        }
    }
}

/// The mesher as it was before the patch grids and the kind table, kept as the reference the
/// new one must equal. One change: the merge visits its (face, slice) groups in sorted order;
/// the old `HashMap` order differed from run to run, so there was no one order to match.
#[cfg(test)]
mod mesh_equality_tests {
    use super::*;

    #[allow(clippy::too_many_lines)]
    fn mesh_cells_reference(
        cells: impl IntoIterator<Item = (IVec3, u16)>,
        get: impl Fn(IVec3) -> u16,
        pal: &Palette,
        rects: &HashMap<String, [f32; 4]>,
        materials: &MaterialIndex,
        merge: bool,
    ) -> Meshes {
        // see-through: glass and water
        let clear = |id: u16| pal.def(id).is_some_and(|d| d.glass || d.liquid || d.flame);
        let liquid = |id: u16| pal.def(id).is_some_and(|d| d.liquid);
        let levels: Vec<u8> = std::iter::once(0).chain(pal.defs.iter().map(water_level)).collect();
        let solid_at = |p: IVec3| {
            let b = get(p);
            b != 0 && !clear(b)
        };
        let mut m = Meshes::default();
        let mut flames: Vec<IVec3> = Vec::new();
        let s = pal.size;
        // faces waiting to be merged: (face, slice) -> (u, v) across it -> (tile, shade)
        type Flat = HashMap<(usize, i32), HashMap<(i32, i32), (Tile, f32)>>;
        let mut flat: Flat = HashMap::new();
        for (p, id) in cells {
            let Some(def) = pal.def(id) else { continue };
            if def.flame {
                flames.push(p);
                continue;
            }
            for (fi, (dir, udir, vdir)) in FACES.into_iter().enumerate() {
                let n = p + dir;
                // hidden behind a solid block, or glass next to the same glass; water against water as
                // `mesh_cells_roofs` says
                let water = def.liquid;
                let above_water = water && liquid(get(p + IVec3::Y));
                match get(n) {
                    0 => {}
                    nb if water && liquid(nb) => {
                        if dir.y != 0 || above_water || !liquid(get(n + IVec3::Y)) {
                            continue;
                        }
                    }
                    nb if !clear(nb) => continue,
                    nb if nb == id => continue,
                    _ => {}
                }
                let strip = water && dir.y == 0 && liquid(get(n));
                let tile = match dir {
                    IVec3::Y => def.top.as_str(),
                    IVec3::NEG_Y => def.bottom(),
                    _ => match &def.side_covered {
                        Some(t) if solid_at(p + IVec3::Y) => t.as_str(),
                        _ => def.side(),
                    },
                };
                // the rule of `tiles()`: a face named as a material takes its slot (else the block's
                // material, else 0) and is drawn with a zero rect; any other name needs its atlas rect
                let named = materials.slot(tile);
                let slot = named.unwrap_or_else(|| def.material.as_deref().and_then(|m| materials.slot(m)).unwrap_or(0));
                let rect = match (rects.get(tile).copied(), named) {
                    (Some(rect), _) => rect,
                    (None, Some(_)) => [0.0; 4],
                    (None, None) => continue,
                };
                let r = Tile { slot, rect };
                let nrm = dir.as_vec3();
                // corner shading: the blocks in front of the face around each corner
                let mut ao = [0.0f32; 4];
                for (k, (cu, cv)) in CORNERS.into_iter().enumerate() {
                    let side1 = n + (udir * cu).round().as_ivec3();
                    let side2 = n + (vdir * cv).round().as_ivec3();
                    let diag = n + (udir * cu + vdir * cv).round().as_ivec3();
                    let (a, b, c) = (solid_at(side1), solid_at(side2), solid_at(diag));
                    let occ = if a && b { 3 } else { a as u8 + b as u8 + c as u8 };
                    ao[k] = [1.0, 0.82, 0.68, 0.55][occ as usize];
                }
                let plain = !def.liquid && !def.glass;
                if merge && plain && ao.iter().all(|a| *a == ao[0]) {
                    // a candidate for merging: by its slice, and where it is across the face
                    let (u, v) = (p.as_vec3().dot(udir).round() as i32, p.as_vec3().dot(vdir).round() as i32);
                    flat.entry((fi, p.as_vec3().dot(nrm).round() as i32)).or_default().insert((u, v), (r, ao[0]));
                    continue;
                }
                let out = if def.liquid {
                    &mut m.water
                } else if def.glass {
                    &mut m.glass
                } else {
                    &mut m.opaque
                };
                let top = (p.y as f32 + 1.0) * s;
                let centre = (p.as_vec3() + Vec3::splat(0.5) + nrm * 0.5) * s;
                let corners = CORNERS.map(|(cu, cv)| {
                    let mut c = centre + (udir * cu + vdir * cv) * (s * 0.5);
                    if water {
                        let cb = c / s;
                        let grid = || (cb.x.round() as i32, cb.z.round() as i32);
                        if (c.y - top).abs() < 1e-4 && !above_water && !strip {
                            let (gx, gz) = grid();
                            c.y = water_corner(&get, &levels, p.y, gx, gz) * s;
                        }
                        if strip && (c.y - p.y as f32 * s).abs() < 1e-4 {
                            let (gx, gz) = grid();
                            c.y = water_corner(&get, &levels, p.y, gx, gz) * s;
                        }
                    }
                    c
                });
                quad(out, corners, (dir, udir, vdir), r, Place::Blocks([1, 1]), ao, (0, 0));
            }
        }
        // merge: the greedy way, row by row, each face as wide and then as tall as it can go
        let mut groups: Vec<_> = flat.into_iter().collect();
        groups.sort_by_key(|(k, _)| *k);
        for ((fi, slice), mut faces) in groups {
            let (dir, udir, vdir) = FACES[fi];
            let nrm = dir.as_vec3();
            let mut keys: Vec<(i32, i32)> = faces.keys().copied().collect();
            keys.sort_by_key(|(u, v)| (*v, *u));
            for (u0, v0) in keys {
                let Some(&(r, shade)) = faces.get(&(u0, v0)) else { continue };
                let same = |f: Option<&(Tile, f32)>| f.is_some_and(|(r2, s2)| *r2 == r && *s2 == shade);
                let mut w = 1;
                while w < 32 && same(faces.get(&(u0 + w, v0))) {
                    w += 1;
                }
                let mut h = 1;
                'grow: while h < 32 {
                    for du in 0..w {
                        if !same(faces.get(&(u0 + du, v0 + h))) {
                            break 'grow;
                        }
                    }
                    h += 1;
                }
                for dv in 0..h {
                    for du in 0..w {
                        faces.remove(&(u0 + du, v0 + dv));
                    }
                }
                // the block at (u, v) in this slice, and a corner of it
                let block = |u: i32, v: i32| nrm * slice as f32 + udir * u as f32 + vdir * v as f32;
                let corner = |b: Vec3, cu: f32, cv: f32| (b + Vec3::splat(0.5) + nrm * 0.5 + (udir * cu + vdir * cv) * 0.5) * s;
                let (u1, v1) = (u0 + w - 1, v0 + h - 1);
                let corners = [
                    corner(block(u0, v0), -1.0, -1.0),
                    corner(block(u1, v0), 1.0, -1.0),
                    corner(block(u1, v1), 1.0, 1.0),
                    corner(block(u0, v1), -1.0, 1.0),
                ];
                quad(&mut m.opaque, corners, (dir, udir, vdir), r, Place::Blocks([w as u8, h as u8]), [shade; 4], (0, 0));
            }
        }
        flame_patches(&mut m.flame, &flames, s);
        m
    }

    fn same_part(a: &MeshData, b: &MeshData, what: &str, colour: bool) {
        assert_eq!(a.pos, b.pos, "{what}: pos");
        assert_eq!(a.idx, b.idx, "{what}: idx");
        assert_eq!(a.nrm, b.nrm, "{what}: nrm");
        assert_eq!(a.uv, b.uv, "{what}: uv");
        assert_eq!(a.tan, b.tan, "{what}: tan");
        // the water's colour is its depth, flow and bits (docs/design/water.md section 8); the
        // reference mesher below still writes the old shade, so its own tests check that colour
        if colour {
            assert_eq!(a.col, b.col, "{what}: col");
        }
        assert_eq!(a.local, b.local, "{what}: local");
        assert_eq!(a.slot, b.slot, "{what}: slot");
    }

    fn same_meshes(a: &Meshes, b: &Meshes, merge: bool, water_colour: bool) {
        same_part(&a.opaque, &b.opaque, &format!("opaque (merge {merge})"), true);
        same_part(&a.glass, &b.glass, &format!("glass (merge {merge})"), true);
        same_part(&a.water, &b.water, &format!("water (merge {merge})"), water_colour);
        same_part(&a.flame, &b.flame, &format!("flame (merge {merge})"), true);
    }

    #[test]
    fn patch_mesher_equals_the_reference() {
        // the real palette and index: grass tops, dirt sides and stone tops are different layers, so
        // the merge keeps grass and stone apart; glass, water and fire keep their legacy tiles
        let (pal, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let (stone, grass, glass, water, water3, fire) = (
            pal.id("stone").unwrap(),
            pal.id("grass").unwrap(),
            pal.id("glass").unwrap(),
            pal.id("water").unwrap(),
            pal.id("water_3").unwrap(),
            pal.id("fire").unwrap(),
        );
        // a 40 x 40 x 40 field from -20 to 19 on each axis, from a seeded xorshift: a flat
        // slab (so faces merge), then random blocks with holes, as glass, water and fire too
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        const N: i32 = 40;
        let mut field = vec![0u16; (N * N * N) as usize];
        for y in 0..N {
            for z in 0..N {
                for x in 0..N {
                    let r = next();
                    let id = match (y, r % 100) {
                        (0..=3, 0..=94) => stone,
                        (0..=3, _) => 0,
                        (_, 0..=39) => 0,
                        (_, 40..=59) => stone,
                        (_, 60..=74) => grass,
                        (_, 75..=84) => glass,
                        (_, 85..=90) => water,
                        (_, 91..=94) => water3,
                        _ => fire,
                    };
                    field[((y * N + z) * N + x) as usize] = id;
                }
            }
        }
        let at = |p: IVec3| {
            let q = p + IVec3::splat(20);
            if q.cmpge(IVec3::ZERO).all() && q.cmplt(IVec3::splat(N)).all() { field[((q.y * N + q.z) * N + q.x) as usize] } else { 0 }
        };
        let mut cells = Vec::new();
        for y in -20..20 {
            for z in -20..20 {
                for x in -20..20 {
                    let p = IVec3::new(x, y, z);
                    if at(p) != 0 {
                        cells.push((p, at(p)));
                    }
                }
            }
        }
        for merge in [true, false] {
            let new = mesh_cells_with(cells.clone(), at, |_| 0, &pal, &rects, &mats, merge, false);
            let old = mesh_cells_reference(cells.clone(), at, &pal, &rects, &mats, merge);
            assert!(new.opaque.faces() > 1000 && new.glass.faces() > 0 && new.water.faces() > 0 && new.flame.faces() > 0);
            assert!(new.opaque.slot.contains(&0) && new.opaque.slot.contains(&1), "both slots are drawn");
            same_meshes(&new, &old, merge, false);
        }
    }

    /// The cached tables draw what the wrapper draws: the yard (a flat, built level), and some of
    /// the sea's chunks (with water; this region has no glass), merged and not.
    #[test]
    fn cached_tables_equal_the_wrapper_on_yard_and_sea() {
        let base = crate::files::base();
        let (pal, mats, atlas) = test_tables();
        let rects = atlas.rects;
        let tables = MeshTables::new(&pal, &rects, &mats);
        // a mood that changes from place to place, so the mood and roof bits are in the check
        let mood = |p: IVec3| u16::from((p.x.rem_euclid(16) as u8) | ((p.z.rem_euclid(2) as u8) << 3));

        let yard = load_level(&std::fs::read_to_string(base.join("data/levels/yard.json")).unwrap(), &pal).unwrap();
        let mut keys: Vec<(IVec3, u16)> = yard.iter().map(|(p, b)| (*p, *b)).collect();
        keys.sort_by_key(|(p, _)| (p.y, p.z, p.x));
        let get = |p: IVec3| yard.get(&p).copied().unwrap_or(0);
        for merge in [true, false] {
            let wrapper = mesh_cells(keys.clone(), get, mood, &pal, &rects, &mats, merge);
            let cached = mesh_cells_with_tables(keys.clone(), get, mood, &tables, merge);
            same_meshes(&cached, &wrapper, merge, true);
        }

        // the sea is 34 M blocks, too many for a test: a region of it, every ninth chunk of that
        let region = vox_core::Bounds { lo: [-256, -64, -256], hi: [256, 192, 256] };
        let sea = load_level_world(&std::fs::read_to_string(base.join("data/levels/sea.json")).unwrap(), &pal, Some(region)).unwrap();
        let mut chunks = sea.keys();
        chunks.sort_by_key(|k| (k.0[1], k.0[2], k.0[0]));
        let chunks: Vec<_> = chunks.into_iter().filter(|k| sea.chunk(*k).is_some_and(|c| !c.is_empty())).step_by(9).collect();
        let n = vox_core::CHUNK;
        let mut water = 0;
        for k in chunks {
            let (o, c) = (k.origin(), sea.chunk(k).unwrap());
            let mut cells = Vec::new();
            for y in 0..n {
                for z in 0..n {
                    for x in 0..n {
                        let p = [o[0] + x, o[1] + y, o[2] + z];
                        match c.get(p) {
                            0 => {}
                            id => cells.push((IVec3::from(p), id)),
                        }
                    }
                }
            }
            let get = |p: IVec3| sea.get(p.to_array());
            for merge in [true, false] {
                let wrapper = mesh_cells(cells.clone(), get, mood, &pal, &rects, &mats, merge);
                let cached = mesh_cells_with_tables(cells.clone(), get, mood, &tables, merge);
                same_meshes(&cached, &wrapper, merge, true);
                if merge {
                    water += cached.water.faces();
                }
            }
        }
        assert!(water > 0, "the sea region has water");
    }
}
