//! Look parts: what a pack's `look/` folder may hold, and the checks on those files
//! (ADR 0022, decisions 4, 9 and 10).
//!
//! A look part changes only how things look: tiles, ambience, fonts, worn items, characters and
//! emotes. This module holds
//!
//! - the rig the game's characters share ([`RIG_BONES`]) and the six wear slots ([`SLOTS`]);
//! - the three small JSON files a pack carries beside its GLBs: `look/wardrobe/items.json`
//!   (attachment data: parent joint, offset, scale per item), `look/characters/characters.json`
//!   (models and their head fit) and `look/emotes/emotes.json`;
//! - [`check_glb`]: a binary glTF is read as untrusted input and held to caps on size, triangles,
//!   nodes, joints, textures and bounds; a character must be opaque; an emote holds clips only,
//!   with caps on length, bone translation and scale;
//! - [`WornId`]: the id of a worn item, bound to the hash of the pack that carries it.
//!
//! Nothing here reads a file system or the network; callers pass bytes.

use serde::Deserialize;
use serde_json::Value;

use crate::Error;

/// The six places an item can be worn. One item per slot.
pub const SLOTS: [&str; 6] = ["hat", "face", "hand", "body", "back", "neck"];
/// Characters the game no longer has, by the name of their model: the first main character
/// (`scene_all`) and the cast of officials, police and rally-goers, all removed on 2026-12-30.
const RETIRED: [&str; 26] = [
    "scene_all", "agent_buzz", "agent_bun", "agent_shaved", "executive", "judge", "officer",
    "plainclothes", "president", "vice_president", "rally_hat", "rally_sign", "reporter",
    "representative", "rep_beard", "rep_cream", "rep_open_collar", "rep_ginger", "riot_a",
    "riot_b", "senator", "senator_glasses", "senator_plum", "senator_bob", "senator_tan",
    "staffer",
];
/// Who a removed character becomes: Blue, the main character.
pub const STAND_IN: &str = "models/blue.glb";

/// Whether `model` (`models/<name>.glb`) is a character the game no longer has. A sign-in token made
/// before he went names him for a day, and an older client for longer.
pub fn is_retired(model: &str) -> bool {
    model.strip_prefix("models/").and_then(|m| m.strip_suffix(".glb")).is_some_and(|m| RETIRED.contains(&m))
}

/// Most items a character wears at once: one per slot.
pub const WEAR_MAX: usize = SLOTS.len();
/// Longest a worn id may be, in bytes (`<pack>:<item>@<64 hex>`). The list sits in a signed token.
pub const WORN_ID_MAX: usize = 32 + 1 + 32 + 1 + 64;

/// The joints of the game's character rig (read from `assets/models/*.glb`), the only nodes an
/// item may hang on or an emote may move.
pub const RIG_BONES: [&str; 16] = [
    "Rig",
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

/// What each of [`RIG_BONES`] hangs under, in the same order. A clip finds a character's parts by their
/// path from the root, so a joint in the wrong place is one nothing moves.
const RIG_PARENTS: [&str; 16] = [
    "Character",
    "Rig",
    "Chest",
    "Chest",
    "UpperArm_L",
    "Chest",
    "UpperArm_R",
    "Hips",
    "UpperLeg_L",
    "Hips",
    "UpperLeg_R",
    "Hips",
    "LowerArm_L",
    "LowerArm_R",
    "LowerLeg_L",
    "LowerLeg_R",
];

fn rig_parent(bone: &str) -> Option<&'static str> {
    RIG_BONES.iter().position(|b| *b == bone).map(|i| RIG_PARENTS[i])
}

/// The places on every character made for holding and wearing things (docs/design/humanoids.md). They
/// move with their joint and no clip moves them.
pub const RIG_POINTS: [&str; 5] = ["Hold_L", "Hold_R", "Hip_L", "Hip_R", "Back"];

/// What an item may be attached to: the rig's joints, without the root, and the places on them.
pub fn parent_ok(name: &str) -> bool {
    name != "Rig" && RIG_BONES.contains(&name) || RIG_POINTS.contains(&name)
}

/// The extensions a look GLB may use or require. Anything else is refused.
const GLB_EXTENSIONS: [&str; 2] = ["KHR_texture_transform", "KHR_materials_emissive_strength"];

/// What a GLB is for, which sets its caps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlbRole {
    /// A worn item.
    Wardrobe,
    /// A character model: opaque, with bounds.
    Character,
    /// A set of animation clips on the game's rig: no meshes at all.
    Emote,
}

/// The caps for one role.
#[derive(Debug, Clone, Copy)]
pub struct GlbLimits {
    pub bytes: usize,
    pub triangles: u64,
    pub nodes: usize,
    pub joints: usize,
    /// a texture's width and height, in pixels, at most
    pub texture: u32,
    /// at most this long on each axis, in metres
    pub extent_max: f32,
    /// a character's height (y extent) is at least this and at most `extent_max`
    pub height_min: f32,
}

impl GlbRole {
    pub fn limits(self) -> GlbLimits {
        match self {
            GlbRole::Wardrobe => GlbLimits {
                bytes: 2 * 1024 * 1024,
                triangles: 20_000,
                nodes: 64,
                joints: 0,
                texture: 512,
                extent_max: 1.5,
                height_min: 0.0,
            },
            GlbRole::Character => GlbLimits {
                bytes: 8 * 1024 * 1024,
                triangles: 100_000,
                nodes: 512,
                joints: 128,
                texture: 1024,
                extent_max: 4.0,
                height_min: 0.2,
            },
            GlbRole::Emote => GlbLimits {
                bytes: 512 * 1024,
                triangles: 0,
                nodes: 64,
                joints: 0,
                texture: 0,
                extent_max: 0.0,
                height_min: 0.0,
            },
        }
    }
}

/// An emote clip is at most this long, in seconds.
pub const CLIP_SECONDS_MAX: f32 = 10.0;
/// A clip has at most this many keyframes on one channel.
pub const CLIP_KEYS_MAX: u32 = 1_200;
/// A clips file holds at most this many clips.
pub const CLIPS_MAX: usize = 8;
/// A bone's animated translation, per axis, in metres, at most.
pub const BONE_MOVE_MAX: f32 = 1.0;
/// A bone's animated scale, per axis, within this range.
pub const BONE_SCALE: (f32, f32) = (0.5, 1.5);

/// What a checked GLB holds, for the caller's own rules.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GlbReport {
    pub triangles: u64,
    pub nodes: usize,
    pub joints: usize,
    /// the size of the meshes' box, in the file's own units (metres)
    pub extent: [f32; 3],
    /// each clip's length in seconds
    pub clips: Vec<f32>,
    /// names of nodes (for item and head lookups)
    pub node_names: Vec<String>,
}

fn bad(msg: impl Into<String>) -> Error {
    Error::Invalid(msg.into())
}

const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;

fn rd32(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn usize_of(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

fn f32s(v: &Value, n: usize) -> Option<Vec<f32>> {
    let a = v.as_array()?;
    (a.len() == n).then_some(())?;
    a.iter().map(|x| x.as_f64().map(|f| f as f32)).collect()
}

/// Read and check the binary glTF in `bytes` for `role`. See the module's text for the rules.
pub fn check_glb(bytes: &[u8], role: GlbRole) -> Result<GlbReport, Error> {
    let lim = role.limits();
    if bytes.len() > lim.bytes {
        return Err(Error::Limit(format!(
            "the GLB is {} bytes, the limit is {}",
            bytes.len(),
            lim.bytes
        )));
    }
    if bytes.get(..4) != Some(b"glTF") || rd32(bytes, 4) != Some(2) {
        return Err(bad("not a GLB (binary glTF 2)"));
    }
    if rd32(bytes, 8).map(|n| n as usize) != Some(bytes.len()) {
        return Err(bad("the GLB's length field does not match the file"));
    }
    // chunks: JSON first, then at most one BIN, then nothing
    let jlen = rd32(bytes, 12).ok_or_else(|| bad("the GLB is cut short"))? as usize;
    if rd32(bytes, 16) != Some(JSON_CHUNK) {
        return Err(bad("the GLB's first chunk is not JSON"));
    }
    let jend = 20usize.checked_add(jlen).filter(|&e| e <= bytes.len()).ok_or_else(|| bad("the JSON chunk runs past the file"))?;
    let doc: Value = serde_json::from_slice(&bytes[20..jend]).map_err(|e| Error::Json(format!("GLB JSON: {e}")))?;
    let mut bin: &[u8] = &[];
    let mut at = jend;
    if at < bytes.len() {
        let blen = rd32(bytes, at).ok_or_else(|| bad("the GLB is cut short"))? as usize;
        if rd32(bytes, at + 4) != Some(BIN_CHUNK) {
            return Err(bad("the GLB's second chunk is not BIN"));
        }
        let s = at + 8;
        let e = s.checked_add(blen).filter(|&e| e <= bytes.len()).ok_or_else(|| bad("the BIN chunk runs past the file"))?;
        bin = &bytes[s..e];
        at = e;
        if at != bytes.len() {
            return Err(bad("the GLB has a chunk after its BIN chunk"));
        }
    }

    // extensions
    for key in ["extensionsUsed", "extensionsRequired"] {
        if let Some(list) = doc.get(key).and_then(Value::as_array) {
            for e in list {
                let name = e.as_str().unwrap_or("");
                if !GLB_EXTENSIONS.contains(&name) {
                    return Err(bad(format!("extension {name:?} is not allowed")));
                }
            }
        }
    }
    // buffers: the one embedded in the file, no uri
    let buffers = doc.get("buffers").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    if buffers.len() > 1 {
        return Err(bad("a look GLB has one buffer"));
    }
    for b in buffers {
        if b.get("uri").is_some() {
            return Err(bad("a buffer names a uri; everything must be inside the GLB"));
        }
        if usize_of(b.get("byteLength").unwrap_or(&Value::Null)).is_none_or(|n| n > bin.len()) {
            return Err(bad("a buffer is longer than the BIN chunk"));
        }
    }
    let arr = |k: &str| doc.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let views = arr("bufferViews");
    let accessors = arr("accessors");
    let nodes = arr("nodes");
    if nodes.len() > lim.nodes {
        return Err(Error::Limit(format!("{} nodes, the limit is {}", nodes.len(), lim.nodes)));
    }
    let mut joints = 0usize;
    for s in arr("skins") {
        joints += s.get("joints").and_then(Value::as_array).map_or(0, Vec::len);
    }
    if joints > lim.joints {
        return Err(Error::Limit(format!("{joints} joints, the limit is {}", lim.joints)));
    }

    // slice of a buffer view, checked
    let view_bytes = |vi: usize| -> Result<&[u8], Error> {
        let v = views.get(vi).ok_or_else(|| bad("a bufferView is missing"))?;
        let off = v.get("byteOffset").map_or(Some(0), usize_of).ok_or_else(|| bad("a bad byteOffset"))?;
        let len = usize_of(v.get("byteLength").unwrap_or(&Value::Null)).ok_or_else(|| bad("a bad byteLength"))?;
        let end = off.checked_add(len).filter(|&e| e <= bin.len()).ok_or_else(|| bad("a bufferView runs past the BIN chunk"))?;
        Ok(&bin[off..end])
    };
    // the floats of a FLOAT accessor of `width` components, tightly packed or strided
    let read_floats = |ai: usize, width: usize| -> Result<Vec<f32>, Error> {
        let a = accessors.get(ai).ok_or_else(|| bad("an accessor is missing"))?;
        let count = usize_of(a.get("count").unwrap_or(&Value::Null)).ok_or_else(|| bad("a bad accessor count"))?;
        if a.get("componentType").and_then(Value::as_u64) != Some(5126) || a.get("sparse").is_some() {
            return Err(bad("an animation accessor must be plain FLOAT"));
        }
        let vi = usize_of(a.get("bufferView").unwrap_or(&Value::Null)).ok_or_else(|| bad("an accessor has no bufferView"))?;
        let view = view_bytes(vi)?;
        let stride = views[vi].get("byteStride").map_or(Some(width * 4), usize_of).ok_or_else(|| bad("a bad byteStride"))?;
        let base = a.get("byteOffset").map_or(Some(0), usize_of).ok_or_else(|| bad("a bad accessor offset"))?;
        let mut out = Vec::with_capacity(count.min(1 << 16) * width);
        for i in 0..count {
            let s = i.checked_mul(stride).and_then(|x| x.checked_add(base)).ok_or_else(|| bad("an accessor overflows"))?;
            for c in 0..width {
                let p = s + c * 4;
                let b = view.get(p..p + 4).ok_or_else(|| bad("an accessor runs past its view"))?;
                let f = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                if !f.is_finite() {
                    return Err(bad("an animation value is not a finite number"));
                }
                out.push(f);
            }
        }
        Ok(out)
    };

    // nodes: a model is drawn as it is built. A matrix, or a scale far from 1, would undo the bounds.
    if role != GlbRole::Emote {
        for n in nodes {
            if n.get("matrix").is_some() {
                return Err(bad("a node uses a matrix; use translation, rotation and scale"));
            }
            if let Some(sc) = n.get("scale") {
                let ok = f32s(sc, 3).is_some_and(|v| v.iter().all(|x| x.is_finite() && (0.5..=2.0).contains(x)));
                // the game's own models hide parts (face swaps) with a scale of 0
                let hidden = f32s(sc, 3).is_some_and(|v| v.iter().all(|x| *x == 0.0));
                if !ok && !(hidden && role == GlbRole::Wardrobe) {
                    return Err(bad("a node's scale must be between 0.5 and 2"));
                }
            }
            if let Some(t) = n.get("translation") {
                if !f32s(t, 3).is_some_and(|v| v.iter().all(|x| x.is_finite() && x.abs() <= 2.0)) {
                    return Err(bad("a node's translation must be within 2 m"));
                }
            }
        }
    }

    // meshes: triangles and bounds
    let mut report = GlbReport { nodes: nodes.len(), joints, ..GlbReport::default() };
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut any_mesh = false;
    for m in arr("meshes") {
        for p in m.get("primitives").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            any_mesh = true;
            if p.get("mode").and_then(Value::as_u64).is_some_and(|m| m != 4) {
                return Err(bad("only triangle meshes are allowed"));
            }
            let pos = usize_of(p.get("attributes").and_then(|a| a.get("POSITION")).unwrap_or(&Value::Null))
                .and_then(|i| accessors.get(i))
                .ok_or_else(|| bad("a mesh has no POSITION"))?;
            // the bounds come from the vertices themselves: a declared min and max prove nothing
            let pi = usize_of(p.get("attributes").and_then(|a| a.get("POSITION")).unwrap_or(&Value::Null)).unwrap_or(usize::MAX);
            let verts = read_floats(pi, 3)?;
            if verts.is_empty() {
                return Err(bad("a mesh has no vertices"));
            }
            let (mut mn, mut mx) = ([f32::MAX; 3], [f32::MIN; 3]);
            for v in verts.chunks_exact(3) {
                for k in 0..3 {
                    mn[k] = mn[k].min(v[k]);
                    mx[k] = mx[k].max(v[k]);
                }
            }
            for k in 0..3 {
                if !mn[k].is_finite() || !mx[k].is_finite() || mn[k] > mx[k] {
                    return Err(bad("POSITION bounds are not numbers"));
                }
                lo[k] = lo[k].min(mn[k]);
                hi[k] = hi[k].max(mx[k]);
            }
            let n = match p.get("indices").and_then(usize_of) {
                Some(i) => accessors.get(i).and_then(|a| a.get("count")).and_then(Value::as_u64),
                None => pos.get("count").and_then(Value::as_u64),
            }
            .ok_or_else(|| bad("a mesh's count is missing"))?;
            report.triangles = report.triangles.saturating_add(n / 3);
        }
    }
    if report.triangles > lim.triangles {
        return Err(Error::Limit(format!("{} triangles, the limit is {}", report.triangles, lim.triangles)));
    }
    if role == GlbRole::Emote && (any_mesh || !arr("skins").is_empty() || !arr("images").is_empty()) {
        return Err(bad("an emote file holds clips only, no meshes, skins or images"));
    }
    if any_mesh {
        for k in 0..3 {
            report.extent[k] = hi[k] - lo[k];
            if report.extent[k] > lim.extent_max {
                return Err(bad(format!("the model is {:.2} m on one axis, the limit is {}", report.extent[k], lim.extent_max)));
            }
        }
        if role == GlbRole::Character && report.extent[1] < lim.height_min {
            return Err(bad(format!("the character is {:.2} m tall, at least {} m is needed", report.extent[1], lim.height_min)));
        }
    } else if role != GlbRole::Emote {
        return Err(bad("the file holds no mesh"));
    }

    // images: PNG inside the file, header-checked
    for im in arr("images") {
        if im.get("uri").is_some() {
            return Err(bad("an image names a uri; everything must be inside the GLB"));
        }
        if im.get("mimeType").and_then(Value::as_str) != Some("image/png") {
            return Err(bad("textures must be PNG"));
        }
        let vi = usize_of(im.get("bufferView").unwrap_or(&Value::Null)).ok_or_else(|| bad("an image has no bufferView"))?;
        let b = view_bytes(vi)?;
        let head = b.get(..24).ok_or_else(|| bad("a texture is not a PNG"))?;
        if head[..8] != [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] || &head[12..16] != b"IHDR" {
            return Err(bad("a texture is not a PNG"));
        }
        let w = rd32(&head[16..], 0).unwrap_or(u32::MAX).swap_bytes();
        let h = rd32(&head[20..], 0).unwrap_or(u32::MAX).swap_bytes();
        if w == 0 || h == 0 || w > lim.texture || h > lim.texture {
            return Err(bad(format!("a texture is {w}x{h}, the limit is {0}x{0}", lim.texture)));
        }
    }
    // opaque: characters cannot hide
    if role == GlbRole::Character {
        for m in arr("materials") {
            if m.get("alphaMode").and_then(Value::as_str).is_some_and(|a| a != "OPAQUE") {
                return Err(bad("a character must be opaque (alphaMode OPAQUE)"));
            }
            let a = m.get("pbrMetallicRoughness").and_then(|p| p.get("baseColorFactor")).and_then(|c| f32s(c, 4));
            if a.is_some_and(|c| c[3] < 1.0) {
                return Err(bad("a character must be opaque (baseColorFactor alpha 1)"));
            }
        }
    }

    // names
    report.node_names = nodes.iter().map(|n| n.get("name").and_then(Value::as_str).unwrap_or("").to_string()).collect();

    // the skeleton: each joint where the game's characters have it. One made for the first rig, whose head
    // hung on the hips, would load and then not move
    let mut parent: Vec<Option<usize>> = vec![None; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        for c in n.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            if let Some(p) = usize_of(c).and_then(|c| parent.get_mut(c)) {
                *p = Some(i);
            }
        }
    }
    if role != GlbRole::Wardrobe {
        for (i, name) in report.node_names.iter().enumerate() {
            let Some(want) = rig_parent(name) else { continue };
            let has = parent[i].map_or("nothing", |p| report.node_names[p].as_str());
            if has != want {
                return Err(bad(format!("the joint {name} hangs under {has}, not {want}: this was made for another rig (docs/design/humanoids.md)")));
            }
        }
    }

    // clips
    let anims = arr("animations");
    if role == GlbRole::Emote && (anims.is_empty() || anims.len() > CLIPS_MAX) {
        return Err(bad(format!("an emote file holds 1 to {CLIPS_MAX} clips")));
    }
    if role != GlbRole::Emote && !anims.is_empty() {
        return Err(bad("only an emote file holds clips"));
    }
    for an in anims {
        let samplers = an.get("samplers").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        let mut length = 0f32;
        for ch in an.get("channels").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            let t = ch.get("target").ok_or_else(|| bad("a channel has no target"))?;
            let ni = usize_of(t.get("node").unwrap_or(&Value::Null)).ok_or_else(|| bad("a channel has no node"))?;
            let name = report.node_names.get(ni).map(String::as_str).unwrap_or("");
            if !RIG_BONES.contains(&name) {
                return Err(bad(format!("a clip moves {name:?}, which is not a joint of the game's rig")));
            }
            let path = t.get("path").and_then(Value::as_str).unwrap_or("");
            let si = usize_of(ch.get("sampler").unwrap_or(&Value::Null)).ok_or_else(|| bad("a channel has no sampler"))?;
            let s = samplers.get(si).ok_or_else(|| bad("a sampler is missing"))?;
            let input = usize_of(s.get("input").unwrap_or(&Value::Null)).ok_or_else(|| bad("a sampler has no input"))?;
            let output = usize_of(s.get("output").unwrap_or(&Value::Null)).ok_or_else(|| bad("a sampler has no output"))?;
            if s.get("interpolation").and_then(Value::as_str).is_some_and(|i| i == "CUBICSPLINE") {
                return Err(bad("cubic spline clips are not allowed"));
            }
            let keys = accessors.get(input).and_then(|a| a.get("count")).and_then(Value::as_u64).unwrap_or(u64::MAX);
            if keys == 0 || keys > u64::from(CLIP_KEYS_MAX) {
                return Err(bad(format!("a channel has {keys} keyframes, the limit is {CLIP_KEYS_MAX}")));
            }
            let times = read_floats(input, 1)?;
            let end = times.iter().copied().fold(0f32, f32::max);
            if times.iter().any(|&t| t < 0.0) || end > CLIP_SECONDS_MAX {
                return Err(bad(format!("a clip runs {end:.1} s, the limit is {CLIP_SECONDS_MAX} s")));
            }
            length = length.max(end);
            match path {
                "rotation" => {}
                "translation" => {
                    let v = read_floats(output, 3)?;
                    if v.iter().any(|x| x.abs() > BONE_MOVE_MAX) {
                        return Err(bad(format!("a bone moves more than {BONE_MOVE_MAX} m")));
                    }
                }
                "scale" => {
                    let v = read_floats(output, 3)?;
                    if v.iter().any(|x| *x < BONE_SCALE.0 || *x > BONE_SCALE.1) {
                        return Err(bad(format!("a bone scales outside {} to {}", BONE_SCALE.0, BONE_SCALE.1)));
                    }
                }
                other => return Err(bad(format!("channel path {other:?} is not allowed"))),
            }
        }
        report.clips.push(length);
    }
    Ok(report)
}

// ---- the JSON files a pack carries ----

/// One worn item's attachment data (`look/wardrobe/items.json`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WardrobeItem {
    /// 1 to 32 of `a-z`, `0-9`, `_` and `-`; the player-visible id is `<pack>:<id>`
    pub id: String,
    pub label: String,
    pub slot: String,
    /// the item's GLB, `look/wardrobe/<name>.glb`
    pub file: String,
    /// the rig joint it hangs on
    pub parent: String,
    #[serde(default)]
    pub offset: [f32; 3],
    #[serde(default = "one")]
    pub scale: f32,
}

fn one() -> f32 {
    1.0
}

#[derive(Deserialize)]
struct ItemsFile {
    items: Vec<WardrobeItem>,
}

/// What a page shows of a worn item, a character or an emote (ids and names, no files).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct WardrobeItemInfo {
    pub id: String,
    pub label: String,
    pub slot: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PackCharacterInfo {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PackEmoteInfo {
    pub id: String,
    pub label: String,
}

impl From<&WardrobeItem> for WardrobeItemInfo {
    fn from(i: &WardrobeItem) -> Self {
        WardrobeItemInfo { id: i.id.clone(), label: i.label.clone(), slot: i.slot.clone() }
    }
}

impl From<&PackCharacter> for PackCharacterInfo {
    fn from(c: &PackCharacter) -> Self {
        PackCharacterInfo { id: c.id.clone(), label: c.label.clone() }
    }
}

impl From<&PackEmote> for PackEmoteInfo {
    fn from(e: &PackEmote) -> Self {
        PackEmoteInfo { id: e.id.clone(), label: e.label.clone() }
    }
}

/// Most items one pack lists.
pub const ITEMS_MAX: usize = 200;

/// An item or character id inside a pack: 1 to 32 of `a-z`, `0-9`, `_`, `-`.
pub fn item_id_ok(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn label_ok(s: &str) -> bool {
    (1..=64).contains(&s.chars().count()) && !s.chars().any(char::is_control)
}

/// Parse and check `look/wardrobe/items.json`.
pub fn parse_wardrobe(bytes: &[u8]) -> Result<Vec<WardrobeItem>, Error> {
    let f: ItemsFile = serde_json::from_slice(bytes).map_err(|e| Error::Json(format!("items.json: {e}")))?;
    if f.items.len() > ITEMS_MAX {
        return Err(Error::Limit(format!("{} items, the limit is {ITEMS_MAX}", f.items.len())));
    }
    let mut seen = std::collections::HashSet::new();
    for i in &f.items {
        if !item_id_ok(&i.id) || !seen.insert(i.id.as_str()) {
            return Err(bad(format!("item id {:?} is not unique 1 to 32 of a-z, 0-9, _ and -", i.id)));
        }
        if !label_ok(&i.label) {
            return Err(bad(format!("item {:?} has no usable label", i.id)));
        }
        if !SLOTS.contains(&i.slot.as_str()) {
            return Err(bad(format!("item {:?}: slot {:?} is not one of {SLOTS:?}", i.id, i.slot)));
        }
        if !parent_ok(&i.parent) {
            return Err(bad(format!("item {:?}: {:?} is not a joint an item can hang on", i.id, i.parent)));
        }
        if !i.file.starts_with("look/wardrobe/") || !i.file.ends_with(".glb") {
            return Err(bad(format!("item {:?}: file must be look/wardrobe/<name>.glb", i.id)));
        }
        if i.offset.iter().any(|x| !x.is_finite() || x.abs() > 1.5) || !i.scale.is_finite() || !(0.1..=4.0).contains(&i.scale) {
            return Err(bad(format!("item {:?}: offset within 1.5 m and scale 0.1 to 4 are the limits", i.id)));
        }
    }
    Ok(f.items)
}

/// A head's measurements, as `data/head_fit.json` holds them. A field left out means the game's
/// default.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct HeadFit {
    pub top: Option<f32>,
    pub width: Option<f32>,
    pub front: Option<f32>,
    pub eye_y: Option<f32>,
    pub mouth_y: Option<f32>,
}

/// One character a pack adds (`look/characters/characters.json`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PackCharacter {
    pub id: String,
    pub label: String,
    /// `look/characters/<name>.glb`
    pub file: String,
    #[serde(default)]
    pub fit: Option<HeadFit>,
    /// the body shape outfits are fitted to: standard, wide or peanut; none is standard
    #[serde(default)]
    pub shape: Option<String>,
}

#[derive(Deserialize)]
struct CharactersFile {
    characters: Vec<PackCharacter>,
}

/// Most characters one pack lists.
pub const CHARACTERS_MAX: usize = 32;

pub fn parse_characters(bytes: &[u8]) -> Result<Vec<PackCharacter>, Error> {
    let f: CharactersFile = serde_json::from_slice(bytes).map_err(|e| Error::Json(format!("characters.json: {e}")))?;
    if f.characters.len() > CHARACTERS_MAX {
        return Err(Error::Limit(format!("{} characters, the limit is {CHARACTERS_MAX}", f.characters.len())));
    }
    let mut seen = std::collections::HashSet::new();
    for c in &f.characters {
        if !item_id_ok(&c.id) || !seen.insert(c.id.as_str()) {
            return Err(bad(format!("character id {:?} is not unique 1 to 32 of a-z, 0-9, _ and -", c.id)));
        }
        if !label_ok(&c.label) {
            return Err(bad(format!("character {:?} has no usable label", c.id)));
        }
        if !c.file.starts_with("look/characters/") || !c.file.ends_with(".glb") {
            return Err(bad(format!("character {:?}: file must be look/characters/<name>.glb", c.id)));
        }
        if let Some(shape) = &c.shape
            && !matches!(shape.as_str(), "standard" | "wide" | "peanut")
        {
            return Err(bad(format!("character {:?}: shape must be standard, wide or peanut", c.id)));
        }
        if let Some(fit) = &c.fit {
            for v in [fit.top, fit.width, fit.front, fit.eye_y, fit.mouth_y].into_iter().flatten() {
                if !v.is_finite() || v.abs() > 3.0 {
                    return Err(bad(format!("character {:?}: a head fit value is out of range", c.id)));
                }
            }
        }
    }
    Ok(f.characters)
}

/// One emote a pack adds (`look/emotes/emotes.json`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PackEmote {
    pub id: String,
    pub label: String,
    /// `look/emotes/<name>.glb`
    pub file: String,
    /// the clip's name inside the file
    pub clip: String,
}

#[derive(Deserialize)]
struct EmotesFile {
    emotes: Vec<PackEmote>,
}

/// Most emotes one pack lists.
pub const EMOTES_MAX: usize = 16;

pub fn parse_emotes(bytes: &[u8]) -> Result<Vec<PackEmote>, Error> {
    let f: EmotesFile = serde_json::from_slice(bytes).map_err(|e| Error::Json(format!("emotes.json: {e}")))?;
    if f.emotes.len() > EMOTES_MAX {
        return Err(Error::Limit(format!("{} emotes, the limit is {EMOTES_MAX}", f.emotes.len())));
    }
    let mut seen = std::collections::HashSet::new();
    for e in &f.emotes {
        if !item_id_ok(&e.id) || !seen.insert(e.id.as_str()) {
            return Err(bad(format!("emote id {:?} is not unique 1 to 32 of a-z, 0-9, _ and -", e.id)));
        }
        if !label_ok(&e.label) || !label_ok(&e.clip) {
            return Err(bad(format!("emote {:?} has no usable label or clip name", e.id)));
        }
        if !e.file.starts_with("look/emotes/") || !e.file.ends_with(".glb") {
            return Err(bad(format!("emote {:?}: file must be look/emotes/<name>.glb", e.id)));
        }
    }
    Ok(f.emotes)
}

// ---- worn ids ----

/// An id in `Character.wear`. Built-in items are bare (`cowboy`). A pack's item is
/// `<pack id>:<item>@<pack hash>`: the hash is the BLAKE3 of the approved `pack.json`, so a
/// sideloaded pack that claims the same id is a different pack and does not match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WornId<'a> {
    Builtin(&'a str),
    Pack { pack: &'a str, item: &'a str, hash: &'a str },
}

impl<'a> WornId<'a> {
    pub fn parse(s: &'a str) -> Option<WornId<'a>> {
        if s.len() > WORN_ID_MAX {
            return None;
        }
        match s.split_once(':') {
            None => item_id_ok(s).then_some(WornId::Builtin(s)),
            Some((pack, rest)) => {
                let (item, hash) = rest.split_once('@')?;
                (crate::pack::valid_pack_id(pack) && item_id_ok(item) && crate::is_hash(hash))
                    .then_some(WornId::Pack { pack, item, hash })
            }
        }
    }

    /// The text form of a pack item's worn id.
    pub fn format(pack: &str, item: &str, hash: &str) -> String {
        format!("{pack}:{item}@{hash}")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn hat_glb() -> Vec<u8> {
        hat("", "[0.2,0.3,0.2]")
    }

    /// A minimal GLB with `json` and `bin`.
    fn glb(json: &str, bin: &[u8]) -> Vec<u8> {
        let mut j = json.as_bytes().to_vec();
        while !j.len().is_multiple_of(4) {
            j.push(b' ');
        }
        let mut b = bin.to_vec();
        while !b.len().is_multiple_of(4) {
            b.push(0);
        }
        let total = 12 + 8 + j.len() + if b.is_empty() { 0 } else { 8 + b.len() };
        let mut v = b"glTF".to_vec();
        v.extend_from_slice(&2u32.to_le_bytes());
        v.extend_from_slice(&(total as u32).to_le_bytes());
        v.extend_from_slice(&(j.len() as u32).to_le_bytes());
        v.extend_from_slice(&JSON_CHUNK.to_le_bytes());
        v.extend_from_slice(&j);
        if !b.is_empty() {
            v.extend_from_slice(&(b.len() as u32).to_le_bytes());
            v.extend_from_slice(&BIN_CHUNK.to_le_bytes());
            v.extend_from_slice(&b);
        }
        v
    }

    fn hat(extra_material: &str, max: &str) -> Vec<u8> {
        let hi: Vec<f32> = serde_json::from_str(max).unwrap();
        let lo = [-0.2f32, 0.0, -0.2];
        let mut bin = Vec::new();
        // four vertices: the two corners that give the bounds, and two between them
        for p in [lo, [hi[0], hi[1], hi[2]], [lo[0], hi[1], lo[2]], [hi[0], lo[1], hi[2]]] {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        glb(
            &format!(
                r#"{{"asset":{{"version":"2.0"}},"nodes":[{{"name":"hat","mesh":0}}],
                "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],
                "materials":[{{{extra_material}}}],
                "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":48}}],
                "buffers":[{{"byteLength":48}}],
                "accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-0.2,0,-0.2],"max":{max}}},
                             {{"componentType":5123,"count":6,"type":"SCALAR"}}]}}"#
            ),
            &bin,
        )
    }

    #[test]
    fn a_small_hat_passes() {
        let r = check_glb(&hat("", "[0.2,0.3,0.2]"), GlbRole::Wardrobe).unwrap();
        assert_eq!(r.triangles, 2);
        assert!((r.extent[1] - 0.3).abs() < 1e-6);
    }

    #[test]
    fn declared_bounds_must_match_the_vertices_and_nodes_cannot_rescale() {
        // a header that claims a small hat over big vertices is measured by its vertices
        let mut lying = hat("", "[0.2,9.0,0.2]");
        let text = String::from_utf8_lossy(&lying).replace("[0.2,9.0,0.2]", "[0.2,0.3,0.2]");
        lying = text.into_bytes();
        assert!(check_glb(&lying, GlbRole::Wardrobe).is_err());
        let scaled = |n: &str| {
            let g = hat("", "[0.2,0.3,0.2]");
            String::from_utf8_lossy(&g).replace(r#""name":"hat""#, &format!(r#""name":"hat",{n}"#)).into_bytes()
        };
        assert!(check_glb(&scaled(r#""scale":[1000,1000,1000]"#), GlbRole::Wardrobe).is_err());
        assert!(check_glb(&scaled(r#""matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1]"#), GlbRole::Wardrobe).is_err());
    }

    #[test]
    fn a_huge_hat_is_refused() {
        assert!(check_glb(&hat("", "[0.2,9.0,0.2]"), GlbRole::Wardrobe).is_err());
    }

    #[test]
    fn a_character_must_be_opaque_and_tall_enough() {
        let tall = "[0.3,1.8,0.3]";
        assert!(check_glb(&hat("", tall), GlbRole::Character).is_ok());
        assert!(check_glb(&hat(r#""alphaMode":"BLEND""#, tall), GlbRole::Character).is_err());
        assert!(check_glb(&hat(r#""pbrMetallicRoughness":{"baseColorFactor":[1,1,1,0.2]}"#, tall), GlbRole::Character).is_err());
        assert!(check_glb(&hat("", "[0.3,0.05,0.3]"), GlbRole::Character).is_err());
    }

    #[test]
    fn external_uris_extensions_and_junk_are_refused() {
        let with = |s: &str| glb(&format!(r#"{{"asset":{{"version":"2.0"}}{s}}}"#), &[]);
        assert!(check_glb(&with(r#","buffers":[{"uri":"x.bin","byteLength":4}]"#), GlbRole::Wardrobe).is_err());
        assert!(check_glb(&with(r#","extensionsUsed":["KHR_materials_transmission"]"#), GlbRole::Wardrobe).is_err());
        assert!(check_glb(b"not a glb", GlbRole::Wardrobe).is_err());
        let mut cut = hat("", "[0.2,0.3,0.2]");
        cut.truncate(cut.len() - 4);
        assert!(check_glb(&cut, GlbRole::Wardrobe).is_err());
        let mut long = hat("", "[0.2,0.3,0.2]");
        long.extend_from_slice(&[0; 8]);
        assert!(check_glb(&long, GlbRole::Wardrobe).is_err());
    }

    /// An emote with one rotation-less translation channel on `bone`, `times` and `moves` (xyz).
    fn emote(bone: &str, path: &str, times: &[f32], values: &[f32]) -> Vec<u8> {
        let mut bin = Vec::new();
        for t in times {
            bin.extend_from_slice(&t.to_le_bytes());
        }
        let tlen = bin.len();
        for v in values {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let w = if path == "rotation" { 4 } else { 3 };
        // the joint and everything it hangs under, itself first
        let mut names = vec![bone];
        while let Some(p) = rig_parent(names[names.len() - 1]) {
            names.push(p);
        }
        let nodes: Vec<String> = names.iter().enumerate().map(|(i, n)| if i == 0 { format!(r#"{{"name":"{n}"}}"#) } else { format!(r#"{{"name":"{n}","children":[{}]}}"#, i - 1) }).collect();
        let nodes = nodes.join(",");
        glb(
            &format!(
                r#"{{"asset":{{"version":"2.0"}},"nodes":[{nodes}],
                "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{tlen}}},{{"buffer":0,"byteOffset":{tlen},"byteLength":{}}}],
                "buffers":[{{"byteLength":{}}}],
                "accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"SCALAR"}},
                             {{"bufferView":1,"componentType":5126,"count":{},"type":"VEC{w}"}}],
                "animations":[{{"samplers":[{{"input":0,"output":1}}],"channels":[{{"sampler":0,"target":{{"node":0,"path":"{path}"}}}}]}}]}}"#,
                values.len() * 4,
                bin.len(),
                times.len(),
                times.len()
            ),
            &bin,
        )
    }

    #[test]
    fn an_emote_for_another_rig_is_refused() {
        let text = |b: &[u8]| check_glb(b, GlbRole::Emote).unwrap_err().to_string();
        let nod = emote("Head", "rotation", &[0.0, 1.0], &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        assert!(check_glb(&nod, GlbRole::Emote).is_ok());
        // the first rig's head hung on its hips (the same length, so the file's sizes still hold)
        let old = |from: &str, to: &str| nod.windows(from.len()).position(|w| w == from.as_bytes()).map(|i| [&nod[..i], to.as_bytes(), &nod[i + from.len()..]].concat()).unwrap();
        let said = text(&old(r#""Chest""#, r#""Belly""#));
        assert!(said.contains("the joint Head hangs under Belly, not Chest"), "{said}");
        // and a joint under nothing is one no clip can find
        assert!(text(&old(r#""children":[0]"#, r#""children":[ ]"#)).contains("the joint Head hangs under nothing"));
    }

    #[test]
    fn the_games_own_characters_have_the_rig_this_checks() {
        let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
        for m in ["blue", "cat", "capybara", "peanut", "brain", "pub", "rhino"] {
            let b = std::fs::read(models.join(format!("{m}.glb"))).unwrap();
            let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
            let j: Value = serde_json::from_slice(&b[20..20 + n]).unwrap();
            let nodes = j["nodes"].as_array().unwrap();
            let up = |name: &str| {
                let i = nodes.iter().position(|n| n["name"] == name).unwrap_or_else(|| panic!("{m} has no {name}"));
                nodes.iter().find(|n| n["children"].as_array().is_some_and(|c| c.iter().any(|c| c.as_u64() == Some(i as u64)))).and_then(|n| n["name"].as_str()).unwrap_or("")
            };
            for (bone, parent) in RIG_BONES.iter().zip(RIG_PARENTS) {
                assert_eq!(up(bone), parent, "{m}: {bone}");
            }
            for p in RIG_POINTS {
                assert!(RIG_BONES.contains(&up(p)), "{m}: {p}");
            }
        }
    }

    #[test]
    fn emote_caps_hold() {
        let ok = emote("Head", "translation", &[0.0, 1.0], &[0.0, 0.0, 0.0, 0.0, 0.2, 0.0]);
        assert_eq!(check_glb(&ok, GlbRole::Emote).unwrap().clips, vec![1.0]);
        // too long
        assert!(check_glb(&emote("Head", "translation", &[0.0, 30.0], &[0.0; 6]), GlbRole::Emote).is_err());
        // a bone flies off
        assert!(check_glb(&emote("Head", "translation", &[0.0, 1.0], &[0.0, 0.0, 0.0, 0.0, 5.0, 0.0]), GlbRole::Emote).is_err());
        // a bone grows
        assert!(check_glb(&emote("Head", "scale", &[0.0, 1.0], &[1.0, 1.0, 1.0, 4.0, 4.0, 4.0]), GlbRole::Emote).is_err());
        assert!(check_glb(&emote("Head", "scale", &[0.0, 1.0], &[1.0, 1.0, 1.0, 1.2, 1.2, 1.2]), GlbRole::Emote).is_ok());
        // not a joint of the rig
        assert!(check_glb(&emote("Tail", "translation", &[0.0, 1.0], &[0.0; 6]), GlbRole::Emote).is_err());
        // NaN
        let mut nan = [0.0f32; 6];
        nan[4] = f32::NAN;
        assert!(check_glb(&emote("Head", "translation", &[0.0, 1.0], &nan), GlbRole::Emote).is_err());
        // a hat is not an emote and an emote is not a hat
        assert!(check_glb(&hat("", "[0.2,0.3,0.2]"), GlbRole::Emote).is_err());
        assert!(check_glb(&ok, GlbRole::Wardrobe).is_err());
    }

    #[test]
    fn wardrobe_items_are_checked() {
        let good = r#"{"items":[{"id":"santa","label":"a santa hat","slot":"hat","file":"look/wardrobe/santa.glb","parent":"Head","offset":[0,0.6,0],"scale":1.0}]}"#;
        assert_eq!(parse_wardrobe(good.as_bytes()).unwrap().len(), 1);
        for (from, to) in [
            (r#""slot":"hat""#, r#""slot":"tail""#),
            (r#""parent":"Head""#, r#""parent":"Rig""#),
            (r#""parent":"Head""#, r#""parent":"Tail""#),
            (r#""scale":1.0"#, r#""scale":40.0"#),
            (r#"[0,0.6,0]"#, r#"[0,60,0]"#),
            ("look/wardrobe/santa.glb", "assets/santa.glb"),
        ] {
            assert!(parse_wardrobe(good.replace(from, to).as_bytes()).is_err(), "{to}");
        }
        for slot in SLOTS {
            assert!(parse_wardrobe(good.replace(r#""slot":"hat""#, &format!(r#""slot":"{slot}""#)).as_bytes()).is_ok());
        }
    }

    #[test]
    fn a_removed_character_is_retired_and_the_rest_are_not() {
        assert!(is_retired("models/scene_all.glb") && is_retired("models/judge.glb"));
        assert!(!is_retired(STAND_IN) && !is_retired("models/roasted_riot.glb") && !is_retired("judge") && !is_retired("pack:judge@00"));
        let c: serde_json::Value = serde_json::from_str(include_str!("../../../data/characters.json")).unwrap();
        let models: Vec<&str> = c["characters"].as_array().unwrap().iter().filter_map(|c| c["model"].as_str()).collect();
        assert!(models.contains(&STAND_IN) && !models.iter().any(|m| is_retired(m)));
    }

    #[test]
    fn characters_and_emotes_files() {
        let c = r#"{"characters":[{"id":"elf","label":"An elf","file":"look/characters/elf.glb","fit":{"top":0.7}}]}"#;
        assert_eq!(parse_characters(c.as_bytes()).unwrap()[0].fit.as_ref().unwrap().top, Some(0.7));
        assert!(parse_characters(c.replace("elf.glb", "elf.png").as_bytes()).is_err());
        let e = r#"{"emotes":[{"id":"jingle","label":"Jingle","file":"look/emotes/jingle.glb","clip":"Jingle"}]}"#;
        assert_eq!(parse_emotes(e.as_bytes()).unwrap().len(), 1);
        assert!(parse_emotes(e.replace("look/emotes", "look/x").as_bytes()).is_err());
    }

    #[test]
    fn character_shape_is_standard_wide_or_peanut() {
        let w = r#"{"characters":[{"id":"elf","label":"An elf","file":"look/characters/elf.glb","shape":"wide"}]}"#;
        assert_eq!(parse_characters(w.as_bytes()).unwrap()[0].shape.as_deref(), Some("wide"));
        let plain = r#"{"characters":[{"id":"elf","label":"An elf","file":"look/characters/elf.glb"}]}"#;
        assert_eq!(parse_characters(plain.as_bytes()).unwrap()[0].shape, None);
        assert!(parse_characters(w.replace("wide", "huge").as_bytes()).is_err());
    }

    #[test]
    fn worn_ids() {
        let h = "a".repeat(64);
        assert_eq!(WornId::parse("cowboy"), Some(WornId::Builtin("cowboy")));
        let s = WornId::format("vox-christmas", "santa", &h);
        assert!(matches!(WornId::parse(&s), Some(WornId::Pack { pack: "vox-christmas", item: "santa", .. })));
        assert!(WornId::parse("vox-christmas:santa").is_none(), "a pack item needs its hash");
        assert!(WornId::parse(&format!("Vox:santa@{h}")).is_none());
        assert!(WornId::parse(&format!("x:y@{}", "z".repeat(64))).is_none());
        assert!(WornId::parse(&"a".repeat(300)).is_none());
    }
}
