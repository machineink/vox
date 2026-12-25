//! Volumetric fire: the material and the cell field a patch of flames is drawn from. A box covers
//! the patch and `assets/shaders/fire_volume.wesl` marches each pixel's ray through it, so the fire
//! has depth, lights its own inside, and bends what is seen through the hot air above it. The fire's
//! shape is a small 3D texture with a texel to each cell, not a mesh (the quad flames of
//! `blocks::flame_cell` are the cheap version of this one, for handhelds and the low presets).

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError, TextureDimension, TextureFormat,
};
use vox_core::world::Cell;

/// How far the field reaches round the flame cells, in cells: the fire spills this far past its
/// outermost cell (half a cell) and the next chunk's volume fades in across the two cells at the edge.
const PAD: i32 = 2;
/// How many cells above its top flame cell the box reaches (the flame stands up to 2.5 cells).
const HEADROOM: f32 = 3.2;
/// Steps along a ray through the box.
pub const STEPS: f32 = 20.0;

/// What one volume is drawn from: the box, and the cell field.
pub struct Field {
    /// the field's first cell
    pub origin: IVec3,
    /// its size in cells
    pub dims: UVec3,
    /// red and green for each cell, x then y then z
    pub data: Vec<u8>,
}

/// The field of some flame cells: red 1 where a cell holds flame, green the fire round it (the
/// mean of the 5 by 5 cells on its level), with `has` saying whether a cell anywhere holds flame
/// (so a chunk's field follows the fire next door). The field is padded by [`PAD`] cells sideways.
pub fn build_field(cells: &[Cell], has: impl Fn(Cell) -> bool) -> Option<Field> {
    let first = cells.first()?;
    let (mut lo, mut hi) = (IVec3::from(*first), IVec3::from(*first));
    for c in cells {
        lo = lo.min(IVec3::from(*c));
        hi = hi.max(IVec3::from(*c));
    }
    let origin = IVec3::new(lo.x - PAD, lo.y, lo.z - PAD);
    let dims = UVec3::new((hi.x - lo.x + 1 + 2 * PAD) as u32, (hi.y - lo.y + 1) as u32, (hi.z - lo.z + 1 + 2 * PAD) as u32);
    let mut data = vec![0u8; dims.x as usize * dims.y as usize * dims.z as usize * 2];
    for z in 0..dims.z as i32 {
        for y in 0..dims.y as i32 {
            for x in 0..dims.x as i32 {
                let c = origin + IVec3::new(x, y, z);
                let mut n = 0;
                for dz in -2..=2 {
                    for dx in -2..=2 {
                        n += u32::from(has([c.x + dx, c.y, c.z + dz]));
                    }
                }
                if n == 0 {
                    continue;
                }
                let i = ((z as usize * dims.y as usize + y as usize) * dims.x as usize + x as usize) * 2;
                data[i] = if has(c.to_array()) { 255 } else { 0 };
                data[i + 1] = (n * 255 / 25) as u8;
            }
        }
    }
    Some(Field { origin, dims, data })
}

/// The field as a texture.
pub fn field_image(f: &Field) -> Image {
    let mut img = Image::new(
        Extent3d { width: f.dims.x, height: f.dims.y, depth_or_array_layers: f.dims.z },
        TextureDimension::D3,
        f.data.clone(),
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::linear();
    img
}

/// The box round a field, in cells: lowest corner and far corner.
pub fn volume_box(f: &Field) -> (Vec3, Vec3) {
    let lo = f.origin.as_vec3();
    (lo, lo + Vec3::new(f.dims.x as f32, f.dims.y as f32 + HEADROOM, f.dims.z as f32))
}

/// The fire volume's material. The uniforms are in cells (see the shader's struct), not metres.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct FireVolumeMaterial {
    /// the box's lowest corner (cells), and the block size in metres
    #[uniform(0)]
    pub lo: Vec4,
    /// the box's far corner (cells)
    #[uniform(0)]
    pub hi: Vec4,
    /// the field's first cell, and this fire's seed
    #[uniform(0)]
    pub origin: Vec4,
    /// the field's size in cells, and the brightness
    #[uniform(0)]
    pub dims: Vec4,
    /// the chunk's x0, z0, x1, z1 in cells
    #[uniform(0)]
    pub chunk: Vec4,
    /// how far the haze bends the picture, haze on, steps along a ray
    #[uniform(0)]
    pub look: Vec4,
    #[texture(1, dimension = "3d")]
    #[sampler(2)]
    pub field: Handle<Image>,
}

impl FireVolumeMaterial {
    /// The material for a field in chunk `chunk_origin` (cells), at block size `size` metres.
    pub fn new(f: &Field, field: Handle<Image>, chunk_origin: [i32; 3], size: f32, haze: bool) -> Self {
        let (lo, hi) = volume_box(f);
        let c0 = Vec2::new(chunk_origin[0] as f32, chunk_origin[2] as f32);
        let n = vox_core::CHUNK as f32;
        // a seed from where the fire is, so two fires do not burn alike
        let seed = (f.origin.x.wrapping_mul(73) ^ f.origin.z.wrapping_mul(131) ^ f.origin.y.wrapping_mul(37)).rem_euclid(1000) as f32 / 37.0;
        Self {
            lo: lo.extend(size),
            hi: hi.extend(0.0),
            origin: f.origin.as_vec3().extend(seed),
            dims: Vec3::new(f.dims.x as f32, f.dims.y as f32, f.dims.z as f32).extend(1.0),
            chunk: Vec4::new(c0.x, c0.y, c0.x + n, c0.y + n),
            look: Vec4::new(0.05, f32::from(u8::from(haze)), STEPS, 0.0),
            field,
        }
    }
}

impl Material for FireVolumeMaterial {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/fire_volume.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    // the frame as it stood before the fire is what the haze bends
    fn reads_view_transmission_texture(&self) -> bool {
        true
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // both sides of the box, so it is still drawn with the eye inside it
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_has_a_texel_to_each_cell_and_the_fire_round_each() {
        let cells: Vec<Cell> = (0..3).map(|x| [10 + x, 4, 7]).collect();
        let f = build_field(&cells, |c| cells.contains(&c)).unwrap();
        assert_eq!(f.origin, IVec3::new(8, 4, 5));
        assert_eq!(f.dims, UVec3::new(3 + 4, 1, 1 + 4));
        let texel = |c: IVec3| {
            let l = c - f.origin;
            let i = ((l.z as usize * f.dims.y as usize + l.y as usize) * f.dims.x as usize + l.x as usize) * 2;
            (f.data[i], f.data[i + 1])
        };
        assert_eq!(texel(IVec3::new(11, 4, 7)).0, 255);
        assert_eq!(texel(IVec3::new(11, 4, 9)).0, 0);
        // the middle of the row has more fire round it than a cell beside it, which has more than
        // the empty cell past its end
        assert!(texel(IVec3::new(11, 4, 7)).1 > texel(IVec3::new(9, 4, 7)).1);
        assert!(texel(IVec3::new(9, 4, 7)).1 > texel(IVec3::new(8, 4, 7)).1);
        assert!(build_field(&[], |_| false).is_none());
    }
}
