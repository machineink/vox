//! Witnesses drawn as ghosts (docs/design/witness.md, section 4): a player the server marks with
//! `ToClient::Ghost` is a black cat of drifting smoke (the server gives every witness the cat's
//! look), see-through, densest at its edge. The material ignores
//! the model's textures and lighting, writes no depth and casts no shadow, so a ghost never hides
//! anything and never darkens the ground. `client::receive` marks the player with [`GhostLook`];
//! [`dress`] gives each mesh under the mark the ghost material, once the model's scene has spawned
//! its meshes (a glTF scene arrives a few frames after the player). The shader is
//! `assets/shaders/ghost.wesl`.

use bevy::{
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError},
    shader::ShaderRef,
};

/// On a witness's entity: its model's meshes are to be drawn as ghosts.
#[derive(Component)]
pub struct GhostLook;

/// The ghost's body colour: black. Anything above it is lifted by the night's exposure into a grey
/// brighter than the moonlit ground, so the cat would read as pale, not black.
pub const GHOST_COLOUR: Vec4 = Vec4::new(0.0, 0.0, 0.0, 1.0);

/// A mesh that already wears the ghost material (so [`dress`] skips it).
#[derive(Component)]
pub struct GhostMesh;

/// On a [`GhostLook`] whose meshes are all ghosts: [`dress`] no longer walks it.
#[derive(Component)]
pub struct Dressed;

/// The ghost's surface (`shaders/ghost.wesl`): dark smoke, densest at the edge.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct GhostMaterial {
    /// the body's colour (rgb; near black); the alpha is worked out in the shader
    #[uniform(0)]
    pub colour: Vec4,
}

impl Material for GhostMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/ghost.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    /// Drawn from both sides, so the back of the hollow shape shows its rim too (Bevy's default
    /// culls the back). Blended meshes do not write depth in Bevy already, so a ghost hides nothing.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Adds the ghost material and [`dress`]. `dress` runs in `PostUpdate`: a glTF scene is spawned in
/// `SpawnScene`, after `Update`, so a mesh dressed in `Update` could be drawn once in its own material.
pub struct GhostPlugin;

impl Plugin for GhostPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<GhostMaterial>::default()).add_systems(PostUpdate, dress);
    }
}

/// Gives every mesh under a [`GhostLook`] the shared ghost material, once. A mesh that already has
/// it is left alone (it has [`GhostMesh`]). Its standard material goes, so the mesh is drawn once.
/// Meshes with another material type are not dressed (the remote models are glTF, which uses
/// the standard material). A look whose meshes are all ghosts gets [`Dressed`] and is not walked
/// again; a look with no meshes yet (its scene not spawned) is walked until it has some.
#[allow(clippy::type_complexity)]
pub fn dress(
    looks: Query<Entity, (With<GhostLook>, Without<Dressed>)>,
    children: Query<&Children>,
    plain: Query<(), (With<Mesh3d>, With<MeshMaterial3d<StandardMaterial>>, Without<GhostMesh>)>,
    ghosts: Query<(), With<GhostMesh>>,
    mut mats: ResMut<Assets<GhostMaterial>>,
    mut shared: Local<Option<Handle<GhostMaterial>>>,
    mut commands: Commands,
) {
    let mut stack: Vec<Entity> = Vec::new();
    for look in &looks {
        stack.clear();
        stack.push(look);
        let (mut any_plain, mut any_ghost) = (false, false);
        while let Some(e) = stack.pop() {
            if let Ok(kids) = children.get(e) {
                stack.extend_from_slice(kids);
            }
            if plain.contains(e) {
                any_plain = true;
                let h = shared
                    .get_or_insert_with(|| {
                        // near black: the witness is a black cat (the shader adds a faint cold
                        // sheen at the edge, so it shows at night)
                        mats.add(GhostMaterial { colour: GHOST_COLOUR })
                    })
                    .clone();
                // try_: the look may be despawned (a witness leaves) before these commands apply
                commands
                    .entity(e)
                    .try_remove::<MeshMaterial3d<StandardMaterial>>()
                    .try_insert((MeshMaterial3d(h), NotShadowCaster, NotShadowReceiver, crate::NoBevel, GhostMesh));
            } else if ghosts.contains(e) {
                any_ghost = true;
            }
        }
        if any_ghost && !any_plain {
            commands.entity(look).try_insert(Dressed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_material_is_blended_and_casts_no_shadow() {
        let m = GhostMaterial { colour: Vec4::ONE };
        assert!(matches!(m.alpha_mode(), AlphaMode::Blend));
        assert!(!<GhostMaterial as Material>::enable_prepass());
        assert!(!<GhostMaterial as Material>::enable_shadows());
    }
}
