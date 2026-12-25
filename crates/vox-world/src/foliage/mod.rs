//! Foliage as the GPU draws it: three sizes of every plant (`lod`), the farthest a cloud of
//! alpha-cutout leaf cards (`cards`), all swaying in the vertex shader (`wind`).
//!
//! What the engine already does, and this builds on: every plant of a species, variant and look
//! shares one mesh and one material, so Bevy batches them into one instanced draw; its GPU mesh
//! preprocessing (`bevy_pbr`'s `mesh_preprocess.wesl`) frustum-culls each instance and tests its
//! visibility range on the GPU, and writes the indirect draw arguments, so the LOD choice and the
//! culling are the GPU's. Where the GPU cannot (a browser's WebGL, an adapter without the
//! feature), Bevy falls back to the same work on the CPU by itself. What this module adds is the
//! table of ranges ([`Lods`], per `Detail::foliage`), a size that is a few hundred triangles
//! instead of tens of thousands, the wind, and the materials that carry it.
//!
//! The materials: [`FoliageMaterial`] is `StandardMaterial` with the wind in its vertex shader
//! (near and block-size plants, and ground cover); [`CardMaterial`] adds the cutout fragment.
//! Both read one `wind` uniform, which [`wind_system`] sets from the weather a few times a
//! second; no plant is touched.

use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

use crate::client::WorldClient;
use crate::detail::Detail;

pub mod cards;
pub mod lod;
pub mod wind;

pub use lod::{Lod, Lods};

/// The wind on a material, the shader's `wind` (`wind::Wind::uniform`).
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct FoliageExt {
    #[uniform(100)]
    pub wind: Vec4,
}

impl MaterialExtension for FoliageExt {
    fn vertex_shader() -> ShaderRef {
        "shaders/foliage.wesl".into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        "shaders/foliage_prepass.wesl".into()
    }
}

/// A plant's voxels (and the ground cover's): vertex colour, sway in the vertex shader.
pub type FoliageMaterial = ExtendedMaterial<StandardMaterial, FoliageExt>;

/// A leaf-card plant (`cards`): the sway, and a ragged leaf cut out of each card.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct CardExt {
    #[uniform(100)]
    pub wind: Vec4,
}

impl MaterialExtension for CardExt {
    fn vertex_shader() -> ShaderRef {
        "shaders/foliage.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/foliage_card.wesl".into()
    }

    /// A card casts no shadow: its cutout is in the fragment shader (`foliage_card.wesl`), which
    /// the shadow pass would not run, so a shadow of the card would be its whole square. Plants
    /// that reach the cards are past where shadows matter; their block-size meshes (`Lod::Mid`)
    /// cast.
    fn enable_shadows() -> bool {
        false
    }

    /// The depth and motion-vector passes (drawn only for a camera that asks for them, the
    /// temporal upscaler's) cut the same leaf shape and carry the wind in last frame's position.
    fn prepass_vertex_shader() -> ShaderRef {
        "shaders/foliage_prepass.wesl".into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        "shaders/foliage_card_prepass.wesl".into()
    }
}

pub type CardMaterial = ExtendedMaterial<StandardMaterial, CardExt>;

/// The materials every plant and ground-cover tuft shares (one handle each, so they batch).
#[derive(Resource, Clone)]
pub struct FoliageMats {
    pub solid: Handle<FoliageMaterial>,
    pub glow: Handle<FoliageMaterial>,
    pub card: Handle<CardMaterial>,
}

impl FromWorld for FoliageMats {
    fn from_world(world: &mut World) -> Self {
        let wind = Vec4::from_array(wind::DEFAULT_WIND);
        let base = StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, reflectance: 0.2, ..default() };
        let solid = world.resource_mut::<Assets<FoliageMaterial>>().add(ExtendedMaterial { base: base.clone(), extension: FoliageExt { wind } });
        let glow = world.resource_mut::<Assets<FoliageMaterial>>().add(ExtendedMaterial {
            base: StandardMaterial { emissive: LinearRgba::rgb(2.0, 2.0, 2.0), perceptual_roughness: 0.6, ..base.clone() },
            extension: FoliageExt { wind },
        });
        // a card is a cutout: a pixel is the leaf or it is not, so the pass keeps its depth, no
        // blending; both faces are lit with the one normal the cluster was given
        let card = world.resource_mut::<Assets<CardMaterial>>().add(ExtendedMaterial {
            base: StandardMaterial { alpha_mode: AlphaMode::AlphaToCoverage, cull_mode: None, double_sided: false, ..base },
            extension: CardExt { wind },
        });
        FoliageMats { solid, glow, card }
    }
}

/// The distances for this app's detail (`Detail::foliage`); the desktop's row with no `Detail`.
pub fn lods(detail: Option<&Detail>) -> Lods {
    Lods::for_level(Detail::of(detail).foliage)
}

/// Sets the wind on the three materials from the world's weather: a few times a second, and only
/// when it changed. At the lowest foliage level nothing sways.
pub fn wind_system(
    time: Res<Time<Real>>,
    w: Res<WorldClient>,
    detail: Option<Res<Detail>>,
    mats: Res<FoliageMats>,
    mut solid: ResMut<Assets<FoliageMaterial>>,
    mut cards: ResMut<Assets<CardMaterial>>,
    mut last: Local<(f32, Vec4)>,
) {
    if time.elapsed_secs() - last.0 < 0.25 {
        return;
    }
    last.0 = time.elapsed_secs();
    let wind = if lods(detail.as_deref()).sway {
        let air = if w.active() && w.ready { w.air() } else { None };
        air.map_or(wind::Wind::default(), |a| wind::Wind::from_weather(a.wind[0], a.wind[2]))
    } else {
        wind::Wind::still()
    };
    let u = Vec4::from_array(wind.uniform());
    if u == last.1 {
        return;
    }
    last.1 = u;
    // `get` first: asking for the mutable asset marks it changed, and the material is rebuilt
    for h in [&mats.solid, &mats.glow] {
        if solid.get(h).is_some_and(|m| m.extension.wind != u) {
            if let Some(mut m) = solid.get_mut(h) {
                m.extension.wind = u;
            }
        }
    }
    if cards.get(&mats.card).is_some_and(|m| m.extension.wind != u) {
        if let Some(mut m) = cards.get_mut(&mats.card) {
            m.extension.wind = u;
        }
    }
}

pub struct FoliagePlugin;

impl Plugin for FoliagePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((MaterialPlugin::<FoliageMaterial>::default(), MaterialPlugin::<CardMaterial>::default()))
            .init_resource::<FoliageMats>()
            .add_systems(Update, wind_system);
    }
}
