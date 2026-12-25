//! Spell looks: a purple fireball, magic missiles and some area effects (an arcane nova, a frost
//! burst, a poison cloud) and effects that sit round a body (an arcane aura, a halo, a flame aura, a
//! shield bubble), each drawn by one ray-marched box (`assets/shaders/spell_fx.wesl`), the
//! way `fire_volume` draws fire. Looks only: no damage, no mana, nothing on the wire. For now they
//! are placed by hand for pictures: `VOX_SPELLS="kind:x:y:z[:metres[:dx:dy:dz]];..."` (cells; kinds
//! `fireball`, `missile`, `nova`, `frost`, `poison`, and for a body `aura`, `halo`, `flameaura`, `shield`) puts them in the world at start-up.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};

/// What a spell looks like. The number is what the shader switches on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpellKind {
    Fireball,
    Missile,
    Nova,
    Frost,
    Poison,
    /// swirling energy round a body
    Aura,
    /// a golden ring over the head
    Halo,
    /// flames licking up round a body
    FlameAura,
    /// a bubble of hexagons that ripples
    Shield,
}

impl SpellKind {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "fireball" => Self::Fireball,
            "missile" => Self::Missile,
            "nova" => Self::Nova,
            "frost" => Self::Frost,
            "poison" => Self::Poison,
            "aura" => Self::Aura,
            "halo" => Self::Halo,
            "flameaura" => Self::FlameAura,
            "shield" => Self::Shield,
            _ => return None,
        })
    }
    /// How far the effect reaches, in metres, when none is asked for.
    pub fn default_metres(self) -> f32 {
        match self {
            Self::Fireball => 1.6,
            Self::Missile => 1.6,
            Self::Nova => 4.0,
            Self::Frost => 2.2,
            Self::Poison => 2.6,
            Self::Aura | Self::FlameAura => 1.4,
            Self::Halo => 1.0,
            Self::Shield => 1.2,
        }
    }
}

/// One spell's material; the box it is drawn in is `radius` metres either way of `center`.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SpellMaterial {
    /// xyz the middle (metres), w the radius (metres)
    #[uniform(0)]
    pub center: Vec4,
    /// xyz the way it travels (a unit vector), w the kind
    #[uniform(0)]
    pub dir: Vec4,
    /// x a seed, y brightness
    #[uniform(0)]
    pub look: Vec4,
}

impl Material for SpellMaterial {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/spell_fx.wesl".into()
    }
    // light added to the frame (and shade taken from it), so it is drawn after the world
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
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

/// One spell from `VOX_SPELLS`: `kind:x:y:z[:metres[:dx:dy:dz]]`, the place in cells. None for text
/// that is not one.
pub fn parse_spell(text: &str) -> Option<(SpellKind, Vec3, f32, Vec3)> {
    let mut it = text.trim().split(':');
    let kind = SpellKind::parse(it.next()?)?;
    let mut num = || it.next().and_then(|s| s.trim().parse::<f32>().ok());
    let at = Vec3::new(num()?, num()?, num()?);
    let metres = num().filter(|m| m.is_finite() && *m > 0.1 && *m < 64.0).unwrap_or_else(|| kind.default_metres());
    let dir = match (num(), num(), num()) {
        (Some(x), Some(y), Some(z)) if Vec3::new(x, y, z).length() > 1e-3 => Vec3::new(x, y, z).normalize(),
        _ => Vec3::new(1.0, 0.0, 0.2).normalize(),
    };
    at.is_finite().then_some((kind, at, metres, dir))
}

/// Puts the spells `VOX_SPELLS` names into the world, once.
fn spawn_demo_spells(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<SpellMaterial>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    *done = true;
    let Ok(list) = std::env::var("VOX_SPELLS") else { return };
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    for (i, text) in list.split(';').filter(|t| !t.trim().is_empty()).enumerate() {
        let Some((kind, at, metres, dir)) = parse_spell(text) else {
            crate::note!("VOX_SPELLS: not a spell: {text:?}");
            continue;
        };
        // the cell's corner to metres; the ground effects stand on the cell they are put at
        let mut centre = at * vox_core::BLOCK_M;
        if matches!(kind, SpellKind::Nova) {
            centre.y += metres * 0.7;
        }
        crate::note!("spell {kind:?} at {centre:?}, {metres} m");
        let material = mats.add(SpellMaterial {
            center: centre.extend(metres),
            dir: dir.extend(kind as u8 as f32),
            look: Vec4::new(i as f32 * 3.7 + 1.0, 1.0, 0.0, 0.0),
        });
        commands.spawn((
            Name::new(format!("spell {kind:?}")),
            Mesh3d(cube.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(centre).with_scale(Vec3::splat(metres * 2.0)),
            NotShadowCaster,
            NotShadowReceiver,
            crate::NoBevel,
        ));
    }
}

pub struct SpellFxPlugin;

impl Plugin for SpellFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<SpellMaterial>::default()).add_systems(Update, spawn_demo_spells);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spell_is_a_kind_a_place_and_optionally_a_size_and_a_way() {
        let (k, at, m, d) = parse_spell("fireball:23:4:-12").unwrap();
        assert_eq!((k, at), (SpellKind::Fireball, Vec3::new(23.0, 4.0, -12.0)));
        assert_eq!(m, SpellKind::Fireball.default_metres());
        assert!((d.length() - 1.0).abs() < 1e-5);
        let (k, _, m, d) = parse_spell("missile:1:2:3:2.5:0:0:2").unwrap();
        assert_eq!((k, m, d), (SpellKind::Missile, 2.5, Vec3::Z));
        assert!(parse_spell("bogus:1:2:3").is_none());
        assert!(parse_spell("nova:1:2").is_none());
        assert!(parse_spell("nova:1:nan:3").is_none());
    }
}
