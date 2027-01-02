//! How water is drawn: its material (`shaders/water.wesl`), the colours and numbers a world's look
//! turns into, and where a world lies in the field that varies the sea from place to place.

use bevy::{prelude::*, render::render_resource::AsBindGroup};
use vox_core::{biome::Source, terrain::TILE};

/// Water: moving waves on the surface, more mirror-like the flatter you look across it, and
/// the sky and sun in it (`shaders/water.wesl`); and, where a world asks for it, a swell that
/// lifts and drops the surface itself, with pale crests.
pub type WaterMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, WaterExt>;

/// The water's numbers. They share one uniform binding (100), read as one struct in the shader
/// (`WaterUniforms`): WebGPU allows 12
/// uniform buffers a stage, and the standard material's own with seven more of these was 13, which
/// a browser refuses (the pipeline fails and the client quits the first time water is drawn).
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct WaterExt {
    /// wave height, wave speed, the wind's direction (x, z)
    #[uniform(100)]
    pub waves: Vec4,
    /// the swell's height in metres (0: none), how pale its crests go, the tide (m below high
    /// water, 0 or less; docs/design/moons.md), the block size (m)
    #[uniform(100)]
    pub swell: Vec4,
    /// where the swell fades out, as metres from the camera: x starts, y is gone (`outdoors`,
    /// `swell_fade_for`); y <= x: no fade. z: the world's own swell height (m), which sets the
    /// waves' lengths: they stay put as the wind raises and lowers the height (x of `swell`)
    #[uniform(100)]
    pub swell_fade: Vec4,
    /// the colour water is at no depth (the world's tint), and the colour it turns to deep down
    /// (`water_colours`)
    #[uniform(100)]
    pub shallow: Vec4,
    #[uniform(100)]
    pub deep: Vec4,
    /// x, y: how much water hides what's under it and how fast it turns deep, per metre of
    /// depth; z: the width of shore foam (m); w: the water level, 2 full, 1 lite, 0 flat
    /// (`water_numbers`)
    #[uniform(100)]
    pub numbers: Vec4,
    /// where this world's origin lies in the field that makes one stretch of sea differ from the
    /// next, and how strongly it does ([`water_region`])
    #[uniform(100)]
    pub region: Vec4,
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

/// The size (m) of a cell of the sea's regions; the shader's `REGION_M` is the same. A planet's
/// tile is a whole number of them across (256 m of quarter-metre blocks, 512 m of half-metre
/// ones), so the field meets itself where the map wraps.
pub const REGION_M: f32 = 128.0;

/// The shader's `region`: x, y the world's own origin in the field (cells), z how many cells the
/// field takes to come round again west to east (0: never), w how strong the regions are (0-1).
/// Tiles of one planet read one field: without the origin the sea would change its look as you
/// crossed from a tile to the next, because each tile counts its blocks from its own middle.
/// `block_m` is the world's block size.
pub fn water_region(source: Option<&Source>, block_m: f32, strength: f32) -> Vec4 {
    let Some(Source::Planet { planet, origin, .. }) = source else { return Vec4::new(0.0, 0.0, 0.0, strength) };
    let cells = |blocks: f64| (blocks * f64::from(block_m) / f64::from(REGION_M)) as f32;
    let round = cells(f64::from(planet.size[0]) * f64::from(TILE)).round();
    Vec4::new(cells(planet.u_of(origin[0]) as f64), cells(f64::from(origin[1])), round, strength)
}

#[cfg(test)]
mod tests;
