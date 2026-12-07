//! The props a world accepts (docs/design/props.md, "Placing" and "Standing in the way").
//!
//! The props folder (`data/props/` unless `--props` says otherwise) holds `catalogue.json`, the
//! accepted props by name (`vox_format::prop::Catalogue`), and one `<hash>.voxp` blob per prop.
//! A world reads them once, when it opens. A blob that does not decode to the name its catalogue
//! entry gives is left out and logged; a missing folder or catalogue means no props at all.
//!
//! What the world keeps of a prop is what its rules need, taken from the decoded definition: the
//! footprint, the height, whether it collides, the surfaces it stands on and whether it is a
//! table. The blob's bytes are not kept, so nothing that
//! arrives later is served or checked against them.
//!
//! A content pack's props (docs/design/content-packs.md, j) are added after those, for each pack
//! the world requires, from `<pack folder>/props/` (`PropLibrary::add_pack`), under the names
//! `<pack>:<id>`. A prop is placed by its hash, so a pack's prop is accepted exactly when its pack
//! was added: a world that does not require the pack has no such hash, and refuses a `Put` of it.
//!
//! A prop already in a world whose hash has since left the catalogue (an orphan) keeps its
//! entity. It takes no cells, so others may build where it stands; it cannot be moved or turned
//! (`NoSuchProp`), but whoever may remove a prop may remove it. Putting its hash back in the
//! catalogue restores it the next time the world opens.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    io::Read,
    ops::Range,
    path::Path,
};

use vox_art::prop::{Collide, Surface};
use vox_core::{
    ChunkKey,
    body::prop_footprint_cells,
    edit::{Around, Support, prop_stands, support_cells},
    entity::{Component, EntityId, Prop, prop_cell},
};
use vox_format::prop::{Catalogue, PropBlob};

/// Largest catalogue read, in bytes.
const MAX_CATALOGUE: u64 = 1 << 20;
/// Largest prop blob read, in bytes.
const MAX_BLOB: u64 = 4 << 20;

/// What a world's rules need of an accepted prop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Footprint {
    /// the floor cells, in 0.5 m blocks, relative to the pivot's floor cell
    floor: Vec<[i16; 2]>,
    /// blocks above each floor cell that the prop takes up
    height: u8,
    /// whether the prop blocks walking (anything but `collide: none`)
    collides: bool,
    /// the surfaces it may stand on or hang from (`place.on`)
    on: Vec<Support>,
    /// whether it has the `table` tag: props that accept the `table` surface stand on it
    table: bool,
}

impl Footprint {
    fn of(blob: &PropBlob) -> Footprint {
        Footprint {
            floor: blob.def.place.footprint.clone(),
            height: blob.def.place.height,
            collides: !matches!(blob.def.collide, Collide::None),
            on: blob
                .def
                .place
                .on
                .iter()
                .map(|s| match s {
                    Surface::Floor => Support::Floor,
                    Surface::Wall => Support::Wall,
                    Surface::Ceiling => Support::Ceiling,
                    Surface::Table => Support::Table,
                    Surface::Water => Support::Water,
                })
                .collect(),
            table: blob.def.tags.iter().any(|t| t == "table"),
        }
    }

    /// The cells a prop covers in the world, the same cells the client's prediction uses
    /// (vox_core::body::prop_footprint_cells).
    fn covers(&self, prop: &Prop) -> Vec<[i32; 3]> {
        prop_footprint_cells(prop.at, prop.yaw, &self.floor, self.height)
    }
}

/// Which sources define a prop hash: the world's own catalogue (`base`), and the content packs,
/// by id, whose catalogues list it (content-packs.md, l).
#[derive(Debug, Default)]
struct Origins {
    base: bool,
    packs: BTreeSet<String>,
}

/// The accepted props, by their hash (the version their blob is named by), and the index of the
/// colliding props placed in the world (see `PropIndex`). The index is kept in step by the world
/// wherever an entity changes (`index_change`), and rebuilt when the entities are loaded
/// (`index_all`).
#[derive(Debug, Default)]
pub struct PropLibrary {
    defs: HashMap<[u8; 16], Footprint>,
    /// Which sources define each accepted hash (`pack_only`).
    origins: HashMap<[u8; 16], Origins>,
    index: PropIndex,
    /// Every prop placed in the world (colliding or not, orphans too), by the column its pivot
    /// stands in: a plot's prop cap counts these, not every entity in the world.
    columns: HashMap<[i32; 2], HashSet<EntityId>>,
    /// The colliding cells props took or left since the agents last asked (`take_moved`), for
    /// their nav layers; past [`MAX_MOVED`] cells only "everything" is kept.
    moved: Moved,
}

/// The most changed prop cells kept for the agents between two ticks; more means everything.
const MAX_MOVED: usize = 4096;

/// What changed of the colliding props' cells since the last `take_moved`.
#[derive(Debug, Default, PartialEq)]
pub struct Moved {
    pub cells: Vec<[i32; 3]>,
    /// too many to list, or the whole index was rebuilt: treat every prop cell as changed
    pub all: bool,
}

/// The colliding props placed in a world, by the chunks their cells fall in. A footprint check
/// looks only at the props in the chunks the new prop's cells are in, so placing one costs what
/// is near it, not what the world holds. A prop that spans several chunks is in each of them.
#[derive(Debug, Default, PartialEq)]
struct PropIndex {
    chunks: HashMap<ChunkKey, HashSet<EntityId>>,
}

impl PropLibrary {
    /// Read the props folder. Never fails: a problem is logged and the prop (or all of them) left out.
    pub fn load(dir: &Path) -> PropLibrary {
        let mut lib = PropLibrary::default();
        match read_capped(&dir.join("catalogue.json"), MAX_CATALOGUE) {
            Ok(bytes) => lib.read_catalogue(dir, &bytes, None),
            Err(e) => tracing::warn!("props: no props accepted: {e}"),
        }
        lib
    }

    /// Adds the props of content pack `pack`, whose unpacked folder is `folder` (already checked
    /// against its `pack.json`'s pins). They are read from `folder/props/` and named
    /// `<pack>:<id>`. A pack with no props has no catalogue, which is not a problem. Never fails:
    /// a problem is logged and the prop left out.
    pub fn add_pack(&mut self, pack: &str, folder: &Path) {
        let dir = folder.join("props");
        let path = dir.join("catalogue.json");
        if !path.exists() {
            return;
        }
        match read_capped(&path, MAX_CATALOGUE) {
            Ok(bytes) => self.read_catalogue(&dir, &bytes, Some(pack)),
            Err(e) => tracing::warn!("props: pack {pack}: no props accepted: {e}"),
        }
    }

    /// The catalogue's props, each blob read from `dir`. `pack` is the pack the catalogue belongs
    /// to (None for the world's own): its props are named `<pack>:<id>` in the log, and each
    /// accepted hash records where it came from.
    fn read_catalogue(&mut self, dir: &Path, bytes: &[u8], pack: Option<&str>) {
        let prefix = pack.map(|p| format!("{p}:")).unwrap_or_default();
        let catalogue = match Catalogue::decode(bytes) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("props: no props accepted ({prefix}): {e}");
                return;
            }
        };
        for (id, entry) in &catalogue.props {
            // the base claims every hash its catalogue lists, even one whose blob fails to load,
            // so a pack can never become the only source of a base prop
            if pack.is_none() {
                self.origins.entry(entry.hash.0).or_default().base = true;
            }
            let path = dir.join(format!("{}.voxp", entry.hash.hex()));
            let blob = read_capped(&path, MAX_BLOB).and_then(|b| PropBlob::decode_named(&b, &entry.hash).map_err(|e| e.to_string()));
            match blob {
                Ok(blob) => {
                    self.defs.insert(entry.hash.0, Footprint::of(&blob));
                    let origins = self.origins.entry(entry.hash.0).or_default();
                    match pack {
                        None => origins.base = true,
                        Some(p) => {
                            origins.packs.insert(p.to_string());
                        }
                    }
                }
                Err(e) => tracing::info!("props: {prefix}{id} left out: {e}"),
            }
        }
    }

    /// Does the world accept this prop (its version)?
    pub fn known(&self, hash: &[u8; 16]) -> bool {
        self.defs.contains_key(hash)
    }

    /// The one content pack that defines this hash, when the world's own catalogue does not and no
    /// other pack does. None otherwise, and for a hash nothing defines. A pack's trigger may watch
    /// only such a prop (content-packs.md, l).
    pub fn pack_only(&self, hash: &[u8; 16]) -> Option<&str> {
        let origins = self.origins.get(hash)?;
        if origins.base || origins.packs.len() != 1 {
            return None;
        }
        origins.packs.first().map(String::as_str)
    }

    /// The chunks a prop's cells fall in, when it collides and its hash is accepted: exactly the
    /// props the index holds. Empty otherwise (a rug, or an orphan, takes no part in the index).
    fn chunks_of(&self, prop: &Prop) -> Vec<ChunkKey> {
        let Some(fp) = self.defs.get(&prop.prop).filter(|f| f.collides) else { return Vec::new() };
        let mut keys: Vec<ChunkKey> = fp.covers(prop).into_iter().map(ChunkKey::of).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    /// Rebuilds the index from the entities a world holds (at open, once they are loaded).
    pub fn index_all<'a>(&mut self, placed: impl Iterator<Item = (EntityId, &'a Component)>) {
        self.index = PropIndex::default();
        self.moved = Moved { cells: Vec::new(), all: true };
        self.columns.clear();
        for (id, c) in placed {
            if let Component::Prop(p) = c {
                self.index_add(id, p);
            }
        }
    }

    /// Keeps the index in step with one entity that changed: it was `old` (None when it is new)
    /// and is now `new` (None when it is removed). Anything but a prop is ignored.
    pub fn index_change(&mut self, id: EntityId, old: Option<&Component>, new: Option<&Component>) {
        if let Some(Component::Prop(p)) = old {
            self.index_remove(id, p);
            self.note_moved(p);
        }
        if let Some(Component::Prop(p)) = new {
            self.index_add(id, p);
            self.note_moved(p);
        }
    }

    /// The cells a placed prop stops a body in: its cells when it collides and its hash is
    /// accepted, none otherwise (a rug, an orphan). The same cells the index holds.
    pub fn colliding_cells(&self, prop: &Prop) -> Vec<[i32; 3]> {
        self.defs.get(&prop.prop).filter(|f| f.collides).map(|fp| fp.covers(prop)).unwrap_or_default()
    }

    /// What changed of the colliding props' cells since the last call, and starts again.
    pub fn take_moved(&mut self) -> Moved {
        std::mem::take(&mut self.moved)
    }

    fn note_moved(&mut self, prop: &Prop) {
        if self.moved.all {
            return;
        }
        let cells = self.colliding_cells(prop);
        if self.moved.cells.len() + cells.len() > MAX_MOVED {
            self.moved = Moved { cells: Vec::new(), all: true };
        } else {
            self.moved.cells.extend(cells);
        }
    }

    fn index_add(&mut self, id: EntityId, prop: &Prop) {
        for k in self.chunks_of(prop) {
            self.index.chunks.entry(k).or_default().insert(id);
        }
        self.columns.entry(column_of(prop_cell(prop.at))).or_default().insert(id);
    }

    fn index_remove(&mut self, id: EntityId, prop: &Prop) {
        for k in self.chunks_of(prop) {
            if let Some(set) = self.index.chunks.get_mut(&k) {
                set.remove(&id);
                if set.is_empty() {
                    self.index.chunks.remove(&k);
                }
            }
        }
        let col = column_of(prop_cell(prop.at));
        if let Some(set) = self.columns.get_mut(&col) {
            set.remove(&id);
            if set.is_empty() {
                self.columns.remove(&col);
            }
        }
    }

    /// The cells a prop of an accepted hash covers in the world, the same cells the footprint
    /// check and the client use. Empty for a hash the world does not accept.
    pub fn cells(&self, prop: &Prop) -> Vec<[i32; 3]> {
        self.defs.get(&prop.prop).map(|fp| fp.covers(prop)).unwrap_or_default()
    }

    /// Does a placed colliding prop cover `cell`? `prop_of` gives the entity's prop by id. Looks
    /// only at the props indexed in the cell's chunk, so it costs what is near the cell.
    pub fn covers_cell<'a>(&self, cell: [i32; 3], prop_of: impl Fn(EntityId) -> Option<&'a Prop>) -> bool {
        let Some(ids) = self.index.chunks.get(&ChunkKey::of(cell)) else { return false };
        ids.iter().filter_map(|&id| prop_of(id)).any(|q| {
            self.defs.get(&q.prop).is_some_and(|fp| fp.covers(q).contains(&cell))
        })
    }

    /// Does a placed prop of an accepted hash stand on a surface it accepts? `solid` says which
    /// blocks hold a prop up (not air, not water), `water` which are water, and `prop_of` gives
    /// an entity's prop by id (a table is a colliding prop with the `table` tag). A hash the
    /// world does not accept stands on nothing here: callers leave orphans alone (see the module
    /// doc).
    pub fn stands<'a>(
        &self,
        prop: &Prop,
        solid: &dyn Fn([i32; 3]) -> bool,
        water: &dyn Fn([i32; 3]) -> bool,
        prop_of: impl Fn(EntityId) -> Option<&'a Prop>,
    ) -> bool {
        let Some(fp) = self.defs.get(&prop.prop) else { return false };
        let table = |cell: [i32; 3]| self.covers_table(cell, &prop_of);
        prop_stands(&fp.on, prop.at, prop.yaw, &fp.floor, fp.height, &Around { solid, water, table: &table })
    }

    /// Does a placed colliding prop with the `table` tag cover `cell`?
    fn covers_table<'a>(&self, cell: [i32; 3], prop_of: &impl Fn(EntityId) -> Option<&'a Prop>) -> bool {
        let Some(ids) = self.index.chunks.get(&ChunkKey::of(cell)) else { return false };
        ids.iter().filter_map(|&id| prop_of(id)).any(|q| {
            self.defs.get(&q.prop).is_some_and(|fp| fp.table && fp.covers(q).contains(&cell))
        })
    }

    /// Does `prop` lean on any of the cells in `broken`: is one of them a cell its surfaces look
    /// at (under it, over it, behind it, or the table under it)? Props of an unknown hash lean on
    /// nothing.
    pub fn leans_on(&self, prop: &Prop, broken: &HashSet<[i32; 3]>) -> bool {
        let Some(fp) = self.defs.get(&prop.prop) else { return false };
        fp.on.iter().any(|&s| support_cells(s, prop.at, prop.yaw, &fp.floor, fp.height).iter().any(|c| broken.contains(c)))
    }

    /// The props (colliding or not) whose pivots stand in the chunk columns around `cell`, nearer
    /// than a footprint reaches: every prop that could lean on it. Costs the neighbourhood, not
    /// the world.
    pub fn around(&self, cell: [i32; 3]) -> Vec<EntityId> {
        let [cx, cz] = column_of(cell);
        let mut ids = Vec::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                if let Some(set) = self.columns.get(&[cx.saturating_add(dx), cz.saturating_add(dz)]) {
                    ids.extend(set.iter().copied());
                }
            }
        }
        ids
    }

    /// How many props have their pivot in the columns `x` and `z` (blocks, lo inclusive, hi
    /// exclusive). Counts the props in the columns those ranges span, `prop_of` giving each by
    /// id, so a plot's cap costs the plot and not the world.
    pub fn count_in<'a>(&self, x: Range<i32>, z: Range<i32>, prop_of: impl Fn(EntityId) -> Option<&'a Prop>) -> usize {
        if x.is_empty() || z.is_empty() {
            return 0;
        }
        let col = |v: i32| ChunkKey::of([v, 0, 0]).0[0];
        let mut n = 0;
        for cx in col(x.start)..=col(x.end - 1) {
            for cz in col(z.start)..=col(z.end - 1) {
                let Some(ids) = self.columns.get(&[cx, cz]) else { continue };
                n += ids
                    .iter()
                    .filter_map(|&id| prop_of(id))
                    .filter(|q| {
                        let c = prop_cell(q.at);
                        x.contains(&c[0]) && z.contains(&c[2])
                    })
                    .count();
            }
        }
        n
    }

    /// The placed colliding props that may stand in `prop`'s way, from the chunks its cells are
    /// in. A superset of what `free` needs: the caller still leaves out the prop being changed.
    pub fn near(&self, prop: &Prop) -> Vec<EntityId> {
        let mut ids: Vec<EntityId> = self
            .chunks_of(prop)
            .iter()
            .filter_map(|k| self.index.chunks.get(k))
            .flatten()
            .copied()
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

/// The column (chunk of x and z) a cell is in.
fn column_of(cell: [i32; 3]) -> [i32; 2] {
    let k = ChunkKey::of(cell).0;
    [k[0], k[2]]
}

/// Is the prop's footprint free in the world? Every cell it covers must be air (`solid` says
/// which are not). A prop that collides also may not share a cell with another colliding prop:
/// `others` are the other props that may stand in its way: the world passes the ones near `prop`
/// (`PropLibrary::near`), not every prop it holds, and leaves out the prop being changed, so a
/// prop can be turned or moved onto its own old cells. A prop with `collide: none` blocks
/// nothing, so other props may stand on its cells and it on theirs. Props whose definitions are
/// not in the library take no cells here.
pub fn free<'a>(
    lib: &PropLibrary,
    prop: &Prop,
    others: impl Iterator<Item = &'a Prop>,
    solid: impl Fn([i32; 3]) -> bool,
) -> bool {
    let Some(fp) = lib.defs.get(&prop.prop) else { return false };
    let mine = fp.covers(prop);
    if mine.iter().any(|&c| solid(c)) {
        return false;
    }
    if !fp.collides {
        return true;
    }
    !others
        .filter_map(|o| lib.defs.get(&o.prop).filter(|f| f.collides).map(|f| f.covers(o)))
        .any(|cells| cells.iter().any(|c| mine.contains(c)))
}

/// A file's bytes, refused past `cap` (read one byte past it to see that it is over).
fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buf = Vec::new();
    file.take(cap + 1).read_to_end(&mut buf).map_err(|e| format!("{}: {e}", path.display()))?;
    if buf.len() as u64 > cap {
        return Err(format!("{} is over {cap} bytes", path.display()));
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, time::Duration};

    use vox_core::entity::PROP_UNITS_PER_BLOCK;

    use super::*;

    const CRATE: [u8; 16] = [1; 16];
    const RUG: [u8; 16] = [2; 16];

    /// A library of a crate (one cell, two high, collides) and a rug (one cell, does not collide).
    fn library() -> PropLibrary {
        let defs = HashMap::from([
            (CRATE, Footprint { floor: vec![[0, 0]], height: 2, collides: true, on: vec![Support::Floor], table: false }),
            (RUG, Footprint { floor: vec![[0, 0]], height: 1, collides: false, on: vec![Support::Floor], table: false }),
        ]);
        PropLibrary { defs, ..PropLibrary::default() }
    }

    /// A prop standing on block (x, z), facing 0.
    fn at(hash: [u8; 16], x: i32, z: i32) -> Prop {
        Prop {
            prop: hash,
            at: [x * PROP_UNITS_PER_BLOCK, 0, z * PROP_UNITS_PER_BLOCK],
            yaw: 0,
            variant: 0,
            state: 0,
            channel: None,
            text: None,
            owner: None,
        }
    }

    /// The world's props, as the full scan (`free` over every other prop) sees them.
    fn free_scan(lib: &PropLibrary, placed: &BTreeMap<EntityId, Component>, p: &Prop, editing: Option<EntityId>) -> bool {
        let others = placed
            .iter()
            .filter(|(id, _)| Some(**id) != editing)
            .filter_map(|(_, c)| match c {
                Component::Prop(q) => Some(q),
                _ => None,
            });
        free(lib, p, others, |_| false)
    }

    /// The same check as the world makes it: only the props `near` returns.
    fn free_near(lib: &PropLibrary, placed: &BTreeMap<EntityId, Component>, p: &Prop, editing: Option<EntityId>) -> bool {
        let others = lib
            .near(p)
            .into_iter()
            .filter(|id| Some(*id) != editing)
            .filter_map(|id| match placed.get(&id) {
                Some(Component::Prop(q)) => Some(q),
                _ => None,
            });
        free(lib, p, others, |_| false)
    }

    /// A folder under the temp dir with a `props/` holding one prop per `(id, height)`: a single
    /// cell at the pivot, `height` blocks high, that collides. Returns the folder and each prop's
    /// hash, in order. The same `(id, height)` gives the same hash under any tag.
    fn props_folder(tag: &str, props: &[(&str, u8)]) -> (std::path::PathBuf, Vec<[u8; 16]>) {
        let folder = std::env::temp_dir().join(format!("vox-pack-props-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("props")).unwrap();
        let mut cat = Catalogue::default();
        let mut hashes = Vec::new();
        for (id, height) in props {
            let def: vox_art::prop::PropDef = serde_json::from_str(&format!(
                r#"{{ "id": "{id}", "name": "{id}", "scale": "prop", "size": [4, 4, 4], "pivot": [1, 0, 1],
                     "place": {{ "on": ["floor"], "footprint": [[0, 0]], "height": {height} }}, "collide": "footprint", "palette_version": 1 }}"#
            ))
            .unwrap();
            let mut grid = vox_art::VoxelGrid::new(def.scale.scale(), def.size).unwrap();
            grid.set([1, 0, 1], 1).unwrap();
            let (bytes, hash) = vox_format::prop::PropBlob { def, grid }.encode().unwrap();
            fs::write(folder.join("props").join(format!("{}.voxp", hash.hex())), bytes).unwrap();
            cat.props.insert(id.to_string(), vox_format::prop::CatalogueEntry { hash, name: id.to_string(), tags: vec![] });
            hashes.push(hash.0);
        }
        fs::write(folder.join("props/catalogue.json"), cat.encode().unwrap()).unwrap();
        (folder, hashes)
    }

    /// A pack folder with one prop `crate` (one cell, collides) in `props/`; returns its hash.
    fn pack_folder(tag: &str) -> (std::path::PathBuf, [u8; 16]) {
        let (folder, hashes) = props_folder(tag, &[("crate", 2)]);
        (folder, hashes[0])
    }

    #[test]
    fn a_packs_props_are_accepted_only_once_the_pack_is_added() {
        let (folder, hash) = pack_folder("accept");
        let mut lib = PropLibrary::load(Path::new("/no/such/props"));
        // a world that does not require the pack has not got its prop
        assert!(!lib.known(&hash));
        lib.add_pack("cave-stone", &folder);
        assert!(lib.known(&hash));
        // and the placed prop takes cells like any accepted prop
        let p = Prop { prop: hash, at: [0, 0, 0], yaw: 0, variant: 0, state: 0, channel: None, text: None, owner: None };
        assert!(free(&lib, &p, std::iter::empty(), |_| false));
        // a pack with no props adds nothing and says nothing
        let empty = std::env::temp_dir().join(format!("vox-pack-props-{}-empty", std::process::id()));
        fs::create_dir_all(&empty).unwrap();
        lib.add_pack("props-none", &empty);
        assert_eq!(lib.defs.len(), 1);
        let _ = fs::remove_dir_all(folder);
        let _ = fs::remove_dir_all(empty);
    }

    #[test]
    fn props_origin_a_base_prop_is_not_a_pack_only_prop() {
        let (base, hashes) = props_folder("origin-base", &[("crate", 2)]);
        let lib = PropLibrary::load(&base.join("props"));
        assert!(lib.known(&hashes[0]));
        assert_eq!(lib.pack_only(&hashes[0]), None);
        // a hash nothing defines has no origin either
        assert_eq!(lib.pack_only(&[9; 16]), None);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn props_origin_a_hash_only_one_pack_defines_names_that_pack() {
        let (folder, hashes) = props_folder("origin-one", &[("barrel", 3)]);
        let mut lib = PropLibrary::load(Path::new("/no/such/props"));
        lib.add_pack("cave-stone", &folder);
        assert_eq!(lib.pack_only(&hashes[0]), Some("cave-stone"));
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn props_origin_a_hash_two_packs_define_is_not_pack_only() {
        let (a, hashes) = props_folder("origin-two-a", &[("barrel", 3)]);
        let (b, _) = props_folder("origin-two-b", &[("barrel", 3)]);
        let mut lib = PropLibrary::load(Path::new("/no/such/props"));
        lib.add_pack("cave-stone", &a);
        lib.add_pack("sea-glass", &b);
        assert!(lib.known(&hashes[0]));
        assert_eq!(lib.pack_only(&hashes[0]), None);
        let _ = fs::remove_dir_all(a);
        let _ = fs::remove_dir_all(b);
    }

    #[test]
    fn props_origin_a_pack_hash_equal_to_a_base_hash_is_not_pack_only() {
        // the base's Crate, which a pack also lists: the world has it from the base too
        let (base, hashes) = props_folder("origin-crate-base", &[("crate", 2)]);
        let (pack, pack_hashes) = props_folder("origin-crate-pack", &[("crate", 2)]);
        assert_eq!(hashes, pack_hashes);
        let mut lib = PropLibrary::load(&base.join("props"));
        lib.add_pack("cave-stone", &pack);
        assert_eq!(lib.pack_only(&hashes[0]), None);
        let _ = fs::remove_dir_all(base);
        let _ = fs::remove_dir_all(pack);
    }

    #[test]
    fn index_agrees_with_a_full_scan_through_put_move_and_remove() {
        let mut lib = library();
        let mut placed: BTreeMap<EntityId, Component> = BTreeMap::new();
        let mut next_id = 0u32;
        let mut seed: u32 = 12345;
        let mut rand = move |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 8) % n
        };
        for _ in 0..1500 {
            let hash = if rand(5) == 0 { RUG } else { CRATE };
            let (x, z) = (rand(40) as i32, rand(40) as i32);
            let p = at(hash, x, z);
            match rand(3) {
                0 => {
                    let id = EntityId(next_id);
                    next_id += 1;
                    if free_near(&lib, &placed, &p, None) {
                        assert!(free_scan(&lib, &placed, &p, None));
                        let c = Component::Prop(p);
                        lib.index_change(id, None, Some(&c));
                        placed.insert(id, c);
                    }
                }
                1 if !placed.is_empty() => {
                    let id = *placed.keys().nth(rand(placed.len() as u32) as usize).unwrap();
                    if free_near(&lib, &placed, &p, Some(id)) {
                        assert!(free_scan(&lib, &placed, &p, Some(id)));
                        let old = placed.insert(id, Component::Prop(p.clone())).unwrap();
                        lib.index_change(id, Some(&old), Some(&Component::Prop(p)));
                    }
                }
                2 if !placed.is_empty() => {
                    let id = *placed.keys().nth(rand(placed.len() as u32) as usize).unwrap();
                    let old = placed.remove(&id).unwrap();
                    lib.index_change(id, Some(&old), None);
                }
                _ => {}
            }
            // the index is what a rebuild from the placed entities makes
            let mut fresh = PropLibrary { defs: lib.defs.clone(), ..PropLibrary::default() };
            fresh.index_all(placed.iter().map(|(id, c)| (*id, c)));
            assert_eq!(lib.index, fresh.index);
            assert_eq!(lib.columns, fresh.columns);
            // and the plot count agrees with a scan of every placed prop, over ranges that cross
            // chunk edges
            let prop_of = |id: EntityId| match placed.get(&id) {
                Some(Component::Prop(q)) => Some(q),
                _ => None,
            };
            for (x, z) in [(0..10, 0..10), (5..40, 3..33), (31..33, 0..40), (-5..64, -5..64)] {
                let scan = placed
                    .values()
                    .filter(|c| matches!(c, Component::Prop(q) if { let p = prop_cell(q.at); x.contains(&p[0]) && z.contains(&p[2]) }))
                    .count();
                assert_eq!(lib.count_in(x.clone(), z.clone(), prop_of), scan);
            }
        }
        // and the check agrees with the full scan for placements all over the grid
        for x in 0..40 {
            for z in 0..40 {
                let p = at(CRATE, x, z);
                assert_eq!(free_near(&lib, &placed, &p, None), free_scan(&lib, &placed, &p, None));
            }
        }
    }

    #[test]
    fn moved_lists_the_colliding_cells_props_took_and_left() {
        let mut lib = library();
        let crate_ = at(CRATE, 3, 3);
        let moved_to = at(CRATE, 8, 3);
        let rug = Component::Prop(at(RUG, 5, 5));
        lib.index_change(EntityId(1), None, Some(&Component::Prop(crate_.clone())));
        lib.index_change(EntityId(2), None, Some(&rug));
        let m = lib.take_moved();
        assert!(!m.all);
        assert_eq!(m.cells, lib.colliding_cells(&crate_), "the crate's cells, none of the rug's");
        assert!(!m.cells.is_empty());
        // a move lists where it was and where it is; taking empties the list
        lib.index_change(EntityId(1), Some(&Component::Prop(crate_.clone())), Some(&Component::Prop(moved_to.clone())));
        let m = lib.take_moved();
        let mut want = lib.colliding_cells(&crate_);
        want.extend(lib.colliding_cells(&moved_to));
        assert_eq!(m.cells, want);
        assert_eq!(lib.take_moved(), Moved::default());
        // a rebuild of the index, or too many cells, is everything
        lib.index_all(std::iter::empty());
        assert!(lib.take_moved().all);
        for i in 0..5000 {
            lib.index_change(EntityId(i), None, Some(&Component::Prop(at(CRATE, i as i32 * 2, 0))));
        }
        assert!(lib.take_moved().all);
    }

    #[test]
    fn a_rug_and_an_orphan_take_no_place_in_the_index() {
        let mut lib = library();
        let rug = Component::Prop(at(RUG, 3, 3));
        let orphan = Component::Prop(at([9; 16], 3, 3));
        lib.index_change(EntityId(1), None, Some(&rug));
        lib.index_change(EntityId(2), None, Some(&orphan));
        assert_eq!(lib.index, PropIndex::default());
    }

    #[test]
    fn one_more_prop_among_4000_in_a_zone_is_checked_fast() {
        let mut lib = library();
        let mut placed: BTreeMap<EntityId, Component> = BTreeMap::new();
        // a crate fills one half-metre cell (PROP_CELL_BLOCKS blocks square), so the crates stand
        // every other cell, and the new one goes in a gap between four of them
        let gap = vox_core::entity::PROP_CELL_BLOCKS;
        for i in 0..4000u32 {
            let c = Component::Prop(at(CRATE, (i % 64) as i32 * 2 * gap, (i / 64) as i32 * 2 * gap));
            lib.index_change(EntityId(i), None, Some(&c));
            placed.insert(EntityId(i), c);
        }
        let p = at(CRATE, gap, gap);
        let start = std::time::Instant::now();
        let free_now = free_near(&lib, &placed, &p, None);
        let took = start.elapsed();
        assert!(free_now);
        assert_eq!(free_now, free_scan(&lib, &placed, &p, None));
        // the timing is for an optimised build only; debug builds check the answer alone
        if !cfg!(debug_assertions) {
            assert!(took < Duration::from_millis(5), "footprint check took {took:?}");
        }
    }
}
