//! Saving a selection as a template (`ToServer::SaveTemplate`, step 6 of
//! docs/design/world-generators.md): the sender's clipboard becomes a template folder
//! (`template.ron` and zone blobs, `vox_format::template`) that generators can draw from after the
//! host next reads its template folder. Editors only, and only where the host was given
//! `--templates-out`: it writes files, so it is off by default.

use super::*;
use vox_core::generator::{
    Anchor, AnchorKind, Facing, GroundPolicy, Surround, SurroundMode, Template, TemplateSpec,
};
use vox_core::wire::WireAnchor;
use vox_format::template::TemplateFolder;

/// A template's name: lowercase letters, digits and `_`, 1 to 32 long (it is a folder name).
fn name_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn kind_of(k: u8) -> Option<AnchorKind> {
    [
        AnchorKind::Door,
        AnchorKind::Road,
        AnchorKind::Corridor,
        AnchorKind::Spawn,
    ]
    .get(usize::from(k))
    .copied()
}

fn facing_of(f: u8) -> Option<Facing> {
    [Facing::North, Facing::East, Facing::South, Facing::West]
        .get(usize::from(f))
        .copied()
}

fn ground_of(g: u8) -> Option<GroundPolicy> {
    [
        GroundPolicy::Pad,
        GroundPolicy::Terrace,
        GroundPolicy::Stilts,
        GroundPolicy::Ignore,
    ]
    .get(usize::from(g))
    .copied()
}

/// The template a clipboard makes: `cells` in `clip_index` order (x outer, z, y), `names` the
/// world's palette (id = index + 1). Only the blocks used go in the template's own palette.
pub(super) fn template_from_clip(
    name: &str,
    size: [u8; 3],
    cells: &[u16],
    names: &[String],
    tags: Vec<String>,
    ground: GroundPolicy,
    anchors: Vec<Anchor>,
) -> Result<Template, String> {
    let mut palette: Vec<String> = Vec::new();
    let mut chunks: std::collections::BTreeMap<ChunkKey, Chunk> = Default::default();
    let mut i = 0;
    for x in 0..i32::from(size[0]) {
        for z in 0..i32::from(size[2]) {
            for y in 0..i32::from(size[1]) {
                let id = cells[i];
                i += 1;
                if id == 0 {
                    continue;
                }
                let block = names
                    .get(usize::from(id) - 1)
                    .ok_or("a block this world cannot name")?;
                let slot = match palette.iter().position(|n| n == block) {
                    Some(p) => p,
                    None => {
                        palette.push(block.clone());
                        palette.len() - 1
                    }
                };
                let key = ChunkKey([
                    x.div_euclid(vox_core::world::CHUNK),
                    y.div_euclid(vox_core::world::CHUNK),
                    z.div_euclid(vox_core::world::CHUNK),
                ]);
                chunks.entry(key).or_default().set(
                    [
                        x.rem_euclid(vox_core::world::CHUNK),
                        y.rem_euclid(vox_core::world::CHUNK),
                        z.rem_euclid(vox_core::world::CHUNK),
                    ],
                    slot as u16 + 1,
                );
            }
        }
    }
    let spec = TemplateSpec {
        name: name.to_string(),
        size: size.map(i32::from),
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
    Template::new(spec, chunks).map_err(|e| e.0)
}

impl WorldState {
    /// The sender's clipboard written as `<templates_out>/<name>`. Refused (`EntityRefused`) when
    /// the host allows no saving, the sender is not an editor, there is no clipboard, the name is
    /// bad or taken, or the template does not check; never overwrites a folder.
    pub(super) fn save_template(
        &mut self,
        conn: u64,
        id: u32,
        name: String,
        tags: Vec<String>,
        ground: u8,
        anchors: Vec<WireAnchor>,
    ) {
        let Some(p) = self.players.get(&conn) else {
            return;
        };
        let (tx, account) = (p.tx.clone(), p.account);
        let editor = match account {
            Some(a) => self.role_of(a) == Some(Role::Editor),
            None => self.cfg.editors_all,
        };
        let bad = |s: &mut Self, why| s.refuse_entity(conn, &tx, id, why);
        let Some(dir) = self.cfg.templates_out.clone() else {
            return bad(self, EntityWhy::Unavailable);
        };
        if !editor {
            return bad(self, EntityWhy::NotYours);
        }
        let Some(clip) = self.players.get(&conn).and_then(|p| p.clipboard.clone()) else {
            return bad(self, EntityWhy::Unavailable);
        };
        let (Some(ground), true) = (
            ground_of(ground),
            name_ok(&name) && tags.len() <= 16 && tags.iter().all(|t| name_ok(t)),
        ) else {
            return bad(self, EntityWhy::Invalid);
        };
        let mut list = Vec::new();
        for a in &anchors {
            let (Some(kind), Some(facing)) = (kind_of(a.kind), facing_of(a.facing)) else {
                return bad(self, EntityWhy::Invalid);
            };
            list.push(Anchor {
                name: a.name.clone(),
                kind,
                at: a.at,
                facing,
            });
        }
        let names: &[String] = self
            .packs
            .as_ref()
            .map_or(&self.cfg.palette, |p| &p.merged.names);
        let t = match template_from_clip(&name, clip.size, &clip.cells, names, tags, ground, list) {
            Ok(t) => t,
            Err(_) => {
                return bad(self, EntityWhy::Invalid);
            }
        };
        let target = dir.join(&name);
        if target.exists() {
            return bad(self, EntityWhy::Blocked);
        }
        // written beside the target and renamed in, so a reader never sees half a template
        let tmp = dir.join(format!(".{name}.saving"));
        let wrote = std::fs::create_dir_all(&tmp)
            .map_err(|e| e.to_string())
            .and_then(|_| t.write_dir(&tmp).map_err(|e| e.to_string()))
            .and_then(|_| std::fs::rename(&tmp, &target).map_err(|e| e.to_string()));
        if wrote.is_err() {
            let _ = std::fs::remove_dir_all(&tmp);
            return bad(self, EntityWhy::Unavailable);
        }
        if !Self::send_to(&tx, &ToClient::TemplateSaved { id }) {
            self.leave(conn);
        }
    }
}
