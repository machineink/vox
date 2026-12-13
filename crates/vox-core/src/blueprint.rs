//! Blueprints (docs/design/build-prefabs-and-drag.md, section 2): small block structures (stairs,
//! columns, walls, walls with windows) a player stamps in one go. A blueprint is drawn as layers of
//! characters; each character is a material slot (`main`, `trim`, `glass`) with a default block,
//! and a stamp may swap the slots' blocks, so a stone wall and an oak wall are one blueprint. The
//! server expands a stamp into a clipboard and pastes it ([`Blueprint::cells`]); the client draws
//! the same cells as a preview. The stock set is `data/blueprints.json`, compiled in.

use serde::Deserialize;
use std::sync::OnceLock;

/// Most material slots a blueprint has, and so the most block ids a stamp carries.
pub const MAX_SLOTS: usize = 4;
/// Longest blueprint name, in bytes.
pub const MAX_NAME: usize = 32;
/// Largest side of a blueprint, in blocks: as a paste's.
pub const MAX_SIDE: u8 = 64;

/// One blueprint, checked ([`parse`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Blueprint {
    pub name: String,
    /// the heading it is listed under on the Blueprints tab
    pub group: String,
    /// x (across), y (up), z (deep), in blocks
    pub size: [u8; 3],
    /// whether a drag repeats it along x (`"stretch": "x"`): walls, fences, floors, stairs
    pub stretch: bool,
    /// the material slots in the order a stamp names their blocks: the character, the slot's
    /// name and its default block's name
    pub slots: Vec<Slot>,
    /// `size[1]` layers bottom up, each `size[2]` rows from front (z 0) to back, each `size[0]`
    /// characters from left (x 0); `.` (or a space) leaves the cell as it is
    rows: Vec<Vec<Vec<u8>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub key: char,
    pub name: String,
    pub block: String,
}

#[derive(Deserialize)]
struct Raw {
    name: String,
    group: String,
    #[serde(default = "quarter")]
    scale: String,
    #[serde(default)]
    stretch: Option<String>,
    slots: std::collections::BTreeMap<char, String>,
    layers: Vec<Vec<String>>,
}

fn quarter() -> String {
    "quarter".into()
}

/// Reads a list of blueprints and checks each: a short ASCII name, at most [`MAX_SLOTS`] slots of
/// the form `"slot:block"`, every row as wide and every layer as deep as the first, every side 1 to
/// [`MAX_SIDE`], and every character a slot's or `.`. Only quarter-metre blueprints are read for
/// now (the 0.5 m planet gets its own set).
pub fn parse(json: &str) -> Result<Vec<Blueprint>, String> {
    let raw: Vec<Raw> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(raw.len());
    for r in raw {
        let name = r.name.clone();
        let bad = |why: &str| format!("blueprint {name}: {why}");
        if r.name.is_empty() || r.name.len() > MAX_NAME || !r.name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(bad("the name must be 1 to 32 letters, digits or _"));
        }
        if r.scale != "quarter" {
            continue;
        }
        let stretch = match r.stretch.as_deref() {
            None => false,
            Some("x") => true,
            Some(_) => return Err(bad("stretch is \"x\" or left out")),
        };
        if r.slots.is_empty() || r.slots.len() > MAX_SLOTS {
            return Err(bad("1 to 4 slots"));
        }
        let mut slots = Vec::new();
        for (key, v) in &r.slots {
            let (slot, block) = v.split_once(':').ok_or_else(|| bad("a slot is \"name:block\""))?;
            if !key.is_ascii_graphic() || *key == '.' {
                return Err(bad("a slot's key is a printable character other than ."));
            }
            slots.push(Slot { key: *key, name: slot.into(), block: block.into() });
        }
        let ys = r.layers.len();
        let zs = r.layers.first().map_or(0, Vec::len);
        let xs = r.layers.first().and_then(|l| l.first()).map_or(0, String::len);
        let side = |n: usize| (1..=usize::from(MAX_SIDE)).contains(&n);
        if !side(xs) || !side(ys) || !side(zs) {
            return Err(bad("every side is 1 to 64"));
        }
        let mut rows = Vec::with_capacity(ys);
        for layer in &r.layers {
            if layer.len() != zs || layer.iter().any(|row| row.len() != xs) {
                return Err(bad("every layer has as many rows, and every row as many cells"));
            }
            let mut l = Vec::with_capacity(zs);
            for row in layer {
                let cells: Vec<u8> = row.bytes().map(|b| if b == b' ' { b'.' } else { b }).collect();
                if cells.iter().any(|&b| b != b'.' && !slots.iter().any(|s| s.key as u32 == u32::from(b))) {
                    return Err(bad("a cell names no slot"));
                }
                l.push(cells);
            }
            rows.push(l);
        }
        out.push(Blueprint { name: r.name, group: r.group, size: [xs as u8, ys as u8, zs as u8], stretch, slots, rows });
    }
    Ok(out)
}

/// The stock blueprints, `data/blueprints.json`, read once.
pub fn stock() -> &'static [Blueprint] {
    static STOCK: OnceLock<Vec<Blueprint>> = OnceLock::new();
    STOCK.get_or_init(|| parse(include_str!("../../../data/blueprints.json")).unwrap_or_default())
}

/// The stock blueprint called `name`.
pub fn find(name: &str) -> Option<&'static Blueprint> {
    stock().iter().find(|b| b.name == name)
}

impl Blueprint {
    /// The blueprint's cells with slot `i` given `blocks[i]` (0 for a cell left as it is), in the
    /// order a paste's clipboard holds them (`edit::clip_index`: x, then z, then y). None unless
    /// there is a block for every slot.
    pub fn cells(&self, blocks: &[u16]) -> Option<Vec<u16>> {
        if blocks.len() != self.slots.len() {
            return None;
        }
        let [xs, ys, zs] = self.size.map(usize::from);
        let mut out = Vec::with_capacity(xs * ys * zs);
        for x in 0..xs {
            for z in 0..zs {
                for y in 0..ys {
                    let c = self.rows[y][z][x];
                    let slot = self.slots.iter().position(|s| s.key as u32 == u32::from(c));
                    out.push(slot.map_or(0, |i| blocks[i]));
                }
            }
        }
        Some(out)
    }

    /// Most copies a stretch makes: as many as fit in [`MAX_SIDE`] along x; 1 when it does not stretch.
    pub fn most_copies(&self) -> u8 {
        if self.stretch { MAX_SIDE / self.size[0].max(1) } else { 1 }
    }

    /// [`Self::cells`] for `copies` side by side along x, and their size. None past
    /// [`Self::most_copies`], for none, or without a block for every slot.
    pub fn cells_repeated(&self, blocks: &[u16], copies: u8) -> Option<([u8; 3], Vec<u16>)> {
        if copies == 0 || copies > self.most_copies() {
            return None;
        }
        // x is the outer order, so copies along x are the list again
        let one = self.cells(blocks)?;
        let [xs, ys, zs] = self.size;
        Some(([xs * copies, ys, zs], one.repeat(usize::from(copies))))
    }

    /// The slots' default blocks as ids, looked up by `id_of`; None when one is not in the palette.
    pub fn defaults(&self, id_of: impl Fn(&str) -> Option<u16>) -> Option<Vec<u16>> {
        self.slots.iter().map(|s| id_of(&s.block)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = r#"[{ "name": "step", "group": "Stairs", "slots": { "a": "main:stone", "t": "trim:planks" },
        "layers": [["aa", "aa"], ["t.", "a."]] }]"#;

    #[test]
    fn a_blueprint_reads_and_expands_in_clipboard_order() {
        let b = &parse(ONE).unwrap()[0];
        assert_eq!(b.size, [2, 2, 2]);
        assert_eq!(b.slots.iter().map(|s| s.key).collect::<String>(), "at");
        let cells = b.cells(&[5, 7]).unwrap();
        // x 0: z 0 (y 0, y 1), z 1 (y 0, y 1); then x 1
        assert_eq!(cells, vec![5, 7, 5, 5, 5, 0, 5, 0]);
        let idx = crate::edit::clip_index(b.size, [0, 1, 0]);
        assert_eq!(cells[idx], 7, "the trim sits at x 0, y 1, z 0");
        assert_eq!(b.cells(&[5]), None, "a block for every slot");
        let ids = |n: &str| match n {
            "stone" => Some(3),
            "planks" => Some(6),
            _ => None,
        };
        assert_eq!(b.defaults(ids), Some(vec![3, 6]));
    }

    #[test]
    fn a_stretch_repeats_along_x_up_to_64() {
        let wall = r#"[{ "name": "w", "group": "Walls", "stretch": "x", "slots": { "a": "main:stone" },
            "layers": [["a."], ["aa"]] }]"#;
        let b = &parse(wall).unwrap()[0];
        assert!(b.stretch);
        assert_eq!(b.most_copies(), 32);
        let (size, cells) = b.cells_repeated(&[4], 3).unwrap();
        assert_eq!(size, [6, 2, 1]);
        for x in 0..6u8 {
            let want = if x % 2 == 0 { [4, 4] } else { [0, 4] };
            let at = |y| cells[crate::edit::clip_index(size, [x, y, 0])];
            assert_eq!([at(0), at(1)], want, "x {x}");
        }
        assert_eq!(b.cells_repeated(&[4], 33), None);
        assert_eq!(b.cells_repeated(&[4], 0), None);
        let fixed = &parse(ONE).unwrap()[0];
        assert_eq!((fixed.most_copies(), fixed.cells_repeated(&[5, 7], 2)), (1, None));
        assert!(parse(&wall.replace("\"x\"", "\"y\"")).is_err());
    }

    #[test]
    fn bad_blueprints_are_refused() {
        let bad = |layers: &str, slots: &str| parse(&format!(r#"[{{"name":"x","group":"g","slots":{slots},"layers":{layers}}}]"#));
        assert!(bad(r#"[["aa","a"]]"#, r#"{"a":"main:stone"}"#).is_err(), "a short row");
        assert!(bad(r#"[["aa"],["aa","aa"]]"#, r#"{"a":"main:stone"}"#).is_err(), "a deeper layer");
        assert!(bad(r#"[["ab"]]"#, r#"{"a":"main:stone"}"#).is_err(), "a cell with no slot");
        assert!(bad(r#"[["a"]]"#, r#"{"a":"stone"}"#).is_err(), "a slot with no name");
        assert!(bad(r#"[[""]]"#, r#"{"a":"main:stone"}"#).is_err(), "no cells");
        let wide = format!(r#"[["{}"]]"#, "a".repeat(65));
        assert!(bad(&wide, r#"{"a":"main:stone"}"#).is_err(), "over 64");
        assert!(parse(r#"[{"name":"no spaces","group":"g","slots":{"a":"main:stone"},"layers":[["a"]]}]"#).is_err());
    }

    #[test]
    fn the_stock_set_reads_and_names_real_blocks() {
        let blocks = include_str!("../../../data/blocks.json");
        let names = crate::palette_names(blocks).unwrap();
        let id_of = |n: &str| names.iter().position(|m| m == n).map(|i| i as u16 + 1);
        let stock = parse(include_str!("../../../data/blueprints.json")).unwrap();
        assert!(stock.len() >= 10, "{} blueprints", stock.len());
        for b in &stock {
            assert!(b.defaults(id_of).is_some(), "{}: a default block is not in the palette", b.name);
            assert!(b.cells(&b.defaults(id_of).unwrap()).unwrap().iter().any(|&c| c != 0), "{} is empty", b.name);
        }
        assert_eq!(stock.len(), stock.iter().map(|b| &b.name).collect::<std::collections::BTreeSet<_>>().len(), "names are unique");
    }
}
