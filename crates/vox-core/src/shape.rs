//! Shapes: what a block looks like and what a body bumps into, in sixteenths of a block.
//!
//! A [`Shape`] is a list of drawn boxes and six bits saying which sides those boxes fully
//! cover, so the mesher can leave out a face that a neighbour hides. Collision is the drawn
//! boxes: a body meets a block where it is drawn. No built-in shape needs a separate or taller
//! collision box (block-catalogue.md, "Scale"), so `Shape` keeps no separate list for one.
//! The built-in shapes (slabs, stairs, posts, doors, trapdoors, gates, paths, and the working blocks'
//! levers, buttons, plates, torches and lanterns) are pure functions here. The connected shapes (fence,
//! wall, pane, wire, stair corners) are [`connect`]'s, from the four neighbours.
//! `data/shapes.json` names the families and the base blocks that take them; [`Families`] reads
//! it, and [`expand`] makes the palette's variant names from it (block-catalogue.md, section 7).
//!
//! Conventions: the sides are in the mesher's order (`FACES` in `vox-world`'s `blocks.rs`:
//! +X, -X, +Z, -Z, +Y, -Y), and north is -z, east is +x, as in `weather.rs` and `terrain.rs`.

/// Sixteenths in one block along each axis.
pub const UNITS: u8 = 16;
/// The covered mask with all six sides set.
pub const ALL_SIDES: u8 = 0b11_1111;

/// One box in sixteenths of a block, per axis (x, y, z): `min` is inside, `max` is outside.
/// Build one with [`Box16::new`] (fixed values in source) or [`Box16::checked`] (untrusted
/// values); both refuse an empty box or one that leaves the block. The fields are private so
/// that no other way can make a box that breaks that rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Box16 {
    min: [u8; 3],
    max: [u8; 3],
}

/// Is `min..max` non-empty and inside the block (`0..16`) on each axis?
const fn fits(min: [u8; 3], max: [u8; 3]) -> bool {
    let mut i = 0;
    while i < 3 {
        if min[i] >= max[i] || max[i] > UNITS {
            return false;
        }
        i += 1;
    }
    true
}

impl Box16 {
    /// The whole block.
    pub const FULL: Box16 = Box16 {
        min: [0; 3],
        max: [UNITS; 3],
    };

    /// A box from values written in the source. Panics if it is empty or leaves the block.
    pub const fn new(min: [u8; 3], max: [u8; 3]) -> Self {
        assert!(fits(min, max), "box must be non-empty and inside the block");
        Box16 { min, max }
    }

    /// A box from untrusted values, or `None` if it is empty or leaves the block.
    pub fn checked(min: [u8; 3], max: [u8; 3]) -> Option<Self> {
        fits(min, max).then_some(Box16 { min, max })
    }

    /// The low corner (inside the box), per axis.
    pub const fn min(&self) -> [u8; 3] {
        self.min
    }

    /// The high corner (just outside the box), per axis.
    pub const fn max(&self) -> [u8; 3] {
        self.max
    }

    /// Does the unit cell at `cell` (each axis 0..16) lie inside this box? Half-open, so two
    /// boxes that touch share no cell.
    pub const fn contains(&self, cell: [u8; 3]) -> bool {
        let mut i = 0;
        while i < 3 {
            if cell[i] < self.min[i] || cell[i] >= self.max[i] {
                return false;
            }
            i += 1;
        }
        true
    }
}

/// One of the six sides of a block. The discriminant is the side's bit in a covered mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Side {
    PosX,
    NegX,
    PosZ,
    NegZ,
    PosY,
    NegY,
}

impl Side {
    /// All six, in bit order.
    pub const ALL: [Side; 6] = [
        Side::PosX,
        Side::NegX,
        Side::PosZ,
        Side::NegZ,
        Side::PosY,
        Side::NegY,
    ];

    /// 0 for x, 1 for y, 2 for z.
    pub const fn axis(self) -> usize {
        match self {
            Side::PosX | Side::NegX => 0,
            Side::PosY | Side::NegY => 1,
            Side::PosZ | Side::NegZ => 2,
        }
    }

    /// Is this the side at the high end of its axis?
    pub const fn positive(self) -> bool {
        matches!(self, Side::PosX | Side::PosZ | Side::PosY)
    }

    /// The side's bit in a covered mask.
    pub const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The way a stair, door or trapdoor faces: the side that is its front. North is -z, east +x.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub const ALL: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

    /// The side that faces the way this points.
    pub const fn front(self) -> Side {
        match self {
            Facing::North => Side::NegZ,
            Facing::East => Side::PosX,
            Facing::South => Side::PosZ,
            Facing::West => Side::NegX,
        }
    }
}

/// Where a door's hinge is: at the low or the high end of the wall it swings along (low is
/// the smaller x for a door facing north or south, the smaller z for one facing east or west).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hinge {
    Low,
    High,
}

/// A plate `thick` sixteenths thick at the low or high end of `axis`, full across the other two.
fn plate(axis: usize, low: bool, thick: u8) -> Box16 {
    let mut min = [0u8; 3];
    let mut max = [UNITS; 3];
    if low {
        max[axis] = thick;
    } else {
        min[axis] = UNITS - thick;
    }
    Box16::new(min, max)
}

/// The side across from `s`: the face of a cell that touches the block on `s`'s far side.
const fn opposite_side(s: Side) -> Side {
    match s {
        Side::PosX => Side::NegX,
        Side::NegX => Side::PosX,
        Side::PosY => Side::NegY,
        Side::NegY => Side::PosY,
        Side::PosZ => Side::NegZ,
        Side::NegZ => Side::PosZ,
    }
}

/// The two axes across a face whose normal is `normal`: the long one (y on a side wall, x on a floor
/// or a ceiling) and the short one.
const fn across(normal: usize) -> (usize, usize) {
    match normal {
        1 => (0, 2),
        0 => (1, 2),
        _ => (1, 0),
    }
}

/// A box on a cell's face `face`: from `near` to `far` sixteenths in from that face, and the spans
/// `long` and `short` on the two axes across it (in the order of [`across`]).
fn on_face(face: Side, near: u8, far: u8, long: Span, short: Span) -> Box16 {
    let normal = face.axis();
    let (l, s) = across(normal);
    let mut min = [0u8; 3];
    let mut max = [0u8; 3];
    min[l] = long.0;
    max[l] = long.1;
    min[s] = short.0;
    max[s] = short.1;
    if face.positive() {
        min[normal] = UNITS - far;
        max[normal] = UNITS - near;
    } else {
        min[normal] = near;
        max[normal] = far;
    }
    Box16::new(min, max)
}

/// Thickness of a door or trapdoor leaf, in sixteenths (3/16 of a block).
const LEAF: u8 = 3;

/// The shape of a block: its drawn boxes (which are also its collision) and the sides they
/// cover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    boxes: Vec<Box16>,
    covered: u8,
}

impl Shape {
    /// A shape with these boxes. Its covered sides are worked out from the boxes.
    pub fn new(boxes: Vec<Box16>) -> Shape {
        let covered = covered_bits(&boxes);
        Shape { boxes, covered }
    }

    /// The drawn boxes. A body collides with these.
    pub fn boxes(&self) -> &[Box16] {
        &self.boxes
    }

    /// The covered sides as a mask (bit [`Side::bit`]).
    pub fn covered(&self) -> u8 {
        self.covered
    }

    /// Does the drawn shape fully cover this side?
    pub fn covers(&self, side: Side) -> bool {
        self.covered & side.bit() != 0
    }

    /// Does the shape cover all six sides (a cube, as far as faces go)?
    pub fn is_full(&self) -> bool {
        self.covered == ALL_SIDES
    }

    /// One whole block: all six sides covered.
    pub fn full() -> Shape {
        Shape::new(vec![Box16::FULL])
    }

    /// A slab: the bottom or the top half of a block.
    pub fn slab(top: bool) -> Shape {
        Shape::new(vec![plate(1, !top, UNITS / 2)])
    }

    /// Stairs: a slab, and a step of the same height on the half of the block away from
    /// `facing`. The bottom kind has its step on top; the top kind has it underneath.
    pub fn stairs(facing: Facing, top: bool) -> Shape {
        let axis = facing.front().axis();
        let mut min = [0u8; 3];
        let mut max = [UNITS; 3];
        let (lo, hi) = if top {
            (0, UNITS / 2)
        } else {
            (UNITS / 2, UNITS)
        };
        min[1] = lo;
        max[1] = hi;
        // The back half is the low half when the front points high, and the high half otherwise.
        if facing.front().positive() {
            max[axis] = UNITS / 2;
        } else {
            min[axis] = UNITS / 2;
        }
        Shape::new(vec![plate(1, !top, UNITS / 2), Box16::new(min, max)])
    }

    /// A fence post: a 4/16 square post, the full height of the block. A fence is built by
    /// stacking cells like any wall here. The rails to connected neighbours are [`connect`]'s.
    pub fn fence_post() -> Shape {
        Shape::new(vec![Box16::new([6, 0, 6], [10, UNITS, 10])])
    }

    /// A wall post: a thicker square post, 8/16 across, the full height of the block.
    pub fn wall_post() -> Shape {
        Shape::new(vec![Box16::new([4, 0, 4], [12, UNITS, 12])])
    }

    /// The post at the middle of a pane of glass: 2/16 square, the full height.
    pub fn pane_center() -> Shape {
        Shape::new(vec![Box16::new([7, 0, 7], [9, UNITS, 9])])
    }

    /// Carpet: one sixteenth high on the floor.
    pub fn carpet() -> Shape {
        Shape::new(vec![Box16::new([0, 0, 0], [UNITS, 1, UNITS])])
    }

    /// A door: one panel cell, one block tall, with no halves. Shut, the panel is 3/16 thick
    /// at the facing edge. Open, it swings 90 degrees about its hinge, so it lies 3/16 thick at
    /// the hinge's end of the other horizontal axis.
    pub fn door(facing: Facing, hinge: Hinge, open: bool) -> Shape {
        if open {
            let across = 2 - facing.front().axis();
            Shape::new(vec![plate(across, hinge == Hinge::Low, LEAF)])
        } else {
            Shape::new(vec![plate(
                facing.front().axis(),
                !facing.front().positive(),
                LEAF,
            )])
        }
    }

    /// A trapdoor: a 3/16 leaf in the bottom or the top of the block. Open, it stands against
    /// the facing side.
    pub fn trapdoor(facing: Facing, top: bool, open: bool) -> Shape {
        if open {
            Shape::new(vec![plate(
                facing.front().axis(),
                !facing.front().positive(),
                LEAF,
            )])
        } else {
            Shape::new(vec![plate(1, !top, LEAF)])
        }
    }

    /// A gate: two rails (as a fence's, at heights 6 to 9 and 12 to 15) across the cell, 2/16
    /// thick. Shut, they run across the cell's front, through its middle. Open, they are swung 90
    /// degrees about the low end of the cell, so they lie along the facing axis at the low edge
    /// of the cell, as a door with a low hinge does.
    pub fn gate(facing: Facing, open: bool) -> Shape {
        let axis = facing.front().axis();
        let across = 2 - axis;
        let mut boxes = Vec::with_capacity(2);
        for (y0, y1) in [(6, 9), (12, 15)] {
            let mut min = [0, y0, 0];
            let mut max = [UNITS, y1, UNITS];
            if open {
                min[across] = 0;
                max[across] = 2;
            } else {
                min[axis] = 7;
                max[axis] = 9;
            }
            boxes.push(Box16::new(min, max));
        }
        Shape::new(boxes)
    }

    /// A path: the top sixteenth of the block is missing, so a trodden strip sits a little lower
    /// than the ground beside it.
    pub fn path() -> Shape {
        Shape::new(vec![Box16::new([0, 0, 0], [UNITS, UNITS - 1, UNITS])])
    }

    /// A lever on the face of its support: a plate 6 by 4 sixteenths and 2 thick on the cell's face
    /// toward the block it is on, and a handle 2 by 2 and 6 long rising out of it. The handle leans
    /// toward the high end of the plate when on and the low end when off; a box stands in for a
    /// tilted handle. `support` is the side of the block that was hit (see [`attach_of`]).
    pub fn lever(support: Side, on: bool) -> Shape {
        let face = opposite_side(support);
        let along = if on { (9, 11) } else { (5, 7) };
        Shape::new(vec![on_face(face, 0, 2, (5, 11), (6, 10)), on_face(face, 2, 8, along, (7, 9))])
    }

    /// A push button on the face of its support: 6 by 2 sixteenths, standing out 4 from the face
    /// when released and 1 when pressed.
    pub fn button(support: Side, pressed: bool) -> Shape {
        let out = if pressed { 1 } else { 4 };
        Shape::new(vec![on_face(opposite_side(support), 0, out, (5, 11), (7, 9))])
    }

    /// A pressure plate on the floor: 14 by 1 by 14 sixteenths, centred. Pressed and released are
    /// drawn alike: a pressed plate would be half a sixteenth, which the grid does not hold.
    pub fn pressure_plate() -> Shape {
        Shape::new(vec![Box16::new([1, 0, 1], [15, 1, 15])])
    }

    /// A torch on the floor: a 2 by 10 by 2 stick, upright and centred.
    pub fn torch_floor() -> Shape {
        Shape::new(vec![Box16::new([7, 0, 7], [9, 10, 9])])
    }

    /// A torch on a wall: the same stick, upright, against the cell's face toward the block it is on.
    pub fn torch_wall(support: Side) -> Shape {
        Shape::new(vec![on_face(opposite_side(support), 0, 2, (0, 10), (7, 9))])
    }

    /// A lantern of 6 by 8 by 6 sixteenths: hung from the top of the cell, or standing on its floor.
    pub fn lantern(hang: bool) -> Shape {
        let (low, high) = if hang { (8, UNITS) } else { (0, 8) };
        Shape::new(vec![Box16::new([5, low, 5], [11, high, 11])])
    }

    /// A wire's dot on the floor: 2 by 1 by 2 sixteenths. [`connect`] adds the arms.
    pub fn wire_dot() -> Shape {
        Shape::new(vec![Box16::new([7, 0, 7], [9, 1, 9])])
    }

    /// How high this block's floor is, in sixteenths: the top of its highest box. A stair counts as
    /// its full height, which is the forgiving answer (health.md, section c). 0 for no boxes.
    pub fn top16(&self) -> u8 {
        self.boxes.iter().map(|b| b.max()[1]).max().unwrap_or(0)
    }

    /// This shape turned about the vertical axis: mirrored along x first (when `mirror`), then
    /// `turns` quarter turns clockwise from above, the same map as a cell's (copy-paste.md, section 4).
    /// Each box keeps its place in the block, so a turned shape is exact in sixteenths.
    pub fn turned(&self, turns: u8, mirror: bool) -> Shape {
        let boxes = self
            .boxes
            .iter()
            .map(|b| {
                let (mut min, mut max) = (b.min(), b.max());
                if mirror {
                    (min[0], max[0]) = (UNITS - max[0], UNITS - min[0]);
                }
                for _ in 0..turns % 4 {
                    // one turn: x becomes (16 - zmax, 16 - zmin) and z becomes (xmin, xmax)
                    (min[0], max[0], min[2], max[2]) = (UNITS - max[2], UNITS - min[2], min[0], max[0]);
                }
                Box16::new(min, max)
            })
            .collect();
        Shape::new(boxes)
    }
}

/// The sides that one of the boxes' union covers entirely: every unit cell in the layer next
/// to the side is inside some box. (A stair's back is covered only by its slab and step
/// together, so a single box is not enough to decide.)
fn covered_bits(boxes: &[Box16]) -> u8 {
    let mut bits = 0;
    for side in Side::ALL {
        let axis = side.axis();
        let layer = if side.positive() { UNITS - 1 } else { 0 };
        let (u, v) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let mut full = true;
        for a in 0..UNITS {
            for b in 0..UNITS {
                let mut cell = [0u8; 3];
                cell[axis] = layer;
                cell[u] = a;
                cell[v] = b;
                if !boxes.iter().any(|bx| bx.contains(cell)) {
                    full = false;
                }
            }
        }
        if full {
            bits |= side.bit();
        }
    }
    bits
}

/// Most families `data/shapes.json` may list. The file is untrusted, so the parse refuses more.
pub const MAX_FAMILIES: usize = 32;
/// Most base blocks one family may name in `data/shapes.json`.
pub const MAX_BASES: usize = 64;

const FACINGS: [&str; 4] = ["n", "e", "s", "w"];
/// The six sides a lever, button or torch can be on, as key letters (see [`attach_of`]).
const SIDES: [&str; 6] = ["u", "d", "n", "e", "s", "w"];
/// A relay's delays in sim ticks, as key text.
const DELAYS: [&str; 4] = ["1", "2", "4", "8"];

/// The variant keys of a family, in the order section 7 of block-catalogue.md gives them. A
/// family with one variant has the key "" (no suffix on its name). The keys are fixed here, so
/// every machine makes the same names from the same bases.
fn variant_keys(family: &str) -> Option<Vec<String>> {
    let parts: Vec<Vec<&str>> = match family {
        "slab" => vec![vec!["bottom", "top"]],
        "stairs" => vec![FACINGS.to_vec(), vec!["bottom", "top"]],
        "fence" | "wall" | "pane" | "carpet" | "path" => vec![vec![""]],
        "gate" => vec![FACINGS.to_vec(), vec!["open", "shut"]],
        "door" => vec![FACINGS.to_vec(), vec!["open", "shut"], vec!["low", "high"]],
        "trapdoor" => vec![FACINGS.to_vec(), vec!["bottom", "top"], vec!["open", "shut"]],
        "lever" => vec![SIDES.to_vec(), vec!["on", "off"]],
        "button" => vec![SIDES.to_vec(), vec!["pressed", "released"]],
        "plate" => vec![vec!["pressed", "released"]],
        "torch" => vec![vec!["u", "n", "e", "s", "w"]],
        "lantern" => vec![vec!["floor", "hang"]],
        "wire" => vec![vec![""]],
        "relay" => vec![FACINGS.to_vec(), DELAYS.to_vec()],
        "logic" => vec![FACINGS.to_vec()],
        _ => return None,
    };
    let mut keys = vec![String::new()];
    for part in parts {
        let mut next = Vec::with_capacity(keys.len() * part.len());
        for k in &keys {
            for p in &part {
                next.push(match (k.is_empty(), p.is_empty()) {
                    (true, _) => p.to_string(),
                    (false, true) => k.clone(),
                    (false, false) => format!("{k}_{p}"),
                });
            }
        }
        keys = next;
    }
    Some(keys)
}

/// The name of one variant: `<base>_<family>`, with `_<key>` after it when the key is not empty.
/// An empty `base` gives the suffix alone (`_slab_top`), which [`variant_of`] strips.
pub fn variant_name(base: &str, family: &str, key: &str) -> String {
    if key.is_empty() {
        format!("{base}_{family}")
    } else {
        format!("{base}_{family}_{key}")
    }
}

/// One family from `data/shapes.json`: its name, and the base blocks that take it (in the order
/// of `data/blocks.json`, which is how [`expand`] reads them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    pub family: String,
    pub bases: Vec<String>,
}

/// The families from `data/shapes.json`, checked against the base blocks they name. The only way
/// to make one is [`Families::parse`], so every value of this type is valid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Families {
    list: Vec<Family>,
}

/// Is `name` a block name the palette takes (lowercase letters, digits and `_`, not empty)?
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

impl Families {
    /// The families in file order.
    pub fn list(&self) -> &[Family] {
        &self.list
    }

    /// Read `data/shapes.json` against the base block names (`data/blocks.json`, in order). It
    /// refuses a file that is not version 1, a family this build does not know, a base that is
    /// not in `base_names`, a repeated family or base, more than [`MAX_FAMILIES`] families or
    /// [`MAX_BASES`] bases in one, and a palette that repeats a name or has more than 65535
    /// names (ids are `u16`, with 0 for air).
    pub fn parse(text: &str, base_names: &[String]) -> Result<Families, String> {
        #[derive(serde::Deserialize)]
        struct File {
            version: u32,
            families: Vec<Def>,
        }
        #[derive(serde::Deserialize)]
        struct Def {
            family: String,
            bases: Vec<String>,
        }
        let f: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if f.version != 1 {
            return Err(format!("shapes.json is version {}, not 1", f.version));
        }
        if f.families.len() > MAX_FAMILIES {
            return Err(format!("shapes.json lists {} families (at most {MAX_FAMILIES})", f.families.len()));
        }
        let mut list: Vec<Family> = Vec::new();
        for def in f.families {
            if variant_keys(&def.family).is_none() {
                return Err(format!("unknown shape family {:?}", def.family));
            }
            if list.iter().any(|x| x.family == def.family) {
                return Err(format!("shape family {:?} is listed twice", def.family));
            }
            if def.bases.len() > MAX_BASES {
                return Err(format!("family {:?} names {} bases (at most {MAX_BASES})", def.family, def.bases.len()));
            }
            let mut named = std::collections::HashSet::new();
            for b in &def.bases {
                if !valid_name(b) {
                    return Err(format!("family {:?} names {b:?}, which is not a block name", def.family));
                }
                if !base_names.contains(b) {
                    return Err(format!("family {:?} names {b:?}, which is not a base block", def.family));
                }
                if !named.insert(b.as_str()) {
                    return Err(format!("family {:?} names {b:?} twice", def.family));
                }
            }
            // in data/blocks.json order, not the file's order, so the expansion does not depend on it
            let bases = base_names.iter().filter(|b| named.contains(b.as_str())).cloned().collect();
            list.push(Family { family: def.family, bases });
        }
        let families = Families { list };
        let names = expand(base_names, &families);
        if names.len() > usize::from(u16::MAX) {
            return Err(format!("the palette would have {} names (at most {})", names.len(), u16::MAX));
        }
        let mut seen = std::collections::HashSet::new();
        for n in &names {
            if !seen.insert(n.as_str()) {
                return Err(format!("the palette repeats the name {n:?}"));
            }
        }
        Ok(families)
    }
}

/// The full palette, in id order: the base names as given, then every family's variants. The
/// order (block-catalogue.md, section 7): families in the order of the file, each family's bases
/// in `base_names` order, each base's variants in the family's fixed order.
pub fn expand(base_names: &[String], families: &Families) -> Vec<String> {
    let mut out: Vec<String> = base_names.to_vec();
    for fam in &families.list {
        let keys = variant_keys(&fam.family).unwrap_or_default();
        for base in base_names {
            if !fam.bases.contains(base) {
                continue;
            }
            for key in &keys {
                out.push(variant_name(base, &fam.family, key));
            }
        }
    }
    out
}

/// A variant name taken apart: its base block, its family and its key (for example `n_bottom`
/// for `planks_stairs_n_bottom`; empty for a family with one variant).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant<'a> {
    pub base: &'a str,
    pub family: &'a str,
    pub key: String,
}

/// The families this build knows, in the order of [`variant_keys`].
const FAMILY_NAMES: [&str; 18] = ["slab", "stairs", "fence", "wall", "pane", "carpet", "gate", "door", "trapdoor", "path", "lever", "button", "plate", "torch", "lantern", "wire", "relay", "logic"];

/// Splits `name` into a base in `base_names` and one of the known families' variants, where
/// `takes(family, base)` says the family takes that base. A base block's own name is not a
/// variant, so it gives `None`.
fn variant_in<'a>(name: &str, base_names: &'a [String], takes: impl Fn(&str, &str) -> bool) -> Option<Variant<'a>> {
    for family in FAMILY_NAMES {
        for key in variant_keys(family).unwrap_or_default() {
            let tail = variant_name("", family, &key);
            let Some(stem) = name.strip_suffix(tail.as_str()) else {
                continue;
            };
            if !takes(family, stem) {
                continue;
            }
            if let Some(base) = base_names.iter().find(|b| b.as_str() == stem) {
                return Some(Variant { base: base.as_str(), family, key });
            }
        }
    }
    None
}

/// The base, family and key of a variant name in `families`, or `None` when `name` is not one
/// of them.
pub fn variant_of<'a>(name: &str, families: &'a Families, base_names: &'a [String]) -> Option<Variant<'a>> {
    variant_in(name, base_names, |family, base| {
        families.list.iter().any(|f| f.family == family && f.bases.iter().any(|b| b == base))
    })
}

/// The base block a name belongs to: the name itself for a base block, its base for a variant
/// of `families`, `None` for a name that is neither.
pub fn base_of<'a>(name: &str, families: &'a Families, base_names: &'a [String]) -> Option<&'a str> {
    if let Some(base) = base_names.iter().find(|b| b.as_str() == name) {
        return Some(base.as_str());
    }
    variant_of(name, families, base_names).map(|v| v.base)
}

/// The base of a variant name when the families file is not at hand (the server's rules read
/// the palette and `data/blocks.json` only). Any family this build knows, on any base in
/// `base_names`: the palette's names were made by [`expand`] from these bases, so a name that
/// has the shape of a variant is one, and it has its base's rules. `None` for a base's own name.
pub fn base_of_any<'a>(name: &str, base_names: &'a [String]) -> Option<&'a str> {
    variant_in(name, base_names, |_, _| true).map(|v| v.base)
}

/// The base and family of a variant name, when the families file is not at hand: the same reading
/// as [`base_of_any`], with the family and key too. `None` for a base block's own name.
pub fn variant_of_any<'a>(name: &str, base_names: &'a [String]) -> Option<Variant<'a>> {
    variant_in(name, base_names, |_, _| true)
}

/// The shape of a variant, from its family and key (as [`variant_of`] reads them), built from the
/// built-in shapes. `None` for a family or a key this build does not know. The palette gives such
/// a variant no shape.
pub fn shape_of_variant(family: &str, key: &str) -> Option<Shape> {
    let parts: Vec<&str> = key.split('_').collect();
    match (family, parts.as_slice()) {
        ("slab", [t]) => Some(Shape::slab(top_of(t)?)),
        ("stairs", [f, t]) => Some(Shape::stairs(facing_of(f)?, top_of(t)?)),
        ("fence", [""]) => Some(Shape::fence_post()),
        ("wall", [""]) => Some(Shape::wall_post()),
        ("pane", [""]) => Some(Shape::pane_center()),
        ("carpet", [""]) => Some(Shape::carpet()),
        ("door", [f, o, h]) => Some(Shape::door(facing_of(f)?, hinge_of(h)?, open_of(o)?)),
        ("trapdoor", [f, t, o]) => Some(Shape::trapdoor(facing_of(f)?, top_of(t)?, open_of(o)?)),
        ("gate", [f, o]) => Some(Shape::gate(facing_of(f)?, open_of(o)?)),
        ("path", [""]) => Some(Shape::path()),
        ("lever", [s, o]) => Some(Shape::lever(attach_of(s)?, on_of(o)?)),
        ("button", [s, p]) => Some(Shape::button(attach_of(s)?, pressed_of(p)?)),
        ("plate", [p]) => pressed_of(p).map(|_| Shape::pressure_plate()),
        ("torch", ["u"]) => Some(Shape::torch_floor()),
        ("torch", [s]) if matches!(*s, "n" | "e" | "s" | "w") => Some(Shape::torch_wall(attach_of(s)?)),
        ("lantern", ["floor"]) => Some(Shape::lantern(false)),
        ("lantern", ["hang"]) => Some(Shape::lantern(true)),
        ("wire", [""]) => Some(Shape::wire_dot()),
        ("relay", [f, d]) => {
            facing_of(f)?;
            DELAYS.contains(d).then(Shape::full)
        }
        ("logic", [f]) => facing_of(f).map(|_| Shape::full()),
        _ => None,
    }
}

/// The shape of a variant name, read the way [`base_of_any`] reads it: any family this build knows on
/// any base in `base_names`. The server reads palette names only, so it has no [`Families`] at hand.
/// `None` for a base block's own name, and for a name that is not a variant.
pub fn shape_of_name(name: &str, base_names: &[String]) -> Option<Shape> {
    let v = variant_in(name, base_names, |_, _| true)?;
    shape_of_variant(v.family, &v.key)
}

/// The variant key a placement picks for `family` (block-catalogue.md, section 7): the same
/// `key` [`variant_keys`] gives, from the way the player faces and where the ray hit.
///
/// `facing` is the way a stair's, door's or trapdoor's front points: the way back toward the player
/// (`controls::facing_of_yaw` gives it), so a stair's step lands on the far side from them. `hit` is
/// the hit point in the placed cell's own coordinates (0 to 1 on each axis). On the axis of `side`
/// it may lie outside that range, and the hinge reads it as it is. `side` is the face of the block
/// that was hit, the placed cell lying just beyond it (`None` when the ray started inside a block).
/// A slab or a trapdoor goes low when the hit is in the lower half, or when it came through the top of the
/// block below (`PosY`); it goes high through the underside of the block above (`NegY`). A door's
/// hinge is the end of its wall the hit is nearer. `None` for a family this build does not know.
///
/// A lever, button or torch takes its key from the side of the block it is on that was hit (`u` for
/// the top of the block below, `d` for the underside of the block above, `n`, `e`, `s`, `w` for the
/// sides): the part stands on the cell's face toward that block. A lantern hangs (`hang`) when its
/// hit is an underside, and stands otherwise. A relay or a logic part faces away from the player, so
/// its key's letter is the opposite of `facing`; a relay takes delay 1.
pub fn choose_variant(family: &str, facing: Facing, hit: [f32; 3], side: Option<Side>) -> Option<String> {
    let f = facing_key(facing);
    let bottom = match side {
        Some(Side::PosY) => true,
        Some(Side::NegY) => false,
        _ => hit[1] < 0.5,
    };
    let half = if bottom { "bottom" } else { "top" };
    // the hinge runs along the wall: across the facing axis
    let across = 2 - facing.front().axis();
    let hinge = if hit[across] < 0.5 { "low" } else { "high" };
    Some(match family {
        "slab" => half.to_string(),
        "stairs" => format!("{f}_{half}"),
        "fence" | "wall" | "pane" | "carpet" | "path" | "wire" => String::new(),
        "gate" => format!("{f}_shut"),
        "door" => format!("{f}_shut_{hinge}"),
        "trapdoor" => format!("{f}_{half}_shut"),
        "lever" => format!("{}_off", attach_key(side)),
        "button" => format!("{}_released", attach_key(side)),
        "plate" => "released".to_string(),
        // a torch has no key for a ceiling, so one on an underside takes the floor's
        "torch" => String::from(match attach_key(side) {
            "d" => "u",
            k => k,
        }),
        "lantern" => String::from(if side == Some(Side::NegY) { "hang" } else { "floor" }),
        // the output points where the player looks, away from them: the opposite of `facing`
        "relay" => format!("{}_1", facing_key(opposite(facing))),
        "logic" => facing_key(opposite(facing)).to_string(),
        _ => return None,
    })
}

/// The families whose key starts with a horizontal facing letter (the facing the piece faces).
const FACING_FIRST: [&str; 6] = ["stairs", "gate", "door", "trapdoor", "relay", "logic"];
/// The families whose key starts with the side the piece is on (`u`, `d`, `n`, `e`, `s`, `w`).
const SIDE_FIRST: [&str; 3] = ["lever", "button", "torch"];

/// A key letter after a mirror along x (`e` and `w` swap) and `turns` quarter turns clockwise (`n`,
/// `e`, `s`, `w` take the next one). `u`, `d` and any other text stay as they are.
fn turn_letter(letter: &str, turns: u8, mirror: bool) -> String {
    let Some(i) = FACINGS.iter().position(|f| *f == letter) else {
        return letter.to_string();
    };
    // n, e, s, w are 0 to 3, and a mirror along x maps i to 4 - i (mod 4): e (1) to w (3), n and s stay
    let i = if mirror { (4 - i) % 4 } else { i };
    FACINGS[(i + usize::from(turns)) % 4].to_string()
}

/// Do two shapes have the same boxes? The order of the boxes is not part of the shape, so both
/// lists are sorted first.
fn same_boxes(a: &Shape, b: &Shape) -> bool {
    let sorted = |s: &Shape| {
        let mut v: Vec<([u8; 3], [u8; 3])> = s.boxes().iter().map(|bx| (bx.min(), bx.max())).collect();
        v.sort();
        v
    };
    sorted(a) == sorted(b)
}

/// The key of a variant turned `turns` quarter turns clockwise about the vertical axis, mirrored
/// along x first when `mirror` (`turns` counts mod 4). The letter rule comes first: a facing family
/// (stairs, gate, door, trapdoor, relay, logic) turns its first part, a side family (lever, button,
/// torch) turns its first part too, and other families have no letter and keep their key. The
/// answer's shape must then equal the source's [`Shape::turned`] shape. The one exception is a
/// door's hinge, which is not a letter: when the letter answer's shape differs, the door's other
/// hinge with the same facing and state is the answer. `None` for an unknown family or key, and for
/// a turned shape no key of the family has (an open gate's fixed low hinge, a floor lever's lean);
/// the caller then keeps the original id (copy-paste.md, section 4).
pub fn turn_variant(family: &str, key: &str, turns: u8, mirror: bool) -> Option<String> {
    let keys = variant_keys(family)?;
    if !keys.iter().any(|k| k == key) {
        return None;
    }
    let lettered = FACING_FIRST.contains(&family) || SIDE_FIRST.contains(&family);
    let mut parts: Vec<String> = key.split('_').map(str::to_string).collect();
    if lettered {
        parts[0] = turn_letter(&parts[0], turns, mirror);
    }
    let answer = parts.join("_");
    let want = shape_of_variant(family, key)?.turned(turns, mirror);
    if shape_of_variant(family, &answer).is_some_and(|s| same_boxes(&s, &want)) {
        return Some(answer);
    }
    if family != "door" {
        return None;
    }
    // a door's hinge is its last part: keep the facing and the open or shut state, try the other hinge
    let head = answer.rsplit_once('_').map_or("", |(h, _)| h);
    keys.into_iter()
        .filter(|k| k.rsplit_once('_').is_some_and(|(h, _)| h == head))
        .find(|k| shape_of_variant(family, k).is_some_and(|s| same_boxes(&s, &want)))
}

/// A facing's letter, as [`FACINGS`] spells it.
const fn facing_key(facing: Facing) -> &'static str {
    match facing {
        Facing::North => "n",
        Facing::East => "e",
        Facing::South => "s",
        Facing::West => "w",
    }
}

/// A key's facing letter, in the order of [`FACINGS`].
fn facing_of(s: &str) -> Option<Facing> {
    FACINGS.iter().position(|f| *f == s).map(|i| Facing::ALL[i])
}

/// `bottom` is false, `top` is true.
fn top_of(s: &str) -> Option<bool> {
    match s {
        "bottom" => Some(false),
        "top" => Some(true),
        _ => None,
    }
}

/// `shut` is false, `open` is true.
fn open_of(s: &str) -> Option<bool> {
    match s {
        "shut" => Some(false),
        "open" => Some(true),
        _ => None,
    }
}

fn hinge_of(s: &str) -> Option<Hinge> {
    match s {
        "low" => Some(Hinge::Low),
        "high" => Some(Hinge::High),
        _ => None,
    }
}

/// The side a lever, button or torch key names: `u` is the top of the block below (`PosY`), `d` the
/// underside of the block above (`NegY`), and `n`, `e`, `s`, `w` the sides (north is -z, east +x). The
/// key names the side of the block that was hit, so the part sits on the cell's face opposite it.
/// `None` for any other text.
fn attach_of(s: &str) -> Option<Side> {
    match s {
        "u" => Some(Side::PosY),
        "d" => Some(Side::NegY),
        "n" => Some(Side::NegZ),
        "s" => Some(Side::PosZ),
        "e" => Some(Side::PosX),
        "w" => Some(Side::NegX),
        _ => None,
    }
}

/// The key letter of a side: the inverse of [`attach_of`]. A ray that started inside a block has no
/// side, and takes the floor (`u`).
fn attach_key(side: Option<Side>) -> &'static str {
    match side {
        Some(Side::NegY) => "d",
        Some(Side::NegZ) => "n",
        Some(Side::PosZ) => "s",
        Some(Side::PosX) => "e",
        Some(Side::NegX) => "w",
        Some(Side::PosY) | None => "u",
    }
}

/// `on` is true, `off` false.
fn on_of(s: &str) -> Option<bool> {
    match s {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// `pressed` is true, `released` false.
fn pressed_of(s: &str) -> Option<bool> {
    match s {
        "pressed" => Some(true),
        "released" => Some(false),
        _ => None,
    }
}

/// How a family's shape reads its four horizontal neighbours (block-catalogue.md, section 7).
/// Fences, walls, panes and wires grow arms toward the neighbours they join; a stair turns a corner
/// beside a perpendicular stair of the same half. The other families do not connect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connect {
    Fence,
    Wall,
    Pane,
    Wire,
    Stairs { facing: Facing, top: bool },
}

/// What a neighbour of a connecting block is: a full solid cube (fences, walls and panes attach to
/// it), or a block that connects, with its own kind (a fence attaches to any fence, of any base).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Neighbour {
    Cube,
    Block(Connect),
}

impl Connect {
    /// The kind of a variant, from its family and key (as [`variant_of`] reads them). `None` for a
    /// family that does not connect.
    pub fn of_variant(family: &str, key: &str) -> Option<Connect> {
        match family {
            "fence" => Some(Connect::Fence),
            "wall" => Some(Connect::Wall),
            "pane" => Some(Connect::Pane),
            "wire" => Some(Connect::Wire),
            "stairs" => {
                let (f, t) = key.split_once('_')?;
                Some(Connect::Stairs { facing: facing_of(f)?, top: top_of(t)? })
            }
            _ => None,
        }
    }
}

/// A range along one axis in sixteenths of a block (`min..max`).
type Span = (u8, u8);

/// The shape of a connecting block with these four horizontal neighbours, in `Facing::ALL` order:
/// north, east, south, west. Each neighbour is what [`Neighbour`] says, or `None` for air and for a
/// block that does not join. The shapes are built once (see [`connected_table`]), so callers get a
/// borrow that lives for the whole program: a fence, wall, pane or wire has 16 shapes and a stair 40.
pub fn connect(kind: Connect, nb: [Option<Neighbour>; 4]) -> &'static Shape {
    let code = match kind {
        Connect::Fence | Connect::Wall | Connect::Pane | Connect::Wire => {
            let kind_index = match kind {
                Connect::Fence => 0,
                Connect::Wall => 1,
                Connect::Wire => WIRE_KIND,
                _ => 2,
            };
            let mask = (0..4).filter(|&i| nb[i].is_some_and(|n| joins(kind, n))).fold(0, |m, i| m | 1 << i);
            kind_index * 16 + mask
        }
        Connect::Stairs { facing, top } => STAIR_CODE + (facing_index(facing) * 2 + usize::from(top)) * 5 + stair_corner(facing, top, &nb),
    };
    &connected_table()[code]
}

/// Where a stair's codes start in [`connected_table`]: after the 16 arm masks of each of the four
/// arm kinds (fence, wall, pane, wire).
const STAIR_CODE: usize = 64;

/// The arm kind of a wire in [`connected_table`] (fence 0, wall 1, pane 2).
const WIRE_KIND: usize = 3;

/// Every connected shape: the arm masks, then the stairs by facing, half and corner.
const CONNECTED: usize = STAIR_CODE + 4 * 2 * 5;

const STRAIGHT: usize = 0;
const OUTER_LEFT: usize = 1;
const OUTER_RIGHT: usize = 2;
const INNER_LEFT: usize = 3;
const INNER_RIGHT: usize = 4;

/// The shapes of [`connect`], built on first use. A `OnceLock` is safe on wasm32 (no threads).
fn connected_table() -> &'static [Shape] {
    static TABLE: std::sync::OnceLock<Vec<Shape>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        (0..CONNECTED)
            .map(|code| {
                if code < STAIR_CODE {
                    let (kind, mask) = (code / 16, code % 16);
                    Shape::new(if kind == WIRE_KIND { wire_boxes(mask) } else { connected_boxes(kind, mask) })
                } else {
                    let s = code - STAIR_CODE;
                    stair_corner_shape(Facing::ALL[s / 10], (s / 5) % 2 == 1, s % 5)
                }
            })
            .collect()
    })
}

/// The index of a facing in `Facing::ALL` (and in a neighbour array).
const fn facing_index(f: Facing) -> usize {
    match f {
        Facing::North => 0,
        Facing::East => 1,
        Facing::South => 2,
        Facing::West => 3,
    }
}

/// The facing a quarter turn anticlockwise seen from above (north, west, south, east).
const fn turn_left(f: Facing) -> Facing {
    match f {
        Facing::North => Facing::West,
        Facing::West => Facing::South,
        Facing::South => Facing::East,
        Facing::East => Facing::North,
    }
}

/// The facing a quarter turn clockwise seen from above.
const fn turn_right(f: Facing) -> Facing {
    match f {
        Facing::North => Facing::East,
        Facing::East => Facing::South,
        Facing::South => Facing::West,
        Facing::West => Facing::North,
    }
}

/// The facing the other way.
const fn opposite(f: Facing) -> Facing {
    match f {
        Facing::North => Facing::South,
        Facing::East => Facing::West,
        Facing::South => Facing::North,
        Facing::West => Facing::East,
    }
}

/// Does a neighbour join a fence, wall or pane: a full cube, or a block of the same family?
fn joins(kind: Connect, nb: Neighbour) -> bool {
    match nb {
        Neighbour::Cube => true,
        Neighbour::Block(other) => matches!((kind, other), (Connect::Fence, Connect::Fence) | (Connect::Wall, Connect::Wall) | (Connect::Pane, Connect::Pane) | (Connect::Wire, Connect::Wire)),
    }
}

/// A fence, wall or pane with the arms in `mask` (bit `i` for `Facing::ALL[i]`): the post, and
/// for each arm a box from the post to the cell's edge. Kind 0 is a fence (two rails per arm, at
/// heights 6 to 9 and 12 to 15), 1 a wall (a body 5 to 11 thick, full height), 2 a pane (a plate 7
/// to 9 thick, full height).
fn connected_boxes(kind: usize, mask: usize) -> Vec<Box16> {
    // the post's low and high corner; the arms' cross-section; where an arm starts at the post
    // (`edge.0` toward +, `edge.1` toward -); the arms' heights
    let (post, across, edge, bars): (Span, Span, Span, &[Span]) = match kind {
        0 => ((6, 10), (7, 9), (10, 6), &[(6, 9), (12, 15)]),
        1 => ((4, 12), (5, 11), (12, 4), &[(0, UNITS)]),
        _ => ((7, 9), (7, 9), (9, 7), &[(0, UNITS)]),
    };
    let mut out = vec![Box16::new([post.0, 0, post.0], [post.1, UNITS, post.1])];
    for i in 0..4 {
        if mask & (1 << i) == 0 {
            continue;
        }
        // north and south run along z, east and west along x
        let axis = if i % 2 == 1 { 0 } else { 2 };
        let along = if i == 1 || i == 2 { (edge.0, UNITS) } else { (0, edge.1) };
        for &(y0, y1) in bars {
            let mut min = [0, y0, 0];
            let mut max = [0, y1, 0];
            min[axis] = along.0;
            max[axis] = along.1;
            min[2 - axis] = across.0;
            max[2 - axis] = across.1;
            out.push(Box16::new(min, max));
        }
    }
    out
}

/// A wire's boxes for the arms in `mask` (bit `i` for `Facing::ALL[i]`): the dot, and for each arm a
/// strip 2 wide and 1 high from the dot to the cell's edge. It lies on the floor, so it is no taller
/// than one sixteenth.
fn wire_boxes(mask: usize) -> Vec<Box16> {
    let mut out = vec![Box16::new([7, 0, 7], [9, 1, 9])];
    for i in 0..4 {
        if mask & (1 << i) == 0 {
            continue;
        }
        // north and south run along z, east and west along x, as in connected_boxes
        let axis = if i % 2 == 1 { 0 } else { 2 };
        let along = if i == 1 || i == 2 { (9, UNITS) } else { (0, 7) };
        let mut min = [0, 0, 0];
        let mut max = [0, 1, 0];
        min[axis] = along.0;
        max[axis] = along.1;
        min[2 - axis] = 7;
        max[2 - axis] = 9;
        out.push(Box16::new(min, max));
    }
    out
}

/// A stair's corner from its neighbours. A stair's front is its low side and its step is on the
/// back half. A perpendicular stair of the same half in front (`nb[i]`) makes an inner corner, and
/// one behind (`nb[(i + 2) % 4]`) an outer corner. A stair in front wins over one behind.
/// The neighbour is high on the side opposite its own front, so the quarter this stair keeps or
/// adds lies on that side: then the two steps meet. A stair with a neighbour in front and one
/// behind takes the front one.
fn stair_corner(facing: Facing, top: bool, nb: &[Option<Neighbour>; 4]) -> usize {
    let i = facing_index(facing);
    let perpendicular = |n: Option<Neighbour>| match n {
        Some(Neighbour::Block(Connect::Stairs { facing: f, top: t })) if t == top && f.front().axis() != facing.front().axis() => Some(f),
        _ => None,
    };
    let left = turn_left(facing);
    // the quarter is on the left when the neighbour's high side (opposite its front) is the left
    let high_left = |f: Facing| opposite(f) == left;
    if let Some(f) = perpendicular(nb[i]) {
        return if high_left(f) { INNER_LEFT } else { INNER_RIGHT };
    }
    if let Some(f) = perpendicular(nb[(i + 2) % 4]) {
        return if high_left(f) { OUTER_LEFT } else { OUTER_RIGHT };
    }
    STRAIGHT
}

/// One piece of a stair's step: the back half (or the front half, `in_front`) of the step's
/// height, across the whole block, or only the quarter toward `side`.
fn stair_piece(facing: Facing, top: bool, in_front: bool, side: Option<Facing>) -> Box16 {
    let (y0, y1) = if top { (0, UNITS / 2) } else { (UNITS / 2, UNITS) };
    let axis = facing.front().axis();
    // the back half is the low half when the front points high, as in `Shape::stairs`
    let back = if facing.front().positive() { (0, UNITS / 2) } else { (UNITS / 2, UNITS) };
    let front_half = if facing.front().positive() { (UNITS / 2, UNITS) } else { (0, UNITS / 2) };
    let mut min = [0, y0, 0];
    let mut max = [UNITS, y1, UNITS];
    let half = if in_front { front_half } else { back };
    min[axis] = half.0;
    max[axis] = half.1;
    if let Some(d) = side {
        // `d` is across the stair, so its axis is the other horizontal one
        let h = if d.front().positive() { (UNITS / 2, UNITS) } else { (0, UNITS / 2) };
        min[2 - axis] = h.0;
        max[2 - axis] = h.1;
    }
    Box16::new(min, max)
}

/// A stair with the given corner (`STRAIGHT`, `OUTER_*`, `INNER_*`). An outer corner keeps only
/// the back quarter on its side; an inner corner adds the front quarter on its side to the step.
fn stair_corner_shape(facing: Facing, top: bool, corner: usize) -> Shape {
    let slab = plate(1, !top, UNITS / 2);
    let (left, right) = (turn_left(facing), turn_right(facing));
    match corner {
        OUTER_LEFT => Shape::new(vec![slab, stair_piece(facing, top, false, Some(left))]),
        OUTER_RIGHT => Shape::new(vec![slab, stair_piece(facing, top, false, Some(right))]),
        INNER_LEFT => Shape::new(vec![slab, stair_piece(facing, top, false, None), stair_piece(facing, top, true, Some(left))]),
        INNER_RIGHT => Shape::new(vec![slab, stair_piece(facing, top, false, None), stair_piece(facing, top, true, Some(right))]),
        _ => Shape::stairs(facing, top),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built-in shape, every variant.
    fn built_in() -> Vec<Shape> {
        let mut v = vec![
            Shape::full(),
            Shape::slab(false),
            Shape::slab(true),
            Shape::fence_post(),
            Shape::wall_post(),
            Shape::pane_center(),
            Shape::carpet(),
        ];
        for facing in Facing::ALL {
            for top in [false, true] {
                v.push(Shape::stairs(facing, top));
                v.push(Shape::trapdoor(facing, top, false));
                v.push(Shape::trapdoor(facing, top, true));
            }
            for hinge in [Hinge::Low, Hinge::High] {
                for open in [false, true] {
                    v.push(Shape::door(facing, hinge, open));
                }
            }
            for open in [false, true] {
                v.push(Shape::gate(facing, open));
            }
        }
        v.push(Shape::path());
        v
    }

    #[test]
    fn shape_full_cube_covers_all_six() {
        let s = Shape::full();
        assert!(s.is_full());
        for side in Side::ALL {
            assert!(s.covers(side), "{side:?}");
        }
    }

    #[test]
    fn shape_bottom_slab_covers_only_the_bottom() {
        let s = Shape::slab(false);
        assert_eq!(s.covered(), Side::NegY.bit());
        assert!(s.covers(Side::NegY));
        assert!(!s.covers(Side::PosY));
        assert!(!s.is_full());
    }

    #[test]
    fn shape_top_slab_covers_only_the_top() {
        assert_eq!(Shape::slab(true).covered(), Side::PosY.bit());
    }

    #[test]
    fn shape_stairs_north_bottom_covers_bottom_and_back() {
        // Front faces north (-z), so the step is on the south (+z) half, and the back is +z.
        let s = Shape::stairs(Facing::North, false);
        assert_eq!(s.covered(), Side::NegY.bit() | Side::PosZ.bit());
        assert!(!s.covers(Side::NegZ), "the front is open above the slab");
    }

    #[test]
    fn shape_stairs_north_top_covers_top_and_back() {
        let s = Shape::stairs(Facing::North, true);
        assert_eq!(s.covered(), Side::PosY.bit() | Side::PosZ.bit());
    }

    #[test]
    fn shape_stairs_south_bottom_has_its_step_on_the_north_half() {
        let s = Shape::stairs(Facing::South, false);
        assert_eq!(s.covered(), Side::NegY.bit() | Side::NegZ.bit());
    }

    #[test]
    fn shape_closed_door_covers_its_facing_side_only() {
        assert_eq!(
            Shape::door(Facing::North, Hinge::Low, false).covered(),
            Side::NegZ.bit()
        );
        assert_eq!(
            Shape::door(Facing::East, Hinge::High, false).covered(),
            Side::PosX.bit()
        );
    }

    #[test]
    fn shape_door_is_one_panel_three_sixteenths_thick_at_the_facing_edge() {
        // Facing north, shut: a full-height, full-width panel at z 0..3 (the north edge).
        let shut = Shape::door(Facing::North, Hinge::Low, false);
        assert_eq!(shut.boxes(), &[Box16::new([0, 0, 0], [UNITS, UNITS, LEAF])]);
        // Facing east, shut: at x 13..16 (the east edge).
        let east = Shape::door(Facing::East, Hinge::High, false);
        assert_eq!(
            east.boxes(),
            &[Box16::new([13, 0, 0], [UNITS, UNITS, UNITS])]
        );
    }

    #[test]
    fn shape_open_door_lies_against_the_hinge_side() {
        // Facing north, the leaf swings to the low x end (west) with a low hinge.
        assert_eq!(
            Shape::door(Facing::North, Hinge::Low, true).covered(),
            Side::NegX.bit()
        );
        assert_eq!(
            Shape::door(Facing::North, Hinge::High, true).covered(),
            Side::PosX.bit()
        );
    }

    #[test]
    fn shape_open_door_rotates_the_panel_to_the_hinge_side() {
        // Facing north, the panel turns from the north edge (z 0..3) to the west edge (x 0..3)
        // with a low hinge, and to the east edge (x 13..16) with a high one. It is still one
        // panel, full height.
        assert_eq!(
            Shape::door(Facing::North, Hinge::Low, true).boxes(),
            &[Box16::new([0, 0, 0], [LEAF, UNITS, UNITS])]
        );
        assert_eq!(
            Shape::door(Facing::North, Hinge::High, true).boxes(),
            &[Box16::new([UNITS - LEAF, 0, 0], [UNITS, UNITS, UNITS])]
        );
    }

    #[test]
    fn shape_trapdoors_cover_the_floor_or_the_facing_side() {
        assert_eq!(
            Shape::trapdoor(Facing::North, false, false).covered(),
            Side::NegY.bit()
        );
        assert_eq!(
            Shape::trapdoor(Facing::North, true, false).covered(),
            Side::PosY.bit()
        );
        assert_eq!(
            Shape::trapdoor(Facing::North, false, true).covered(),
            Side::NegZ.bit()
        );
    }

    #[test]
    fn shape_carpet_covers_the_bottom_and_posts_cover_nothing() {
        assert_eq!(Shape::carpet().covered(), Side::NegY.bit());
        assert_eq!(Shape::fence_post().covered(), 0);
        assert_eq!(Shape::wall_post().covered(), 0);
        assert_eq!(Shape::pane_center().covered(), 0);
    }

    #[test]
    fn shape_covered_bits_match_a_cell_by_cell_check() {
        for shape in built_in() {
            for side in Side::ALL {
                // Walk every cell in the layer beside this side and see whether a drawn box
                // holds it; the side is covered only if all 256 are held.
                let mut on_face = 0;
                let mut all_held = true;
                for x in 0..UNITS {
                    for y in 0..UNITS {
                        for z in 0..UNITS {
                            let cell = [x, y, z];
                            let layer = if side.positive() { UNITS - 1 } else { 0 };
                            if cell[side.axis()] != layer {
                                continue;
                            }
                            on_face += 1;
                            if !shape.boxes().iter().any(|b| b.contains(cell)) {
                                all_held = false;
                            }
                        }
                    }
                }
                assert_eq!(on_face, 256);
                assert_eq!(shape.covers(side), all_held, "{side:?} of {shape:?}");
            }
        }
    }

    #[test]
    fn shape_fence_post_is_full_height() {
        // The post runs from the floor to the top of its block, and collides only there.
        let post = Shape::fence_post();
        assert_eq!(post.boxes(), &[Box16::new([6, 0, 6], [10, UNITS, 10])]);
        assert_eq!(post.boxes()[0].min()[1], 0);
        assert_eq!(post.boxes()[0].max()[1], UNITS);
    }

    #[test]
    fn shape_wall_post_is_full_height() {
        let post = Shape::wall_post();
        assert_eq!(post.boxes(), &[Box16::new([4, 0, 4], [12, UNITS, 12])]);
        assert_eq!(post.boxes()[0].min()[1], 0);
        assert_eq!(post.boxes()[0].max()[1], UNITS);
    }

    #[test]
    fn shape_box_refuses_empty_and_oversized_values() {
        assert!(Box16::checked([3, 0, 0], [3, 1, 1]).is_none(), "min == max");
        assert!(Box16::checked([9, 0, 0], [4, 1, 1]).is_none(), "min > max");
        assert!(Box16::checked([0, 0, 0], [17, 1, 1]).is_none(), "above 16");
        assert!(
            Box16::checked([0, 0, 0], [1, 17, 1]).is_none(),
            "y above 16"
        );
        assert!(Box16::checked([0, 0, 0], [UNITS; 3]).is_some());
    }

    #[test]
    fn shape_box_accessors_return_the_corners() {
        let b = Box16::new([6, 0, 6], [10, 16, 10]);
        assert_eq!(b.min(), [6, 0, 6]);
        assert_eq!(b.max(), [10, 16, 10]);
        assert_eq!(Box16::FULL.min(), [0; 3]);
        assert_eq!(Box16::FULL.max(), [UNITS; 3]);
    }

    #[test]
    fn shape_built_in_boxes_are_inside_the_block() {
        for shape in built_in() {
            for b in shape.boxes() {
                assert!(
                    Box16::checked(b.min(), b.max()).is_some(),
                    "{b:?} of {shape:?}"
                );
            }
        }
    }

    #[test]
    fn shape_box_contains_is_half_open() {
        let b = Box16::new([6, 0, 6], [10, 16, 10]);
        assert!(b.contains([6, 15, 9]));
        assert!(!b.contains([10, 0, 6]));
        assert!(!b.contains([9, 16, 9]));
        assert!(!b.contains([5, 0, 6]));
    }

    #[test]
    fn shape_sides_are_in_the_mesher_order() {
        // vox-world's FACES: +X, -X, +Z, -Z, +Y, -Y; bit i is side i.
        let order = [
            Side::PosX,
            Side::NegX,
            Side::PosZ,
            Side::NegZ,
            Side::PosY,
            Side::NegY,
        ];
        for (i, side) in order.into_iter().enumerate() {
            assert_eq!(Side::ALL[i], side);
            assert_eq!(side.bit(), 1 << i);
        }
    }

    const BLOCKS: &str = include_str!("../../../data/blocks.json");
    const SHAPES: &str = include_str!("../../../data/shapes.json");

    fn bases() -> Vec<String> {
        crate::palette_names(BLOCKS).expect("blocks.json parses")
    }

    fn families_of(text: &str) -> Result<Families, String> {
        Families::parse(text, &bases())
    }

    #[test]
    fn shape_expansion_starts_with_the_bases_unchanged() {
        let b = bases();
        let f = families_of(SHAPES).expect("shapes.json parses against blocks.json");
        let names = expand(&b, &f);
        assert_eq!(&names[..b.len()], &b[..]);
        // 27 bases take slab (2 variants) and stairs (8 variants): 27 * 10 = 270 more; then 6 fences,
        // 8 walls, 17 panes and 16 carpets, one variant each: 47 more; 6 gates (8 variants each): 48;
        // 7 doors and 7 trapdoors (16 variants each): 224; the path: 1; then the working blocks' 82
        // (see `WORKING_VARIANTS`)
        assert_eq!(names.len(), b.len() + 270 + 47 + 48 + 224 + 1 + WORKING_VARIANTS);
    }

    #[test]
    fn shape_expansion_has_no_duplicates() {
        let f = families_of(SHAPES).unwrap();
        let names = expand(&bases(), &f);
        let mut seen = std::collections::HashSet::new();
        for n in &names {
            assert!(seen.insert(n.as_str()), "duplicate palette name {n:?}");
        }
        assert!(names.len() <= usize::from(u16::MAX));
    }

    #[test]
    fn shape_expansion_is_deterministic() {
        let b = bases();
        let a = expand(&b, &families_of(SHAPES).unwrap());
        let c = expand(&b, &families_of(SHAPES).unwrap());
        assert_eq!(a, c);
    }

    #[test]
    fn shape_variant_order_follows_section_7() {
        let b = bases();
        let f = families_of(SHAPES).unwrap();
        let names = expand(&b, &f);
        let at = |n: &str| names.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n} missing"));
        // slab comes before stairs, and within a family the keys keep their fixed order
        assert!(at("stone_slab_bottom") < at("stone_slab_top"));
        assert!(at("stone_slab_top") < at("stone_stairs_n_bottom"));
        assert!(at("stone_stairs_n_bottom") < at("stone_stairs_n_top"));
        assert!(at("stone_stairs_n_top") < at("stone_stairs_e_bottom"));
        // within a family, the bases follow blocks.json order (stone before cobblestone)
        assert!(at("stone_slab_top") < at("cobblestone_slab_bottom"));
        assert_eq!(names.iter().filter(|n| n.ends_with("_stairs_w_top")).count(), 27);
    }

    #[test]
    fn shape_stairs_variant_names_its_base() {
        let b = bases();
        let f = families_of(SHAPES).unwrap();
        let v = variant_of("planks_stairs_n_bottom", &f, &b).expect("a stair of planks");
        assert_eq!(v.base, "planks");
        assert_eq!(v.family, "stairs");
        assert_eq!(v.key, "n_bottom");
        assert_eq!(base_of("planks_stairs_n_bottom", &f, &b), Some("planks"));
        assert_eq!(base_of("birch_planks_slab_top", &f, &b), Some("birch_planks"));
        // a base is its own base; a name that is neither is none
        assert_eq!(base_of("planks", &f, &b), Some("planks"));
        assert_eq!(base_of("planks_stairs_n_top_x", &f, &b), None);
        assert_eq!(base_of("grass_stairs_n_bottom", &f, &b), None, "grass takes no stairs");
    }

    #[test]
    fn shape_every_variant_has_a_base_in_the_palette() {
        let b = bases();
        let f = families_of(SHAPES).unwrap();
        for name in expand(&b, &f).iter().skip(b.len()) {
            let base = base_of(name, &f, &b).unwrap_or_else(|| panic!("{name} has no base"));
            assert!(b.iter().any(|x| x == base));
        }
    }

    #[test]
    fn shape_refuses_an_unknown_base() {
        let text = r#"{"version":1,"families":[{"family":"slab","bases":["stone","nope"]}]}"#;
        let err = families_of(text).unwrap_err();
        assert!(err.contains("nope"), "{err}");
    }

    #[test]
    fn shape_refuses_an_unknown_family() {
        let text = r#"{"version":1,"families":[{"family":"ladder","bases":["stone"]}]}"#;
        let err = families_of(text).unwrap_err();
        assert!(err.contains("ladder"), "{err}");
    }

    #[test]
    fn shape_refuses_a_repeated_family_or_base() {
        let twice = r#"{"version":1,"families":[{"family":"slab","bases":["stone"]},{"family":"slab","bases":["sand"]}]}"#;
        assert!(families_of(twice).is_err());
        let base_twice = r#"{"version":1,"families":[{"family":"slab","bases":["stone","stone"]}]}"#;
        assert!(families_of(base_twice).is_err());
    }

    #[test]
    fn shape_refuses_other_versions_and_bad_names() {
        let v2 = r#"{"version":2,"families":[]}"#;
        assert!(families_of(v2).is_err());
        let upper = r#"{"version":1,"families":[{"family":"slab","bases":["Stone"]}]}"#;
        assert!(families_of(upper).is_err());
    }

    #[test]
    fn shape_refuses_more_families_or_bases_than_the_caps() {
        // only ten families exist, so more than 32 can only repeat one: refused either way
        let many: Vec<String> = (0..=MAX_FAMILIES).map(|_| r#"{"family":"fence","bases":[]}"#.to_string()).collect();
        let text = format!(r#"{{"version":1,"families":[{}]}}"#, many.join(","));
        let err = families_of(&text).unwrap_err();
        assert!(err.contains("families"), "{err}");
        let bases: Vec<String> = (0..=MAX_BASES).map(|_| "\"stone\"".to_string()).collect();
        let text = format!(r#"{{"version":1,"families":[{{"family":"slab","bases":[{}]}}]}}"#, bases.join(","));
        assert!(families_of(&text).is_err(), "more than {MAX_BASES} bases");
    }

    #[test]
    fn shape_of_variant_is_the_built_in_shape_for_its_key() {
        assert_eq!(shape_of_variant("stairs", "n_bottom"), Some(Shape::stairs(Facing::North, false)));
        assert_eq!(shape_of_variant("stairs", "w_top"), Some(Shape::stairs(Facing::West, true)));
        assert_eq!(shape_of_variant("slab", "top"), Some(Shape::slab(true)));
        assert_eq!(shape_of_variant("fence", ""), Some(Shape::fence_post()));
        assert_eq!(shape_of_variant("door", "e_open_high"), Some(Shape::door(Facing::East, Hinge::High, true)));
        assert_eq!(shape_of_variant("trapdoor", "w_top_shut"), Some(Shape::trapdoor(Facing::West, true, false)));
        assert_eq!(shape_of_variant("gate", "e_open"), Some(Shape::gate(Facing::East, true)));
        assert_eq!(shape_of_variant("path", ""), Some(Shape::path()));
    }

    #[test]
    fn shape_of_variant_has_a_shape_for_every_key() {
        for family in FAMILY_NAMES {
            for key in variant_keys(family).unwrap_or_default() {
                assert!(shape_of_variant(family, &key).is_some(), "{family} {key:?}");
            }
        }
    }

    #[test]
    fn shape_family_bases_are_in_blocks_json_and_the_families_are_in_order() {
        let b = bases();
        let f = families_of(SHAPES).unwrap();
        let order: Vec<&str> = f.list().iter().map(|x| x.family.as_str()).collect();
        assert_eq!(order, ["slab", "stairs", "fence", "wall", "pane", "carpet", "gate", "door", "trapdoor", "path", "lever", "button", "plate", "torch", "lantern", "wire", "relay", "logic"]);
        for fam in f.list() {
            for base in &fam.bases {
                assert!(b.contains(base), "{} names {base}, which is not in blocks.json", fam.family);
            }
        }
    }

    #[test]
    fn shape_gate_boxes_are_inside_the_cell() {
        for key in variant_keys("gate").unwrap() {
            let shape = shape_of_variant("gate", &key).unwrap();
            assert_eq!(shape.boxes().len(), 2, "two rails for {key:?}");
            for b in shape.boxes() {
                assert!(Box16::checked(b.min(), b.max()).is_some(), "{b:?} for {key:?}");
                assert!(b.max().iter().all(|&m| m <= UNITS), "{b:?} for {key:?}");
            }
        }
    }

    #[test]
    fn shape_path_is_fifteen_sixteenths_tall() {
        let p = shape_of_variant("path", "").expect("a path has a shape");
        assert_eq!(p.boxes(), &[Box16::new([0, 0, 0], [UNITS, 15, UNITS])]);
        assert_eq!(p.boxes()[0].max()[1], 15);
        assert_eq!(p.covered(), Side::NegY.bit());
        let names = expand(&bases(), &families_of(SHAPES).unwrap());
        assert!(names.contains(&"dirt_path".to_string()));
    }

    #[test]
    fn shape_top16_slab_bottom_is_8() {
        assert_eq!(Shape::slab(false).top16(), 8);
    }

    #[test]
    fn shape_top16_slab_top_is_16() {
        assert_eq!(Shape::slab(true).top16(), 16);
    }

    #[test]
    fn shape_top16_full_is_16() {
        assert_eq!(Shape::full().top16(), 16);
    }

    #[test]
    fn shape_top16_carpet_is_under_8() {
        assert!(Shape::carpet().top16() < 8);
    }

    #[test]
    fn shape_top16_stair_counts_its_full_height() {
        assert_eq!(Shape::stairs(Facing::North, false).top16(), 16);
    }

    #[test]
    fn shape_top16_no_boxes_is_0() {
        assert_eq!(Shape::new(Vec::new()).top16(), 0);
    }

    #[test]
    fn shape_top16_of_name_reads_a_variant_of_a_base() {
        let bases = vec!["planks".to_string()];
        assert_eq!(shape_of_name("planks_slab_bottom", &bases), Some(Shape::slab(false)));
        assert_eq!(shape_of_name("planks_slab_top", &bases), Some(Shape::slab(true)));
        assert_eq!(shape_of_name("planks_stairs_n_bottom", &bases), Some(Shape::stairs(Facing::North, false)));
    }

    #[test]
    fn shape_top16_of_name_gives_none_for_a_base_or_an_unknown_name() {
        let bases = vec!["planks".to_string()];
        assert_eq!(shape_of_name("planks", &bases), None);
        assert_eq!(shape_of_name("planks_slab_middle", &bases), None);
        assert_eq!(shape_of_name("stone_slab_bottom", &bases), None, "stone is not in the bases");
    }

    #[test]
    fn shape_of_variant_refuses_a_key_it_does_not_know() {
        assert_eq!(shape_of_variant("stairs", "x_bottom"), None);
        assert_eq!(shape_of_variant("slab", "n_top"), None);
        assert_eq!(shape_of_variant("fence", "n"), None);
        assert_eq!(shape_of_variant("ladder", ""), None);
    }

    #[test]
    fn shape_choose_slab_goes_low_in_the_lower_half_and_high_in_the_upper() {
        assert_eq!(choose_variant("slab", Facing::North, [0.5, 0.25, 0.5], None).as_deref(), Some("bottom"));
        assert_eq!(choose_variant("slab", Facing::North, [0.5, 0.75, 0.5], None).as_deref(), Some("top"));
    }

    #[test]
    fn shape_choose_slab_follows_the_face_that_was_hit() {
        // the top of the block below: the new slab sits on it
        assert_eq!(choose_variant("slab", Facing::North, [0.5, 0.0, 0.5], Some(Side::PosY)).as_deref(), Some("bottom"));
        // the underside of the block above: the new slab hangs from it
        assert_eq!(choose_variant("slab", Facing::North, [0.5, 1.0, 0.5], Some(Side::NegY)).as_deref(), Some("top"));
        // a side hit uses the height of the hit
        assert_eq!(choose_variant("slab", Facing::North, [0.5, 0.9, 0.0], Some(Side::NegZ)).as_deref(), Some("top"));
    }

    #[test]
    fn shape_choose_stairs_face_the_player_and_take_the_half() {
        assert_eq!(choose_variant("stairs", Facing::East, [0.5, 0.25, 0.5], None).as_deref(), Some("e_bottom"));
        assert_eq!(choose_variant("stairs", Facing::South, [0.5, 0.75, 0.5], None).as_deref(), Some("s_top"));
    }

    #[test]
    fn shape_choose_door_is_shut_with_its_hinge_from_the_hit() {
        // a north-facing door hinges along x
        assert_eq!(choose_variant("door", Facing::North, [0.2, 0.5, 0.5], None).as_deref(), Some("n_shut_low"));
        assert_eq!(choose_variant("door", Facing::North, [0.8, 0.5, 0.5], None).as_deref(), Some("n_shut_high"));
        // an east-facing door hinges along z
        assert_eq!(choose_variant("door", Facing::East, [0.5, 0.5, 0.9], None).as_deref(), Some("e_shut_high"));
    }

    #[test]
    fn shape_choose_trapdoor_and_gate() {
        assert_eq!(choose_variant("trapdoor", Facing::South, [0.5, 0.3, 0.5], None).as_deref(), Some("s_bottom_shut"));
        assert_eq!(choose_variant("trapdoor", Facing::South, [0.5, 0.7, 0.5], None).as_deref(), Some("s_top_shut"));
        assert_eq!(choose_variant("gate", Facing::West, [0.5, 0.5, 0.5], None).as_deref(), Some("w_shut"));
    }

    #[test]
    fn shape_choose_one_variant_families_have_no_key() {
        for f in ["fence", "wall", "pane", "carpet", "path"] {
            assert_eq!(choose_variant(f, Facing::North, [0.5, 0.5, 0.5], None).as_deref(), Some(""));
        }
        assert_eq!(choose_variant("ladder", Facing::North, [0.5, 0.5, 0.5], None), None);
    }

    #[test]
    fn shape_choose_only_gives_keys_the_family_has() {
        // every key choose_variant can give is one of the family's variant keys
        for family in FAMILY_NAMES {
            let keys = variant_keys(family).unwrap();
            for facing in Facing::ALL {
                for hit in [[0.1, 0.1, 0.1], [0.9, 0.9, 0.9]] {
                    for side in [None, Some(Side::PosY), Some(Side::NegY), Some(Side::PosX)] {
                        let key = choose_variant(family, facing, hit, side).unwrap();
                        assert!(keys.contains(&key), "{family}: {key:?} is not one of its keys");
                    }
                }
            }
        }
    }

    /// The working-block families (block-catalogue.md, sections 3.9 and 3.10).
    const WORKING: [&str; 8] = ["lever", "button", "plate", "torch", "lantern", "wire", "relay", "logic"];

    /// The variants the working families add to the palette: a lever 12, two buttons 12 each, three
    /// plates 2 each, a torch 5, a lantern 2, a wire 1, a relay 16 and four logic parts 4 each.
    const WORKING_VARIANTS: usize = 12 + 24 + 6 + 5 + 2 + 1 + 16 + 16;

    #[test]
    fn shape_working_families_take_their_bases() {
        let f = families_of(SHAPES).unwrap();
        let want: [(&str, &[&str]); 8] = [
            ("lever", &["lever"]),
            ("button", &["button_wood", "button_stone"]),
            ("plate", &["plate_wood", "plate_stone", "plate_metal"]),
            ("torch", &["torch"]),
            ("lantern", &["lantern"]),
            ("wire", &["wire"]),
            ("relay", &["relay"]),
            ("logic", &["inverter", "gate_and", "gate_or", "gate_xor"]),
        ];
        assert_eq!(want.len(), WORKING.len());
        for (family, bases) in want {
            let def = f.list().iter().find(|x| x.family == family).unwrap_or_else(|| panic!("{family} is not listed"));
            assert_eq!(def.bases, bases, "{family}");
        }
    }

    #[test]
    fn shape_working_families_have_their_keys() {
        let counts = [("lever", 12), ("button", 12), ("plate", 2), ("torch", 5), ("lantern", 2), ("wire", 1), ("relay", 16), ("logic", 4)];
        for (family, n) in counts {
            assert_eq!(variant_keys(family).unwrap().len(), n, "{family}");
        }
    }

    #[test]
    fn shape_working_block_keys_have_shapes_inside_the_cell() {
        for family in WORKING {
            for key in variant_keys(family).unwrap() {
                let shape = shape_of_variant(family, &key).unwrap_or_else(|| panic!("{family} {key:?} has no shape"));
                assert!(!shape.boxes().is_empty(), "{family} {key:?}");
                for b in shape.boxes() {
                    assert!(Box16::checked(b.min(), b.max()).is_some(), "{family} {key:?}: {b:?}");
                }
            }
        }
    }

    #[test]
    fn shape_lever_plate_sits_on_the_face_it_is_on() {
        // hit on the top of the block below: the plate lies on the cell's floor, the handle rises from it
        let on = shape_of_variant("lever", "u_on").unwrap();
        assert!(on.boxes().contains(&Box16::new([5, 0, 6], [11, 2, 10])), "the plate, 6 by 2 by 4, centred");
        assert!(on.boxes().contains(&Box16::new([9, 2, 7], [11, 8, 9])), "the handle leans to the high end when on");
        let off = shape_of_variant("lever", "u_off").unwrap();
        assert!(off.boxes().contains(&Box16::new([5, 2, 7], [7, 8, 9])), "and to the low end when off");
        // hit on the east face of the block: the plate is on the cell's west face
        let wall = shape_of_variant("lever", "e_on").unwrap();
        assert!(wall.boxes().contains(&Box16::new([0, 5, 6], [2, 11, 10])), "the plate on the west face");
        assert!(wall.boxes().contains(&Box16::new([2, 9, 7], [8, 11, 9])), "the handle out from the wall");
    }

    #[test]
    fn shape_button_and_plate_are_small_and_low() {
        // a released button stands 4 out from the face, a pressed one 1
        let up = shape_of_variant("button", "d_released").unwrap();
        assert_eq!(up.boxes(), &[Box16::new([5, 12, 7], [11, 16, 9])], "hit on the underside: on the cell's top");
        let down = shape_of_variant("button", "u_pressed").unwrap();
        assert_eq!(down.boxes(), &[Box16::new([5, 0, 7], [11, 1, 9])]);
        assert_eq!(shape_of_variant("plate", "pressed"), shape_of_variant("plate", "released"));
        assert_eq!(shape_of_variant("plate", "released").unwrap().boxes(), &[Box16::new([1, 0, 1], [15, 1, 15])]);
    }

    #[test]
    fn shape_torch_stands_upright_or_against_its_wall() {
        assert_eq!(shape_of_variant("torch", "u").unwrap().boxes(), &[Box16::new([7, 0, 7], [9, 10, 9])]);
        // the north face of the block was hit: the block is south of the cell, so the torch is on the cell's south side
        assert_eq!(shape_of_variant("torch", "n").unwrap().boxes(), &[Box16::new([7, 0, 14], [9, 10, 16])]);
        assert_eq!(shape_of_variant("torch", "d"), None, "a torch has no underside key");
    }

    #[test]
    fn shape_lantern_hangs_at_the_top_or_stands_low() {
        assert_eq!(shape_of_variant("lantern", "floor").unwrap().boxes(), &[Box16::new([5, 0, 5], [11, 8, 11])]);
        assert_eq!(shape_of_variant("lantern", "hang").unwrap().boxes(), &[Box16::new([5, 8, 5], [11, 16, 11])]);
    }

    #[test]
    fn shape_relay_and_logic_are_full_cubes() {
        assert!(shape_of_variant("relay", "w_8").unwrap().is_full());
        assert!(shape_of_variant("logic", "s").unwrap().is_full());
        assert_eq!(shape_of_variant("relay", "n_3"), None, "no delay 3");
        assert_eq!(shape_of_variant("logic", "x"), None);
    }

    #[test]
    fn shape_choose_lever_button_and_torch_take_the_side_that_was_hit() {
        let hit = [0.5, 0.5, 0.5];
        assert_eq!(choose_variant("lever", Facing::North, hit, Some(Side::PosY)).as_deref(), Some("u_off"));
        assert_eq!(choose_variant("lever", Facing::North, hit, Some(Side::NegY)).as_deref(), Some("d_off"));
        assert_eq!(choose_variant("lever", Facing::North, hit, Some(Side::NegZ)).as_deref(), Some("n_off"));
        assert_eq!(choose_variant("lever", Facing::North, hit, Some(Side::PosZ)).as_deref(), Some("s_off"));
        assert_eq!(choose_variant("lever", Facing::North, hit, Some(Side::PosX)).as_deref(), Some("e_off"));
        assert_eq!(choose_variant("lever", Facing::North, hit, Some(Side::NegX)).as_deref(), Some("w_off"));
        assert_eq!(choose_variant("lever", Facing::North, hit, None).as_deref(), Some("u_off"));
        assert_eq!(choose_variant("button", Facing::East, hit, Some(Side::PosX)).as_deref(), Some("e_released"));
        assert_eq!(choose_variant("torch", Facing::East, hit, Some(Side::NegZ)).as_deref(), Some("n"));
        assert_eq!(choose_variant("torch", Facing::East, hit, Some(Side::PosY)).as_deref(), Some("u"));
        // a ceiling has no torch key, so an underside takes the floor's
        assert_eq!(choose_variant("torch", Facing::East, hit, Some(Side::NegY)).as_deref(), Some("u"));
    }

    #[test]
    fn shape_choose_plate_lantern_relay_logic_and_wire() {
        let hit = [0.5, 0.5, 0.5];
        assert_eq!(choose_variant("plate", Facing::North, hit, Some(Side::PosY)).as_deref(), Some("released"));
        assert_eq!(choose_variant("lantern", Facing::North, hit, Some(Side::NegY)).as_deref(), Some("hang"));
        assert_eq!(choose_variant("lantern", Facing::North, hit, Some(Side::PosY)).as_deref(), Some("floor"));
        assert_eq!(choose_variant("lantern", Facing::North, hit, None).as_deref(), Some("floor"));
        // the facing is the way back toward the player, so a relay facing north points its output south
        assert_eq!(choose_variant("relay", Facing::North, hit, None).as_deref(), Some("s_1"));
        assert_eq!(choose_variant("logic", Facing::East, hit, None).as_deref(), Some("w"));
        assert_eq!(choose_variant("wire", Facing::East, hit, None).as_deref(), Some(""));
    }

    #[test]
    fn shape_working_families_add_their_variants_to_the_palette() {
        let f = families_of(SHAPES).expect("shapes.json parses against blocks.json");
        assert_eq!(expand(&bases(), &f).len(), bases().len() + 270 + 47 + 48 + 224 + 1 + WORKING_VARIANTS);
    }

    #[test]
    fn shape_working_variant_names_read_back_to_their_base() {
        let b = bases();
        let text = r#"{"version":1,"families":[{"family":"lever","bases":["stone"]},{"family":"relay","bases":["stone"]},{"family":"wire","bases":["stone"]}]}"#;
        let f = families_of(text).unwrap();
        let names = expand(&b, &f);
        assert_eq!(names.len(), b.len() + 12 + 16 + 1);
        for name in names.iter().skip(b.len()) {
            assert_eq!(base_of(name, &f, &b), Some("stone"), "{name}");
        }
        let v = variant_of("stone_relay_n_1", &f, &b).expect("a relay");
        assert_eq!((v.family, v.key.as_str()), ("relay", "n_1"));
        assert!(names.contains(&"stone_wire".to_string()));
    }
}

/// Connections: a fence, wall or pane joins its neighbours, a stair turns its corners.
#[cfg(test)]
mod connect_tests {
    use super::*;

    const FENCE: Option<Neighbour> = Some(Neighbour::Block(Connect::Fence));

    fn count_rails_on(shape: &Shape, axis: usize, positive: bool) -> usize {
        // an arm toward +x or -x is a box from the post to the cell's edge, so its edge is at 16 or 0
        shape.boxes().iter().filter(|b| if positive { b.max()[axis] == UNITS && b.min()[axis] >= 8 } else { b.min()[axis] == 0 && b.max()[axis] <= 8 }).count()
    }

    #[test]
    fn shape_fence_between_two_fences_has_two_rails_each_side() {
        // north and south are not joined; east and west are
        let s = connect(Connect::Fence, [None, FENCE, None, FENCE]);
        assert_eq!(s.boxes().len(), 1 + 2 + 2, "the post and two rails each side");
        assert_eq!(count_rails_on(s, 0, true), 2);
        assert_eq!(count_rails_on(s, 0, false), 2);
        assert_eq!(count_rails_on(s, 2, true), 0);
        assert!(s.boxes().contains(&Box16::new([10, 6, 7], [16, 9, 9])), "the east rail at 6 to 9");
        assert!(s.boxes().contains(&Box16::new([0, 12, 7], [6, 15, 9])), "the west rail at 12 to 15");
    }

    #[test]
    fn shape_fence_next_to_a_stone_block_attaches() {
        let s = connect(Connect::Fence, [None, Some(Neighbour::Cube), None, None]);
        assert_eq!(s.boxes().len(), 1 + 2, "the post and two rails toward the block");
        assert!(s.boxes().contains(&Box16::new([10, 6, 7], [16, 9, 9])));
    }

    #[test]
    fn shape_fence_does_not_join_a_wall_or_a_stair() {
        let wall = Some(Neighbour::Block(Connect::Wall));
        let stairs = Some(Neighbour::Block(Connect::Stairs { facing: Facing::East, top: false }));
        assert_eq!(connect(Connect::Fence, [wall, stairs, None, None]).boxes(), Shape::fence_post().boxes());
    }

    #[test]
    fn shape_lone_pane_is_its_post() {
        assert_eq!(connect(Connect::Pane, [None; 4]).boxes(), Shape::pane_center().boxes());
        assert_eq!(connect(Connect::Fence, [None; 4]).boxes(), Shape::fence_post().boxes());
        assert_eq!(connect(Connect::Wall, [None; 4]).boxes(), Shape::wall_post().boxes());
    }

    #[test]
    fn shape_pane_has_a_plate_toward_each_joined_side() {
        let s = connect(Connect::Pane, [Some(Neighbour::Cube), None, Some(Neighbour::Block(Connect::Pane)), None]);
        assert_eq!(s.boxes().len(), 3);
        assert!(s.boxes().contains(&Box16::new([7, 0, 0], [9, 16, 7])), "the north plate runs from the edge to the post");
        assert!(s.boxes().contains(&Box16::new([7, 0, 9], [9, 16, 16])), "the south plate runs from the post to the edge");
    }

    #[test]
    fn shape_wall_between_two_walls_has_the_body() {
        let wall = Some(Neighbour::Block(Connect::Wall));
        let s = connect(Connect::Wall, [None, wall, None, wall]);
        assert!(s.boxes().contains(&Box16::new([12, 0, 5], [16, 16, 11])), "the east body, full height, 5 to 11 thick");
        assert!(s.boxes().contains(&Box16::new([0, 0, 5], [4, 16, 11])), "the west body");
        assert!(s.boxes().contains(&Box16::new([4, 0, 4], [12, 16, 12])), "the post");
        assert_eq!(s.boxes().len(), 3);
    }

    #[test]
    fn shape_a_connected_wall_arm_covers_no_side() {
        // a full-height wall body touches the cell's edge over 5 to 11 only, so no side is covered
        let s = connect(Connect::Wall, [None, Some(Neighbour::Cube), None, None]);
        assert_eq!(s.covered() & Side::PosX.bit(), 0);
    }

    #[test]
    fn shape_stair_beside_a_perpendicular_stair_in_front_gets_an_inner_corner() {
        // North stairs (step on the south half) with a west stair in front of them. The west stair
        // is high on its east half, so this stair keeps its whole back half and adds the front-east
        // quarter: an L that carries on from the west stair's step.
        let plain = Shape::stairs(Facing::North, false);
        let s = connect(Connect::Stairs { facing: Facing::North, top: false }, [Some(Neighbour::Block(Connect::Stairs { facing: Facing::West, top: false })), None, None, None]);
        assert_ne!(s.boxes(), plain.boxes());
        assert_eq!(s.boxes().len(), 3, "the slab, the back half and the front-east quarter");
        assert!(s.boxes().contains(&Box16::new([0, 8, 8], [16, 16, 16])), "the back half stays whole");
        assert!(s.boxes().contains(&Box16::new([8, 8, 0], [16, 16, 8])), "the front-east quarter");
    }

    #[test]
    fn shape_stair_beside_a_perpendicular_stair_behind_gets_an_outer_corner() {
        // North stairs with an east stair behind them (south). The east stair is high on its west
        // half, so this stair keeps only the back-west quarter of its step.
        let s = connect(Connect::Stairs { facing: Facing::North, top: false }, [None, None, Some(Neighbour::Block(Connect::Stairs { facing: Facing::East, top: false })), None]);
        assert_eq!(s.boxes().len(), 2, "the slab and the quarter step");
        assert!(s.boxes().contains(&Box16::new([0, 8, 8], [8, 16, 16])), "the back-west quarter");
        assert!(!s.boxes().contains(&Box16::new([0, 8, 8], [16, 16, 16])), "the step is no longer the whole back half");
    }

    #[test]
    fn shape_stair_with_a_stair_of_the_other_half_or_facing_the_same_way_stays_straight() {
        let stairs = Shape::stairs(Facing::North, false);
        let top = Some(Neighbour::Block(Connect::Stairs { facing: Facing::West, top: true }));
        let same_axis = Some(Neighbour::Block(Connect::Stairs { facing: Facing::South, top: false }));
        assert_eq!(connect(Connect::Stairs { facing: Facing::North, top: false }, [top, None, None, None]).boxes(), stairs.boxes());
        assert_eq!(connect(Connect::Stairs { facing: Facing::North, top: false }, [None, None, same_axis, None]).boxes(), stairs.boxes());
    }

    #[test]
    fn shape_connect_kinds_come_from_variant_names() {
        assert_eq!(Connect::of_variant("fence", ""), Some(Connect::Fence));
        assert_eq!(Connect::of_variant("stairs", "e_top"), Some(Connect::Stairs { facing: Facing::East, top: true }));
        assert_eq!(Connect::of_variant("carpet", ""), None, "carpet does not connect");
        assert_eq!(Connect::of_variant("slab", "top"), None);
        assert_eq!(Connect::of_variant("wire", ""), Some(Connect::Wire));
    }

    #[test]
    fn shape_wire_alone_is_its_dot_and_covers_nothing() {
        let s = connect(Connect::Wire, [None; 4]);
        assert_eq!(s.boxes(), Shape::wire_dot().boxes());
        assert_eq!(s.covered(), 0, "a wire is a sixteenth high and covers no side");
    }

    #[test]
    fn shape_wire_arms_reach_wires_and_cubes_but_not_panes() {
        let wire = Some(Neighbour::Block(Connect::Wire));
        let east = connect(Connect::Wire, [None, wire, None, None]);
        assert_eq!(east.boxes().len(), 2);
        assert!(east.boxes().contains(&Box16::new([9, 0, 7], [16, 1, 9])), "the arm to the east");
        let north = connect(Connect::Wire, [Some(Neighbour::Cube), None, None, None]);
        assert!(north.boxes().contains(&Box16::new([7, 0, 0], [9, 1, 7])), "a full cube to the north is joined");
        let pane = Some(Neighbour::Block(Connect::Pane));
        assert_eq!(connect(Connect::Wire, [None, pane, None, None]).boxes(), Shape::wire_dot().boxes());
    }

    /// Every variant of every family this build knows: its family, its key and its shape.
    fn every_variant() -> Vec<(&'static str, String, Shape)> {
        let mut out = Vec::new();
        for family in FAMILY_NAMES {
            for key in variant_keys(family).unwrap_or_default() {
                let shape = shape_of_variant(family, &key).expect("every key has a shape");
                out.push((family, key, shape));
            }
        }
        out
    }

    #[test]
    fn shape_turned_one_turn_moves_a_north_stair_to_the_east() {
        assert!(same_boxes(&Shape::stairs(Facing::North, false).turned(1, false), &Shape::stairs(Facing::East, false)));
        assert!(same_boxes(&Shape::stairs(Facing::North, true).turned(1, false), &Shape::stairs(Facing::East, true)));
    }

    #[test]
    fn shape_turned_a_mirrored_east_stair_faces_west() {
        assert!(same_boxes(&Shape::stairs(Facing::East, false).turned(0, true), &Shape::stairs(Facing::West, false)));
    }

    #[test]
    fn shape_turned_four_turns_and_two_mirrors_are_the_identity() {
        for (family, key, shape) in every_variant() {
            assert!(same_boxes(&shape.turned(4, false), &shape), "{family} {key}: four turns");
            assert!(same_boxes(&shape.turned(0, true).turned(0, true), &shape), "{family} {key}: two mirrors");
            for t in 0..4 {
                let back = shape.turned(t, false).turned((4 - t) % 4, false);
                assert!(same_boxes(&back, &shape), "{family} {key}: {t} turns then back");
            }
        }
    }

    #[test]
    fn shape_turned_keeps_the_heights() {
        // a turn is about the vertical axis, so each box keeps its y range and its order
        for (family, key, shape) in every_variant() {
            for t in 0..4 {
                for mirror in [false, true] {
                    let turned = shape.turned(t, mirror);
                    assert_eq!(turned.boxes().len(), shape.boxes().len(), "{family} {key}");
                    for (a, b) in turned.boxes().iter().zip(shape.boxes()) {
                        assert_eq!((a.min()[1], a.max()[1]), (b.min()[1], b.max()[1]), "{family} {key}: y stays");
                    }
                }
            }
        }
    }

    #[test]
    fn shape_turn_variant_answers_for_every_key() {
        for family in FAMILY_NAMES {
            for key in variant_keys(family).unwrap_or_default() {
                let src = shape_of_variant(family, &key).expect("every key has a shape");
                for turns in 0..4u8 {
                    for mirror in [false, true] {
                        let want = src.turned(turns, mirror);
                        match turn_variant(family, &key, turns, mirror) {
                            Some(got) => {
                                let got_shape = shape_of_variant(family, &got).expect("the answer is a variant");
                                assert!(same_boxes(&got_shape, &want), "{family} {key} turns {turns} mirror {mirror} gave {got}");
                            }
                            // no key that keeps the rest of this key (its state) has the turned shape: an open
                            // gate's hinge is fixed, and a floor lever's lean is its state
                            None => {
                                let rest = |k: &str| k.split_once('_').map_or(String::new(), |(_, r)| r.to_string());
                                assert!(
                                    !variant_keys(family).unwrap_or_default().iter().any(|k| rest(k) == rest(&key) && shape_of_variant(family, k).is_some_and(|s| same_boxes(&s, &want))),
                                    "{family} {key} turns {turns} mirror {mirror}: no answer, but a key with its state has that shape"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn shape_turn_variant_four_turns_and_two_mirrors_give_the_key_back() {
        for family in FAMILY_NAMES {
            for key in variant_keys(family).unwrap_or_default() {
                let mut k = Some(key.clone());
                for _ in 0..4 {
                    k = k.and_then(|x| turn_variant(family, &x, 1, false));
                }
                // a chain that stops at a turn no key has (see the answers test) is not checked here
                if let Some(back) = k {
                    assert_eq!(back, key, "{family}: four turns");
                }
                let mut k = Some(key.clone());
                for _ in 0..2 {
                    k = k.and_then(|x| turn_variant(family, &x, 0, true));
                }
                if let Some(back) = k {
                    assert_eq!(back, key, "{family}: two mirrors");
                }
            }
        }
    }

    #[test]
    fn shape_turn_variant_gate_open_has_a_fixed_low_hinge() {
        // an open gate swings about the low end of its axis (`Shape::gate`), so a north gate open at
        // its west end has no key once mirrored to its east end, and the caller keeps the original id
        assert_eq!(turn_variant("gate", "n_open", 1, false).as_deref(), Some("e_open"));
        assert_eq!(turn_variant("gate", "n_open", 0, true), None);
        assert_eq!(turn_variant("gate", "n_open", 2, false), None);
        // shut gates have no hinge and turn fully
        assert_eq!(turn_variant("gate", "n_shut", 2, false).as_deref(), Some("s_shut"));
    }

    #[test]
    fn shape_turn_variant_floor_lever_keeps_its_state() {
        // an on lever leans along x, so a mirror gives the shape of the off lever; the state must not
        // flip, so the answer is no key at all (the caller keeps the original id)
        assert_eq!(turn_variant("lever", "u_on", 0, true), None);
        assert_eq!(turn_variant("lever", "u_on", 1, false), None);
        // a wall lever leans along y, which a turn keeps
        assert_eq!(turn_variant("lever", "n_on", 1, false).as_deref(), Some("e_on"));
    }

    #[test]
    fn shape_turn_variant_stairs_face_the_way_they_turn() {
        assert_eq!(turn_variant("stairs", "n_bottom", 1, false).as_deref(), Some("e_bottom"));
        assert_eq!(turn_variant("stairs", "e_top", 0, true).as_deref(), Some("w_top"));
        // mirror first, then the turn: east mirrors to west, which one turn makes north
        assert_eq!(turn_variant("stairs", "e_top", 1, true).as_deref(), Some("n_top"));
    }

    #[test]
    fn shape_turn_variant_door_keeps_its_hinge_side() {
        // a north door hung on its low (west) end turns to face east, still on the low end
        assert_eq!(turn_variant("door", "n_open_low", 1, false).as_deref(), Some("e_open_low"));
        // mirrored along x, the low end becomes the high end
        assert_eq!(turn_variant("door", "n_open_low", 0, true).as_deref(), Some("n_open_high"));
        // a shut door's hinge is not seen in its shape, so the letter rule alone decides
        assert_eq!(turn_variant("door", "n_shut_high", 1, false).as_deref(), Some("e_shut_high"));
    }

    #[test]
    fn shape_turn_variant_plate_keeps_its_key() {
        // pressed and released plates are drawn alike, so the key has no letter and stays
        assert_eq!(shape_of_variant("plate", "pressed"), shape_of_variant("plate", "released"));
        assert_eq!(turn_variant("plate", "pressed", 1, true).as_deref(), Some("pressed"));
    }

    #[test]
    fn shape_turn_variant_unknown_family_or_key_is_none() {
        assert_eq!(turn_variant("nope", "", 0, false), None);
        assert_eq!(turn_variant("stairs", "x_bottom", 0, false), None);
        assert_eq!(turn_variant("stairs", "n", 0, false), None);
    }

    #[test]
    fn shape_turn_variant_of_any_splits_the_name() {
        let names = vec!["planks".to_string()];
        let v = variant_of_any("planks_stairs_n_bottom", &names).expect("a variant");
        assert_eq!((v.base, v.family, v.key.as_str()), ("planks", "stairs", "n_bottom"));
        assert!(variant_of_any("planks", &names).is_none(), "a base block is not a variant");
    }
}
