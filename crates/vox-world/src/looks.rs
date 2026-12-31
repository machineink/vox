//! What players wear and who they are, from the game and from installed packs (ADR 0022).
//!
//! The server sends each player's [`vox_core::wire::Look`] (a model and up to six worn ids). A
//! worn id is either one of the game's own (`cowboy`, from `data/wardrobe.json`) or a pack's
//! (`<pack>:<item>@<pack hash>`). A pack's item is drawn only if the player has installed that
//! exact pack (the hash must match, so a sideloaded pack that claims the same id shows nothing);
//! anything else is skipped and the player keeps the default look, never an error.
//!
//! - [`Installed`]: the look parts of the packs the launcher passed with `--pack`, set once at
//!   start ([`set_installed`]).
//! - [`plan`]: the pure part: which worn ids become which scenes, on which joint, where and how
//!   large. Both your own dress-up (`vox-client`) and the other players' ([`dress_remotes`]) use it.
//! - [`dress_remotes`]: puts the plan on a remote player's model once its skeleton is there.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use bevy::prelude::*;
use bevy::world_serialization::WorldAssetRoot;
use bevy::gltf::GltfAssetLabel;
use vox_dist::look::{PackCharacter, PackEmote, WardrobeItem, WornId};

use crate::files;
use crate::pose::Remote;
use crate::wardrobe::{Fit, OUTFIT_JOINTS, Shape, Slot, hat_top, placement};

/// One installed pack's look parts.
#[derive(Clone, Debug, Default)]
pub struct InstalledPack {
    /// the pack's id, as its `pack.json` says (`vox-christmas`)
    pub id: String,
    pub hash: String,
    pub items: HashMap<String, WardrobeItem>,
    pub characters: HashMap<String, PackCharacter>,
    pub emotes: Vec<PackEmote>,
}

static INSTALLED: OnceLock<HashMap<String, InstalledPack>> = OnceLock::new();

/// Record the installed packs' look parts (by pack hash). Set once, before the world starts.
pub fn set_installed(packs: Vec<InstalledPack>) {
    let _ = INSTALLED.set(packs.into_iter().map(|p| (p.hash.clone(), p)).collect());
}

/// The installed pack with exactly this hash and id, if any.
pub fn installed(pack: &str, hash: &str) -> Option<&'static InstalledPack> {
    INSTALLED.get()?.get(hash).filter(|p| p.id == pack)
}

/// Every installed pack.
pub fn all_installed() -> Vec<&'static InstalledPack> {
    let mut v: Vec<_> = INSTALLED.get().map(|m| m.values().collect()).unwrap_or_default();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

/// The asset path of a model id: a path stays as it is (a retired character's is his stand-in's); `<pack>:<character>@<hash>` is that pack's
/// character if installed. `None` for a pack character this client does not have.
pub fn model_asset(model: &str) -> Option<String> {
    match WornId::parse(model) {
        Some(WornId::Pack { pack, item, hash }) => {
            let c = installed(pack, hash)?.characters.get(item)?;
            Some(files::look_asset_path(hash, &c.file))
        }
        _ if vox_dist::look::is_retired(model) => Some(vox_dist::look::STAND_IN.to_string()),
        _ => Some(model.to_string()),
    }
}

/// The head measurements of a pack character (`look/characters/characters.json`), if it has any.
pub fn pack_fit(model: &str) -> Option<Fit> {
    let Some(WornId::Pack { pack, item, hash }) = WornId::parse(model) else { return None };
    let f = installed(pack, hash)?.characters.get(item)?.fit.clone()?;
    let d = crate::wardrobe::DEFAULT_FIT;
    Some(Fit {
        top: f.top.unwrap_or(d.top),
        width: f.width.unwrap_or(d.width),
        front: f.front.unwrap_or(d.front),
        eye_y: f.eye_y.unwrap_or(d.eye_y),
        mouth_y: f.mouth_y.unwrap_or(d.mouth_y),
    })
}

/// One worn thing to put on a character.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    /// the worn id as given
    pub id: String,
    /// the scene's asset path
    pub asset: String,
    /// the slot (`hat`, `face`, `hand`, `body`, `back`, `neck`)
    pub slot: String,
    /// the name of the joint it hangs on
    pub parent: String,
    pub at: Vec3,
    pub scale: f32,
    /// the index of the scene of the asset to spawn: 0, except for a body item's joints, where it
    /// is the joint's index in `wardrobe::OUTFIT_JOINTS`
    pub scene: usize,
}

/// A built-in body item's joints: one `Planned` per joint of `OUTFIT_JOINTS` except the head, each
/// with its own scene. The file is the wearer's shape's, else the standard one; if neither is a
/// string the item is left out (no entries).
fn body_joints(id: &str, it: &serde_json::Value, shape: Shape) -> Vec<Planned> {
    let picked = it.get("files").and_then(|f| f.get(shape.name()).and_then(|v| v.as_str()).or_else(|| f.get("standard").and_then(|v| v.as_str())));
    let Some(file) = picked else { return Vec::new() };
    OUTFIT_JOINTS
        .iter()
        .enumerate()
        .filter(|(_, joint)| **joint != "Head")
        .map(|(i, joint)| Planned { id: id.to_string(), asset: file.to_string(), slot: "body".to_string(), parent: joint.to_string(), at: Vec3::ZERO, scale: 1.0, scene: i })
        .collect()
}

/// Which of `wear` can be drawn and where it goes. `builtin` is `data/wardrobe.json`'s items. A
/// built-in hat, face piece or held thing sits by the head fit (`wardrobe::placement`); a pack's
/// item sits where its own attachment data says; a built-in body item is one piece per joint, in
/// the wearer's `shape`. One item per slot (the first wins), at most six. Ids this client cannot
/// draw are left out.
pub fn plan(wear: &[String], shape: Shape, fit: &Fit, bare_top: Option<f32>, has_bare_head: bool, builtin: &[serde_json::Value]) -> Vec<Planned> {
    let mut out: Vec<Planned> = Vec::new();
    let mut slots: HashSet<String> = HashSet::new();
    for id in wear.iter().take(vox_dist::look::WEAR_MAX) {
        let ps: Vec<Planned> = match WornId::parse(id) {
            Some(WornId::Builtin(b)) => {
                let Some(it) = builtin.iter().find(|i| i.get("id").and_then(|v| v.as_str()) == Some(b)) else { continue };
                let slot = it.get("slot").and_then(|v| v.as_str()).unwrap_or("");
                if slot == "body" {
                    body_joints(id, it, shape)
                } else {
                    let Some(file) = it.get("file").and_then(|v| v.as_str()) else { continue };
                    let kind = match slot {
                        "hat" => Slot::Hat,
                        "face" => Slot::Face,
                        "hand" => Slot::Hand,
                        // the game's own wardrobe has nothing for the other slots yet
                        _ => continue,
                    };
                    let placed = Fit { top: hat_top(fit, bare_top, has_bare_head), ..*fit };
                    let (at, scale) = placement(kind, b, &placed);
                    vec![Planned {
                        id: id.clone(),
                        asset: file.to_string(),
                        slot: slot.to_string(),
                        parent: if kind == Slot::Hand { "Hand_R" } else { "Head" }.to_string(),
                        at,
                        scale,
                        scene: 0,
                    }]
                }
            }
            Some(WornId::Pack { pack, item, hash }) => {
                let Some(it) = installed(pack, hash).and_then(|p| p.items.get(item)) else { continue };
                vec![Planned {
                    id: id.clone(),
                    asset: files::look_asset_path(hash, &it.file),
                    slot: it.slot.clone(),
                    parent: it.parent.clone(),
                    at: Vec3::from(it.offset),
                    scale: it.scale,
                    scene: 0,
                }]
            }
            None => continue,
        };
        // a slot is counted once, by the item that takes it first (a body item's joints share one)
        if let Some(first) = ps.first()
            && slots.insert(first.slot.clone())
        {
            out.extend(ps);
        }
    }
    out
}

/// What a remote player wears, as the server said.
#[derive(Component, Clone, Debug, Default)]
pub struct Wearing(pub Vec<String>);

#[derive(Component)]
pub struct Dressed;

/// The game's own wardrobe and head measurements, read once.
#[derive(Resource)]
pub struct Wardrobe {
    pub items: Vec<serde_json::Value>,
    pub fits: HashMap<String, Fit>,
    pub bare: HashMap<String, f32>,
    /// model file -> its body shape (`data/body_fit.json`)
    pub shapes: HashMap<String, Shape>,
}

impl Wardrobe {
    fn load() -> Wardrobe {
        let json = files::read_string(&files::base().join("data/wardrobe.json")).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).unwrap_or_default();
        Wardrobe {
            items: json.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
            fits: crate::wardrobe::load_fits(),
            bare: crate::wardrobe::load_bare(),
            shapes: crate::wardrobe::load_shapes(),
        }
    }

    /// The fit for a model: a pack character's own, else the game's table by file name, else the default.
    pub fn fit_of(&self, model: &str) -> Fit {
        pack_fit(model).unwrap_or_else(|| self.fits.get(model.rsplit('/').next().unwrap_or("")).copied().unwrap_or(crate::wardrobe::DEFAULT_FIT))
    }

    /// The body shape a model is fitted to: a pack character's own `shape`, else the game's table by
    /// file name, else Standard. A file from a pack is not in the table, whatever it is called.
    pub fn shape_of(&self, model: &str) -> Shape {
        if let Some(WornId::Pack { pack, item, hash }) = WornId::parse(model) {
            return installed(pack, hash).and_then(|p| p.characters.get(item)).and_then(|c| c.shape.as_deref()).and_then(Shape::parse).unwrap_or_default();
        }
        match model.rsplit_once('/') {
            Some((folder, file)) if folder == "models" => self.shapes.get(file).copied().unwrap_or_default(),
            _ => Shape::Standard,
        }
    }
}

/// Put what each remote player wears on their model, once the model's skeleton has spawned.
pub fn dress_remotes(
    remotes: Query<(Entity, &Remote, &Wearing), Without<Dressed>>,
    children: Query<&Children>,
    names: Query<&Name>,
    wardrobe: Res<Wardrobe>,
    assets: Res<AssetServer>,
    mut commands: Commands,
) {
    for (e, r, w) in &remotes {
        if !r.rig.as_ref().is_some_and(|g| g.complete()) {
            continue;
        }
        let mut bones: HashMap<String, Entity> = HashMap::new();
        for d in children.iter_descendants(e) {
            if let Ok(n) = names.get(d) {
                bones.entry(n.as_str().to_string()).or_insert(d);
            }
        }
        if !bones.contains_key("Head") {
            continue;
        }
        commands.entity(e).insert(Dressed);
        let file = r.model.rsplit('/').next().unwrap_or("");
        let fit = wardrobe.fit_of(&r.model);
        let bare_top = wardrobe.bare.get(file).copied();
        let shape = wardrobe.shape_of(&r.model);
        for p in plan(&w.0, shape, &fit, bare_top, bones.contains_key("Head_bare"), &wardrobe.items) {
            let Some(parent) = crate::wardrobe::hangs_on(&bones, &p.parent) else { continue };
            let scene = assets.load(GltfAssetLabel::Scene(p.scene).from_asset(p.asset));
            commands
                .spawn((WorldAssetRoot(scene), Transform::from_translation(p.at).with_scale(Vec3::splat(p.scale)), ChildOf(parent)))
                .observe(crate::bevel::mark_bevellable);
        }
    }
}

/// The emote clips installed packs carry (`look/emotes/*.glb`), being loaded. Each is an animation
/// GLB on the game's rig; its clip is merged into your character's animation graph by
/// [`add_pack_emotes`], so it plays like the game's own. Others see it through your streamed
/// poses, so they need no copy of the pack (ADR 0022 decision 4).
#[derive(Resource, Default)]
pub struct PackEmotes {
    list: Vec<PackEmoteClip>,
}

struct PackEmoteClip {
    /// what the Emotes screen shows and the wheel picks by
    name: String,
    /// the clip's name inside the file
    clip: String,
    gltf: Handle<bevy::gltf::Gltf>,
}

fn load_pack_emotes(mut out: ResMut<PackEmotes>, assets: Res<AssetServer>) {
    for p in all_installed() {
        for e in &p.emotes {
            out.list.push(PackEmoteClip {
                name: e.label.clone(),
                clip: e.clip.clone(),
                gltf: assets.load::<bevy::gltf::Gltf>(files::look_asset_path(&p.hash, &e.file)),
            });
        }
    }
}

impl PackEmotes {
    /// Whether every emote file has loaded or failed to (a failed one is left out).
    pub fn settled(&self, assets: &AssetServer) -> bool {
        self.list.iter().all(|e| !matches!(assets.load_state(&e.gltf), bevy::asset::LoadState::NotLoaded | bevy::asset::LoadState::Loading))
    }
}

/// Add the packs' emote clips to `graph`, under names not already in `taken`. Returns each clip's
/// name and node, to be played by name like any other.
pub fn add_pack_emotes(
    graph: &mut AnimationGraph,
    emotes: &PackEmotes,
    gltfs: &Assets<bevy::gltf::Gltf>,
    taken: &HashSet<String>,
) -> Vec<(String, AnimationNodeIndex)> {
    let mut out: Vec<(String, AnimationNodeIndex)> = Vec::new();
    for e in &emotes.list {
        if taken.contains(&e.name) || out.iter().any(|(n, _)| *n == e.name) {
            continue;
        }
        let Some(g) = gltfs.get(&e.gltf) else { continue };
        let Some(clip) = g.named_animations.get(e.clip.as_str()).or_else(|| g.animations.first()) else { continue };
        out.push((e.name.clone(), graph.add_clip(clip.clone(), 1.0, graph.root)));
    }
    out
}

pub struct LooksPlugin;

impl Plugin for LooksPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Wardrobe::load())
            .init_resource::<PackEmotes>()
            .add_systems(Startup, load_pack_emotes)
            .add_systems(Update, dress_remotes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wardrobe::DEFAULT_FIT;
    use serde_json::json;

    fn builtin() -> Vec<serde_json::Value> {
        vec![
            json!({"id": "cowboy", "slot": "hat", "file": "props/wardrobe/cowboy.glb"}),
            json!({"id": "crown", "slot": "hat", "file": "props/wardrobe/crown.glb"}),
            json!({"id": "shades", "slot": "face", "file": "props/wardrobe/shades.glb"}),
        ]
    }

    /// Two outfits: `chef` has a standard and a wide file, `robe` only a standard one, `loose` none.
    fn body_items() -> Vec<serde_json::Value> {
        vec![
            json!({"id": "chef", "slot": "body", "files": {"standard": "props/outfits/chef/standard.glb", "wide": "props/outfits/chef/wide.glb"}}),
            json!({"id": "robe", "slot": "body", "files": {"standard": "props/outfits/robe/standard.glb"}}),
            json!({"id": "loose", "slot": "body"}),
        ]
    }

    fn pack(hash: &str) -> InstalledPack {
        InstalledPack {
            id: "vox-christmas".into(),
            hash: hash.into(),
            items: HashMap::from([(
                "scarf".to_string(),
                WardrobeItem { id: "scarf".into(), label: "a scarf".into(), slot: "neck".into(), file: "look/wardrobe/scarf.glb".into(), parent: "Head".into(), offset: [0.0, -0.1, 0.0], scale: 1.0 },
            )]),
            characters: HashMap::from([("elf".to_string(), PackCharacter { id: "elf".into(), label: "An elf".into(), file: "look/characters/elf.glb".into(), fit: Some(vox_dist::look::HeadFit { top: Some(0.9), ..Default::default() }), shape: None })]),
            emotes: vec![],
        }
    }

    #[test]
    fn builtin_items_are_planned_by_the_fit_and_one_per_slot() {
        let w = ["cowboy".to_string(), "crown".to_string(), "shades".to_string(), "nothing".to_string()];
        let p = plan(&w, Shape::Standard, &DEFAULT_FIT, None, false, &builtin());
        assert_eq!(p.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["cowboy", "shades"], "the first hat wins, the unknown one is skipped");
        assert_eq!((p[0].parent.as_str(), p[1].parent.as_str()), ("Head", "Head"));
        assert!(p.iter().all(|x| x.scene == 0), "a hat or face piece is scene 0");
    }

    #[test]
    fn a_pack_item_is_drawn_only_when_the_installed_hash_matches() {
        let hash = "c".repeat(64);
        set_installed(vec![pack(&hash)]);
        let mine = format!("vox-christmas:scarf@{hash}");
        let other = format!("vox-christmas:scarf@{}", "d".repeat(64));
        let wrong_pack = format!("someone-else:scarf@{hash}");
        let p = plan(&[mine.clone(), other, wrong_pack, "vox-christmas:scarf".into()], Shape::Standard, &DEFAULT_FIT, None, false, &builtin());
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].id, mine);
        assert_eq!((p[0].slot.as_str(), p[0].parent.as_str(), p[0].at), ("neck", "Head", Vec3::new(0.0, -0.1, 0.0)));
        assert_eq!(p[0].asset, format!("lookpack/{hash}/look/wardrobe/scarf.glb"));
        // a pack character: its model path and head fit, only with the right hash
        let model = format!("vox-christmas:elf@{hash}");
        assert_eq!(model_asset(&model), Some(format!("lookpack/{hash}/look/characters/elf.glb")));
        assert_eq!(model_asset(&format!("vox-christmas:elf@{}", "e".repeat(64))), None);
        assert_eq!(model_asset("models/blue.glb").as_deref(), Some("models/blue.glb"));
        assert_eq!(model_asset("models/scene_all.glb").as_deref(), Some("models/blue.glb"), "a retired character has a stand-in");
        assert_eq!(pack_fit(&model).map(|f| f.top), Some(0.9));
    }

    #[test]
    fn a_body_item_is_one_piece_per_joint_in_the_wearers_shape() {
        let mut all = builtin();
        all.extend(body_items());
        let p = plan(&["chef".to_string()], Shape::Wide, &DEFAULT_FIT, None, false, &all);
        assert_eq!(p.len(), 14, "every joint but the head");
        assert_eq!(p.iter().map(|x| x.scene).collect::<Vec<_>>(), (0..15).filter(|i| *i != 1).collect::<Vec<_>>());
        let parents: Vec<&str> = p.iter().map(|x| x.parent.as_str()).collect();
        let want: Vec<&str> = OUTFIT_JOINTS.iter().enumerate().filter(|(i, _)| *i != 1).map(|(_, j)| *j).collect();
        assert_eq!(parents, want);
        assert!(p.iter().all(|x| x.asset == "props/outfits/chef/wide.glb" && x.id == "chef" && x.slot == "body" && x.at == Vec3::ZERO && x.scale == 1.0));
    }

    #[test]
    fn a_body_item_falls_back_to_standard_and_a_bad_one_is_skipped() {
        let mut all = builtin();
        all.extend(body_items());
        let p = plan(&["chef".to_string()], Shape::Peanut, &DEFAULT_FIT, None, false, &all);
        assert_eq!(p.len(), 14);
        assert!(p.iter().all(|x| x.asset == "props/outfits/chef/standard.glb"), "no peanut file: standard");
        assert!(plan(&["loose".to_string()], Shape::Standard, &DEFAULT_FIT, None, false, &all).is_empty(), "no files: skipped");
    }

    #[test]
    fn one_body_slot_takes_the_first_body_item_only() {
        let mut all = builtin();
        all.extend(body_items());
        let p = plan(&["chef".to_string(), "robe".to_string(), "cowboy".to_string()], Shape::Standard, &DEFAULT_FIT, None, false, &all);
        assert_eq!(p.len(), 14 + 1, "the first body item's fourteen joints, then the hat");
        assert!(p[..14].iter().all(|x| x.id == "chef"));
        assert_eq!((p[14].id.as_str(), p[14].scene), ("cowboy", 0));
    }
}
