//! vox-world: a Vox world on screen, shared by the desktop app (`vox_stream --world`)
//! and the player client (`vox-client`, on the desktop and in the browser).
//!
//! - [`ambience`]: the biome's sound round you (loops of real recordings, blended).
//! - [`agents`]: the agents the server moves (characters, drawn 0.2 s behind their samples).
//! - [`works_sound`]: the click or creak when a door, lever, button or plate changes, near you.
//! - [`bevel`]: the bevelled edges, seams and beard, hair and cloth detail on voxel models (a
//!   normal-map atlas, and the pass that puts it on the meshes).
//! - [`biomes`]: the biome round the camera, blended: tints for the sky and haze, the weather shifted
//! - [`blocks`]: block definitions, the texture atlas, meshing, and the block, water and flame
//!   materials.
//! - [`client`]: the link to a world server, chunks and their meshes, walking and building,
//!   the camera (Diablo-style or behind the shoulder, and fixed shots), other players, the
//!   weather between keyframes, the HUD.
//! - [`cover`]: ground cover round you (grass tufts, flowers, ferns), drawn, not blocks.
//! - [`outdoors`]: the sky, the sun or moons, haze, fog, rain, the endless floor.
//! - [`plants`]: trees and plants the biomes grow round you, at a quarter of a block.
//! - [`portals`]: doorways that show an echo of another place and lead there.
//! - [`pose`] and [`proto`]: avatars over the network (the pose format and playing it back).
//! - [`files`]: reading the game's files from disk, or (in the browser) from what was fetched.
//! - [`detail`]: how much a desktop, a browser or a phone draws and keeps.
//! - [`wheel`] and [`emote`]: the block wheel and the emote wheel, held open by the bumpers.
//! - [`wardrobe`]: where a hat, a face piece or a held item sits on a character (its head fit).
//! - [`clips`]: one animation-graph builder for the avatar, the puppets and the game's character.
//! - [`voice`]: voice chat; `voice::cpal_io` finds and opens the microphone and speaker for the
//!   game and for Vox Stream.
//! - [`appdir`]: the Vox folder both desktop apps keep their files in, and the log's shared sink.
//!
//! What the host app provides: a camera marked [`WorldCamera`], a [`LocalAvatar`] describing
//! the player's own character (and acting on its `walking`), and a [`WorldRender`] with the
//! quality to draw at. Lights it wants the sun to drive are marked [`KeyLight`].

pub mod agents;
pub mod ambience;
pub mod appdir;
pub mod bevel;
pub mod works_sound;
pub mod biomes;
pub mod blocks;
pub mod client;
pub mod clips;
pub mod combat;
pub mod combat_fx;
pub mod combat_hud;
pub mod cover;
pub mod drops;
pub mod detail;
pub mod editor;
pub mod emote;
pub mod entities;
pub mod aa;
pub mod far_march;
pub mod framegen;
pub mod upscale;
pub mod far_tree;
pub mod fire_draw;
pub mod spell_fx;
pub mod fire_volume;
pub mod rubble;
pub mod files;
pub mod fluid;
pub mod foliage;
pub mod ghost;
pub mod heart_art;
pub mod hud;
pub mod hud_strip;
pub mod icicles;
pub mod icons;
pub mod input;
pub mod items;
pub mod journal;
pub mod looks;
pub mod materials;
pub mod menu;
pub mod minimap;
pub mod outdoors;
pub mod packs;
pub mod signed_packs;
pub mod shadows;
pub mod sky_hud;
pub mod socials;
pub mod talk;
pub mod telegraph;
pub mod plants;
pub mod portals;
pub mod pose;
pub mod props;
pub mod proto;
pub mod ui_fonts;
pub mod way_hint;
pub mod voice;
pub mod wardrobe;
pub mod water;
pub mod wheel;
pub mod wildlife;

use bevy::{gltf::Gltf, prelude::*};

/// The character's gait (which clip plays), chosen by `client::feel::gait`.
pub use client::feel::Gait;

/// Log a line (the host app can route these to its own log with [`files::set_logger`]).
#[macro_export]
macro_rules! note {
    ($($t:tt)*) => { $crate::files::log(&format!($($t)*)) };
}

/// The camera the world is seen through.
#[derive(Component, Default)]
pub struct WorldCamera;

/// Meshes the host app's bevel pass should leave alone (blocks are already square).
#[derive(Component, Default, Clone, Copy)]
pub struct NoBevel;

/// The light the sun or moon drives; fill and rim lights are turned off in a world.
#[derive(Component, Default)]
pub struct KeyLight;
#[derive(Component, Default)]
pub struct FillLight;
#[derive(Component, Default)]
pub struct RimLight;

/// How much to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Level {
    Low,
    #[default]
    Medium,
    High,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Low => "low",
            Level::Medium => "medium",
            Level::High => "high",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "low" => Level::Low,
            "medium" | "med" => Level::Medium,
            "high" => Level::High,
            _ => return None,
        })
    }
}

/// The host's rendering choices, and whether a world is lighting the scene.
#[derive(Resource, Clone, Copy, Debug)]
pub struct WorldRender {
    pub level: Level,
    pub shadows: bool,
    /// set while a world draws its own sky and light
    pub outdoors: bool,
    /// light from the whole sky through generated environment maps (needs compute shaders,
    /// which some browsers' WebGPU lacks); without them, flat ambient light stands in
    pub env_maps: bool,
}

impl Default for WorldRender {
    fn default() -> Self {
        WorldRender { level: Level::Medium, shadows: true, outdoors: false, env_maps: true }
    }
}

/// The player's own character, as the host app has it.
#[derive(Resource, Default, Clone, Debug)]
pub struct LocalAvatar {
    /// its model file under the assets folder (others load it to see you)
    pub model: String,
    /// shown for players whose model can't be loaded
    pub fallback: String,
    /// the character's scene root, once spawned
    pub root: Option<Entity>,
    pub gltf: Option<Handle<Gltf>>,
    /// its animation is running (the nodes are there)
    pub ready: bool,
    /// it has a Walk clip
    pub can_walk: bool,
    /// set by the world: walking (gait Walk or Run, and the character has a Walk clip) or
    /// standing; the host app's own readers still use this
    pub walking: bool,
    /// set by the world from the speed the body really makes (`feel::gait`): which clip plays
    pub gait: Gait,
    /// the playback speed for the gait's clip (1 is the clip's own pace); 0 until the world sets it
    pub gait_rate: f32,
    /// set by the emote wheel or the Emotes screen: play this clip once, or over and over if it is one
    /// that goes on (`socials::loops`). The host takes it; walking stops it
    pub emote: Option<String>,
    /// the character's clips by name, as the host has them: the Emotes screen offers these
    pub clips: Vec<String>,
}
