//! The social emotes (docs/design/socials.md): bow, hug, roll about laughing. Their clips are in one
//! file for the shared rig (`assets/emotes/socials.glb`, no meshes), added to a character's animation
//! graph beside the clips its own model has, so a new emote needs no change to any model. Others see
//! them with no message of their own: your pose is streamed.
//!
//! `assets/emotes/socials.json` says what each is called, its group on the Emotes screen, whether it
//! goes on until you move, and the words that ask for it. tools/assets/build_socials.py makes both.

use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
};

use bevy::{asset::LoadState, gltf::Gltf, prelude::*};
use serde::Deserialize;

/// The clip file, under `assets/`.
const CLIPS: &str = "emotes/socials.glb";

#[derive(Deserialize, Debug)]
pub struct Social {
    /// the clip's name, and what the player sees
    pub name: String,
    pub group: String,
    /// plays over and over until you move
    #[serde(default, rename = "loop")]
    pub looped: bool,
    /// what a player or a script may call it (`rofl`)
    #[serde(default)]
    words: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    groups: Vec<String>,
    emotes: Vec<Social>,
    /// words for clips the models have themselves (`punch` is `Jab`)
    #[serde(default)]
    other_words: HashMap<String, String>,
}

pub struct Catalogue {
    pub groups: Vec<String>,
    pub emotes: Vec<Social>,
    by_name: HashMap<String, usize>,
    by_word: HashMap<String, String>,
}

/// The emotes and their words, read once.
pub fn catalogue() -> &'static Catalogue {
    static C: OnceLock<Catalogue> = OnceLock::new();
    C.get_or_init(|| {
        // the file is built and tested with the code (`the_catalogue_reads`), so a bad one is only ever
        // a mistake in this repository: the game then has its models' own clips
        let f: File = serde_json::from_str(include_str!("../../../assets/emotes/socials.json")).unwrap_or_else(|e| {
            crate::note!("[emote] socials.json: {e}");
            File { groups: Vec::new(), emotes: Vec::new(), other_words: HashMap::new() }
        });
        let by_name = f.emotes.iter().enumerate().map(|(i, e)| (e.name.clone(), i)).collect();
        let by_word = f.emotes.iter().flat_map(|e| e.words.iter().map(|w| (w.clone(), e.name.clone()))).chain(f.other_words).collect();
        Catalogue { groups: f.groups, emotes: f.emotes, by_name, by_word }
    })
}

impl Catalogue {
    pub fn get(&self, name: &str) -> Option<&Social> {
        self.by_name.get(name).map(|i| &self.emotes[*i])
    }

    /// The clip a word asks for (`rofl`), or the emote of that name however it is written
    /// (`roll_laughing`, `Roll laughing`).
    pub fn asked(&self, word: &str) -> Option<&str> {
        let key = crate::agents::clip_key(word);
        self.by_word.get(&key).map(String::as_str).or_else(|| self.emotes.iter().find(|e| crate::agents::clip_key(&e.name) == key).map(|e| e.name.as_str()))
    }
}

/// Whether this emote goes on until you move.
pub fn loops(clip: &str) -> bool {
    catalogue().get(clip).is_some_and(|e| e.looped)
}

/// The clip file, once asked for.
#[derive(Resource, Default)]
pub struct Socials {
    clips: Option<Handle<Gltf>>,
}

impl Socials {
    /// Whether the file has loaded or failed to (then the models' own clips are all there is).
    pub fn settled(&self, assets: &AssetServer) -> bool {
        self.clips.as_ref().is_none_or(|h| !matches!(assets.load_state(h), LoadState::NotLoaded | LoadState::Loading))
    }

    pub fn gltf<'a>(&self, gltfs: &'a Assets<Gltf>) -> Option<&'a Gltf> {
        self.clips.as_ref().and_then(|h| gltfs.get(h))
    }

    /// Adds every social emote to `graph` but those whose names are `taken`. Returns each one's name
    /// and node.
    pub fn add(&self, graph: &mut AnimationGraph, gltfs: &Assets<Gltf>, taken: &HashSet<String>) -> Vec<(String, AnimationNodeIndex)> {
        let Some(gltf) = self.gltf(gltfs) else { return Vec::new() };
        crate::clips::add_clips(graph, gltf, |n| !taken.contains(n)).into_iter().map(|c| (c.name, c.node)).collect()
    }
}

fn load(mut s: ResMut<Socials>, assets: Res<AssetServer>) {
    s.clips = Some(assets.load::<Gltf>(CLIPS));
}

pub struct SocialsPlugin;

impl Plugin for SocialsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Socials>().add_systems(Startup, load);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json_of(glb: &[u8]) -> serde_json::Value {
        let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        serde_json::from_slice(&glb[20..20 + n]).unwrap()
    }

    fn read(path: &str) -> Vec<u8> {
        std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets").join(path)).unwrap()
    }

    /// Each node's path from the root: Bevy matches a clip to a character's parts by it.
    fn paths(j: &serde_json::Value) -> Vec<String> {
        let nodes = j["nodes"].as_array().unwrap();
        let mut parent = vec![None; nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            for c in n["children"].as_array().into_iter().flatten() {
                parent[c.as_u64().unwrap() as usize] = Some(i);
            }
        }
        (0..nodes.len())
            .map(|i| {
                let mut names = Vec::new();
                let mut at = Some(i);
                while let Some(k) = at {
                    names.push(nodes[k]["name"].as_str().unwrap().to_string());
                    at = parent[k];
                }
                names.reverse();
                names.join("/")
            })
            .collect()
    }

    #[test]
    fn the_catalogue_reads_and_its_clips_are_in_the_file() {
        let c = catalogue();
        assert!(c.emotes.len() > 150, "{}", c.emotes.len());
        let j = json_of(&read(CLIPS));
        let clips: Vec<&str> = j["animations"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
        let named: Vec<&str> = c.emotes.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(clips, named);
        for e in &c.emotes {
            assert!(c.groups.contains(&e.group), "{} is in no group", e.name);
            assert!(crate::emote::is_emote(&e.name));
        }
    }

    #[test]
    fn the_clips_move_parts_every_character_has() {
        // the tail is the one part some do without (the peanuts, the capybara, the Brain, Pub)
        let moved: Vec<String> = paths(&json_of(&read(CLIPS))).into_iter().filter(|p| !p.ends_with("/Tail")).collect();
        assert!(moved.contains(&"Character/Rig/Hips/Chest/Head".to_string()));
        for m in ["blue", "cat", "capybara", "peanut", "brain", "pub", "rhino"] {
            let have = paths(&json_of(&read(&format!("models/{m}.glb"))));
            for p in &moved {
                assert!(have.contains(p), "{m} has no {p}");
            }
        }
    }

    #[test]
    fn no_clip_has_the_name_of_one_the_models_have() {
        let j = json_of(&read("models/variants/rig.glb"));
        let shared: Vec<&str> = j["animations"].as_array().unwrap().iter().filter_map(|a| a["name"].as_str()).collect();
        for e in &catalogue().emotes {
            assert!(!shared.contains(&e.name.as_str()), "{}", e.name);
        }
        // and a word for one of theirs names one they have
        for clip in catalogue().by_word.values() {
            assert!(catalogue().get(clip).is_some() || shared.contains(&clip.as_str()), "{clip}");
        }
    }

    #[test]
    fn a_word_or_a_name_finds_its_emote() {
        let c = catalogue();
        assert_eq!(c.asked("rofl"), Some("Roll laughing"));
        assert_eq!(c.asked("BOW"), Some("Bow"));
        assert_eq!(c.asked("roll_laughing"), Some("Roll laughing"));
        assert_eq!(c.asked("punch"), Some("Jab"));
        assert_eq!(c.asked("nothing of the kind"), None);
        assert!(loops("Tango") && !loops("Bow") && !loops("Victory"));
    }
}
