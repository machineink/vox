//! Where a worn item sits on a character: the head fit each model was measured with
//! (`data/head_fit.json`), the bare head some models carry under a hat (`data/bare_heads.json`),
//! and the placement of hats, face pieces and held things. Each model's body shape (standard,
//! wide or peanut, `data/body_fit.json`) says which outfit fit it takes. The game's dress-up
//! (`vox-client`) and Vox Stream's chat dress-up both place items with these, so an item sits the
//! same in both.

use std::collections::HashMap;

use bevy::math::Vec3;

use crate::files;

/// A model's head, as measured into data/head_fit.json (tools/assets/build_wardrobe.py).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// the top of the head: a hat sits here
    pub top: f32,
    pub width: f32,
    /// the front of the face: face pieces sit just in front of it
    pub front: f32,
    pub eye_y: f32,
    pub mouth_y: f32,
}

/// The fit of a model that data/head_fit.json does not list, and the value of a field an entry
/// leaves out.
pub const DEFAULT_FIT: Fit = Fit {
    top: 0.62,
    width: 0.7,
    front: 0.31,
    eye_y: 0.25,
    mouth_y: 0.07,
};

/// The head width that is drawn at scale 1. A wider head scales its hats and face pieces to match.
const REFERENCE_WIDTH: f32 = 0.62;

fn read_data(rel: &str) -> Option<String> {
    files::read_string(&files::base().join(rel))
}

/// data/head_fit.json: model file -> its fit. A file that is missing or does not parse gives no
/// entries, so every model then takes [`DEFAULT_FIT`].
pub fn load_fits() -> HashMap<String, Fit> {
    let Some(v) = read_data("data/head_fit.json")
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
    else {
        return HashMap::new();
    };
    let Some(o) = v.as_object() else {
        return HashMap::new();
    };
    o.iter().map(|(k, f)| (k.clone(), fit_of(f))).collect()
}

/// One entry of head_fit.json. A field it leaves out takes its value from [`DEFAULT_FIT`].
fn fit_of(f: &serde_json::Value) -> Fit {
    let g = |n: &str, d: f32| f.get(n).and_then(|x| x.as_f64()).map_or(d, |x| x as f32);
    Fit {
        top: g("top", DEFAULT_FIT.top),
        width: g("width", DEFAULT_FIT.width),
        front: g("front", DEFAULT_FIT.front),
        eye_y: g("eye_y", DEFAULT_FIT.eye_y),
        mouth_y: g("mouth_y", DEFAULT_FIT.mouth_y),
    }
}

/// data/bare_heads.json (tools/assets/build_bare_heads.py): model file -> the top of its bare head.
pub fn load_bare() -> HashMap<String, f32> {
    read_data("data/bare_heads.json")
        .and_then(|s| serde_json::from_str::<HashMap<String, f32>>(&s).ok())
        .unwrap_or_default()
}

/// The body a character has (data/body_fit.json). The first three are cuts of clothes on the standard
/// bones. The rest have proportions of their own (docs/design/humanoids.md): they wear the standard cut,
/// stretched to them by their model ([`hangs_on`]), and have social emotes of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Shape {
    #[default]
    Standard,
    Wide,
    Peanut,
    Stout,
    Slim,
    Small,
    Tiny,
    Big,
    Giant,
}

/// Where something worn on `joint` hangs: the model's `Fit_<joint>`, which is shaped to turn what fits the
/// standard body into what fits this one, or the joint itself on a character without one.
pub fn hangs_on<T: Copy>(bones: &HashMap<String, T>, joint: &str) -> Option<T> {
    bones.get(&format!("Fit_{joint}")).or_else(|| bones.get(joint)).copied()
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Shape::Standard => "standard",
            Shape::Wide => "wide",
            Shape::Peanut => "peanut",
            Shape::Stout => "stout",
            Shape::Slim => "slim",
            Shape::Small => "small",
            Shape::Tiny => "tiny",
            Shape::Big => "big",
            Shape::Giant => "giant",
        }
    }

    pub fn parse(s: &str) -> Option<Shape> {
        match s {
            "standard" => Some(Shape::Standard),
            "wide" => Some(Shape::Wide),
            "peanut" => Some(Shape::Peanut),
            "stout" => Some(Shape::Stout),
            "slim" => Some(Shape::Slim),
            "small" => Some(Shape::Small),
            "tiny" => Some(Shape::Tiny),
            "big" => Some(Shape::Big),
            "giant" => Some(Shape::Giant),
            _ => None,
        }
    }
}

/// The joints of an outfit GLB, one scene per joint in this order: the same as `ORDER` in
/// tools/assets/humanoid/carry.py. A joint the outfit does not cover has an empty scene.
pub const OUTFIT_JOINTS: [&str; 15] = [
    "Hips",
    "Head",
    "UpperArm_L",
    "LowerArm_L",
    "UpperArm_R",
    "LowerArm_R",
    "UpperLeg_L",
    "LowerLeg_L",
    "UpperLeg_R",
    "LowerLeg_R",
    "Chest",
    "Hand_L",
    "Hand_R",
    "Foot_L",
    "Foot_R",
];

/// data/body_fit.json's entries: model file -> shape name. An entry whose value is not a known
/// shape is left out, and anything that is not an object gives no entries (every model is then
/// Standard).
pub fn shapes_of(v: &serde_json::Value) -> HashMap<String, Shape> {
    let Some(o) = v.as_object() else {
        return HashMap::new();
    };
    o.iter()
        .filter_map(|(k, s)| Shape::parse(s.as_str()?).map(|sh| (k.clone(), sh)))
        .collect()
}

/// data/body_fit.json: model file -> its body shape. A file that is missing or does not parse
/// gives no entries, so every model is then Standard.
pub fn load_shapes() -> HashMap<String, Shape> {
    read_data("data/body_fit.json")
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .map(|v| shapes_of(&v))
        .unwrap_or_default()
}

/// Where a hat sits. A model with a bare head under the hat (`has_bare_head`, and the model lists
/// one in `bare_heads.json`) puts it at that head's top; otherwise at the fit's top.
pub fn hat_top(fit: &Fit, bare_top: Option<f32>, has_bare_head: bool) -> f32 {
    match (has_bare_head, bare_top) {
        (true, Some(t)) => t,
        _ => fit.top,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Hat,
    Face,
    Hand,
}

impl Slot {
    pub fn name(self) -> &'static str {
        match self {
            Slot::Hat => "hat",
            Slot::Face => "face",
            Slot::Hand => "hand",
        }
    }
}

/// Where an item sits and how big it is: its offset from its parent (the head, or the right
/// hand for a held item) and its scale. For a hat, `fit.top` must be the [`hat_top`].
pub fn placement(slot: Slot, id: &str, fit: &Fit) -> (Vec3, f32) {
    let head_scale = (fit.width / REFERENCE_WIDTH).clamp(0.85, 1.35);
    match slot {
        Slot::Hat => (Vec3::new(0.0, fit.top - 0.01, 0.0), head_scale),
        Slot::Face => {
            // the moustache sits just above the mouth, the clown halfway between eyes and mouth
            let y = match id {
                "moustache" => fit.mouth_y + 0.06,
                "clown" => (fit.eye_y + fit.mouth_y) / 2.0,
                _ => fit.eye_y,
            };
            (Vec3::new(0.0, y, fit.front + 0.005), head_scale)
        }
        Slot::Hand => (Vec3::new(0.0, -0.10, 0.05), 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIT: Fit = Fit {
        top: 0.6,
        width: 0.75,
        front: 0.306,
        eye_y: 0.25,
        mouth_y: 0.07,
    };

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn moustache_sits_above_the_mouth() {
        let (p, s) = placement(Slot::Face, "moustache", &FIT);
        assert!(close(p, Vec3::new(0.0, 0.13, 0.311)), "{p:?}");
        assert!((s - 0.75 / 0.62).abs() < 1e-5, "{s}");
    }

    #[test]
    fn clown_sits_halfway_between_eyes_and_mouth() {
        let (p, _) = placement(Slot::Face, "clown", &FIT);
        assert!(close(p, Vec3::new(0.0, 0.16, 0.311)), "{p:?}");
    }

    #[test]
    fn other_face_pieces_sit_at_the_eyes() {
        let (p, _) = placement(Slot::Face, "shades", &FIT);
        assert!(close(p, Vec3::new(0.0, 0.25, 0.311)), "{p:?}");
    }

    #[test]
    fn default_fit_fills_in_missing_fields() {
        assert_eq!(fit_of(&json!({})), DEFAULT_FIT);
        assert_eq!(
            fit_of(&json!({"top": 0.5})),
            Fit {
                top: 0.5,
                ..DEFAULT_FIT
            }
        );
        assert_eq!(DEFAULT_FIT.width, 0.7);
    }

    #[test]
    fn head_scale_is_clamped() {
        let narrow = Fit { width: 0.1, ..FIT };
        let wide = Fit { width: 5.0, ..FIT };
        assert_eq!(placement(Slot::Hat, "cowboy", &narrow).1, 0.85);
        assert_eq!(placement(Slot::Hat, "cowboy", &wide).1, 1.35);
    }

    #[test]
    fn hat_sits_on_the_top_of_the_head() {
        let (p, _) = placement(Slot::Hat, "cowboy", &FIT);
        assert!(close(p, Vec3::new(0.0, 0.59, 0.0)), "{p:?}");
    }

    #[test]
    fn hat_uses_the_bare_head_only_when_there_is_one() {
        assert_eq!(hat_top(&FIT, Some(0.55), true), 0.55);
        assert_eq!(hat_top(&FIT, Some(0.55), false), 0.6, "no bare head shown");
        assert_eq!(hat_top(&FIT, None, true), 0.6, "model has no bare head");
        let bare = Fit {
            top: hat_top(&FIT, Some(0.55), true),
            ..FIT
        };
        let (p, _) = placement(Slot::Hat, "cowboy", &bare);
        assert!(close(p, Vec3::new(0.0, 0.54, 0.0)), "{p:?}");
    }

    #[test]
    fn held_item_sits_in_the_hand() {
        let (p, s) = placement(Slot::Hand, "coffee", &FIT);
        assert!(close(p, Vec3::new(0.0, -0.10, 0.05)), "{p:?}");
        assert_eq!(s, 1.0);
    }

    #[test]
    fn shape_names_round_trip() {
        for sh in [Shape::Standard, Shape::Wide, Shape::Peanut, Shape::Stout, Shape::Slim, Shape::Small, Shape::Tiny, Shape::Big, Shape::Giant] {
            assert_eq!(Shape::parse(sh.name()), Some(sh));
        }
        assert_eq!(Shape::parse("huge"), None);
        assert_eq!(Shape::parse("Wide"), None, "names are lower case");
    }

    #[test]
    fn shapes_of_keeps_good_entries_and_drops_bad_ones() {
        let v = json!({"a.glb": "wide", "b.glb": "huge", "c.glb": 3, "d.glb": "peanut"});
        let m = shapes_of(&v);
        assert_eq!(m.len(), 2);
        assert_eq!(m.get("a.glb"), Some(&Shape::Wide));
        assert_eq!(m.get("d.glb"), Some(&Shape::Peanut));
        assert!(shapes_of(&json!(["wide"])).is_empty(), "not an object");
        assert!(shapes_of(&json!("wide")).is_empty(), "not an object");
    }

    #[test]
    fn default_shape_is_standard() {
        assert_eq!(Shape::default(), Shape::Standard);
    }

    #[test]
    fn every_head_fit_has_all_five_keys() {
        // so that DEFAULT_FIT fills in nothing for a listed model today
        let text = read_data("data/head_fit.json").expect("data/head_fit.json");
        let v: serde_json::Value = serde_json::from_str(&text).expect("json");
        let o = v.as_object().expect("object");
        assert!(!o.is_empty());
        for (k, f) in o {
            let f = f.as_object().unwrap_or_else(|| panic!("{k}"));
            for key in ["top", "width", "front", "eye_y", "mouth_y"] {
                assert!(f.get(key).is_some_and(|x| x.is_f64()), "{k} lacks {key}");
            }
            assert_eq!(f.len(), 5, "{k}");
        }
    }
}
