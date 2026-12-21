//! Block material arrays and the material index. A block pack's maps (colour, normal, height,
//! roughness, glow) are one texture array each, one layer per material, read from the KTX2 files
//! `ctt` writes (`docs/design/block-catalogue.md` section 5, `block-catalogue-spike-encoder.md`).
//! `decode_array` decodes one such file. `MaterialIndex` reads `data/materials.json`: one row per
//! material slot, with its array layer and how it looks. A variant is a row that shares its base's
//! layer (its photo) and has its own tint and values. The pack names, the format choice and
//! `PackList` reads a pack list (`packs.json`), and `load_packs` reads one size and format's three
//! packs from it, checked by hash before anything is decoded. `PackSwap` (run each frame by
//! `swap_packs`) reads the list and this device's packs and swaps them in for the fallback arrays,
//! then drops the fallback, so one size stays in memory. `network_set` reads the same three arrays from
//! the world's `vox-textures` pack, and `swap_packs` swaps in whichever set is read first.
//!
//! `build_fallback_arrays` builds the same three arrays on the CPU from the 128 px fallback PNGs
//! (the ones in git), and the table texture (`table_texels`) from the index. `BlockExt` binds them.

use std::{collections::HashSet, path::Path};

use bevy::{
    asset::{Assets, RenderAssetUsages},
    ecs::system::{Local, NonSendMut, Res, ResMut},
    image::{
        CompressedImageFormatSupport, CompressedImageFormats, Image, ImageAddressMode, ImageSampler, ImageSamplerDescriptor,
        ImageType,
    },
    math::Vec3,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension},
};
use serde::Deserialize;
use vox_core::signed_pack::{Kind as PackKind, Manifest, key_hex};

/// The most material slots one array holds: wgpu's default `max_texture_array_layers`.
pub const MAX_ROWS: usize = 256;

fn one() -> f32 {
    1.0
}
fn white() -> [f32; 3] {
    [1.0; 3]
}

/// One row of `data/materials.json`: a material slot, its array layer and its look. A missing
/// field takes the default of `blocks::BlockDef`: bump 1, tint white, the rest 0. Rows that share a
/// `layer` are a base and its variants: they read the same photos and differ by their values.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct MaterialRow {
    pub name: String,
    pub layer: u32,
    #[serde(default = "white")]
    pub tint: [f32; 3],
    #[serde(default = "one")]
    pub bump: f32,
    #[serde(default)]
    pub relief: f32,
    #[serde(default)]
    pub soak: f32,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default)]
    pub glow: f32,
    /// the base this material is a variant of (its photos are the base's); None for a base
    #[serde(default)]
    pub of: Option<String>,
    /// the average colour in linear light (the far field's colour)
    #[serde(default)]
    pub average: [f32; 3],
}

impl MaterialRow {
    fn is_finite(&self) -> bool {
        [self.bump, self.relief, self.soak, self.metallic, self.glow].iter().all(|v| v.is_finite())
            && self.tint.iter().chain(&self.average).all(|v| v.is_finite())
    }
}

#[derive(Deserialize)]
struct IndexFile {
    version: u32,
    materials: Vec<MaterialRow>,
}

/// The material index. A row is a material slot (its position is the slot a block's face names);
/// its `layer` is the array layer of its photo in every array of the pack. The layers are `0..layers`
/// with none missing; the first row with a layer is its base.
#[derive(Clone, Debug)]
pub struct MaterialIndex {
    rows: Vec<MaterialRow>,
    layers: usize,
}

/// The rule `tools/assets/materials.py` checks a name by: `^[a-z0-9_]+$`, the whole string. A name
/// is a file name under the materials folder, so anything else (a `/`, a `.`, an empty name) is
/// refused rather than read from outside the folder.
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

impl MaterialIndex {
    /// Reads an index. Refuses anything it cannot use: another version, more than `MAX_ROWS`
    /// rows, a layer that is not below the row count, layers with a gap (the layers used must be
    /// `0..n` with none missing), a name twice or a name outside `^[a-z0-9_]+$`, or a value that is
    /// not finite. The file comes from a pack, which is untrusted, so each check is needed.
    pub fn parse(text: &str) -> Result<MaterialIndex, String> {
        let f: IndexFile = serde_json::from_str(text).map_err(|e| format!("materials: {e}"))?;
        if f.version != 1 {
            return Err(format!("materials: version {} (this reader reads 1)", f.version));
        }
        if f.materials.len() > MAX_ROWS {
            return Err(format!("materials: {} rows, at most {MAX_ROWS}", f.materials.len()));
        }
        // A layer is below the row count: each layer has a row, so there are at most as many
        // layers as rows. A layer past the end is refused before it can index anything.
        let mut used = vec![false; f.materials.len()];
        for (i, row) in f.materials.iter().enumerate() {
            if !valid_name(&row.name) {
                return Err(format!("materials: name {:?} must match ^[a-z0-9_]+$", row.name));
            }
            match used.get_mut(row.layer as usize) {
                Some(u) => *u = true,
                None => return Err(format!("materials: {} is at layer {}, past the {} rows", row.name, row.layer, f.materials.len())),
            }
            if f.materials[..i].iter().any(|o| o.name == row.name) {
                return Err(format!("materials: the name {} is used twice", row.name));
            }
            if !row.is_finite() {
                return Err(format!("materials: {} has a value that is not finite", row.name));
            }
        }
        let layers = used.iter().position(|u| !u).unwrap_or(used.len());
        if used[layers..].iter().any(|u| *u) {
            return Err(format!("materials: no row has layer {layers}, so the layers have a gap"));
        }
        Ok(MaterialIndex { rows: f.materials, layers })
    }

    pub fn rows(&self) -> &[MaterialRow] {
        &self.rows
    }

    /// How many array layers the index has (the arrays' depth, and a pack's `layers`): its bases,
    /// since a variant shares its base's layer.
    pub fn layers(&self) -> usize {
        self.layers
    }

    /// The slot of a material, by name: its row's position. A block's face names a slot, and the
    /// shader reads the row's array layer from the table (`table_texels`).
    pub fn slot(&self, name: &str) -> Option<u32> {
        self.rows.iter().position(|r| r.name == name).map(|i| i as u32)
    }

    pub fn row(&self, slot: u32) -> Option<&MaterialRow> {
        self.rows.get(slot as usize)
    }

    /// The colour map a material's picture is drawn from, and the tint it is drawn with. A variant
    /// has no photo of its own: it reads its base's (`of`) and is tinted by its own `tint`, as the
    /// block shader tints it. A base is its own photo with no tint. `None` for a name not in the index.
    pub fn photo(&self, name: &str) -> Option<(&str, [f32; 3])> {
        let row = self.rows.iter().find(|r| r.name == name)?;
        Some(match &row.of {
            Some(base) => (base.as_str(), row.tint),
            None => (row.name.as_str(), white()),
        })
    }

    /// An index with no rows (no `data/materials.json`): the dummy arrays and table.
    pub fn empty() -> MaterialIndex {
        MaterialIndex { rows: Vec::new(), layers: 0 }
    }
}

/// Decodes a KTX2 file as a texture array for a `2d_array` binding (`BlockExt`).
///
/// `supported` is the GPU's compressed formats (`CompressedImageFormatSupport` in the main world,
/// set by the render plugin). `srgb` is passed to Bevy's loader, which uses it for ASTC only
/// (the spike's notes); BC and raw formats take their format from the file.
pub fn decode_array(bytes: &[u8], supported: CompressedImageFormats, srgb: bool) -> Result<Image, String> {
    // Repeat addressing: a face's texture continues across the block, and merged faces rely on
    // it (the UV is a function of position, not of the face's corner).
    let sampler = ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        // 8x anisotropic: ground at grazing angles (the legacy atlas already had 8x); needs linear filters
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    };
    let mut image = Image::from_buffer(
        bytes,
        ImageType::Extension("ktx2"),
        supported,
        srgb,
        ImageSampler::Descriptor(sampler),
        RenderAssetUsages::default(),
    )
    .map_err(|e| format!("ktx2 array: {e}"))?;
    // A file with layerCount 0 is one layer (Bevy reads it as `max(1)`), and Bevy then leaves the
    // view's dimension unset, so the view is a plain 2D one. A `2d_array` binding needs a
    // `2d_array` view, so set it for one layer as well as for several (Bevy sets it for two or
    // more by itself).
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..Default::default()
    });
    Ok(image)
}

/// The format a pack's files are built in, as the name in their file names (`colour.256.bc.ktx2`).
/// `Raw` is the uncompressed fallback that every GPU reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackFormat {
    /// BCn: BC7 for colour and data, BC5 for normals
    Bc,
    /// ASTC 4x4
    Astc,
    /// uncompressed RGBA8 (RG8 for normals)
    Raw,
}

impl PackFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            PackFormat::Bc => "bc",
            PackFormat::Astc => "astc",
            PackFormat::Raw => "raw",
        }
    }
}

/// The best format the GPU reads: `bc`, then `astc`, else `raw`. The design also lists `etc2`
/// (`block-catalogue.md`, section 5), but no ETC2 pack is built, so a GPU that reads only ETC2
/// takes `raw`. Only the flags for BC and ASTC are checked; the rest of the support set is not
/// used here.
pub fn pick_format(s: CompressedImageFormats) -> PackFormat {
    if s.contains(CompressedImageFormats::BC) {
        PackFormat::Bc
    } else if s.contains(CompressedImageFormats::ASTC_LDR) {
        PackFormat::Astc
    } else {
        PackFormat::Raw
    }
}

/// The texture sizes a pack comes in, in pixels. 128 is the fallback that is always in git.
pub const SIZES: [u32; 4] = [128, 256, 512, 1024];

/// The nearest size in [`SIZES`] not above `px`, and never below 128.
pub fn clamp_px(px: u32) -> u32 {
    SIZES.iter().rev().copied().find(|&s| s <= px).unwrap_or(SIZES[0])
}

/// The size a pack is drawn at in `fmt`. Raw (a GPU without BC or ASTC, such as Firefox's WebGPU)
/// stores three to four bytes a texel where BC and ASTC store about one, so raw packs are built only
/// at 128 and 256 (block-catalogue.md section 4; the raw set is about 131 MB at 256 and 33 MB at
/// 128, section 2): the browser draws raw at 128 ("Firefox and mobile 128", section 5), and a
/// native GPU without BC, which is rare, at most 256.
pub fn effective_px(px: u32, fmt: PackFormat) -> u32 {
    effective_px_on(px, fmt, cfg!(target_arch = "wasm32"))
}

/// [`effective_px`] with the platform given, so both cases are tested on any target.
fn effective_px_on(px: u32, fmt: PackFormat, browser: bool) -> u32 {
    let px = clamp_px(px);
    match fmt {
        PackFormat::Raw if browser => SIZES[0],
        PackFormat::Raw => px.min(SIZES[1]),
        PackFormat::Bc | PackFormat::Astc => px,
    }
}

/// The most packs one list holds: three maps for each of the sizes and formats that exist.
const MAX_PACKS: usize = 3 * SIZES.len() * 3;

/// The largest pack file: the pack format's own limit for this build (256 MiB native, 128 MiB in the
/// browser, `vox_core::signed_pack::max_file_bytes`). Packs are read whole, so a list that names a bigger one
/// is refused. A 1024 px array of all 79 layers is about 90 MB on disk (zstd), so a lower limit
/// here refused the desktop's whole list.
const MAX_PACK_BYTES: u64 = vox_core::signed_pack::max_file_bytes();

/// The map a pack holds, as `packs.json` names it. Colour is read as sRGB; the other two are data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackMap {
    Colour,
    Normal,
    Data,
}

/// One pack in a list: a KTX2 file named by the BLAKE3 hash of its bytes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PackEntry {
    pub blake3: String,
    pub bytes: u64,
    pub format: PackFormat,
    pub layers: u32,
    pub map: PackMap,
    pub size: u32,
}

#[derive(Deserialize)]
struct PackListFile {
    version: u32,
    materials: usize,
    packs: Vec<PackEntry>,
}

/// The packs a build wrote (`packs.json`): which file holds which map at which size and format.
#[derive(Clone, Debug, PartialEq)]
pub struct PackList {
    materials: usize,
    packs: Vec<PackEntry>,
}

/// A name is 64 lowercase hex digits: the BLAKE3 hash, as `blake3::Hash::to_hex` writes it.
fn valid_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl PackList {
    /// Reads a list. The file comes from a pack, which is untrusted, so it refuses: another version,
    /// a count of materials outside 1 to `MAX_ROWS`, more than `MAX_PACKS` packs, a name that is not
    /// 64 lowercase hex digits, a size of 0 or over `MAX_PACK_BYTES`, a size that is not in `SIZES`,
    /// a layer count that is not the list's materials, or a second pack for the same map, size and
    /// format. Unknown maps and formats fail in the decode.
    pub fn parse(text: &str) -> Result<PackList, String> {
        let f: PackListFile = serde_json::from_str(text).map_err(|e| format!("packs: {e}"))?;
        if f.version != 1 {
            return Err(format!("packs: version {} (this reader reads 1)", f.version));
        }
        if f.materials == 0 || f.materials > MAX_ROWS {
            return Err(format!("packs: {} materials, between 1 and {MAX_ROWS}", f.materials));
        }
        if f.packs.len() > MAX_PACKS {
            return Err(format!("packs: {} packs, at most {MAX_PACKS}", f.packs.len()));
        }
        for (i, p) in f.packs.iter().enumerate() {
            if !valid_hash(&p.blake3) {
                return Err(format!("packs: pack {i} name is not 64 lowercase hex digits"));
            }
            if p.bytes == 0 || p.bytes > MAX_PACK_BYTES {
                return Err(format!("packs: {} is {} bytes, between 1 and {MAX_PACK_BYTES}", p.blake3, p.bytes));
            }
            if !SIZES.contains(&p.size) {
                return Err(format!("packs: {} is size {}, not one of {SIZES:?}", p.blake3, p.size));
            }
            if p.layers as usize != f.materials {
                return Err(format!("packs: {} has {} layers, the list has {} materials", p.blake3, p.layers, f.materials));
            }
            if f.packs[..i].iter().any(|o| o.map == p.map && o.size == p.size && o.format == p.format) {
                return Err(format!("packs: a second {:?} pack at size {} {}", p.map, p.size, p.format.as_str()));
            }
        }
        Ok(PackList { materials: f.materials, packs: f.packs })
    }

    /// The colour, normal and data packs at one size and format, in that order; `None` when the list
    /// has no full set for it.
    pub fn pack_names(&self, size: u32, fmt: PackFormat) -> Option<[PackEntry; 3]> {
        let pick = |map| self.packs.iter().find(|p| p.map == map && p.size == size && p.format == fmt).cloned();
        Some([pick(PackMap::Colour)?, pick(PackMap::Normal)?, pick(PackMap::Data)?])
    }
}

/// The folder the packs are in, under the base folder (`files::base`), and the list that names them.
/// A pack is named by the hash of its bytes, so a file never changes under its name.
pub const PACK_DIR: &str = "assets/blocks/packs";
pub const PACK_LIST: &str = "assets/blocks/packs/packs.json";

/// The file name of a pack in [`PACK_DIR`].
fn pack_file(e: &PackEntry) -> String {
    format!("{}.ktx2", e.blake3)
}

/// Checks one pack's bytes (their length, then their hash, before anything is decoded), decodes
/// them, and checks the size and the layer count. `srgb` is set for colour only (`decode_array`).
fn decode_one(e: &PackEntry, bytes: &[u8], size: u32, supported: CompressedImageFormats, materials: usize) -> Result<Image, String> {
    let file = pack_file(e);
    if bytes.len() as u64 != e.bytes {
        return Err(format!("packs: {file} is {} bytes, the list says {}", bytes.len(), e.bytes));
    }
    let hash = blake3::hash(bytes).to_hex();
    if hash.as_str() != e.blake3.as_str() {
        return Err(format!("packs: {file} hashes to {}", hash.as_str()));
    }
    let image = decode_array(bytes, supported, e.map == PackMap::Colour).map_err(|e| format!("packs: {file}: {e}"))?;
    let s = image.texture_descriptor.size;
    if s.width != size || s.height != size {
        return Err(format!("packs: {file} is {} x {}, the list says {size} x {size}", s.width, s.height));
    }
    if s.depth_or_array_layers as usize != materials {
        return Err(format!("packs: {file} has {} layers, the index has {materials} materials", s.depth_or_array_layers));
    }
    Ok(image)
}

/// The three packs of one set, decoded from their bytes in colour, normal, data order.
fn decode_set(
    list: &PackList,
    set: &[PackEntry; 3],
    bytes: [&[u8]; 3],
    size: u32,
    supported: CompressedImageFormats,
    materials: usize,
) -> Result<[Image; 3], String> {
    if list.materials != materials {
        return Err(format!("packs: the list is for {} materials, the index has {materials}", list.materials));
    }
    Ok([
        decode_one(&set[0], bytes[0], size, supported, materials)?,
        decode_one(&set[1], bytes[1], size, supported, materials)?,
        decode_one(&set[2], bytes[2], size, supported, materials)?,
    ])
}

/// The colour, normal and data arrays of one size and format, read from `dir` as the list names them.
/// Any failure returns why; the caller keeps its fallback arrays and logs the reason. Nothing is set
/// up here: the caller decides when to use the result.
pub fn load_packs(
    list: &PackList,
    dir: &Path,
    size: u32,
    fmt: PackFormat,
    supported: CompressedImageFormats,
    materials: usize,
) -> Result<[Image; 3], String> {
    let set = list.pack_names(size, fmt).ok_or_else(|| format!("packs: the list has no {size} {} set", fmt.as_str()))?;
    let bytes = set
        .iter()
        .map(|e| {
            let file = pack_file(e);
            crate::files::read(&dir.join(&file)).ok_or_else(|| format!("packs: can't read {file}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    decode_set(list, &set, [bytes[0].as_slice(), bytes[1].as_slice(), bytes[2].as_slice()], size, supported, materials)
}

/// The pack the world's network packs carry the block textures in (`signed-packs.md`, section 8;
/// built by `tools/assets/pack_materials.sh`).
pub const NETWORK_PACK: &str = "vox-textures";

/// The colour, normal and data arrays of a network pack's set at this device's size and format, read
/// from the pack's folder `dir` (`packs/<id>/`, whose files the fetch has checked). The pack's
/// `materials.json` must read the same rows as the local index: its layers are the slots the blocks
/// use, so a pack built from another index would put each texture on the wrong material. Any failure
/// returns why; the caller keeps the fallback arrays.
pub fn network_set(
    m: &Manifest,
    dir: &str,
    px: u32,
    fmt: PackFormat,
    local: &MaterialIndex,
    supported: CompressedImageFormats,
    read: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<[Image; 3], String> {
    let size = effective_px(px, fmt);
    let found = crate::signed_packs::texture_entries(m, px, fmt);
    let materials = local.layers();
    let mut set = Vec::with_capacity(3);
    for (name, map) in [("colour", PackMap::Colour), ("normal", PackMap::Normal), ("data", PackMap::Data)] {
        let path = format!("textures/{name}.{size}.{}.ktx2", fmt.as_str());
        let e = found.iter().find(|e| e.path == path).ok_or_else(|| format!("{NETWORK_PACK} has no {path}"))?;
        let entry = PackEntry { blake3: key_hex(&e.hash), bytes: e.len, format: fmt, layers: materials as u32, map, size };
        set.push((path, entry));
    }
    if !m.entries.iter().any(|e| e.kind == PackKind::Materials && e.path == "materials.json") {
        return Err(format!("{NETWORK_PACK} has no materials.json"));
    }
    let index = read(&format!("{dir}materials.json")).ok_or_else(|| format!("packs: can't read {dir}materials.json"))?;
    let text = std::str::from_utf8(&index).map_err(|e| format!("packs: {NETWORK_PACK}'s materials.json: {e}"))?;
    let theirs = MaterialIndex::parse(text)?;
    if theirs.rows() != local.rows() {
        return Err(format!("{NETWORK_PACK}'s materials.json differs from data/materials.json, so its layers would not match the blocks' slots"));
    }
    let bytes: Vec<Vec<u8>> = set
        .iter()
        .map(|(path, _)| read(&format!("{dir}{path}")).ok_or_else(|| format!("packs: can't read {dir}{path}")))
        .collect::<Result<_, _>>()?;
    let list = PackList { materials, packs: set.iter().map(|(_, e)| e.clone()).collect() };
    let entries = [set[0].1.clone(), set[1].1.clone(), set[2].1.clone()];
    decode_set(&list, &entries, [bytes[0].as_slice(), bytes[1].as_slice(), bytes[2].as_slice()], size, supported, materials)
}

/// Where the swap to the packs stands (`PackSwap`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SwapState {
    /// the list or a pack is not here yet: asked for, and tried again next frame
    #[default]
    Waiting,
    /// the arrays are in the world's material, at this size and format
    Loaded { size: u32, format: PackFormat },
    /// a list or a pack did not check out (why); the fallback arrays stay, and nothing is retried
    Failed(String),
    /// the list has no set this device can use; the fallback arrays stay
    Fallback,
}

/// Frames a swap waits for a file before it gives up: a minute at 60 frames a second. A fetch in
/// the browser that has not come back by then is taken as lost, and the fallback arrays stay.
const WAIT_FRAMES: u32 = 3600;

/// The swap from the fallback arrays to this device's packs: one [`PackSwap::step`] a frame until
/// it is done (`swap_packs`). Only the state is kept here, so the steps can be tested with a fake
/// folder. `asked` and `waited` serve the browser, where a missing file is fetched once and waited for.
#[derive(Clone, Debug, Default)]
pub struct PackSwap {
    pub state: SwapState,
    /// the paths asked for so far; each is asked for once, so a fetch is not started again
    asked: HashSet<String>,
    /// frames spent waiting for a file (at most [`WAIT_FRAMES`])
    waited: u32,
}

/// The set a device draws: `px` in `fmt` if the list has it, else the next size down in `fmt`, else
/// raw 128, the set every list is meant to carry. `None` when the list has none of these.
fn choose_set(list: &PackList, px: u32, fmt: PackFormat) -> Option<(u32, PackFormat, [PackEntry; 3])> {
    SIZES
        .iter()
        .rev()
        .copied()
        .filter(|&s| s <= px)
        .find_map(|s| list.pack_names(s, fmt).map(|set| (s, fmt, set)))
        .or_else(|| list.pack_names(SIZES[0], PackFormat::Raw).map(|set| (SIZES[0], PackFormat::Raw, set)))
}

impl PackSwap {
    /// True once the state is no longer `Waiting`: no more steps are needed.
    pub fn done(&self) -> bool {
        self.state != SwapState::Waiting
    }

    /// One step. `list_text` is `packs.json` if it is here yet. `have`, `read` and `want` take a path
    /// under the base folder (`files::exists`, `files::read`, `files::want`). `arrives_later` is true where
    /// a missing file is fetched and may come later; false where a file that is not there is final
    /// (`swap_packs` passes false on every target: the site serves no folder packs). `size` is the texture size the device asks for and `fmt` the format it reads
    /// (`pick_format`); `effective_px` and the fallback chain in [`choose_set`] decide the set.
    /// `supported` decodes the files, `materials` is the index's row count. Returns the three arrays
    /// once, when all three are read and checked; then the state is `Loaded`.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        list_text: Option<&str>,
        have: impl Fn(&str) -> bool,
        read: impl Fn(&str) -> Option<Vec<u8>>,
        want: impl Fn(&str),
        arrives_later: bool,
        size: u32,
        fmt: PackFormat,
        supported: CompressedImageFormats,
        materials: usize,
    ) -> Option<[Image; 3]> {
        if self.done() {
            return None;
        }
        let Some(text) = list_text else {
            if !arrives_later {
                crate::note!("[blocks] no block packs folder ({PACK_LIST}); the textures wait for the world's pack");
                self.state = SwapState::Fallback;
                return None;
            }
            self.wait(&[PACK_LIST.to_string()], &want);
            return None;
        };
        let list = match PackList::parse(text) {
            Ok(list) => list,
            Err(e) => return self.fail(e),
        };
        let Some((px, fmt, set)) = choose_set(&list, effective_px(size, fmt), fmt) else {
            crate::note!("[blocks] the packs list has no set this device can use; the fallback arrays stay");
            self.state = SwapState::Fallback;
            return None;
        };
        // all three must be here before any is read: a read copies the bytes out, and the browser
        // fetches the packs one at a time, so reading the finished ones early would copy them again
        // every frame
        let paths: [String; 3] = set.each_ref().map(|e| format!("{PACK_DIR}/{}", pack_file(e)));
        let missing: Vec<String> = paths.iter().filter(|p| !have(p.as_str())).cloned().collect();
        if !missing.is_empty() {
            if !arrives_later {
                return self.fail(format!("packs: {} is not here", missing[0]));
            }
            self.wait(&missing, &want);
            return None;
        }
        let bytes: [Vec<u8>; 3] = paths.each_ref().map(|p| read(p.as_str()).unwrap_or_default());
        match decode_set(&list, &set, bytes.each_ref().map(Vec::as_slice), px, supported, materials) {
            Ok(images) => {
                self.state = SwapState::Loaded { size: px, format: fmt };
                Some(images)
            }
            Err(e) => {
                self.fail(e);
                None
            }
        }
    }

    /// Asks for the paths not asked for yet (in the browser `want` starts a fetch, once for each), and
    /// counts a frame of waiting. After `WAIT_FRAMES` the swap gives up and keeps the fallback arrays:
    /// a fetch that never comes back must not hold the swap for the whole session.
    fn wait(&mut self, paths: &[String], want: &impl Fn(&str)) {
        for p in paths {
            if !self.asked.contains(p) {
                want(p.as_str());
                self.asked.insert(p.clone());
            }
        }
        self.waited += 1;
        if self.waited >= WAIT_FRAMES {
            crate::note!("[blocks] the block packs did not arrive in {WAIT_FRAMES} frames; the fallback arrays stay");
            self.state = SwapState::Fallback;
        }
    }

    /// Records a failure: noted, and kept, so the session does not try again.
    fn fail(&mut self, e: String) -> Option<[Image; 3]> {
        crate::note!("[blocks] {e}");
        self.state = SwapState::Failed(e);
        None
    }
}

/// Swaps the world's block material from the fallback arrays to this device's packs, once they are
/// read. The size is `Detail::texture_px` (512 when no `Detail` is inserted, the desktop's) and the
/// format `pick_format` of the GPU's compressed formats (raw when the render plugin has not set
/// them). The images are kept in the render world only, and the fallback images are removed from
/// `Assets<Image>`, so one size stays in memory. Added next to `blocks::setup`; runs each frame until
/// the swap is done.
///
/// Two sources, one swap per session: the folder's packs (`PackSwap`, the list at [`PACK_LIST`]) are
/// tried first in each frame, then the world's `vox-textures` pack once the driver has it ready
/// ([`network_set`]). Whichever set is read first is swapped in, and nothing is swapped again. The
/// larger set does not win: the folder's set is decided on the desktop's first frame, before a world's
/// list can arrive, so a size comparison would need a second swap. A network set that fails keeps the
/// fallback and is not tried again. A missing folder list or pack is final on every target: the
/// desktop has the folder or not, and the site serves none (the browser's textures come only in the
/// world's pack, so it never asks for the folder list).
#[allow(clippy::too_many_arguments)] // the system's parameters: one per resource it reads
pub fn swap_packs(
    mut swap: Local<PackSwap>,
    mut network_over: Local<bool>,
    blocks: Option<Res<crate::blocks::Blocks>>,
    detail: Option<Res<crate::detail::Detail>>,
    support: Option<Res<CompressedImageFormatSupport>>,
    driver: Option<NonSendMut<crate::signed_packs::PackDriver>>,
    mut images: ResMut<Assets<Image>>,
    mut block_mats: ResMut<Assets<crate::blocks::BlockMaterial>>,
) {
    // one swap per session: a set that is loaded, from either source, is not replaced
    if matches!(swap.state, SwapState::Loaded { .. }) {
        return;
    }
    let folder_done = swap.done();
    if folder_done && *network_over {
        return;
    }
    let Some(blocks) = blocks else { return };
    // no index means no pack can match; no world material means blocks::setup failed
    if blocks.materials.rows().is_empty() || block_mats.get(&blocks.world_solid).is_none() {
        return;
    }
    let base = crate::files::base();
    let supported = support.map_or(CompressedImageFormats::NONE, |s| s.0);
    let px = crate::detail::Detail::of(detail.as_deref()).texture_px;
    let fmt = pick_format(supported);
    let mut arrays = None;
    if !folder_done {
        let list = crate::files::read_string(&base.join(PACK_LIST));
        let have = |p: &str| crate::files::exists(&base.join(p));
        let read = |p: &str| crate::files::read(&base.join(p));
        let want = |p: &str| crate::files::want(&base.join(p));
        arrays = swap.step(
            list.as_deref(),
            have,
            read,
            want,
            // the folder's packs are the desktop's: the site serves none (its block textures come in
            // the world's vox-textures pack, `network_set` below), so the browser does not ask
            false,
            px,
            fmt,
            supported,
            blocks.materials.layers(),
        );
    }
    if arrays.is_none()
        && !*network_over
        && let Some(driver) = driver.as_ref()
        && let Some((dir, manifest)) = driver.ready_pack(NETWORK_PACK)
    {
        let read = |p: &str| crate::files::read(&base.join(p));
        match network_set(manifest, &dir, px, fmt, &blocks.materials, supported, read) {
            Ok(set) => {
                swap.state = SwapState::Loaded { size: effective_px(px, fmt), format: fmt };
                arrays = Some(set);
            }
            Err(e) => {
                crate::note!("[blocks] {e}; the fallback arrays stay");
                *network_over = true;
            }
        }
    }
    let Some(arrays) = arrays else { return };
    let aniso = crate::detail::Detail::of(detail.as_deref()).anisotropy;
    let [colour, normal, data] = arrays.map(|mut img| {
        img.asset_usage = RenderAssetUsages::RENDER_WORLD;
        crate::detail::set_anisotropy(&mut img, aniso);
        images.add(img)
    });
    // the old handles leave the material, then their images leave `Assets<Image>`
    let Some(mut m) = block_mats.get_mut(&blocks.world_solid) else { return };
    let ext = &mut m.extension;
    let old = [
        std::mem::replace(&mut ext.colour_array, colour),
        std::mem::replace(&mut ext.normal_array, normal),
        std::mem::replace(&mut ext.data_array, data),
    ];
    drop(m);
    for h in &old {
        images.remove(h.id());
    }
    if let SwapState::Loaded { size, format } = swap.state {
        crate::note!("[blocks] block packs in use: {} at {size} px", format.as_str());
    }
}

/// The texel size of the fallback arrays, in pixels: the 128 px set that is always in git.
const FALLBACK_PX: u32 = SIZES[0];
/// Mip levels down to 1x1 (128 gives 8).
const MIP_LEVELS: u32 = FALLBACK_PX.ilog2() + 1;

/// The three material arrays and the table texture, built on the CPU at start.
pub struct FallbackArrays {
    /// RGBA8, sRGB; alpha for glass
    pub colour: Image,
    /// RG8 (the normal's x and y; z is rebuilt in the shader)
    pub normal: Image,
    /// RGBA8, linear: R height, G roughness, B glow mask, A 255
    pub data: Image,
    /// Rgba32Float, three texels a row, one row a slot: see [`table_texels`]
    pub table: Image,
}

/// The table texture's values, row-major, three texels a row. Texel `(0, slot)` is `[tint r, tint g,
/// tint b, bump]`, `(1, slot)` is `[relief, soak, metallic, glow]`, and `(2, slot)` is `[layer, 0, 0,
/// 0]`: the row's array layer as a float (a variant's is its base's). With no rows it is one row of
/// the defaults `blocks::BlockDef` uses (layer 0), so the binding is always valid.
pub fn table_texels(index: &MaterialIndex) -> Vec<[f32; 4]> {
    if index.rows().is_empty() {
        return vec![[1.0, 1.0, 1.0, 1.0], [0.0; 4], [0.0; 4]];
    }
    index
        .rows()
        .iter()
        .flat_map(|r| {
            [
                [r.tint[0], r.tint[1], r.tint[2], r.bump],
                [r.relief, r.soak, r.metallic, r.glow],
                [r.layer as f32, 0.0, 0.0, 0.0],
            ]
        })
        .collect()
}

/// One material's maps at full size, as the PNGs store them (8 bits a channel). They stay at 8 bits
/// so that 256 layers stay small (about 160 KiB a layer); each layer is expanded to floats only
/// while its mips are made. `data` is R height, G roughness, B glow, A 255, as the data array has it.
struct Layer {
    colour: Vec<[u8; 4]>,
    normal: Vec<[u8; 2]>,
    data: Vec<[u8; 4]>,
}

/// Builds the arrays from the fallback PNGs under `dir`: one layer per array layer of `index`, in
/// order, read from the first row that has the layer (the base; a variant has no PNGs of its own).
/// Each file must be 128 by 128. The colour, normal, height and roughness PNGs are needed; the glow
/// PNG is optional (no file: glow 0). With an empty index, one dummy layer (mid grey, flat normal,
/// roughness 0.8), so the bindings are valid.
pub fn build_fallback_arrays(index: &MaterialIndex, dir: &Path) -> Result<FallbackArrays, String> {
    if index.rows().is_empty() {
        return Ok(dummy_arrays());
    }
    let mut layers = Vec::with_capacity(index.layers());
    for l in 0..index.layers() {
        let row = index
            .rows()
            .iter()
            .find(|r| r.layer as usize == l)
            .ok_or_else(|| format!("materials: no row has layer {l}"))?;
        layers.push(load_layer(dir, &row.name)?);
    }
    Ok(assemble(&layers, &table_texels(index)))
}

/// The one dummy layer and a one-row table of defaults.
pub fn dummy_arrays() -> FallbackArrays {
    let n = (FALLBACK_PX * FALLBACK_PX) as usize;
    let layer = Layer {
        colour: vec![[128, 128, 128, 255]; n],
        normal: vec![[128, 128]; n],
        data: vec![[0, 204, 0, 255]; n],
    };
    assemble(&[layer], &table_texels(&MaterialIndex::empty()))
}

fn load_layer(dir: &Path, name: &str) -> Result<Layer, String> {
    let colour = read_png(dir, name, "colour")?;
    let normal = read_png(dir, name, "normal")?;
    let height = read_png(dir, name, "height")?;
    let rough = read_png(dir, name, "rough")?;
    let n = (FALLBACK_PX * FALLBACK_PX) as usize;
    // no glow PNG: no glow (a material without one is not lit)
    let glow: Vec<u8> = match crate::files::read(&dir.join(format!("{name}.glow.png"))) {
        Some(bytes) => decode_png(bytes, &format!("{name}.glow.png"))?.iter().map(grey).collect(),
        None => vec![0; n],
    };
    Ok(Layer {
        colour,
        normal: normal.iter().map(|p| [p[0], p[1]]).collect(),
        data: (0..n).map(|i| [grey(&height[i]), grey(&rough[i]), glow[i], 255]).collect(),
    })
}

/// The file `<name>.<kind>.png` under `dir`, decoded to RGBA8.
fn read_png(dir: &Path, name: &str, kind: &str) -> Result<Vec<[u8; 4]>, String> {
    let file = format!("{name}.{kind}.png");
    let bytes = crate::files::read(&dir.join(&file)).ok_or_else(|| format!("materials: can't read {file}"))?;
    decode_png(bytes, &file)
}

/// Decodes an 8-bit PNG to RGBA8. `blocks::read_png` takes only RGBA and grey with alpha; the
/// fallback set has RGB and grey files too, so this one takes all four.
fn decode_png(bytes: Vec<u8>, what: &str) -> Result<Vec<[u8; 4]>, String> {
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut r = d.read_info().map_err(|e| format!("materials: {what}: {e}"))?;
    // The size comes from the header, so a file of the wrong size is refused before any pixel is
    // decoded or any buffer is sized from it.
    let (w, h) = (r.info().width, r.info().height);
    if w != FALLBACK_PX || h != FALLBACK_PX {
        return Err(format!("materials: {what} is {w} x {h}, should be {FALLBACK_PX} x {FALLBACK_PX}"));
    }
    let size = r.output_buffer_size().ok_or_else(|| format!("materials: {what}: image too large"))?;
    let mut buf = vec![0; size];
    let info = r.next_frame(&mut buf).map_err(|e| format!("materials: {what}: {e}"))?;
    let data = &buf[..info.buffer_size()];
    Ok(match info.color_type {
        png::ColorType::Rgba => data.as_chunks::<4>().0.to_vec(),
        png::ColorType::Rgb => data.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::Grayscale => data.iter().map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => data.as_chunks::<2>().0.iter().map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        other => return Err(format!("materials: {what} is {other:?}, not 8-bit")),
    })
}

/// The weights `tools/assets/build_materials.py` uses for a material's glow mask (`LUMA`). They sum
/// to 1, so a grey PNG (height, roughness) reads as its own value.
const LUMA: [f32; 3] = [0.299, 0.587, 0.114];

/// Luminance of a texel, a byte, by [`LUMA`].
fn grey(p: &[u8; 4]) -> u8 {
    (p[0] as f32 * LUMA[0] + p[1] as f32 * LUMA[1] + p[2] as f32 * LUMA[2]).round().clamp(0.0, 255.0) as u8
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Colour,
    Normal,
    Data,
}

/// One layer's full-size map for `kind`, each texel as floats in 0 to 1 (a normal as x and y).
fn base_texels(layer: &Layer, kind: Kind) -> Vec<[f32; 4]> {
    let unit = |p: &[u8; 4]| p.map(|c| c as f32 / 255.0);
    match kind {
        Kind::Colour => layer.colour.iter().map(unit).collect(),
        Kind::Normal => layer.normal.iter().map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, 0.0, 0.0]).collect(),
        Kind::Data => layer.data.iter().map(unit).collect(),
    }
}

/// Every layer's mip chain, laid out layer by layer, each layer's mips largest first. This is the
/// order Bevy uploads (`TextureDataOrder::LayerMajor`, its default). A layer is expanded to floats
/// here, one at a time, so only one layer's floats are held at once.
fn encode_stack(layers: &[Layer], kind: Kind) -> Vec<u8> {
    let mut out = Vec::new();
    for layer in layers {
        let mut level = base_texels(layer, kind);
        let mut n = FALLBACK_PX as usize;
        loop {
            for p in &level {
                push_texel(&mut out, *p, kind);
            }
            if n == 1 {
                break;
            }
            level = box_down(&level, n, kind);
            n /= 2;
        }
    }
    out
}

fn push_texel(out: &mut Vec<u8>, p: [f32; 4], kind: Kind) {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    match kind {
        Kind::Colour => out.extend([q(p[0]), q(p[1]), q(p[2]), q(p[3])]),
        Kind::Normal => out.extend([q(p[0]), q(p[1])]),
        Kind::Data => out.extend([q(p[0]), q(p[1]), q(p[2]), 255]),
    }
}

/// The next mip level of a square `n` by `n` level: a 2 by 2 box filter. Normals are averaged as
/// vectors and renormalised, so a mip's normal stays a unit vector.
fn box_down(level: &[[f32; 4]], n: usize, kind: Kind) -> Vec<[f32; 4]> {
    let m = n / 2;
    let mut out = Vec::with_capacity(m * m);
    for y in 0..m {
        for x in 0..m {
            let p = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| level[(y * 2 + dy) * n + x * 2 + dx]);
            out.push(if kind == Kind::Normal { average_normal(p) } else { average(p) });
        }
    }
    out
}

/// The mean of four texels. Colour is averaged as stored (sRGB-encoded, not in linear light), so a
/// coarse mip comes out darker than a linear-light average would. The fallback set does not average
/// in linear light.
fn average(p: [[f32; 4]; 4]) -> [f32; 4] {
    let mut s = [0.0f32; 4];
    for t in p {
        for (acc, c) in s.iter_mut().zip(t) {
            *acc += c * 0.25;
        }
    }
    s
}

/// Four normals stored as x and y (0 to 1 each, mapped from -1 to 1): z is rebuilt from x and y,
/// the four vectors are averaged and the average renormalised, then x and y are stored again.
fn average_normal(p: [[f32; 4]; 4]) -> [f32; 4] {
    let v = p.map(|t| {
        let (x, y) = (t[0] * 2.0 - 1.0, t[1] * 2.0 - 1.0);
        Vec3::new(x, y, (1.0 - x * x - y * y).max(0.0).sqrt())
    });
    let n = (v[0] + v[1] + v[2] + v[3]) * 0.25;
    let n = n.normalize_or(Vec3::Z);
    [n.x * 0.5 + 0.5, n.y * 0.5 + 0.5, 0.0, 0.0]
}

fn assemble(layers: &[Layer], table: &[[f32; 4]]) -> FallbackArrays {
    let n = layers.len() as u32;
    FallbackArrays {
        colour: array_image(encode_stack(layers, Kind::Colour), TextureFormat::Rgba8UnormSrgb, n),
        normal: array_image(encode_stack(layers, Kind::Normal), TextureFormat::Rg8Unorm, n),
        data: array_image(encode_stack(layers, Kind::Data), TextureFormat::Rgba8Unorm, n),
        table: table_image(table),
    }
}

/// A `2d_array` texture of the fallback size with its full mip chain, repeat addressing (the
/// same as `decode_array`), and a `2d_array` view.
fn array_image(data: Vec<u8>, format: TextureFormat, layers: u32) -> Image {
    let mut img = Image::new_uninit(
        Extent3d { width: FALLBACK_PX, height: FALLBACK_PX, depth_or_array_layers: layers },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = MIP_LEVELS;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        // 8x anisotropic: ground at grazing angles (the legacy atlas already had 8x); needs linear filters
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    img.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..Default::default()
    });
    img
}

/// The table: three texels a row, one row a slot. Read with `textureLoad`, so no filtering.
fn table_image(texels: &[[f32; 4]]) -> Image {
    let data: Vec<u8> = texels.iter().flat_map(|t| t.iter().flat_map(|c| c.to_le_bytes())).collect();
    let mut img = Image::new_uninit(
        Extent3d { width: 3, height: (texels.len() / 3) as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba32Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(data);
    img.sampler = ImageSampler::nearest();
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by `ctt`: R8G8B8A8 sRGB, two layers, four mip levels, 8 by 8, Zstandard.
    const ARRAY2: &[u8] = include_bytes!("../testdata/array2.ktx2");

    /// Made by `tools/assets/build_materials.py` from the P1.9 fixture: three bases, and the variant
    /// `fix_stone_red` (row 3, layer 0, shares fix_stone's photo).
    const FIXTURE: &str = include_str!("../testdata/materials/materials.json");

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn reads_the_fixture_index() {
        let idx = MaterialIndex::parse(FIXTURE).expect("fixture parses");
        assert_eq!(idx.rows().len(), 4);
        assert_eq!(idx.layers(), 3);
        assert_eq!(idx.slot("fix_stone"), Some(0));
        assert_eq!(idx.slot("fix_wood"), Some(1));
        assert_eq!(idx.slot("fix_glow"), Some(2));
        assert_eq!(idx.slot("fix_stone_red"), Some(3));
        assert_eq!(idx.slot("fix_missing"), None);
        let wood = idx.row(1).expect("slot 1");
        assert_eq!(wood.name, "fix_wood");
        assert!(wood.tint.iter().zip([0.8, 0.6, 0.4]).all(|(a, b)| approx(*a, b)), "{:?}", wood.tint);
        assert!(approx(wood.metallic, 0.1));
        assert!(approx(idx.row(2).expect("slot 2").glow, 2.0));
        assert!(idx.row(4).is_none());
    }

    #[test]
    fn a_variant_is_its_own_slot_on_its_base_layer() {
        let idx = MaterialIndex::parse(FIXTURE).expect("fixture parses");
        // the slot is the row, so the variant's slot is 3; its layer is fix_stone's, 0
        let red = idx.row(idx.slot("fix_stone_red").expect("a slot")).expect("row");
        assert_eq!((red.name.as_str(), red.layer), ("fix_stone_red", 0));
        assert!(red.tint.iter().zip([1.0, 0.4, 0.4]).all(|(a, b)| approx(*a, b)), "{:?}", red.tint);
        assert_eq!(idx.row(0).expect("row 0").layer, 0);
    }

    #[test]
    fn shared_layers_are_fine_and_the_layer_count_counts_once() {
        let text = r#"{"version": 1, "materials": [
            {"name": "a", "layer": 0}, {"name": "b", "layer": 0}, {"name": "c", "layer": 1}, {"name": "d", "layer": 1}
        ]}"#;
        let idx = MaterialIndex::parse(text).expect("shared layers parse");
        assert_eq!(idx.rows().len(), 4);
        assert_eq!(idx.layers(), 2);
        // a variant can come before its base's layer is first named by a later base: order is free
        let out_of_order = r#"{"version": 1, "materials": [{"name": "a", "layer": 1}, {"name": "b", "layer": 0}]}"#;
        assert_eq!(MaterialIndex::parse(out_of_order).expect("parses").layers(), 2);
    }

    #[test]
    fn refuses_a_layer_gap_with_a_variant_sharing_the_layer_after_it() {
        // layers 0 and 2 are used and 1 is not: the variant on 2 does not fill the gap
        let text = r#"{"version": 1, "materials": [
            {"name": "a", "layer": 0}, {"name": "b", "layer": 2}, {"name": "c", "layer": 2}
        ]}"#;
        let err = MaterialIndex::parse(text).unwrap_err();
        assert!(err.contains("no row has layer 1") && err.contains("gap"), "{err}");
    }

    #[test]
    fn refuses_a_layer_past_the_rows() {
        let text = r#"{"version": 1, "materials": [{"name": "a", "layer": 1}]}"#;
        let err = MaterialIndex::parse(text).unwrap_err();
        assert!(err.contains("past the 1 rows"), "{err}");
    }

    #[test]
    fn missing_fields_take_block_defaults() {
        let text = r#"{"version": 1, "materials": [{"name": "plain", "layer": 0}]}"#;
        let idx = MaterialIndex::parse(text).expect("parses");
        let row = idx.row(0).expect("slot 0");
        assert_eq!(row.tint, [1.0; 3]);
        assert_eq!(row.bump, 1.0);
        assert_eq!((row.relief, row.soak, row.metallic, row.glow), (0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn refuses_another_version() {
        let text = FIXTURE.replace("\"version\": 1", "\"version\": 2");
        let err = MaterialIndex::parse(&text).unwrap_err();
        assert!(err.contains("version 2"), "{err}");
    }

    #[test]
    fn refuses_a_value_that_is_not_finite() {
        // 1e39 is a finite f64 but overflows the f32 field to infinity
        let text = FIXTURE.replace("\"glow\": 2.0", "\"glow\": 1e39");
        let err = MaterialIndex::parse(&text).unwrap_err();
        assert!(err.contains("not finite"), "{err}");
        // 1e999 is out of range for the number reader itself
        let text = FIXTURE.replace("\"glow\": 2.0", "\"glow\": 1e999");
        assert!(MaterialIndex::parse(&text).is_err());
    }

    #[test]
    fn refuses_a_duplicate_name() {
        let text = FIXTURE.replace("\"name\": \"fix_wood\"", "\"name\": \"fix_stone\"");
        let err = MaterialIndex::parse(&text).unwrap_err();
        assert!(err.contains("used twice"), "{err}");
    }

    #[test]
    fn refuses_a_name_outside_the_rule() {
        // a name is a file name under the materials folder: the rule is the one materials.py checks
        for bad in ["../wood", "wood/x", "Wood", "wood.x", "", "wood wood"] {
            let text = FIXTURE.replace("\"name\": \"fix_wood\"", &format!("\"name\": \"{bad}\""));
            let err = MaterialIndex::parse(&text).unwrap_err();
            assert!(err.contains("must match"), "{bad:?}: {err}");
        }
    }

    #[test]
    fn refuses_a_layer_gap() {
        // fix_glow moves from layer 2 to 3: layer 2 is then used by nobody, a gap
        let text = FIXTURE.replace("\"layer\": 2", "\"layer\": 3");
        let err = MaterialIndex::parse(&text).unwrap_err();
        assert!(err.contains("no row has layer 2") && err.contains("gap"), "{err}");
    }

    #[test]
    fn caps_the_rows_at_256() {
        let rows = |n: usize| -> String {
            let r: Vec<String> = (0..n).map(|i| format!(r#"{{"name": "m{i}", "layer": {i}}}"#)).collect();
            format!(r#"{{"version": 1, "materials": [{}]}}"#, r.join(","))
        };
        assert_eq!(MaterialIndex::parse(&rows(MAX_ROWS)).expect("256 rows").rows().len(), MAX_ROWS);
        assert!(MaterialIndex::parse(&rows(MAX_ROWS + 1)).is_err());
    }

    #[test]
    fn decodes_two_layer_array() {
        let image = decode_array(ARRAY2, CompressedImageFormats::NONE, true).expect("array2.ktx2 decodes");
        let size = image.texture_descriptor.size;
        assert_eq!((size.width, size.height, size.depth_or_array_layers), (8, 8, 2));
        assert_eq!(image.texture_descriptor.mip_level_count, 4);
        let view = image.texture_view_descriptor.as_ref().and_then(|v| v.dimension);
        assert_eq!(view, Some(TextureViewDimension::D2Array));
    }

    #[test]
    fn format_order_is_bc_then_astc_then_raw() {
        let bc = CompressedImageFormats::BC;
        let astc = CompressedImageFormats::ASTC_LDR;
        let etc2 = CompressedImageFormats::ETC2;
        assert_eq!(pick_format(bc | astc | etc2), PackFormat::Bc);
        assert_eq!(pick_format(bc), PackFormat::Bc);
        assert_eq!(pick_format(astc | etc2), PackFormat::Astc);
        assert_eq!(pick_format(astc), PackFormat::Astc);
        // no ETC2 pack is built, so an ETC2-only GPU reads the raw set
        assert_eq!(pick_format(etc2), PackFormat::Raw);
        assert_eq!(pick_format(CompressedImageFormats::NONE), PackFormat::Raw);
    }

    #[test]
    fn format_names_are_the_file_name_tags() {
        assert_eq!(PackFormat::Bc.as_str(), "bc");
        assert_eq!(PackFormat::Astc.as_str(), "astc");
        assert_eq!(PackFormat::Raw.as_str(), "raw");
    }

    #[test]
    fn size_clamps_to_the_nearest_size_not_above() {
        assert_eq!(SIZES, [128, 256, 512, 1024]);
        assert_eq!(clamp_px(700), 512);
        assert_eq!(clamp_px(512), 512);
        assert_eq!(clamp_px(511), 256);
        assert_eq!(clamp_px(256), 256);
        assert_eq!(clamp_px(255), 128);
        assert_eq!(clamp_px(5000), 1024);
        assert_eq!(clamp_px(1024), 1024);
        assert_eq!(clamp_px(50), 128, "never below 128");
        assert_eq!(clamp_px(0), 128);
    }

    #[test]
    fn raw_is_128_in_the_browser_and_at_most_256_natively() {
        assert_eq!(effective_px_on(1024, PackFormat::Raw, true), 128);
        assert_eq!(effective_px_on(256, PackFormat::Raw, true), 128);
        assert_eq!(effective_px_on(512, PackFormat::Raw, false), 256);
        assert_eq!(effective_px_on(256, PackFormat::Raw, false), 256);
        assert_eq!(effective_px_on(50, PackFormat::Raw, false), 128);
        assert_eq!(effective_px_on(512, PackFormat::Bc, true), 512);
        assert_eq!(effective_px_on(1024, PackFormat::Astc, false), 1024);
        assert_eq!(effective_px_on(700, PackFormat::Astc, true), 512);
    }

    fn fixture_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/materials")
    }

    /// Bytes of one layer's whole mip chain, for a texel of `bpp` bytes.
    fn layer_bytes(bpp: usize) -> usize {
        (0..MIP_LEVELS).map(|m| ((FALLBACK_PX >> m) * (FALLBACK_PX >> m)) as usize * bpp).sum()
    }

    #[test]
    fn fixture_arrays_have_three_layers_and_eight_mips() {
        let idx = MaterialIndex::parse(FIXTURE).expect("fixture parses");
        let a = build_fallback_arrays(&idx, &fixture_dir()).expect("fixture builds");
        for (img, format, bpp) in [
            (&a.colour, TextureFormat::Rgba8UnormSrgb, 4),
            (&a.normal, TextureFormat::Rg8Unorm, 2),
            (&a.data, TextureFormat::Rgba8Unorm, 4),
        ] {
            let d = &img.texture_descriptor;
            assert_eq!((d.size.width, d.size.height, d.size.depth_or_array_layers), (128, 128, 3));
            assert_eq!(d.mip_level_count, 8);
            assert_eq!(d.format, format);
            assert_eq!(img.data.as_ref().map(Vec::len), Some(3 * layer_bytes(bpp)));
            let view = img.texture_view_descriptor.as_ref().and_then(|v| v.dimension);
            assert_eq!(view, Some(TextureViewDimension::D2Array));
        }
        let t = &a.table.texture_descriptor;
        assert_eq!((t.size.width, t.size.height), (3, 4));
        assert_eq!(t.format, TextureFormat::Rgba32Float);
        assert_eq!(a.table.data.as_ref().map(Vec::len), Some(3 * 4 * 16));
    }

    #[test]
    fn table_has_one_row_per_slot_and_wood_tint_in_texel_0_1() {
        let idx = MaterialIndex::parse(FIXTURE).expect("fixture parses");
        let t = table_texels(&idx);
        assert_eq!(t.len(), 12, "four rows of three texels");
        // texel (0, 1) is index 3 (row 1, texel 0, three texels a row): wood's tint and bump
        let wood = t[3];
        assert!(wood.iter().zip([0.8, 0.6, 0.4, 1.0]).all(|(a, b)| approx(*a, b)), "{wood:?}");
        // texel (1, 2) is index 7: glow's relief, soak, metallic and glow
        assert!(approx(t[7][3], 2.0), "{:?}", t[7]);
    }

    #[test]
    fn table_texel_2_holds_each_rows_layer() {
        let idx = MaterialIndex::parse(FIXTURE).expect("fixture parses");
        let t = table_texels(&idx);
        // a row's layer is not its row number: the variant (row 3) reads layer 0, its base's
        let layers: Vec<f32> = (0..4).map(|r| t[r * 3 + 2][0]).collect();
        assert_eq!(layers, vec![0.0, 1.0, 2.0, 0.0]);
        assert!((2..12).step_by(3).all(|i| t[i][1..] == [0.0; 3]), "the rest of texel 2 is zero");
        // with no rows, one row of defaults on layer 0
        let none = table_texels(&MaterialIndex::empty());
        assert_eq!(none.len(), 3);
        assert_eq!(none[2], [0.0; 4]);
    }

    #[test]
    fn fallback_arrays_have_one_layer_per_base_not_per_row() {
        // four rows, three bases: the arrays have one layer per base, and the table's rows are four
        let idx = MaterialIndex::parse(FIXTURE).expect("fixture parses");
        let a = build_fallback_arrays(&idx, &fixture_dir()).expect("fixture builds");
        assert_eq!(a.colour.texture_descriptor.size.depth_or_array_layers, 3);
        assert_eq!(a.table.texture_descriptor.size.height, 4);
    }

    #[test]
    fn glow_layer_has_glow_and_plain_layer_has_none() {
        let idx = MaterialIndex::parse(FIXTURE).expect("fixture parses");
        let a = build_fallback_arrays(&idx, &fixture_dir()).expect("fixture builds");
        let data = a.data.data.as_ref().expect("data bytes");
        let n = (FALLBACK_PX * FALLBACK_PX) as usize;
        // layer-major: layer k starts after k whole chains; B is the third byte of a texel
        let b_sum = |layer: usize| -> u32 {
            let start = layer * layer_bytes(4);
            data[start..start + n * 4].as_chunks::<4>().0.iter().map(|t| t[2] as u32).sum()
        };
        assert!(b_sum(2) > 0, "fix_glow has a glow PNG");
        assert_eq!(b_sum(0), 0, "fix_stone has no glow PNG");
    }

    #[test]
    fn grey_uses_the_generator_weights() {
        // 0.299, 0.587 and 0.114 of 255, rounded; a grey texel reads as itself
        assert_eq!(grey(&[255, 0, 0, 255]), 76);
        assert_eq!(grey(&[0, 255, 0, 255]), 150);
        assert_eq!(grey(&[0, 0, 255, 255]), 29);
        assert_eq!(grey(&[77, 77, 77, 255]), 77);
    }

    #[test]
    fn empty_index_gives_one_dummy_layer() {
        let a = build_fallback_arrays(&MaterialIndex::empty(), Path::new("/nonexistent")).expect("dummy");
        let d = &a.data.texture_descriptor;
        assert_eq!((d.size.width, d.size.height, d.size.depth_or_array_layers), (128, 128, 1));
        assert_eq!(d.mip_level_count, 8);
        assert_eq!(a.data.data.as_ref().map(Vec::len), Some(layer_bytes(4)));
        assert_eq!(a.normal.data.as_ref().map(Vec::len), Some(layer_bytes(2)));
        assert_eq!(a.colour.texture_descriptor.size.depth_or_array_layers, 1);
        assert_eq!(a.table.texture_descriptor.size.height, 1);
        let t = table_texels(&MaterialIndex::empty());
        assert_eq!(t, vec![[1.0, 1.0, 1.0, 1.0], [0.0; 4], [0.0; 4]]);
    }

    #[test]
    fn a_missing_png_is_an_error() {
        let idx = MaterialIndex::parse(r#"{"version": 1, "materials": [{"name": "nope", "layer": 0}]}"#).expect("parses");
        let err = build_fallback_arrays(&idx, &fixture_dir()).err().expect("missing files");
        assert!(err.contains("nope.colour.png"), "{err}");
    }

    #[test]
    fn garbage_is_an_error() {
        let junk = b"this is not a KTX2 file, only some bytes";
        assert!(decode_array(junk, CompressedImageFormats::NONE, true).is_err());
    }

    /// `packs.json` and its three raw 128 px packs, made by the P1.9 build (`ctt`, three layers).
    const PACKS: &str = include_str!("../testdata/materials/packs/packs.json");

    fn packs_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/materials/packs")
    }

    /// A fresh copy of the fixture packs in a temp folder, for a test that changes a file.
    fn packs_copy(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("vox-packs-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        for e in std::fs::read_dir(packs_dir()).expect("fixture dir") {
            let p = e.expect("entry").path();
            std::fs::copy(&p, dir.join(p.file_name().expect("name"))).expect("copy");
        }
        dir
    }

    #[test]
    fn pack_list_names_the_three_maps_in_order() {
        let list = PackList::parse(PACKS).expect("fixture list parses");
        let [c, n, d] = list.pack_names(128, PackFormat::Raw).expect("raw 128 set");
        assert_eq!((c.map, n.map, d.map), (PackMap::Colour, PackMap::Normal, PackMap::Data));
        assert_eq!(c.blake3, "22987a949869783969dcafb36bd3c7a55900b23fea368c92cde74dfc79ccf6a7");
        assert_eq!(c.bytes, 98820);
        assert!(list.pack_names(256, PackFormat::Raw).is_none(), "no 256 set");
        assert!(list.pack_names(128, PackFormat::Bc).is_none(), "no bc set");
    }

    #[test]
    fn raw_packs_load_with_three_layers_and_their_formats() {
        let list = PackList::parse(PACKS).expect("fixture list parses");
        let [c, n, d] = load_packs(&list, &packs_dir(), 128, PackFormat::Raw, CompressedImageFormats::NONE, 3)
            .expect("raw 128 packs load");
        for (img, format) in [
            (&c, TextureFormat::Rgba8UnormSrgb),
            (&n, TextureFormat::Rg8Unorm),
            (&d, TextureFormat::Rgba8Unorm),
        ] {
            let s = img.texture_descriptor.size;
            assert_eq!((s.width, s.height, s.depth_or_array_layers), (128, 128, 3));
            assert_eq!(img.texture_descriptor.format, format);
            let view = img.texture_view_descriptor.as_ref().and_then(|v| v.dimension);
            assert_eq!(view, Some(TextureViewDimension::D2Array));
        }
    }

    #[test]
    fn a_flipped_byte_fails_the_hash_check() {
        let dir = packs_copy("flip");
        let list = PackList::parse(PACKS).expect("fixture list parses");
        let [c, ..] = list.pack_names(128, PackFormat::Raw).expect("set");
        let path = dir.join(format!("{}.ktx2", c.blake3));
        let mut bytes = std::fs::read(&path).expect("read copy");
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0x01;
        std::fs::write(&path, &bytes).expect("write copy");
        let err = load_packs(&list, &dir, 128, PackFormat::Raw, CompressedImageFormats::NONE, 3).expect_err("corrupt");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(err.contains("hashes to"), "{err}");
    }

    #[test]
    fn a_wrong_length_fails_before_the_hash() {
        let dir = packs_copy("short");
        let list = PackList::parse(PACKS).expect("fixture list parses");
        let [c, ..] = list.pack_names(128, PackFormat::Raw).expect("set");
        let path = dir.join(format!("{}.ktx2", c.blake3));
        let bytes = std::fs::read(&path).expect("read copy");
        std::fs::write(&path, &bytes[..bytes.len() - 1]).expect("write copy");
        let err = load_packs(&list, &dir, 128, PackFormat::Raw, CompressedImageFormats::NONE, 3).expect_err("short");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(err.contains("bytes"), "{err}");
    }

    #[test]
    fn a_missing_pack_is_an_error() {
        let list = PackList::parse(PACKS).expect("fixture list parses");
        let err = load_packs(&list, Path::new("/nonexistent"), 128, PackFormat::Raw, CompressedImageFormats::NONE, 3)
            .expect_err("missing");
        assert!(err.contains("can't read"), "{err}");
    }

    #[test]
    fn a_wrong_layer_count_fails() {
        let list = PackList::parse(PACKS).expect("fixture list parses");
        // the index has two materials, the packs three layers
        let err = load_packs(&list, &packs_dir(), 128, PackFormat::Raw, CompressedImageFormats::NONE, 2)
            .expect_err("layers");
        assert!(err.contains("the index has 2"), "{err}");
        // a list that says two materials cannot name three-layer packs
        let two = PACKS.replace("\"materials\": 3", "\"materials\": 2");
        let err = PackList::parse(&two).expect_err("layers");
        assert!(err.contains("layers"), "{err}");
    }

    #[test]
    fn a_malformed_list_is_refused() {
        // a name that is not 64 lowercase hex digits
        let upper = PACKS.replace("22987a9498697839", "22987A9498697839");
        assert!(PackList::parse(&upper).unwrap_err().contains("hex"));
        let short = PACKS.replace("22987a949869783969dcafb36bd3c7a55900b23fea368c92cde74dfc79ccf6a7", "22987a94");
        assert!(PackList::parse(&short).unwrap_err().contains("hex"));
        // a file larger than the limit, and an empty one
        let huge = PACKS.replace("\"bytes\": 98820", &format!("\"bytes\": {}", MAX_PACK_BYTES + 1));
        assert!(PackList::parse(&huge).unwrap_err().contains("bytes"));
        // a 90 MB array (1024 px, 79 layers) is within it
        let big = PACKS.replace("\"bytes\": 98820", "\"bytes\": 90284975");
        assert!(PackList::parse(&big).is_ok());
        let empty = PACKS.replace("\"bytes\": 98820", "\"bytes\": 0");
        assert!(PackList::parse(&empty).is_err());
        // a size and a map and a format outside the known sets
        let size = PACKS.replacen("\"size\": 128", "\"size\": 100", 1);
        assert!(PackList::parse(&size).unwrap_err().contains("size 100"));
        let map = PACKS.replacen("\"map\": \"colour\"", "\"map\": \"height\"", 1);
        assert!(PackList::parse(&map).is_err());
        let format = PACKS.replacen("\"format\": \"raw\"", "\"format\": \"etc2\"", 1);
        assert!(PackList::parse(&format).is_err());
        // another version, and a second colour pack at the same size and format
        let version = PACKS.replace("\"version\": 1", "\"version\": 2");
        assert!(PackList::parse(&version).unwrap_err().contains("version 2"));
        let dup = PACKS.replacen("\"map\": \"normal\"", "\"map\": \"colour\"", 1);
        assert!(PackList::parse(&dup).unwrap_err().contains("second"));
    }

    /// The fixture's packs, keyed as `PackSwap::step` asks for them (`PACK_DIR/<file>`).
    fn fixture_files() -> std::collections::HashMap<String, Vec<u8>> {
        let mut files = std::collections::HashMap::new();
        for e in std::fs::read_dir(packs_dir()).expect("fixture dir") {
            let p = e.expect("entry").path();
            let name = p.file_name().expect("name").to_string_lossy().into_owned();
            files.insert(format!("{PACK_DIR}/{name}"), std::fs::read(&p).expect("read"));
        }
        files
    }

    /// One step over a fake folder. Returns what it gave back and what it asked for.
    fn step_once(
        s: &mut PackSwap,
        list: Option<&str>,
        files: &std::collections::HashMap<String, Vec<u8>>,
        size: u32,
        fmt: PackFormat,
    ) -> (Option<[Image; 3]>, Vec<String>) {
        let wanted = std::cell::RefCell::new(Vec::new());
        // the browser's view: a missing file is fetched and comes later
        let out = s.step(
            list,
            |p| files.contains_key(p),
            |p| files.get(p).cloned(),
            |p| wanted.borrow_mut().push(p.to_string()),
            true,
            size,
            fmt,
            CompressedImageFormats::NONE,
            3,
        );
        (out, wanted.into_inner())
    }

    #[test]
    fn swap_waits_without_a_list_and_asks_for_it() {
        let mut s = PackSwap::default();
        let (out, wanted) = step_once(&mut s, None, &std::collections::HashMap::new(), 128, PackFormat::Raw);
        assert!(out.is_none());
        assert_eq!(s.state, SwapState::Waiting);
        assert_eq!(wanted, vec![PACK_LIST.to_string()]);
    }

    #[test]
    fn swap_asks_for_the_three_packs_it_has_not_got() {
        let list = PackList::parse(PACKS).expect("fixture list");
        let [c, n, d] = list.pack_names(128, PackFormat::Raw).expect("raw 128");
        let mut s = PackSwap::default();
        let (out, wanted) = step_once(&mut s, Some(PACKS), &std::collections::HashMap::new(), 128, PackFormat::Raw);
        assert!(out.is_none());
        assert_eq!(s.state, SwapState::Waiting);
        let asked: Vec<String> = [c, n, d].iter().map(|e| format!("{PACK_DIR}/{}.ktx2", e.blake3)).collect();
        assert_eq!(wanted, asked, "colour, normal, data, in the list's order");
    }

    #[test]
    fn swap_loads_the_packs_once_and_then_does_nothing() {
        let files = fixture_files();
        let mut s = PackSwap::default();
        let (out, wanted) = step_once(&mut s, Some(PACKS), &files, 128, PackFormat::Raw);
        assert!(wanted.is_empty(), "{wanted:?}");
        let [c, n, d] = out.expect("all three are here");
        assert_eq!(s.state, SwapState::Loaded { size: 128, format: PackFormat::Raw });
        for (img, format) in [
            (&c, TextureFormat::Rgba8UnormSrgb),
            (&n, TextureFormat::Rg8Unorm),
            (&d, TextureFormat::Rgba8Unorm),
        ] {
            let sz = img.texture_descriptor.size;
            assert_eq!((sz.width, sz.height, sz.depth_or_array_layers), (128, 128, 3));
            assert_eq!(img.texture_descriptor.format, format);
        }
        let (again, _) = step_once(&mut s, Some(PACKS), &files, 128, PackFormat::Raw);
        assert!(again.is_none(), "the arrays come back once");
    }

    #[test]
    fn swap_fails_on_a_corrupt_pack_and_never_retries() {
        let mut files = fixture_files();
        let list = PackList::parse(PACKS).expect("fixture list");
        let [c, ..] = list.pack_names(128, PackFormat::Raw).expect("raw 128");
        let key = format!("{PACK_DIR}/{}.ktx2", c.blake3);
        let mid = files[&key].len() / 2;
        files.get_mut(&key).expect("colour pack")[mid] ^= 0x01;
        let mut s = PackSwap::default();
        let (out, _) = step_once(&mut s, Some(PACKS), &files, 128, PackFormat::Raw);
        assert!(out.is_none());
        match &s.state {
            SwapState::Failed(e) => assert!(e.contains("hashes to"), "{e}"),
            other => panic!("expected Failed, got {other:?}"),
        }
        // the good files are back, and the failure stays
        let (out, wanted) = step_once(&mut s, Some(PACKS), &fixture_files(), 128, PackFormat::Raw);
        assert!(out.is_none() && wanted.is_empty());
        assert!(matches!(s.state, SwapState::Failed(_)));
    }

    #[test]
    fn a_missing_size_falls_back_to_raw_128() {
        // the list has raw 128 only: a device that asks for bc 256 gets raw 128, and so does one that
        // asks for raw 512 (raw is at most 256 natively, and 256 is not in the list)
        let files = fixture_files();
        let mut s = PackSwap::default();
        let (out, _) = step_once(&mut s, Some(PACKS), &files, 256, PackFormat::Bc);
        assert!(out.is_some());
        assert_eq!(s.state, SwapState::Loaded { size: 128, format: PackFormat::Raw });
        let mut s = PackSwap::default();
        let (out, _) = step_once(&mut s, Some(PACKS), &files, 512, PackFormat::Raw);
        assert!(out.is_some());
        assert_eq!(s.state, SwapState::Loaded { size: 128, format: PackFormat::Raw });
    }

    #[test]
    fn a_list_without_a_usable_set_is_the_fallback() {
        // every pack is bc: a raw device has no set to draw, so the fallback arrays stay
        let bc = PACKS.replace("\"format\": \"raw\"", "\"format\": \"bc\"");
        let mut s = PackSwap::default();
        let (out, wanted) = step_once(&mut s, Some(&bc), &fixture_files(), 128, PackFormat::Raw);
        assert!(out.is_none() && wanted.is_empty());
        assert_eq!(s.state, SwapState::Fallback);
    }

    #[test]
    fn swap_asks_for_each_path_once() {
        let mut s = PackSwap::default();
        let empty = std::collections::HashMap::new();
        let (_, first) = step_once(&mut s, Some(PACKS), &empty, 128, PackFormat::Raw);
        assert_eq!(first.len(), 3, "{first:?}");
        let (out, second) = step_once(&mut s, Some(PACKS), &empty, 128, PackFormat::Raw);
        assert!(out.is_none() && second.is_empty(), "{second:?}");
        assert_eq!(s.state, SwapState::Waiting);
    }

    #[test]
    fn swap_reads_nothing_until_all_three_are_here() {
        let list = PackList::parse(PACKS).expect("fixture list");
        let [c, ..] = list.pack_names(128, PackFormat::Raw).expect("raw 128");
        let colour = format!("{PACK_DIR}/{}.ktx2", c.blake3);
        let mut s = PackSwap::default();
        let out = s.step(
            Some(PACKS),
            |p| p == colour.as_str(),
            |p: &str| -> Option<Vec<u8>> { panic!("read {p} before the other two are here") },
            |_| {},
            true,
            128,
            PackFormat::Raw,
            CompressedImageFormats::NONE,
            3,
        );
        assert!(out.is_none());
        assert_eq!(s.state, SwapState::Waiting);
    }

    #[test]
    fn swap_gives_up_after_the_frame_budget() {
        let mut s = PackSwap::default();
        let empty = std::collections::HashMap::new();
        for _ in 0..WAIT_FRAMES - 1 {
            step_once(&mut s, None, &empty, 128, PackFormat::Raw);
        }
        assert_eq!(s.state, SwapState::Waiting);
        step_once(&mut s, None, &empty, 128, PackFormat::Raw);
        assert_eq!(s.state, SwapState::Fallback);
    }

    #[test]
    fn native_without_a_list_is_the_fallback() {
        let mut s = PackSwap::default();
        let wanted = std::cell::RefCell::new(Vec::new());
        let out = s.step(
            None,
            |_| false,
            |_| None,
            |p| wanted.borrow_mut().push(p.to_string()),
            false,
            128,
            PackFormat::Raw,
            CompressedImageFormats::NONE,
            3,
        );
        assert!(out.is_none() && s.done());
        assert_eq!(s.state, SwapState::Fallback);
        assert!(wanted.borrow().is_empty(), "nothing is fetched on the desktop");
    }

    #[test]
    fn native_missing_pack_fails() {
        let mut s = PackSwap::default();
        let out = s.step(
            Some(PACKS),
            |_| false,
            |_| None,
            |_| {},
            false,
            128,
            PackFormat::Raw,
            CompressedImageFormats::NONE,
            3,
        );
        assert!(out.is_none() && s.done());
        match &s.state {
            SwapState::Failed(e) => assert!(e.contains("not here"), "{e}"),
            other => panic!("expected Failed, got {other:?}"),
        }
    }

    #[test]
    fn a_bad_list_fails_and_is_not_retried() {
        let mut s = PackSwap::default();
        let (out, _) = step_once(&mut s, Some("{"), &std::collections::HashMap::new(), 128, PackFormat::Raw);
        assert!(out.is_none());
        assert!(matches!(s.state, SwapState::Failed(_)));
    }

    /// A network pack holding the fixture's raw 128 set and its `materials.json`, as the fetch would
    /// have it: the manifest, and the file bytes keyed by `dir` and the entry's path.
    fn network_pack(dir: &str) -> (Manifest, std::collections::HashMap<String, Vec<u8>>) {
        let list = PackList::parse(PACKS).expect("fixture list");
        let [c, n, d] = list.pack_names(128, PackFormat::Raw).expect("raw 128");
        let mut files = std::collections::HashMap::new();
        let mut entries = Vec::new();
        let mut add = |path: String, kind: PackKind, format: &str, px: u16, bytes: Vec<u8>| {
            entries.push(vox_core::signed_pack::Entry {
                path: path.clone(),
                kind,
                format: format.into(),
                px,
                len: bytes.len() as u64,
                hash: *blake3::hash(&bytes).as_bytes(),
            });
            files.insert(format!("{dir}{path}"), bytes);
        };
        for (name, e) in [("colour", c), ("normal", n), ("data", d)] {
            let bytes = std::fs::read(packs_dir().join(format!("{}.ktx2", e.blake3))).expect("fixture pack");
            add(format!("textures/{name}.128.raw.ktx2"), PackKind::Texture, "ktx2-raw", 128, bytes);
        }
        add("materials.json".into(), PackKind::Materials, "json", 0, FIXTURE.as_bytes().to_vec());
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let m = Manifest {
            format: vox_core::signed_pack::FORMAT,
            name: NETWORK_PACK.into(),
            version: 1,
            publisher: [7; 32],
            depends: Vec::new(),
            entries,
            mirrors: Vec::new(),
        };
        (m, files)
    }

    #[test]
    fn network_set_takes_the_three_entries_for_this_size_and_format() {
        let dir = "signed-packs/0a0a0a/";
        let (m, files) = network_pack(dir);
        let local = MaterialIndex::parse(FIXTURE).expect("fixture index");
        let asked = std::cell::RefCell::new(Vec::new());
        let read = |p: &str| {
            asked.borrow_mut().push(p.to_string());
            files.get(p).cloned()
        };
        let [c, n, d] = network_set(&m, dir, 128, PackFormat::Raw, &local, CompressedImageFormats::NONE, read)
            .expect("the network set");
        let mut got = asked.into_inner();
        got.sort();
        let mut want: Vec<String> = ["colour", "normal", "data"].iter().map(|map| format!("{dir}textures/{map}.128.raw.ktx2")).collect();
        want.push(format!("{dir}materials.json"));
        want.sort();
        assert_eq!(got, want, "the three maps at 128 raw, and the index");
        for (img, format) in [
            (&c, TextureFormat::Rgba8UnormSrgb),
            (&n, TextureFormat::Rg8Unorm),
            (&d, TextureFormat::Rgba8Unorm),
        ] {
            let s = img.texture_descriptor.size;
            assert_eq!((s.width, s.height, s.depth_or_array_layers), (128, 128, 3));
            assert_eq!(img.texture_descriptor.format, format);
        }
    }

    #[test]
    fn network_set_keeps_the_fallback_on_a_corrupt_file() {
        let dir = "signed-packs/0b0b0b/";
        let (m, mut files) = network_pack(dir);
        let local = MaterialIndex::parse(FIXTURE).expect("fixture index");
        let key = format!("{dir}textures/colour.128.raw.ktx2");
        let mid = files[&key].len() / 2;
        files.get_mut(&key).expect("colour file")[mid] ^= 0x01;
        let Err(err) = network_set(&m, dir, 128, PackFormat::Raw, &local, CompressedImageFormats::NONE, |p: &str| files.get(p).cloned()) else {
            panic!("a corrupt file is refused");
        };
        assert!(err.contains("hashes to"), "{err}");
    }

    #[test]
    fn network_set_refuses_a_materials_json_that_differs() {
        let dir = "signed-packs/0c0c0c/";
        let (m, files) = network_pack(dir);
        // the local index has one metallic value changed, so its rows are not the pack's rows
        let local = MaterialIndex::parse(&FIXTURE.replacen("\"metallic\": 0.1", "\"metallic\": 0.2", 1)).expect("index");
        let Err(err) = network_set(&m, dir, 128, PackFormat::Raw, &local, CompressedImageFormats::NONE, |p: &str| files.get(p).cloned()) else {
            panic!("a different index is refused");
        };
        assert!(err.contains("differs"), "{err}");
    }

    #[test]
    fn network_set_has_no_set_at_a_size_it_does_not_hold() {
        let dir = "signed-packs/0d0d0d/";
        let (m, files) = network_pack(dir);
        let local = MaterialIndex::parse(FIXTURE).expect("fixture index");
        let Err(err) = network_set(&m, dir, 256, PackFormat::Bc, &local, CompressedImageFormats::NONE, |p: &str| files.get(p).cloned()) else {
            panic!("there is no 256 bc set");
        };
        assert!(err.contains("has no textures/colour.256.bc.ktx2"), "{err}");
    }

    #[test]
    fn network_set_reads_the_pack_folder() {
        // the fetch keeps a ready pack's files under packs/<id>/ in crate::files
        let dir = format!("signed-packs/{}/", "7e".repeat(32));
        let (m, files) = network_pack(&dir);
        for (path, bytes) in &files {
            crate::files::put(path, bytes.clone());
        }
        let local = MaterialIndex::parse(FIXTURE).expect("fixture index");
        let read = |p: &str| crate::files::read(&crate::files::base().join(p));
        let out = network_set(&m, &dir, 128, PackFormat::Raw, &local, CompressedImageFormats::NONE, read);
        crate::files::forget(&dir);
        let [c, ..] = out.expect("the set from the folder");
        assert_eq!(c.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
    }
}
