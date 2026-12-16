//! What a generator drew itself because no template fitted, as requests for a drawn one
//! (step 7 of docs/design/world-generators.md; the refinement path of docs/design/planet-graph.md).
//! A request is plain data: the role, the tag the template must carry to be drawn from the pool,
//! the box it must fill, the doors it must keep, and a sentence of context. A tool (or Claude, as
//! `vox-forge` does for the planet's sites) answers it with a recipe, which is expanded and checked
//! like any other input (`vox_graph::draw_template`) and saved as a template folder; the next
//! start finds it in the pool and the generator uses it. Nothing here calls a model, and no game
//! path waits for one: a world with no answer keeps its stock buildings.
//!
//! [`template_from_cells`] is the other half: blocks named by block, as a recipe expands to, made
//! into a checked [`Template`].

use super::city::City;
use super::claim::{GroundPolicy, Surround, SurroundMode};
use super::dungeon::Dungeon;
use super::dungeon::plan::RoomKind;
use super::template::{Anchor, Template, TemplateError, TemplateSpec};
use crate::world::{CHUNK, Chunk, ChunkKey};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One place a generator would use a template for, and has none.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TemplateRequest {
    /// The generator that asks: `"city"` or `"dungeon"`.
    pub generator: String,
    /// What the template is: `"house"`, `"shop"`, `"hall"`; `"room"`, `"entrance"`, `"goal"`.
    pub role: String,
    /// The tag a template must carry to be drawn from the pool (`"town_house"`).
    pub tag: String,
    /// The box it must fill, in blocks (x, y, z); its low corner is `(0, 0, 0)`.
    pub size: [i32; 3],
    /// The anchors it must keep, in its own blocks (a door on the side the road is, say).
    pub anchors: Vec<Anchor>,
    /// How many places in this world would take it.
    pub count: u32,
    /// What the template is for, in a sentence, for whoever draws it.
    pub about: String,
}

/// The requests of a generator, fewest first-seen: one per role and size, counted.
fn collect(items: impl IntoIterator<Item = TemplateRequest>) -> Vec<TemplateRequest> {
    let mut seen: BTreeMap<(String, [i32; 3]), usize> = BTreeMap::new();
    let mut out: Vec<TemplateRequest> = Vec::new();
    for r in items {
        match seen.get(&(r.tag.clone(), r.size)) {
            Some(&i) => out[i].count += 1,
            None => {
                seen.insert((r.tag.clone(), r.size), out.len());
                out.push(r);
            }
        }
    }
    out
}

impl City {
    /// The buildings this city made itself (no template in the pool fitted the lot), asked for as
    /// templates: the stock building's size and door, one request per role and size.
    pub fn requests(&self) -> Vec<TemplateRequest> {
        collect(self.plan().buildings.iter().filter(|b| b.procedural).map(|b| {
            let spec = &b.template.spec;
            let role = b.role.name();
            TemplateRequest {
                generator: "city".into(),
                role: role.into(),
                tag: spec.tags.first().cloned().unwrap_or_else(|| format!("{}_{role}", self.params().pool)),
                size: spec.size,
                anchors: spec.anchors.clone(),
                count: 1,
                about: format!("a {role} on a lot of a town street: one door, on the side the road is, a floor, walls, a roof; a place people can walk in and out of"),
            }
        }))
    }
}

impl Dungeon {
    /// The rooms this dungeon made itself (no template in the pool fitted), asked for as
    /// templates: the room's floor size and height, one request per kind and size. A template
    /// must bring its own doorways (`Corridor` anchors on its walls) where corridors may meet it.
    pub fn requests(&self) -> Vec<TemplateRequest> {
        let pool = &self.params().pool;
        collect(self.plan().rooms.iter().filter(|r| r.placement.is_none()).map(|r| {
            let role = match r.kind {
                RoomKind::Entrance => "entrance",
                RoomKind::Normal => "room",
                RoomKind::Goal => "goal",
            };
            TemplateRequest {
                generator: "dungeon".into(),
                role: role.into(),
                tag: format!("{pool}_{role}"),
                size: [r.size[0], r.height + 1, r.size[1]],
                anchors: Vec::new(),
                count: 1,
                about: format!("a {role} chamber of a crypt, lit by torchlight, with a stone floor and walls, openings to corridors on its walls"),
            }
        }))
    }
}

/// A template from blocks named by block (what a recipe expands to), cell by cell inside the box
/// `size`: the names found become the template's palette in the order they first appear. Checked
/// like any template ([`Template::new`]): the box, the anchors, the ground policy. A cell outside
/// the box is refused, not clipped.
#[allow(clippy::too_many_arguments)]
pub fn template_from_cells(
    name: &str,
    size: [i32; 3],
    cells: &[([i32; 3], String)],
    anchors: Vec<Anchor>,
    tags: Vec<String>,
    ground: GroundPolicy,
) -> Result<Template, TemplateError> {
    let mut palette: Vec<String> = Vec::new();
    let mut chunks: BTreeMap<ChunkKey, Chunk> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (at, block) in cells {
        if (0..3).any(|i| at[i] < 0 || at[i] >= size[i]) {
            return Err(TemplateError(format!(
                "{name}: a cell {at:?} is outside the box {size:?}"
            )));
        }
        if !seen.insert(*at) {
            continue;
        }
        let slot = match palette.iter().position(|n| n == block) {
            Some(p) => p,
            None => {
                palette.push(block.clone());
                palette.len() - 1
            }
        };
        let key = ChunkKey(at.map(|v| v.div_euclid(CHUNK)));
        chunks
            .entry(key)
            .or_default()
            .set(at.map(|v| v.rem_euclid(CHUNK)), slot as u16 + 1);
    }
    let spec = TemplateSpec {
        name: name.to_string(),
        size,
        palette,
        anchors,
        tags,
        ground,
        surround: Surround {
            radius: 2,
            mode: SurroundMode::Thin,
        },
        slots: Vec::new(),
    };
    Template::new(spec, chunks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::{CityParams, DungeonParams, TemplatePools};

    #[test]
    fn a_city_with_no_templates_asks_for_every_role_it_drew_and_counts_them() {
        let city = City::new(&CityParams::default(), TemplatePools::default());
        let asks = city.requests();
        let total: u32 = asks.iter().map(|r| r.count).sum();
        assert_eq!(
            total as usize,
            city.plan().buildings.len(),
            "every building was drawn by the city itself"
        );
        for r in &asks {
            assert_eq!(r.generator, "city");
            assert!(
                r.tag.starts_with("town_") || r.tag.starts_with(&city.params().pool),
                "{}",
                r.tag
            );
            assert!(
                r.anchors
                    .iter()
                    .any(|a| a.kind == super::super::AnchorKind::Door),
                "a building keeps its door: {r:?}"
            );
            assert!(r.size.iter().all(|&s| s > 0));
        }
        let mut keys: Vec<_> = asks.iter().map(|r| (r.tag.clone(), r.size)).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), asks.len(), "one request per role and size");
        // the same city asks the same
        assert_eq!(
            City::new(&CityParams::default(), TemplatePools::default()).requests(),
            asks
        );
    }

    #[test]
    fn a_dungeon_with_no_templates_asks_for_its_rooms_by_kind() {
        let d = Dungeon::new(&DungeonParams::default(), TemplatePools::default());
        let asks = d.requests();
        let total: u32 = asks.iter().map(|r| r.count).sum();
        assert_eq!(total as usize, d.plan().rooms.len());
        let tags: std::collections::BTreeSet<_> = asks.iter().map(|r| r.tag.as_str()).collect();
        assert!(
            tags.contains("crypt_entrance") || tags.contains("crypt_room"),
            "{tags:?}"
        );
        assert!(
            tags.iter()
                .all(|t| t.starts_with(&format!("{}_", d.params().pool)))
        );
    }

    #[test]
    fn cells_named_by_block_make_a_checked_template_and_stray_cells_are_refused() {
        let cells = vec![
            ([0, 0, 0], "stone".to_string()),
            ([1, 0, 0], "stone".to_string()),
            ([1, 1, 0], "lamp".to_string()),
            ([1, 1, 0], "lamp".to_string()),
        ];
        let t = template_from_cells(
            "t",
            [2, 2, 1],
            &cells,
            Vec::new(),
            vec!["x".into()],
            GroundPolicy::Pad,
        )
        .unwrap();
        assert_eq!(
            t.spec.palette,
            vec!["stone".to_string(), "lamp".to_string()]
        );
        assert_eq!(t.cells().len(), 3, "a repeated cell is one block");
        assert!(
            template_from_cells(
                "t",
                [2, 2, 1],
                &[([2, 0, 0], "stone".into())],
                Vec::new(),
                vec![],
                GroundPolicy::Pad
            )
            .is_err()
        );
    }
}
