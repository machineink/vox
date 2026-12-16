//! Templates: small authored structures that generators and builders set into worlds
//! (`docs/design/world-generators.md`, "Templates"). A template is its blocks (decoded chunks,
//! cells numbered from its own corner, palette by name), a description (`TemplateSpec`: size,
//! anchors, tags, ground policy, surround, material slots) and nothing else. No file access here:
//! `vox-format` reads and writes the folder (`template.ron` and `zones/*.blocks`).
//!
//! A [`Placement`] sets a template in a world at a point, turned by a [`Transform`] (a quarter
//! turn count and a mirror, chosen by a seed), with its material slots swapped. Everything about
//! a placement is integer arithmetic, so every machine sees the same one.

use super::claim::{GroundPolicy, Surround, SurroundMode};
use crate::world::{CHUNK, Chunk, ChunkKey};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The largest a template may be along an axis, in blocks.
pub const MAX_SIDE: i32 = 128;
/// Most anchors, slots and tags a template may name.
const MAX_NAMES: usize = 256;

/// Which way an anchor faces: the way out of the door, the way the road runs off, and so on. `North`
/// is toward lower z, `East` toward higher x.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    /// A quarter turn clockwise seen from above (north to east to south to west).
    pub fn turned(self) -> Facing {
        match self {
            Facing::North => Facing::East,
            Facing::East => Facing::South,
            Facing::South => Facing::West,
            Facing::West => Facing::North,
        }
    }

    /// The mirror image across the x axis' middle (east and west swap).
    pub fn mirrored(self) -> Facing {
        match self {
            Facing::East => Facing::West,
            Facing::West => Facing::East,
            other => other,
        }
    }
}

/// What an anchor is for: where other works connect to a template.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AnchorKind {
    /// A way in or out of the building.
    Door,
    /// Where a road meets it.
    Road,
    /// Where a dungeon's corridor meets it.
    Corridor,
    /// Where a character may start.
    Spawn,
}

/// A named point in a template, in its own blocks.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Anchor {
    pub name: String,
    pub kind: AnchorKind,
    pub at: [i32; 3],
    pub facing: Facing,
}

/// A material slot: a role (`"wall"`, `"roof"`) and the palette entry that fills it by default. A
/// placement may swap the entry for another block, so one template serves many materials.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Slot {
    pub name: String,
    pub block: String,
}

/// Everything about a template but its blocks: the contents of `template.ron`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TemplateSpec {
    pub name: String,
    /// The box the blocks fill, in blocks (x, y, z); cell `(0, 0, 0)` is its low corner.
    pub size: [i32; 3],
    /// The block names the cells' ids refer to: id = index + 1, 0 is air.
    pub palette: Vec<String>,
    #[serde(default)]
    pub anchors: Vec<Anchor>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub ground: GroundPolicy,
    pub surround: Surround,
    #[serde(default)]
    pub slots: Vec<Slot>,
}

/// Why a template was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateError(pub String);

impl std::fmt::Display for TemplateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TemplateError {}

/// A checked template: its description and its blocks. Build one with [`Template::new`].
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub spec: TemplateSpec,
    chunks: BTreeMap<ChunkKey, Chunk>,
}

fn refuse<T>(why: impl Into<String>) -> Result<T, TemplateError> {
    Err(TemplateError(why.into()))
}

impl Template {
    /// A template from its description and blocks, checked: a side of 1 to [`MAX_SIDE`]; every
    /// non-air cell inside the box and naming a palette entry; anchors inside the box with unique
    /// names; slots naming palette entries; a surround radius of 0 to 64; and a `stilt` slot where
    /// the ground policy is `Stilts` (it is the pillars' block). Empty chunks are dropped.
    pub fn new(
        spec: TemplateSpec,
        chunks: impl IntoIterator<Item = (ChunkKey, Chunk)>,
    ) -> Result<Template, TemplateError> {
        if spec.size.iter().any(|&s| !(1..=MAX_SIDE).contains(&s)) {
            return refuse(format!(
                "{}: size {:?} is not 1 to {MAX_SIDE} on each side",
                spec.name, spec.size
            ));
        }
        if spec.anchors.len() > MAX_NAMES
            || spec.slots.len() > MAX_NAMES
            || spec.tags.len() > MAX_NAMES
        {
            return refuse(format!(
                "{}: more than {MAX_NAMES} anchors, slots or tags",
                spec.name
            ));
        }
        if !(0..=64).contains(&spec.surround.radius) {
            return refuse(format!(
                "{}: surround radius {} is not 0 to 64",
                spec.name, spec.surround.radius
            ));
        }
        let mut names = BTreeSet::new();
        for a in &spec.anchors {
            if !names.insert(a.name.as_str()) {
                return refuse(format!("{}: two anchors are named {}", spec.name, a.name));
            }
            if (0..3).any(|i| !(0..spec.size[i]).contains(&a.at[i])) {
                return refuse(format!(
                    "{}: anchor {} at {:?} is outside the template",
                    spec.name, a.name, a.at
                ));
            }
        }
        for s in &spec.slots {
            if !spec.palette.contains(&s.block) {
                return refuse(format!(
                    "{}: slot {} names {}, which is not in the palette",
                    spec.name, s.name, s.block
                ));
            }
        }
        if spec.ground == GroundPolicy::Stilts && !spec.slots.iter().any(|s| s.name == "stilt") {
            return refuse(format!(
                "{}: stilts need a slot named stilt for the pillars",
                spec.name
            ));
        }
        let mut kept = BTreeMap::new();
        for (key, chunk) in chunks {
            if chunk.is_empty() {
                continue;
            }
            for cy in 0..CHUNK {
                for cz in 0..CHUNK {
                    for cx in 0..CHUNK {
                        let id = chunk.get([cx, cy, cz]);
                        if id == 0 {
                            continue;
                        }
                        let at = [
                            key.0[0] * CHUNK + cx,
                            key.0[1] * CHUNK + cy,
                            key.0[2] * CHUNK + cz,
                        ];
                        if (0..3).any(|i| !(0..spec.size[i]).contains(&at[i])) {
                            return refuse(format!(
                                "{}: a block at {at:?} is outside the template",
                                spec.name
                            ));
                        }
                        if usize::from(id) > spec.palette.len() {
                            return refuse(format!(
                                "{}: a block at {at:?} has id {id}, past the palette",
                                spec.name
                            ));
                        }
                    }
                }
            }
            kept.insert(key, chunk);
        }
        Ok(Template { spec, chunks: kept })
    }

    pub fn name(&self) -> &str {
        &self.spec.name
    }

    /// The non-empty chunks, by key (cells numbered from the template's corner).
    pub fn chunks(&self) -> &BTreeMap<ChunkKey, Chunk> {
        &self.chunks
    }

    /// Every non-air cell, as its position in the template and its palette id, in a fixed order
    /// (chunk key, then y, z, x).
    pub fn cells(&self) -> Vec<([i32; 3], u16)> {
        let mut out = Vec::new();
        for (key, chunk) in &self.chunks {
            for cy in 0..CHUNK {
                for cz in 0..CHUNK {
                    for cx in 0..CHUNK {
                        let id = chunk.get([cx, cy, cz]);
                        if id != 0 {
                            out.push((
                                [
                                    key.0[0] * CHUNK + cx,
                                    key.0[1] * CHUNK + cy,
                                    key.0[2] * CHUNK + cz,
                                ],
                                id,
                            ));
                        }
                    }
                }
            }
        }
        out
    }
}

/// A turn and a mirror: how a template is set down. The mirror comes first (across x), then
/// `turns` quarter turns clockwise seen from above.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Transform {
    /// 0 to 3.
    pub turns: u8,
    pub mirror: bool,
}

impl Transform {
    /// The transform a seed picks: all eight are equally likely.
    pub fn from_seed(seed: u64) -> Transform {
        let h = crate::terrain::mix(seed ^ 0x7e3a_91c5_d204_b6f8);
        Transform {
            turns: (h & 3) as u8,
            mirror: (h >> 2) & 1 == 1,
        }
    }

    /// The template's size after the transform: x and z swap on an odd number of turns.
    pub fn size(self, size: [i32; 3]) -> [i32; 3] {
        if self.turns % 2 == 1 {
            [size[2], size[1], size[0]]
        } else {
            size
        }
    }

    /// The cell `c` of a template of `size`, moved by the transform to a cell of the transformed box.
    pub fn cell(self, c: [i32; 3], size: [i32; 3]) -> [i32; 3] {
        let (mut x, y, mut z) = (
            if self.mirror {
                size[0] - 1 - c[0]
            } else {
                c[0]
            },
            c[1],
            c[2],
        );
        let (mut w, mut d) = (size[0], size[2]);
        for _ in 0..self.turns % 4 {
            // a quarter turn clockwise: (x, z) goes to (d - 1 - z, x), and the box turns with it
            (x, z) = (d - 1 - z, x);
            (w, d) = (d, w);
        }
        let _ = (w, d);
        [x, y, z]
    }

    /// A facing after the transform.
    pub fn facing(self, f: Facing) -> Facing {
        let mut f = if self.mirror { f.mirrored() } else { f };
        for _ in 0..self.turns % 4 {
            f = f.turned();
        }
        f
    }
}

/// A template set down in a world: where, turned how, with which materials.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub template: Arc<Template>,
    /// The world's block where the transformed box's low corner is (x, y, z). The ground's top
    /// block under a `Pad` is one lower than `at[1]`: the template's bottom layer rests on it.
    pub at: [i64; 3],
    pub transform: Transform,
    /// Slot name and the block name that replaces the slot's default.
    pub swaps: Vec<(String, String)>,
}

/// An anchor in the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedAnchor {
    pub name: String,
    pub kind: AnchorKind,
    pub at: [i64; 3],
    pub facing: Facing,
}

impl Placement {
    /// The transformed box's size.
    pub fn size(&self) -> [i32; 3] {
        self.transform.size(self.template.spec.size)
    }

    /// The footprint in the world's columns, `[min, max)` as x then z.
    pub fn footprint(&self) -> ([i64; 2], [i64; 2]) {
        let s = self.size();
        (
            [self.at[0], self.at[2]],
            [self.at[0] + i64::from(s[0]), self.at[2] + i64::from(s[2])],
        )
    }

    /// The world block of template cell `c`.
    pub fn world_cell(&self, c: [i32; 3]) -> [i64; 3] {
        let t = self.transform.cell(c, self.template.spec.size);
        [
            self.at[0] + i64::from(t[0]),
            self.at[1] + i64::from(t[1]),
            self.at[2] + i64::from(t[2]),
        ]
    }

    /// The template's anchors, moved into the world.
    pub fn anchors(&self) -> Vec<PlacedAnchor> {
        self.template
            .spec
            .anchors
            .iter()
            .map(|a| PlacedAnchor {
                name: a.name.clone(),
                kind: a.kind,
                at: self.world_cell(a.at),
                facing: self.transform.facing(a.facing),
            })
            .collect()
    }

    /// The world's id for each of the template's palette entries (index = template id - 1): looked up
    /// by name in `palette` (position + 1), after the slot swaps. 0 where the palette lacks the name,
    /// which leaves that block out.
    pub fn ids(&self, palette: &[String]) -> Vec<u16> {
        self.template
            .spec
            .palette
            .iter()
            .map(|name| {
                let slot = self.template.spec.slots.iter().find(|s| s.block == *name);
                let swapped = slot
                    .and_then(|s| self.swaps.iter().find(|(n, _)| *n == s.name))
                    .map(|(_, b)| b.as_str());
                let want = swapped.unwrap_or(name);
                palette
                    .iter()
                    .position(|n| n == want)
                    .map_or(0, |i| i as u16 + 1)
            })
            .collect()
    }

    /// The block the pillars of a `Stilts` template are made of, in `palette`'s ids: the `stilt` slot,
    /// swapped if the placement says so.
    pub fn stilt_id(&self, palette: &[String]) -> Option<u16> {
        let slot = self
            .template
            .spec
            .slots
            .iter()
            .find(|s| s.name == "stilt")?;
        let want = self
            .swaps
            .iter()
            .find(|(n, _)| n == "stilt")
            .map_or(slot.block.as_str(), |(_, b)| b.as_str());
        palette.iter().position(|n| n == want).map(|i| i as u16 + 1)
    }
}

impl Surround {
    /// No skirt at all.
    pub fn none() -> Surround {
        Surround {
            radius: 0,
            mode: SurroundMode::Blend,
        }
    }
}
