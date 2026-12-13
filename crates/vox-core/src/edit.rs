//! Who may change a world's entities, and whether a change is allowed: the rules behind
//! `Put` and `Remove` (docs/design/world-editor.md, "Who may edit what" and "Security").
//!
//! These are pure functions over state the caller gathers (the plots, the player's feet, what
//! the zone already holds, the blocks under a spawn), so the server, the directory and the
//! tests all run the same checks. No I/O, no threads, no clocks: wasm-safe.
//!
//! [`Component::validate`] checks the values; this module checks rights, destinations, place
//! and caps. Each refusal is a distinct [`EntityWhy`] so a client can say why.

use crate::body::{prop_base_cells, prop_behind_cell};
use crate::entity::{Component, Dest, EntityWhy, Prop, prop_cell};
use crate::world::{Bounds, Cell};
use serde::{Deserialize, Serialize};

/// Most entities one zone holds.
pub const MAX_ZONE_ENTITIES: usize = 4_000;
/// Most player portals one plot holds (the directory's PORTALS_PER_PLOT).
pub const PORTALS_PER_PLOT: usize = 2;
/// Most props one plot holds (docs/design/props.md, "Placing").
pub const PROPS_PER_PLOT: usize = 64;
/// A Basic builder's portal is 2 to 4 m wide and 3 to 8 m tall (docs/design/world-editor.md; the
/// directory's and the page's limits). Metres, so they do not change with the block size.
pub const BASIC_PORTAL_WIDTH_M: [f32; 2] = [2.0, 4.0];
/// See [`BASIC_PORTAL_WIDTH_M`].
pub const BASIC_PORTAL_HEIGHT_M: [f32; 2] = [3.0, 8.0];

/// Whether a Basic builder may give a portal `size` (width and height, in blocks). Finite
/// numbers only, and both ends of each range count. The directory and the page use this too.
/// `scale` is the world's block size.
pub fn basic_portal_size_ok(size: [f32; 2], scale: Scale) -> bool {
    let wide = scale.blocks(BASIC_PORTAL_WIDTH_M[0])..=scale.blocks(BASIC_PORTAL_WIDTH_M[1]);
    let high = scale.blocks(BASIC_PORTAL_HEIGHT_M[0])..=scale.blocks(BASIC_PORTAL_HEIGHT_M[1]);
    size.iter().all(|v| v.is_finite()) && wide.contains(&size[0]) && high.contains(&size[1])
}
/// How far, in metres from the eyes, a player may edit: 8 m (the client stops a little short).
pub const REACH_M: f32 = 8.0;
/// [`REACH_M`] in blocks at [`Scale::Quarter`], for tests and tools.
pub const REACH: f32 = crate::in_blocks(REACH_M);
/// Eye height above the feet, in blocks at [`Scale::Quarter`] (a world asks [`Player::at`]).
pub use crate::body::EYES;
use crate::Scale;
use crate::body::Player;

/// What a player may do in a world: a plot's builder (basic) or the world's owner or one of
/// its editors (advanced).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Builder,
    Editor,
}

/// A plot's footprint and the accounts that may build in it.
#[derive(Clone, Debug, PartialEq)]
pub struct PlotArea {
    pub x0: i32,
    pub z0: i32,
    pub x1: i32,
    pub z1: i32,
    pub builders: Vec<u64>,
}

impl PlotArea {
    /// Is the column at (x, z) inside the plot? Lo inclusive, hi exclusive, as the server's
    /// Plot::holds.
    pub fn holds(&self, x: i32, z: i32) -> bool {
        (self.x0..self.x1).contains(&x) && (self.z0..self.z1).contains(&z)
    }
}

/// Everything a check needs about the edit and the player making it.
pub struct Ctx<'a> {
    pub role: Role,
    /// None for a guest, who may edit nothing.
    pub account: Option<u64>,
    /// The player's feet, if known. Used for the height a painted biome is placed at; reach is
    /// `reach`.
    pub at: Option<[f32; 3]>,
    /// Is this cell within what the player may edit from where they are: their streamed view, or
    /// 8 m from their eyes when they stream nothing. The caller decides (a body that stands still,
    /// as in the editor, reaches what it streams). [`reach_from`] is the 8 m rule.
    pub reach: &'a dyn Fn(Cell) -> bool,
    /// The world's block size (docs/design/world-block-size.md).
    pub scale: Scale,
    pub bounds: Bounds,
    pub plots: &'a [PlotArea],
    /// Entities already in the target zone.
    pub zone_entities: usize,
    /// An existing entity is moving into a zone other than its own. The server works the zones
    /// out from the two positions (vox-core keeps no zone grid), and the target zone's cap then
    /// applies as it does to a new entity.
    pub moves_zone: bool,
    /// The player's portals already in the target plot.
    pub plot_portals: usize,
    /// Spawn points in the world now (the last one may not be removed).
    pub spawns: usize,
    /// Is that cell solid?
    pub ground: &'a dyn Fn(Cell) -> bool,
    /// Props already in the plot a prop lands in (the caller counts for the plot the new
    /// position falls in).
    pub props_in_plot: usize,
    /// Is the prop's footprint free: no solid block and no other prop's footprint under it?
    /// The caller answers from its occupancy and must leave out the entity being changed, or
    /// a prop could never be turned in place.
    pub prop_footprint_free: &'a dyn Fn(&Prop) -> bool,
    /// Every cell the prop covers, from its definition's footprint and height. The reach and
    /// plot checks look at the pivot alone; these cells are checked for the world's bounds (for
    /// anyone) and for a builder's plot. The caller answers from its library, and `known_prop`
    /// refuses an unknown prop before this is asked.
    pub prop_cells: &'a dyn Fn(&Prop) -> Vec<Cell>,
    /// Does the world accept this prop (its version hash)?
    pub known_prop: &'a dyn Fn(&[u8; 16]) -> bool,
    /// Does the prop have a surface it accepts to stand on (see [`prop_stands`])? The caller
    /// answers from its library (the definition's surfaces) and its blocks; it leaves the prop
    /// being changed out of what counts as a table.
    pub prop_supported: &'a dyn Fn(&Prop) -> bool,
}

/// What a prop may stand on or hang from. The same five as `vox_art::prop::Surface`, which
/// vox-core cannot depend on; the callers map one to the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    /// the block under every footprint cell is solid
    Floor,
    /// a solid block behind the pivot
    Wall,
    /// a solid block over the top of every footprint cell
    Ceiling,
    /// every footprint cell stands on a colliding prop that is a table
    Table,
    /// the block under every footprint cell is water
    Water,
}

/// What the world holds around a prop, as [`prop_stands`] asks it. Each answers for one cell.
pub struct Around<'a> {
    /// a block that holds a prop up: not air, not water
    pub solid: &'a dyn Fn(Cell) -> bool,
    pub water: &'a dyn Fn(Cell) -> bool,
    /// a cell a colliding prop with the table tag covers
    pub table: &'a dyn Fn(Cell) -> bool,
}

/// The cells `surface` looks at for a prop at `at` (5 cm units) turned by `yaw`: the blocks (or
/// table cells) it must find. Empty when the prop has no footprint, or the cells overflow.
///
/// Facing: a prop at yaw 0 faces -z (as a Bevy model does), so its back is the +z side; yaw
/// turns it as [`prop_footprint_cells`] turns its footprint. A wall prop's pivot is its back, so
/// the wall is the cell behind the pivot's cell.
pub fn support_cells(surface: Support, at: [i32; 3], yaw: u8, footprint: &[[i16; 2]], height: u8) -> Vec<Cell> {
    let bottom = prop_base_cells(at, yaw, footprint);
    // the height is in half-metres (a prop's cells), the blocks above its top that far up
    let top = i32::from(height) * crate::entity::PROP_CELL_BLOCKS;
    match surface {
        Support::Floor | Support::Table | Support::Water => {
            bottom.into_iter().filter_map(|[x, y, z]| Some([x, y.checked_sub(1)?, z])).collect()
        }
        Support::Ceiling => bottom.into_iter().filter_map(|[x, y, z]| Some([x, y.checked_add(top)?, z])).collect(),
        // the block behind the pivot's, turned with the prop
        Support::Wall => prop_behind_cell(at, yaw).into_iter().collect(),
    }
}

/// Does a prop with these surfaces and shape have at least one it can stand on here? Each
/// surface needs all of its [`support_cells`] to hold (the wall needs its one).
pub fn prop_stands(
    on: &[Support],
    at: [i32; 3],
    yaw: u8,
    footprint: &[[i16; 2]],
    height: u8,
    around: &Around,
) -> bool {
    on.iter().any(|&surface| {
        let cells = support_cells(surface, at, yaw, footprint, height);
        let holds: &dyn Fn(Cell) -> bool = match surface {
            Support::Floor | Support::Wall | Support::Ceiling => around.solid,
            Support::Water => around.water,
            Support::Table => around.table,
        };
        !cells.is_empty() && cells.into_iter().all(holds)
    })
}

/// The cell a position stands in: the floor of each coordinate.
fn cell_of(at: [f32; 3]) -> Cell {
    [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32]
}

/// Where a painted biome counts as placed: its middle, at the height of the editor's feet (it
/// lies on the ground plane, so how high you fly over it doesn't put it out of reach).
fn paint_cell(ctx: &Ctx, b: &crate::entity::BiomePaint) -> Cell {
    let m = b.middle();
    let y = ctx.at.map_or(0, |a| a[1].floor() as i32);
    [m[0].floor() as i32, y, m[1].floor() as i32]
}

/// The 8 m rule: is the cell's middle within [`REACH`] of the player's eyes, with the feet at
/// `at`? Without a known position nothing is in reach, so the check fails closed. A player who
/// streams no view is judged by this.
pub fn reach_from(at: Option<[f32; 3]>, scale: Scale) -> impl Fn(Cell) -> bool {
    let (eyes, reach) = (Player::at(scale).eyes, scale.blocks(REACH_M));
    move |cell| {
        let Some(at) = at else { return false };
        let eye = [at[0], at[1] + eyes, at[2]];
        let d2: f32 = (0..3).map(|i| (cell[i] as f32 + 0.5 - eye[i]).powi(2)).sum();
        d2 <= reach * reach
    }
}

/// Is the cell inside a plot where `account` builds?
fn in_own_plot(plots: &[PlotArea], account: u64, cell: Cell) -> bool {
    plots
        .iter()
        .any(|p| p.holds(cell[0], cell[2]) && p.builders.contains(&account))
}

/// The index of the plot holding a cell, if one does.
fn plot_index(plots: &[PlotArea], cell: Cell) -> Option<usize> {
    plots.iter().position(|p| p.holds(cell[0], cell[2]))
}

/// A cell must be inside the world and within the player's reach.
fn check_cell(ctx: &Ctx, cell: Cell) -> Result<(), EntityWhy> {
    if !ctx.bounds.contains(cell) {
        return Err(EntityWhy::Outside);
    }
    if !(ctx.reach)(cell) {
        return Err(EntityWhy::TooFar);
    }
    Ok(())
}

/// Every cell a prop covers must be inside the world, for anyone; a builder's must also be inside
/// their own plot. Only the pivot is in reach, so without this a prop could hang over a
/// neighbour's plot or past the world's edge.
fn check_footprint(ctx: &Ctx, account: u64, cells: &[Cell]) -> Result<(), EntityWhy> {
    for &cell in cells {
        if !ctx.bounds.contains(cell) {
            return Err(EntityWhy::Outside);
        }
        if ctx.role == Role::Builder && !in_own_plot(ctx.plots, account, cell) {
            return Err(EntityWhy::NotYours);
        }
    }
    Ok(())
}

/// A spawn needs room to stand: the cell under the feet solid, and the character's height
/// above the feet clear. Only the centre column is checked.
fn check_standing(ctx: &Ctx, at: [f32; 3]) -> Result<(), EntityWhy> {
    standing_room(ctx.ground, at, ctx.scale)
}

/// Is there room to stand at `at` (see [`check_standing`])? Its own function so a script's move,
/// which has no [`Ctx`], judges the same room.
pub fn standing_room(ground: &dyn Fn(Cell) -> bool, at: [f32; 3], scale: Scale) -> Result<(), EntityWhy> {
    let [x, y, z] = cell_of(at);
    if !ground([x, y - 1, z]) {
        return Err(EntityWhy::Blocked);
    }
    let cells = Player::at(scale).height.ceil() as i32;
    if (0..cells).any(|dy| ground([x, y + dy, z])) {
        return Err(EntityWhy::Blocked);
    }
    Ok(())
}

/// A world's id: 1 to 64 of `a-z`, `0-9`, `-` and `_`. The same rule as bins/vox-host's
/// `valid_id` (vox-core cannot depend on the host, so the two copies must agree).
fn valid_world_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// A `Url` destination the editor may use: `":<port>"` for this host (digits only, no leading
/// zero, 1 to 65535), or `"/w/<id>/ws"` for a world on it. A whole `ws://` or `wss://` address
/// is refused: the client would dial it with a ticket.
fn valid_url(url: &str) -> bool {
    if let Some(port) = url.strip_prefix(':') {
        return (1..=5).contains(&port.len())
            && port.bytes().all(|b| b.is_ascii_digit())
            && !port.starts_with('0')
            && port.parse::<u32>().is_ok_and(|p| (1..=65535).contains(&p));
    }
    if let Some(id) = url.strip_prefix("/w/").and_then(|r| r.strip_suffix("/ws")) {
        return valid_world_id(id);
    }
    false
}

/// A dungeon name: 1 to 64 of `a-z`, `0-9`, `_` and `-`.
fn valid_dungeon(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// May this player place or change this entity? `old` is what is there now (None for a new
/// entity). Checked in order: the values, the rights (a portal's key is the directory's: it is
/// stamped after the directory charges, so a client never sets one and a changed one is
/// refused), the destination, the size, the caps, then the place.
///
/// A prop's owner is the account that placed it: a new prop must name the placer, and an edit
/// keeps the owner it had, so nobody hands a prop over or takes one. Editors place props
/// anywhere in reach; the plot cap then applies to a prop only when it lies in a plot.
///
/// Reach applies to every role ("anywhere in the world, within reach of where you stand"): the
/// caller's `ctx.reach` decides it, and a position it cannot place fails closed.
pub fn check_put(ctx: &Ctx, old: Option<&Component>, new: &Component) -> Result<(), EntityWhy> {
    new.validate()?;
    let Some(account) = ctx.account else {
        return Err(EntityWhy::NotYours);
    };
    // An entity keeps its kind: a settings entity is never made a spawn, nor a portal a spawn
    // (which would drop the portal's key and dodge its charge).
    if old.is_some_and(|o| std::mem::discriminant(o) != std::mem::discriminant(new)) {
        return Err(EntityWhy::NotYours);
    }

    if let Component::Portal(p) = new {
        // The key a portal keeps: an old portal's, or none for a new one.
        let kept = match old {
            Some(Component::Portal(o)) => o.key,
            _ => None,
        };
        if p.key != kept {
            return Err(EntityWhy::NotYours);
        }
        // A keyed portal's name and level come from the directory, which filled them in when
        // it charged the portal; nobody may change them by a Put, whatever their role.
        if let Some(Component::Portal(o)) = old
            && o.key.is_some()
            && (p.name != o.name || p.level != o.level)
        {
            return Err(EntityWhy::NotYours);
        }
    }

    if let Component::Prop(p) = new {
        if !(ctx.known_prop)(&p.prop) {
            return Err(EntityWhy::NoSuchProp);
        }
        let owner_kept = match old {
            Some(Component::Prop(o)) => p.owner == o.owner,
            _ => p.owner == Some(account),
        };
        if !owner_kept {
            return Err(EntityWhy::NotYours);
        }
    }

    if ctx.role == Role::Builder {
        match new {
            Component::Portal(p) => {
                // Basic builders place and move portals in their own plot and nothing else.
                if let Some(old) = old {
                    let Component::Portal(o) = old else {
                        return Err(EntityWhy::NotYours);
                    };
                    // A portal from a level file has no key and is not a player's to move. A
                    // new portal has no key yet (checked above), so only an existing one must
                    // have one.
                    if o.key.is_none() || !in_own_plot(ctx.plots, account, cell_of(o.at)) {
                        return Err(EntityWhy::NotYours);
                    }
                }
                if !in_own_plot(ctx.plots, account, cell_of(p.at)) {
                    return Err(EntityWhy::NotYours);
                }
                match &p.to {
                    Dest::World { world } if valid_world_id(world) => {}
                    // A pair's key names another doorway; only the directory knows which exist,
                    // so it checks the key.
                    Dest::Pair { .. } => {}
                    _ => return Err(EntityWhy::BadDest),
                }
                if !basic_portal_size_ok(p.size, ctx.scale) {
                    return Err(EntityWhy::TooBig);
                }
                if old.is_none() && ctx.plot_portals >= PORTALS_PER_PLOT {
                    return Err(EntityWhy::TooMany);
                }
            }
            Component::Prop(p) => {
                // A channel wires a prop to a switch or a light; a builder may keep the channel
                // a prop has but not choose one.
                let old_channel = match old {
                    Some(Component::Prop(o)) => o.channel,
                    _ => None,
                };
                if p.channel.is_some() && p.channel != old_channel {
                    return Err(EntityWhy::NotYours);
                }
                // A builder places props in their own plot, and moves or changes only the
                // props they placed (the owner was checked above to be unchanged).
                if let Some(Component::Prop(o)) = old
                    && (o.owner != Some(account) || !in_own_plot(ctx.plots, account, prop_cell(o.at)))
                {
                    return Err(EntityWhy::NotYours);
                }
                if !in_own_plot(ctx.plots, account, prop_cell(p.at)) {
                    return Err(EntityWhy::NotYours);
                }
            }
            _ => return Err(EntityWhy::NotYours),
        }
    }

    // The owner rule (scripting.md, decision 8). A trigger names the editor who last chose it, and
    // its rights are that editor's. Pausing (enabled from true to false, nothing else changed) and
    // a Put that changes nothing keep the owner; any other change, re-enabling included, makes
    // the editor making it the owner. A builder never gets here: its `_` arm refused the trigger.
    if let Component::Trigger(t) = new {
        let kept = match old {
            Some(Component::Trigger(o))
                if o == t || (o.enabled && !t.enabled && *t == crate::trigger::Trigger { enabled: false, ..o.clone() }) =>
            {
                o.owner
            }
            _ => Some(account),
        };
        if t.owner != kept {
            return Err(EntityWhy::NotYours);
        }
    }

    if let (Role::Editor, Component::Portal(p)) = (ctx.role, new) {
        match &p.to {
            Dest::Url { url, .. } if !valid_url(url) => return Err(EntityWhy::BadDest),
            Dest::World { world } if !valid_world_id(world) => return Err(EntityWhy::BadDest),
            Dest::Dungeon { name, .. } if !valid_dungeon(name) => return Err(EntityWhy::BadDest),
            _ => {}
        }
    }

    // Settings have no position; everything else is placed, in the cell it stands in.
    let cell = match new {
        Component::Portal(p) => Some(cell_of(p.at)),
        Component::Spawn(s) => Some(cell_of(s.at)),
        Component::Objective(o) => Some(cell_of(o.at)),
        Component::Prop(p) => Some(prop_cell(p.at)),
        Component::Node(n) => Some(n.at),
        Component::BiomePaint(b) => Some(paint_cell(ctx, b)),
        Component::Trigger(t) => match &t.watch {
            crate::trigger::Watch::Box { min, .. } => Some(*min),
            _ => None,
        },
        Component::Agent(crate::agent::Agent { home: at, .. }) | Component::Waypoint(crate::entity::Waypoint { at, .. }) => Some(cell_of(*at)),
        Component::Settings(_) => None,
    };
    if let Some(cell) = cell {
        check_cell(ctx, cell)?;
    }
    if let Component::Prop(p) = new {
        check_footprint(ctx, account, &(ctx.prop_cells)(p))?;
    }

    // A new entity, or one moving into another zone, needs room in the zone it lands in.
    if (old.is_none() || ctx.moves_zone) && ctx.zone_entities >= MAX_ZONE_ENTITIES {
        return Err(EntityWhy::TooMany);
    }

    if let Component::Prop(p) = new {
        let here = prop_cell(p.at);
        // A prop that is new here, or moves into another plot, needs room in that plot.
        let entering = match old {
            Some(Component::Prop(o)) => plot_index(ctx.plots, prop_cell(o.at)) != plot_index(ctx.plots, here),
            _ => true,
        };
        if entering && plot_index(ctx.plots, here).is_some() && ctx.props_in_plot >= PROPS_PER_PLOT {
            return Err(EntityWhy::TooMany);
        }
        // Turning or moving a prop needs its footprint free; a change of text alone does not.
        // a variant may change what the prop covers, so it counts as part of the placement
        let placement_kept = matches!(
            old,
            Some(Component::Prop(o)) if o.prop == p.prop && o.at == p.at && o.yaw == p.yaw && o.variant == p.variant
        );
        if !placement_kept && !(ctx.prop_footprint_free)(p) {
            return Err(EntityWhy::Blocked);
        }
        // and a surface it accepts: floating props are refused (a text or state edit keeps its
        // place, and so keeps whatever it stood on)
        if !placement_kept && !(ctx.prop_supported)(p) {
            return Err(EntityWhy::NoSupport);
        }
    }

    if let Component::Spawn(s) = new {
        check_standing(ctx, s.at)?;
    }
    Ok(())
}

/// May this player remove this entity? Basic builders remove only their own plot's player
/// portals and the props they placed there. Advanced editors remove anything except the
/// world's settings (never removable) and its last spawn point (a world needs one). Reach
/// applies to every removal, as to a Put.
///
/// Refusal choices: removing settings is `NotYours` (it is the world's own, not an entity
/// anyone owns); removing the last spawn is `Blocked`.
pub fn check_remove(ctx: &Ctx, old: &Component) -> Result<(), EntityWhy> {
    let Some(account) = ctx.account else {
        return Err(EntityWhy::NotYours);
    };
    let cell = match (ctx.role, old) {
        (Role::Builder, Component::Portal(p)) => {
            if p.key.is_none() || !in_own_plot(ctx.plots, account, cell_of(p.at)) {
                return Err(EntityWhy::NotYours);
            }
            Some(cell_of(p.at))
        }
        (Role::Builder, Component::Prop(p)) => {
            if p.owner != Some(account) || !in_own_plot(ctx.plots, account, prop_cell(p.at)) {
                return Err(EntityWhy::NotYours);
            }
            Some(prop_cell(p.at))
        }
        (Role::Builder, _) => return Err(EntityWhy::NotYours),
        (Role::Editor, Component::Settings(_)) => return Err(EntityWhy::NotYours),
        (Role::Editor, Component::Spawn(_)) if ctx.spawns <= 1 => return Err(EntityWhy::Blocked),
        (Role::Editor, Component::Portal(p)) => Some(cell_of(p.at)),
        (Role::Editor, Component::Spawn(s)) => Some(cell_of(s.at)),
        (Role::Editor, Component::Objective(o)) => Some(cell_of(o.at)),
        (Role::Editor, Component::Prop(p)) => Some(prop_cell(p.at)),
        (Role::Editor, Component::Node(n)) => Some(n.at),
        (Role::Editor, Component::BiomePaint(b)) => Some(paint_cell(ctx, b)),
        (Role::Editor, Component::Trigger(t)) => match &t.watch {
            crate::trigger::Watch::Box { min, .. } => Some(*min),
            _ => None,
        },
        (Role::Editor, Component::Agent(crate::agent::Agent { home: at, .. }) | Component::Waypoint(crate::entity::Waypoint { at, .. })) => Some(cell_of(*at)),
    };
    if let Some(cell) = cell {
        check_cell(ctx, cell)?;
    }
    Ok(())
}

/// How a box fill writes its cells (docs/design/editor-camera-and-volumes.md, section 3). The
/// server sends one of these with a `Fill`; `fill_cells` gives the cells it touches.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillMode {
    /// every cell becomes the block (block 0 clears the box to air)
    Solid,
    /// the shell becomes the block and the inside becomes air
    Hollow,
    /// the four vertical sides only; the top and bottom are left alone
    Walls,
    /// only cells now holding `from` become the block; `fill_cells` yields the whole box, and
    /// the caller compares each cell with `from`
    Replace { from: u16 },
}

/// Most blocks along one side of a box fill. With [`MAX_FILL_CELLS`] it keeps one message from
/// writing more than a zone's worth of blocks.
pub const MAX_FILL_SIDE: i32 = 64;
/// Most cells one box fill may touch: 64 × 64 × 64 (a box of [`MAX_FILL_SIDE`] on each side).
pub const MAX_FILL_CELLS: u32 = 64 * 64 * 64;

/// Orders two inclusive corners per axis into (min, max). `None` if a side is less than one block
/// or more than [`MAX_FILL_SIDE`]. Sides are worked out in i64, so corners at i32::MIN and
/// i32::MAX refuse cleanly: wasm32 wraps on overflow, and a client can send any numbers.
pub fn fill_box(a: Cell, b: Cell) -> Option<(Cell, Cell)> {
    let ordered: [(i32, i32); 3] = std::array::from_fn(|i| (a[i].min(b[i]), a[i].max(b[i])));
    let fits = ordered.iter().all(|&(lo, hi)| {
        let side = i64::from(hi) - i64::from(lo) + 1;
        (1..=i64::from(MAX_FILL_SIDE)).contains(&side)
    });
    fits.then(|| (ordered.map(|p| p.0), ordered.map(|p| p.1)))
}

/// What a box fill is checked against: the player's role and account, the world's bounds, its
/// plots, and how many palette entries it has. The fill check reads no other state, so the
/// server and the tests run the same rules.
pub struct FillCheck<'a> {
    pub role: Role,
    /// None for a guest, who may fill nothing
    pub account: Option<u64>,
    pub bounds: Bounds,
    pub plots: &'a [PlotArea],
    /// Palette ids 1 to `palette_len` exist; 0 is air
    pub palette_len: usize,
}

/// Checks a box fill and returns its ordered corners and the number of cells the mode touches.
/// Rules in order; the first failure wins (docs/design/editor-camera-and-volumes.md, section 3):
/// the size (`TooBig`), the block ids (`Invalid`), the world's bounds (`Outside`), then rights
/// (`NotYours`). Reach, rate and what the client streams are the server's to check. An editor may
/// fill any box in the world; a builder needs every column of the box to lie in a plot where they
/// build, so a box may span touching plots. Leaving out cells in other people's plots for an
/// editor is the caller's job, not a refusal.
pub fn check_fill(
    c: &FillCheck,
    a: Cell,
    b: Cell,
    block: u16,
    mode: FillMode,
) -> Result<(Cell, Cell, u32), EntityWhy> {
    let (min, max) = fill_box(a, b).ok_or(EntityWhy::TooBig)?;
    let valid_id = |id: u16| id == 0 || usize::from(id) <= c.palette_len;
    if !valid_id(block) {
        return Err(EntityWhy::Invalid);
    }
    if let FillMode::Replace { from } = mode {
        // replacing a block with itself changes nothing, so the request is malformed
        if !valid_id(from) || from == block {
            return Err(EntityWhy::Invalid);
        }
    }
    // corners inside a box-shaped world means the whole box is inside it
    if !c.bounds.contains(min) || !c.bounds.contains(max) {
        return Err(EntityWhy::Outside);
    }
    let Some(account) = c.account else {
        return Err(EntityWhy::NotYours);
    };
    if c.role == Role::Builder {
        for x in min[0]..=max[0] {
            for z in min[2]..=max[2] {
                if !in_own_plot(c.plots, account, [x, min[1], z]) {
                    return Err(EntityWhy::NotYours);
                }
            }
        }
    }
    Ok((min, max, fill_count(min, max, mode)))
}

/// Whether `mode` touches cell `c` of the box, and if so whether the cell gets the block
/// (`Some(true)`) or is cleared to air (`Some(false)`).
fn fill_touch(min: Cell, max: Cell, mode: FillMode, c: Cell) -> Option<bool> {
    let on_shell = (0..3).any(|i| c[i] == min[i] || c[i] == max[i]);
    match mode {
        FillMode::Solid | FillMode::Replace { .. } => Some(true),
        FillMode::Hollow => Some(on_shell),
        FillMode::Walls => {
            let on_side = c[0] == min[0] || c[0] == max[0] || c[2] == min[2] || c[2] == max[2];
            on_side.then_some(true)
        }
    }
}

/// The cells `mode` touches in the box `min..=max`, each with `shell`: true when the cell gets
/// the block, false when Hollow clears it. The order is x outer, then z, then y innermost, so a
/// column's changes reach one chunk at a time. Expects an ordered box (from [`fill_box`]).
pub fn fill_cells(min: Cell, max: Cell, mode: FillMode) -> impl Iterator<Item = (Cell, bool)> {
    (min[0]..=max[0]).flat_map(move |x| {
        (min[2]..=max[2]).flat_map(move |z| {
            (min[1]..=max[1]).filter_map(move |y| {
                let c = [x, y, z];
                fill_touch(min, max, mode, c).map(|shell| (c, shell))
            })
        })
    })
}

/// How many cells `fill_cells(min, max, mode)` yields, worked out from the sides without walking
/// the box (`check_fill` returns it before any cell is touched). Expects an ordered box from
/// [`fill_box`]; larger boxes give a saturated, meaningless count.
pub fn fill_count(min: Cell, max: Cell, mode: FillMode) -> u32 {
    let side = |i: usize| (i64::from(max[i]) - i64::from(min[i]) + 1).max(0);
    let (sx, sy, sz) = (side(0), side(1), side(2));
    // Walls touch the columns on the x and z faces; the columns inside them are left alone
    let inner_x = (sx - 2).max(0);
    let inner_z = (sz - 2).max(0);
    let volume = sx.saturating_mul(sy).saturating_mul(sz);
    let columns = sx.saturating_mul(sz).saturating_sub(inner_x.saturating_mul(inner_z));
    let n = match mode {
        // Hollow touches every cell too: the inside is cleared to air, not skipped
        FillMode::Solid | FillMode::Hollow | FillMode::Replace { .. } => volume,
        FillMode::Walls => sy.saturating_mul(columns),
    };
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The size of a box turned `turn` quarter turns about the vertical axis: x and z swap on an odd
/// turn, y stays.
pub fn turn_size(size: [u8; 3], turn: u8) -> [u8; 3] {
    if turn % 2 == 1 { [size[2], size[1], size[0]] } else { size }
}

/// Where a cell of a clipboard of `size` lands: mirrored along x when `mirror`, then turned
/// `turn` quarter turns clockwise seen from above (north is -z, east +x). The mirror comes first,
/// so a mirror and a turn do not commute. `cell` must lie inside `size`.
/// docs/design/copy-paste.md, section 4.
pub fn turn_cell(size: [u8; 3], cell: [u8; 3], turn: u8, mirror: bool) -> [u8; 3] {
    let [mut x, y, mut z] = cell;
    let mut width = size[0];
    let mut depth = size[2];
    if mirror {
        x = width - 1 - x;
    }
    for _ in 0..turn % 4 {
        // north (z = 0) becomes east (x = the new width - 1)
        (x, z) = (depth - 1 - z, x);
        (width, depth) = (depth, width);
    }
    [x, y, z]
}

/// Where a cell of a clipboard of `size` sits in the clipboard's cell list: x outer, then z, then
/// y innermost, the order [`fill_cells`] walks. `cell` must lie inside `size`.
pub fn clip_index(size: [u8; 3], cell: [u8; 3]) -> usize {
    (usize::from(cell[0]) * usize::from(size[2]) + usize::from(cell[2])) * usize::from(size[1])
        + usize::from(cell[1])
}

/// Checks a copy of the box between two inclusive corners and returns its ordered corners and
/// its cell count. Rules in order: the size (`TooBig`), the world's bounds (`Outside`), then
/// rights (`NotYours`). An editor may copy anywhere. A builder may copy open ground and the plots
/// they build in, but not a column in someone else's plot: blocks are public, but a plot's
/// builders may not want it duplicated (docs/design/copy-paste.md, section 3).
pub fn check_copy(c: &FillCheck, a: Cell, b: Cell) -> Result<(Cell, Cell, u32), EntityWhy> {
    let (min, max) = fill_box(a, b).ok_or(EntityWhy::TooBig)?;
    if !c.bounds.contains(min) || !c.bounds.contains(max) {
        return Err(EntityWhy::Outside);
    }
    let account = c.account.ok_or(EntityWhy::NotYours)?;
    if c.role == Role::Builder {
        for x in min[0]..=max[0] {
            for z in min[2]..=max[2] {
                let column = [x, min[1], z];
                if plot_index(c.plots, column).is_some() && !in_own_plot(c.plots, account, column) {
                    return Err(EntityWhy::NotYours);
                }
            }
        }
    }
    Ok((min, max, fill_count(min, max, FillMode::Solid)))
}

/// Checks a paste of a clipboard of `size`, turned `turn` quarter turns, with its lowest corner
/// at `at`. Returns the box's ordered corners and its cell count. Rules in order: a side of 0 or
/// over [`MAX_FILL_SIDE`] (`TooBig`), a turn over 3 (`Invalid`), the world's bounds (`Outside`),
/// then rights (`NotYours`): a builder needs every column of the box in a plot they build in, so
/// open ground is refused. The server checks the clipboard's ids and counts the cost.
pub fn check_paste(c: &FillCheck, at: Cell, size: [u8; 3], turn: u8) -> Result<(Cell, Cell, u32), EntityWhy> {
    if size.iter().any(|&s| s == 0 || i32::from(s) > MAX_FILL_SIDE) {
        return Err(EntityWhy::TooBig);
    }
    if turn > 3 {
        return Err(EntityWhy::Invalid);
    }
    let turned = turn_size(size, turn);
    // the far corner is worked out in i64, so one past i32::MAX is Outside rather than a wrap
    let far: [i64; 3] = std::array::from_fn(|i| i64::from(at[i]) + i64::from(turned[i]) - 1);
    if far.iter().any(|&f| i32::try_from(f).is_err()) {
        return Err(EntityWhy::Outside);
    }
    let max = far.map(|f| f as i32);
    let min = at;
    if !c.bounds.contains(min) || !c.bounds.contains(max) {
        return Err(EntityWhy::Outside);
    }
    let account = c.account.ok_or(EntityWhy::NotYours)?;
    if c.role == Role::Builder {
        for x in min[0]..=max[0] {
            for z in min[2]..=max[2] {
                if !in_own_plot(c.plots, account, [x, min[1], z]) {
                    return Err(EntityWhy::NotYours);
                }
            }
        }
    }
    Ok((min, max, fill_count(min, max, FillMode::Solid)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{Axis, Objective, PROP_UNITS_PER_BLOCK, Portal, Prop, Settings, Spawn};
    use crate::trigger::Trigger;

    /// The prop every test places: a catalogue name nobody's world refuses by default.
    const HASH: [u8; 16] = [9; 16];

    fn any_prop(_: &[u8; 16]) -> bool {
        true
    }

    fn free_footprint(_: &Prop) -> bool {
        true
    }

    fn supported(_: &Prop) -> bool {
        true
    }

    /// A prop that covers only its pivot's cell.
    fn pivot_only(p: &Prop) -> Vec<Cell> {
        vec![prop_cell(p.at)]
    }

    /// A prop two cells long, along x from its pivot's cell.
    fn two_long(p: &Prop) -> Vec<Cell> {
        let c = prop_cell(p.at);
        vec![c, [c[0] + 1, c[1], c[2]]]
    }

    fn floor(c: Cell) -> bool {
        c[1] < 0
    }

    fn no_ground(_: Cell) -> bool {
        false
    }

    /// A floor at y = -1, and a ceiling at y = 2 above the spawn column.
    fn ceiling(c: Cell) -> bool {
        c[1] < 0 || c[1] == 2
    }

    fn plot(builders: &[u64]) -> PlotArea {
        PlotArea { x0: 0, z0: 0, x1: 10, z1: 10, builders: builders.to_vec() }
    }

    fn ctx<'a>(
        role: Role,
        account: Option<u64>,
        at: Option<[f32; 3]>,
        plots: &'a [PlotArea],
        ground: &'a dyn Fn(Cell) -> bool,
    ) -> Ctx<'a> {
        Ctx {
            role,
            account,
            at,
            // the test's closure lives as long as the test; leaking it is how a helper hands a
            // `&'a` to the Ctx it returns
            reach: &*Box::leak(Box::new(reach_from(at, Scale::Quarter))),
            scale: Scale::Quarter,
            bounds: Bounds::default(),
            plots,
            zone_entities: 0,
            moves_zone: false,
            plot_portals: 0,
            spawns: 2,
            ground,
            props_in_plot: 0,
            prop_footprint_free: &free_footprint,
            prop_cells: &pivot_only,
            known_prop: &any_prop,
            prop_supported: &supported,
        }
    }

    /// The 5 cm position in the middle of `block`, so a prop there is in that block at any block size.
    fn mid(block: i32) -> i32 {
        block * PROP_UNITS_PER_BLOCK + PROP_UNITS_PER_BLOCK / 2
    }

    /// A prop at `at` (5 cm units) owned by `owner`.
    fn prop(at: [i32; 3], owner: Option<u64>) -> Prop {
        Prop { prop: HASH, at, yaw: 0, variant: 0, state: 0, channel: None, text: None, owner }
    }

    fn portal(at: [f32; 3], to: Dest) -> Portal {
        Portal {
            name: "door".into(),
            at,
            axis: Axis::X,
            size: [8.0, 12.0],
            yaw: 0.0,
            level: "yard".into(),
            to,
            key: None,
        }
    }

    fn world_dest() -> Dest {
        Dest::World { world: "yard".into() }
    }

    fn url_dest(url: &str) -> Dest {
        Dest::Url { url: url.into(), arrive: [0.0; 3] }
    }

    #[test]
    fn builder_outside_plot_is_not_yours() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Portal(portal([50.5, 0.0, 5.5], world_dest()));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_in_own_plot_is_ok() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
        assert_eq!(check_put(&c, None, &p), Ok(()));
    }

    #[test]
    fn builder_non_portal_is_not_yours() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let s = Component::Spawn(Spawn { at: [5.5, 0.0, 5.5], yaw: 0.0 });
        assert_eq!(check_put(&c, None, &s), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_url_dest_is_bad_dest() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(":7781")));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest));
    }

    #[test]
    fn builder_portal_in_the_page_range_is_not_too_big() {
        // The page lets a Basic builder pick 8 to 16 blocks wide and 12 to 32 tall (2 to 4 m
        // wide, 3 to 8 m tall). A size the page allows must not be refused here.
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let mut p = portal([5.5, 0.0, 5.5], world_dest());
        p.size = [12.0, 20.0];
        assert_eq!(check_put(&c, None, &Component::Portal(p)), Ok(()));
    }

    #[test]
    fn builder_too_big_is_refused() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let mut p = portal([5.5, 0.0, 5.5], world_dest());
        p.size = [17.0, 12.0];
        assert_eq!(check_put(&c, None, &Component::Portal(p)), Err(EntityWhy::TooBig));
    }

    #[test]
    fn basic_portal_size_takes_the_page_range_and_refuses_the_rest() {
        // 2 to 4 m wide and 3 to 8 m tall at 0.25 m blocks: 8 to 16 and 12 to 32 blocks.
        for ok in [[8.0, 12.0], [16.0, 32.0], [12.0, 20.0]] {
            assert!(basic_portal_size_ok(ok, Scale::Quarter), "{ok:?} should pass");
        }
        for bad in [[7.0, 12.0], [17.0, 12.0], [8.0, 11.0], [8.0, 33.0], [f32::NAN, 12.0], [8.0, f32::INFINITY], [f32::NEG_INFINITY, 12.0]] {
            assert!(!basic_portal_size_ok(bad, Scale::Quarter), "{bad:?} should be refused");
        }
    }

    /// The page cannot import Rust, so it keeps its own copy of the Basic limits. This reads the
    /// page's source and checks its two lines still match the metres above (in blocks).
    #[test]
    fn the_page_basic_portal_limits_match_the_metres() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/site/src/features/editor/state.ts"))
            .unwrap_or_else(|e| panic!("cannot read the page's state.ts: {e}"));
        assert_eq!(ts_pair(&src, "BASIC_WIDTH"), BASIC_PORTAL_WIDTH_M.map(crate::in_blocks), "{DRIFT}");
        assert_eq!(ts_pair(&src, "BASIC_HEIGHT"), BASIC_PORTAL_HEIGHT_M.map(crate::in_blocks), "{DRIFT}");
    }

    const DRIFT: &str = "the page's Basic portal size (apps/site/src/features/editor/state.ts) has drifted from vox-core::edit::BASIC_PORTAL_*_M; change both together (in blocks)";

    /// The two numbers of `export const NAME ... = [a, b];`, tolerant of spacing.
    fn ts_pair(src: &str, name: &str) -> [f32; 2] {
        let decl = format!("export const {name}");
        let at = src.find(&decl).unwrap_or_else(|| panic!("{DRIFT}: {name} is not declared"));
        let (_, after) = src[at..].split_once('=').unwrap_or_else(|| panic!("{DRIFT}: {name} has no value"));
        let value = after.split_once(';').map_or(after, |(v, _)| v).trim();
        let inner = value
            .strip_prefix('[')
            .and_then(|v| v.strip_suffix(']'))
            .unwrap_or_else(|| panic!("{DRIFT}: {name} is not a [a, b] pair"));
        let nums: Vec<f32> = inner
            .split(',')
            .map(|n| n.trim().parse::<f32>().unwrap_or_else(|_| panic!("{DRIFT}: {name} has a number that is not one")))
            .collect();
        <[f32; 2]>::try_from(nums).unwrap_or_else(|_| panic!("{DRIFT}: {name} needs exactly two numbers"))
    }

    #[test]
    fn builder_plot_portal_cap_is_too_many() {
        let plots = [plot(&[7])];
        let mut c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        c.plot_portals = PORTALS_PER_PLOT;
        let p = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooMany));
    }

    #[test]
    fn guest_is_not_yours() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Editor, None, Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(":7781")));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
    }

    #[test]
    fn editor_wss_address_is_bad_dest() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        for url in ["wss://vox.example:443/ws", "ws://vox.example:7781/ws"] {
            let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(url)));
            assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest), "{url}");
        }
    }

    #[test]
    fn editor_port_destination_is_ok() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(":7781")));
        assert_eq!(check_put(&c, None, &p), Ok(()));
    }

    #[test]
    fn editor_world_path_destination_is_ok() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest("/w/yard/ws")));
        assert_eq!(check_put(&c, None, &p), Ok(()));
    }

    #[test]
    fn editor_bad_dungeon_name_is_bad_dest() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let dest = Dest::Dungeon { name: "Crypt!".into(), arrive: [0.0; 3] };
        let p = Component::Portal(portal([5.5, 0.0, 5.5], dest));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest));
    }

    #[test]
    fn position_outside_bounds_is_outside() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([599.0, 0.0, 0.0]), &plots, &floor);
        let p = Component::Portal(portal([600.5, 0.0, 0.5], world_dest()));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Outside));
    }

    #[test]
    fn position_out_of_reach_is_too_far() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([0.0, 0.0, 0.0]), &plots, &floor);
        let p = Component::Portal(portal([100.5, 0.0, 0.5], world_dest()));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooFar));
    }

    #[test]
    fn reach_is_the_callers_to_say() {
        let plots: [PlotArea; 0] = [];
        // a far cell (100 blocks along x from a feet at the origin): the view decides, not the 8 m
        let p = Component::Portal(portal([100.5, 0.0, 0.5], world_dest()));
        let held = |_: Cell| true;
        let not_held = |_: Cell| false;
        let c = Ctx { reach: &held, ..ctx(Role::Editor, Some(1), Some([0.0, 0.0, 0.0]), &plots, &floor) };
        assert_eq!(check_put(&c, None, &p), Ok(()));
        let c = Ctx { reach: &not_held, ..ctx(Role::Editor, Some(1), Some([0.0, 0.0, 0.0]), &plots, &floor) };
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooFar));
    }

    #[test]
    fn zone_cap_refuses_a_new_entity() {
        let plots: [PlotArea; 0] = [];
        let mut c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        c.zone_entities = MAX_ZONE_ENTITIES;
        let p = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooMany));
        // Moving an existing one is not a new entity (it keeps its key).
        let mut old = portal([5.5, 0.0, 5.5], world_dest());
        old.key = Some(3);
        let old = Component::Portal(old);
        let mut moved = portal([5.5, 0.0, 5.5], world_dest());
        moved.key = Some(3);
        assert_eq!(check_put(&c, Some(&old), &Component::Portal(moved)), Ok(()));
    }

    #[test]
    fn spawn_without_floor_is_blocked() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &no_ground);
        let s = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
        assert_eq!(check_put(&c, None, &s), Err(EntityWhy::Blocked));
    }

    #[test]
    fn spawn_on_floor_is_ok() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &floor);
        let s = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
        assert_eq!(check_put(&c, None, &s), Ok(()));
    }

    #[test]
    fn spawn_under_ceiling_is_blocked() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &ceiling);
        let s = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
        assert_eq!(check_put(&c, None, &s), Err(EntityWhy::Blocked));
    }

    fn node_at(at: Cell) -> Component {
        Component::Node(crate::entity::Node {
            kind: "house".into(),
            detail: 0,
            at,
            size: [4, 4, 4],
            parent: None,
            recipe: None,
            seed: 0,
        })
    }

    #[test]
    fn editors_paint_biomes_in_reach_and_builders_dont() {
        // 2 x 2 cells round the origin: its middle is block (0, 0)
        let paint = |at: [i32; 2]| Component::BiomePaint(crate::entity::BiomePaint { at, size: [2, 2], biome: "desert".into() });
        let plots = [plot(&[1])];
        let builder = ctx(Role::Builder, Some(1), Some([0.5, 40.0, 0.5]), &plots, &floor);
        assert_eq!(check_put(&builder, None, &paint([-1, -1])), Err(EntityWhy::NotYours));
        assert_eq!(check_remove(&builder, &paint([-1, -1])), Err(EntityWhy::NotYours));
        // an editor flying 10 m over it reaches it: it's measured on the ground plane at their height
        let editor = ctx(Role::Editor, Some(1), Some([0.5, 40.0, 0.5]), &plots, &floor);
        assert_eq!(check_put(&editor, None, &paint([-1, -1])), Ok(()));
        assert_eq!(check_remove(&editor, &paint([-1, -1])), Ok(()));
        assert_eq!(check_put(&editor, None, &paint([10, 0])), Err(EntityWhy::TooFar));
        assert_eq!(check_put(&editor, None, &paint([40, 0])), Err(EntityWhy::Outside));
    }

    #[test]
    fn builder_node_is_not_yours_and_editor_node_is_placed_in_reach() {
        let plots = [plot(&[1])];
        let builder = ctx(Role::Builder, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        assert_eq!(check_put(&builder, None, &node_at([5, 0, 5])), Err(EntityWhy::NotYours));
        let editor = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        assert_eq!(check_put(&editor, None, &node_at([5, 0, 5])), Ok(()));
        assert_eq!(check_put(&editor, None, &node_at([100, 0, 5])), Err(EntityWhy::TooFar));
    }

    #[test]
    fn editor_may_remove_a_node_in_reach_and_builder_may_not() {
        let plots = [plot(&[1])];
        let builder = ctx(Role::Builder, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        assert_eq!(check_remove(&builder, &node_at([5, 0, 5])), Err(EntityWhy::NotYours));
        let editor = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        assert_eq!(check_remove(&editor, &node_at([5, 0, 5])), Ok(()));
    }

    #[test]
    fn objective_outside_bounds_is_outside() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([511.0, 0.0, 0.0]), &plots, &floor);
        let o = Component::Objective(Objective { name: "altar".into(), at: [-600.5, 0.0, 0.5], radius: 3.0 });
        assert_eq!(check_put(&c, None, &o), Err(EntityWhy::Outside));
    }

    #[test]
    fn settings_need_no_position() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), None, &plots, &floor);
        let s = Component::Settings(Settings { json: "{}".into() });
        assert_eq!(check_put(&c, None, &s), Ok(()));
    }

    #[test]
    fn builder_cannot_remove_settings() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let s = Component::Settings(Settings { json: "{}".into() });
        assert_eq!(check_remove(&c, &s), Err(EntityWhy::NotYours));
    }

    #[test]
    fn editor_cannot_remove_settings() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let s = Component::Settings(Settings { json: "{}".into() });
        assert_eq!(check_remove(&c, &s), Err(EntityWhy::NotYours));
    }

    #[test]
    fn editor_cannot_remove_last_spawn() {
        let plots: [PlotArea; 0] = [];
        let mut c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &floor);
        c.spawns = 1;
        let s = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
        assert_eq!(check_remove(&c, &s), Err(EntityWhy::Blocked));
        c.spawns = 2;
        assert_eq!(check_remove(&c, &s), Ok(()));
    }

    #[test]
    fn builder_cannot_remove_another_builders_portal() {
        let plots = [plot(&[8])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let mut p = portal([5.5, 0.0, 5.5], world_dest());
        p.key = Some(3);
        assert_eq!(check_remove(&c, &Component::Portal(p)), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_can_remove_own_keyed_portal() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let mut p = portal([5.5, 0.0, 5.5], world_dest());
        p.key = Some(3);
        assert_eq!(check_remove(&c, &Component::Portal(p)), Ok(()));
    }

    fn keyed(at: [f32; 3], to: Dest, key: i64) -> Portal {
        let mut p = portal(at, to);
        p.key = Some(key);
        p
    }

    #[test]
    fn builder_changing_a_portal_key_is_not_yours() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 4));
        assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_clearing_a_portal_key_is_not_yours() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        let new = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
        assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_renaming_a_keyed_portal_is_not_yours() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        let mut p = keyed([5.5, 0.0, 5.5], world_dest(), 3);
        p.name = "renamed".into();
        assert_eq!(check_put(&c, Some(&old), &Component::Portal(p)), Err(EntityWhy::NotYours));
    }

    #[test]
    fn editor_relevelling_a_keyed_portal_is_not_yours() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        let mut p = keyed([5.5, 0.0, 5.5], world_dest(), 3);
        p.level = "orbit".into();
        assert_eq!(check_put(&c, Some(&old), &Component::Portal(p)), Err(EntityWhy::NotYours));
    }

    #[test]
    fn editor_renaming_an_unkeyed_portal_is_ok() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Portal(portal([5.5, 0.0, 5.5], world_dest()));
        let mut p = portal([5.5, 0.0, 5.5], world_dest());
        p.name = "renamed".into();
        assert_eq!(check_put(&c, Some(&old), &Component::Portal(p)), Ok(()));
    }

    #[test]
    fn builder_new_portal_with_a_key_is_not_yours() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        assert_eq!(check_put(&c, None, &new), Err(EntityWhy::NotYours));
    }

    #[test]
    fn editor_new_portal_with_a_key_is_not_yours() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        assert_eq!(check_put(&c, None, &new), Err(EntityWhy::NotYours));
    }

    #[test]
    fn editor_changing_a_keyed_portal_key_is_not_yours() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 4));
        assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_cannot_move_a_portal_from_a_foreign_plot_into_its_own() {
        let plots = [
            plot(&[7]),
            PlotArea { x0: 20, z0: 0, x1: 30, z1: 10, builders: vec![8] },
        ];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Portal(keyed([25.5, 0.0, 5.5], world_dest(), 3));
        let new = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_world_dest_with_a_bad_id_is_bad_dest() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        for id in ["Yard", "a:b", "", "a/b"] {
            let p = Component::Portal(portal([5.5, 0.0, 5.5], Dest::World { world: id.into() }));
            assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest), "{id}");
        }
    }

    #[test]
    fn url_destinations_follow_the_host_id_rule() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let ok = [":7781", ":1", ":65535", "/w/yard/ws", "/w/atlas-ea-1-2/ws"];
        let bad = [
            ":0",
            ":65536",
            ":+80",
            ":-1",
            ": 80",
            ":00080",
            ":\u{0661}\u{0662}",
            "/w//ws",
            "/w/a/ws/x",
            "/w/../ws",
            "/w/a:b/ws",
            "/w/A/ws",
            "/w/a~b/ws",
            "ws://x/ws",
            "wss://x/ws",
        ];
        for url in ok {
            let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(url)));
            assert_eq!(check_put(&c, None, &p), Ok(()), "{url}");
        }
        for url in bad {
            let p = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(url)));
            assert_eq!(check_put(&c, None, &p), Err(EntityWhy::BadDest), "{url}");
        }
    }

    #[test]
    fn nan_position_is_invalid() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Portal(portal([f32::NAN, 0.0, 5.5], world_dest()));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Invalid));
    }

    #[test]
    fn settings_cannot_become_a_spawn() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([0.5, 0.0, 0.5]), &plots, &floor);
        let old = Component::Settings(Settings { json: "{}".into() });
        let new = Component::Spawn(Spawn { at: [0.5, 0.0, 0.5], yaw: 0.0 });
        assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
    }

    #[test]
    fn last_spawn_cannot_become_a_portal() {
        let plots: [PlotArea; 0] = [];
        let mut c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        c.spawns = 1;
        let old = Component::Spawn(Spawn { at: [5.5, 0.0, 5.5], yaw: 0.0 });
        let new = Component::Portal(portal([5.5, 0.0, 5.5], url_dest(":7781")));
        assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
    }

    #[test]
    fn keyed_portal_cannot_become_a_spawn() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        let new = Component::Spawn(Spawn { at: [5.5, 0.0, 5.5], yaw: 0.0 });
        assert_eq!(check_put(&c, Some(&old), &new), Err(EntityWhy::NotYours));
    }

    #[test]
    fn moving_into_a_full_zone_is_too_many() {
        let plots: [PlotArea; 0] = [];
        let mut c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        c.zone_entities = MAX_ZONE_ENTITIES;
        let old = Component::Portal(keyed([5.5, 0.0, 5.5], world_dest(), 3));
        let moved = Component::Portal(keyed([6.5, 0.0, 5.5], world_dest(), 3));
        c.moves_zone = true;
        assert_eq!(check_put(&c, Some(&old), &moved), Err(EntityWhy::TooMany));
        // within its own zone, a full zone is no obstacle (the entity is already counted there)
        c.moves_zone = false;
        assert_eq!(check_put(&c, Some(&old), &moved), Ok(()));
    }

    // Props: a builder's plot is x and z in 0..10 (blocks), and the reach point is (5, 0, 5).
    // A prop at 5 cm units [mid(5), 0, mid(5)] is in block [5, 0, 5].

    #[test]
    fn unknown_prop_is_no_such_prop() {
        let plots: [PlotArea; 0] = [];
        let unknown = |_: &[u8; 16]| false;
        let c = Ctx { known_prop: &unknown, ..ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
        let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NoSuchProp));
    }

    #[test]
    fn builder_places_own_prop_in_own_plot() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
        assert_eq!(check_put(&c, None, &p), Ok(()));
    }

    #[test]
    fn new_prop_owned_by_someone_else_is_not_yours() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(8)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
        let unowned = Component::Prop(prop([mid(5), 0, mid(5)], None));
        assert_eq!(check_put(&c, None, &unowned), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_prop_outside_own_plot_is_not_yours() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Prop(prop([555, 0, 55], Some(7)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_cannot_move_someone_elses_prop() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(8)));
        let moved = Component::Prop(Prop { yaw: 1, ..prop([mid(5), 0, mid(5)], Some(8)) });
        assert_eq!(check_put(&c, Some(&old), &moved), Err(EntityWhy::NotYours));
        // a level file's prop (no owner) is not a builder's to move either
        let level = Component::Prop(prop([mid(5), 0, mid(5)], None));
        assert_eq!(check_put(&c, Some(&level), &moved), Err(EntityWhy::NotYours));
    }

    #[test]
    fn builder_moves_own_prop_within_plot() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
        let moved = Component::Prop(prop([mid(6), 0, mid(5)], Some(7)));
        assert_eq!(check_put(&c, Some(&old), &moved), Ok(()));
    }

    #[test]
    fn prop_owner_cannot_be_handed_over() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
        let handed = Component::Prop(prop([mid(5), 0, mid(5)], Some(2)));
        assert_eq!(check_put(&c, Some(&old), &handed), Err(EntityWhy::NotYours));
    }

    #[test]
    fn editor_places_prop_in_reach_outside_plots() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
        assert_eq!(check_put(&c, None, &p), Ok(()));
        let far = Component::Prop(prop([1000, 0, 55], Some(1)));
        assert_eq!(check_put(&c, None, &far), Err(EntityWhy::TooFar));
    }

    #[test]
    fn sixty_fifth_prop_in_a_plot_is_too_many() {
        let plots = [plot(&[7])];
        let mut c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
        c.props_in_plot = PROPS_PER_PLOT - 1;
        assert_eq!(check_put(&c, None, &p), Ok(()));
        c.props_in_plot = PROPS_PER_PLOT;
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooMany));
    }

    #[test]
    fn moving_a_prop_within_its_plot_is_not_counted_again() {
        let plots = [plot(&[7])];
        let mut c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        c.props_in_plot = PROPS_PER_PLOT;
        let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
        let moved = Component::Prop(prop([mid(6), 0, mid(5)], Some(7)));
        assert_eq!(check_put(&c, Some(&old), &moved), Ok(()));
    }

    #[test]
    fn prop_on_a_taken_footprint_is_blocked() {
        let plots: [PlotArea; 0] = [];
        let taken = |_: &Prop| false;
        let c = Ctx { prop_footprint_free: &taken, ..ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
        let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Blocked));
    }

    #[test]
    fn changing_only_a_prop_text_skips_the_footprint_check() {
        let plots: [PlotArea; 0] = [];
        let taken = |_: &Prop| false;
        let c = Ctx { prop_footprint_free: &taken, ..ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
        let old = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
        let mut text = prop([mid(5), 0, mid(5)], Some(1));
        text.text = Some("open".into());
        assert_eq!(check_put(&c, Some(&old), &Component::Prop(text)), Ok(()));
        // turning it is a placement change, so the footprint is checked again
        let turned = Component::Prop(Prop { yaw: 3, ..prop([mid(5), 0, mid(5)], Some(1)) });
        assert_eq!(check_put(&c, Some(&old), &turned), Err(EntityWhy::Blocked));
    }

    #[test]
    fn prop_yaw_24_is_invalid() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let p = Component::Prop(Prop { yaw: 24, ..prop([mid(5), 0, mid(5)], Some(1)) });
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Invalid));
    }

    #[test]
    fn prop_text_over_140_is_too_big_and_control_characters_are_invalid() {
        let plots: [PlotArea; 0] = [];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let long = Component::Prop(Prop { text: Some("a".repeat(141)), ..prop([mid(5), 0, mid(5)], Some(1)) });
        assert_eq!(check_put(&c, None, &long), Err(EntityWhy::TooBig));
        let ctl = Component::Prop(Prop { text: Some("hi\u{7}".into()), ..prop([mid(5), 0, mid(5)], Some(1)) });
        assert_eq!(check_put(&c, None, &ctl), Err(EntityWhy::Invalid));
    }

    #[test]
    fn prop_into_a_full_zone_is_too_many() {
        let plots: [PlotArea; 0] = [];
        let mut c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        c.zone_entities = MAX_ZONE_ENTITIES;
        let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(1)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::TooMany));
    }

    #[test]
    fn remove_prop_by_role() {
        let plots = [plot(&[7])];
        let builder = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let own = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
        assert_eq!(check_remove(&builder, &own), Ok(()));
        let theirs = Component::Prop(prop([mid(5), 0, mid(5)], Some(8)));
        assert_eq!(check_remove(&builder, &theirs), Err(EntityWhy::NotYours));
        let level = Component::Prop(prop([mid(5), 0, mid(5)], None));
        assert_eq!(check_remove(&builder, &level), Err(EntityWhy::NotYours));

        let editor = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        assert_eq!(check_remove(&editor, &theirs), Ok(()));
        assert_eq!(check_remove(&editor, &level), Ok(()));
        let far = Component::Prop(prop([1000, 0, 55], Some(1)));
        assert_eq!(check_remove(&editor, &far), Err(EntityWhy::TooFar));
    }

    #[test]
    fn builder_prop_overhanging_its_plot_is_not_yours() {
        // the pivot is in plot 0..10, the second cell (10, 0, 5) is not
        let plots = [plot(&[7])];
        let c = Ctx { prop_cells: &two_long, ..ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor) };
        let p = Component::Prop(prop([mid(9), 0, mid(5)], Some(7)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NotYours));
        // the same prop from an editor may overhang, as it is in reach
        let e = Ctx { prop_cells: &two_long, ..ctx(Role::Editor, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor) };
        assert_eq!(check_put(&e, None, &p), Ok(()));
    }

    #[test]
    fn prop_overhanging_the_world_is_outside_for_anyone() {
        let plots: [PlotArea; 0] = [];
        let bounds = Bounds { lo: [0, 0, 0], hi: [10, 10, 10] };
        // pivot (9, 0, 5) is inside the world, the second cell (10, 0, 5) is not
        let c = Ctx { bounds, prop_cells: &two_long, ..ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
        let p = Component::Prop(prop([mid(9), 0, mid(5)], Some(1)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::Outside));
        let plots = [plot(&[1])];
        let b = Ctx { bounds, prop_cells: &two_long, ..ctx(Role::Builder, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor) };
        assert_eq!(check_put(&b, None, &p), Err(EntityWhy::Outside));
    }

    #[test]
    fn builder_may_keep_a_prop_channel_but_not_choose_one() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let wired = |ch: Option<u16>| Component::Prop(Prop { channel: ch, ..prop([mid(5), 0, mid(5)], Some(7)) });
        assert_eq!(check_put(&c, None, &wired(Some(3))), Err(EntityWhy::NotYours));
        assert_eq!(check_put(&c, None, &wired(None)), Ok(()));
        // an edit that leaves the channel as it was is fine
        let old = wired(Some(3));
        let turned = Component::Prop(Prop { yaw: 1, channel: Some(3), ..prop([mid(5), 0, mid(5)], Some(7)) });
        assert_eq!(check_put(&c, Some(&old), &turned), Ok(()));
        // changing it is not
        let rewired = Component::Prop(Prop { channel: Some(4), ..prop([mid(5), 0, mid(5)], Some(7)) });
        assert_eq!(check_put(&c, Some(&old), &rewired), Err(EntityWhy::NotYours));
        // an editor may set one
        let e = ctx(Role::Editor, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        assert_eq!(check_put(&e, None, &wired(Some(3))), Ok(()));
    }

    /// Surfaces for a one-cell prop (half a metre square) one metre high, in a world with a floor at y = -1 and a wall of
    /// solid blocks at z = 3 (and water at y = -1 for x >= 20).
    fn stands(on: &[Support], at: [i32; 3], yaw: u8, solid: &dyn Fn(Cell) -> bool) -> bool {
        let water = |c: Cell| c[1] == -1 && c[0] >= 20;
        // a table under the prop's whole half-metre cell: the 2 x 2 blocks of block (7, 7)'s cell
        let table = |c: Cell| c[1] == 0 && (6..8).contains(&c[0]) && (6..8).contains(&c[2]);
        let around = Around { solid, water: &water, table: &table };
        prop_stands(on, at, yaw, &[[0, 0]], 2, &around)
    }

    #[test]
    fn a_floor_prop_needs_a_block_under_it() {
        let blocks = |c: Cell| c[1] == -1;
        assert!(stands(&[Support::Floor], [mid(5), 0, mid(5)], 0, &blocks));
        assert!(!stands(&[Support::Floor], [mid(5), PROP_UNITS_PER_BLOCK, mid(5)], 0, &blocks), "over air");
        // any one surface is enough
        assert!(stands(&[Support::Ceiling, Support::Floor], [mid(5), 0, mid(5)], 0, &blocks));
    }

    #[test]
    fn a_ceiling_prop_needs_a_block_over_its_top() {
        // a metre high is four blocks: on floor cell y = 0 the cell over it is y = 4
        let blocks = |c: Cell| c[1] == 4;
        assert!(stands(&[Support::Ceiling], [mid(5), 0, mid(5)], 0, &blocks));
        assert!(!stands(&[Support::Ceiling], [mid(5), PROP_UNITS_PER_BLOCK, mid(5)], 0, &blocks));
    }

    #[test]
    fn a_wall_prop_needs_a_block_behind_its_pivot_whichever_way_it_faces() {
        // yaw 0: the back is +z; each quarter turn (6 steps) moves it on: +x, then -z, then -x
        let at = [mid(5), 0, mid(5)];
        let back = |yaw: u8| support_cells(Support::Wall, at, yaw, &[[0, 0]], 2);
        assert_eq!(back(0), vec![[5, 0, 6]]);
        assert_eq!(back(6), vec![[6, 0, 5]]);
        assert_eq!(back(12), vec![[5, 0, 4]]);
        assert_eq!(back(18), vec![[4, 0, 5]]);
        let wall = |c: Cell| c == [5, 0, 6];
        assert!(stands(&[Support::Wall], at, 0, &wall));
        assert!(!stands(&[Support::Wall], at, 12, &wall), "turned to the other side");
    }

    #[test]
    fn a_water_prop_needs_water_and_a_table_prop_a_table() {
        let none = |_: Cell| false;
        assert!(stands(&[Support::Water], [mid(20), 0, mid(5)], 0, &none));
        assert!(!stands(&[Support::Water], [mid(5), 0, mid(5)], 0, &none), "no water there");
        assert!(stands(&[Support::Table], [mid(7), PROP_UNITS_PER_BLOCK, mid(7)], 0, &none));
        assert!(!stands(&[Support::Table], [mid(7), 0, mid(7)], 0, &none), "not on the table's cell");
    }

    #[test]
    fn a_placement_with_nothing_to_stand_on_is_refused_but_a_text_edit_is_not() {
        let plots = [];
        let nothing = |_: &Prop| false;
        let c = Ctx { prop_supported: &nothing, ..ctx(Role::Editor, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor) };
        let p = Component::Prop(prop([mid(5), 0, mid(5)], Some(7)));
        assert_eq!(check_put(&c, None, &p), Err(EntityWhy::NoSupport));
        // the same prop with new text keeps its place, and what it stood on
        let words = Component::Prop(Prop { text: Some("hi".into()), ..prop([mid(5), 0, mid(5)], Some(7)) });
        assert_eq!(check_put(&c, Some(&p), &words), Ok(()));
        // a move needs a surface again
        let moved = Component::Prop(prop([mid(6), 0, mid(5)], Some(7)));
        assert_eq!(check_put(&c, Some(&p), &moved), Err(EntityWhy::NoSupport));
    }

    #[test]
    fn prop_cell_is_the_block_for_a_negative_position() {
        assert_eq!(prop_cell([-1, -PROP_UNITS_PER_BLOCK, -PROP_UNITS_PER_BLOCK - 1]), [-1, -1, -2]);
    }

    fn fill_ctx(role: Role, account: Option<u64>, plots: &[PlotArea]) -> FillCheck<'_> {
        FillCheck { role, account, bounds: Bounds::default(), plots, palette_len: 5 }
    }

    #[test]
    fn fill_box_orders_corners_and_refuses_bad_sides() {
        assert_eq!(fill_box([3, 0, 3], [1, 0, 1]), Some(([1, 0, 1], [3, 0, 3])));
        assert_eq!(fill_box([0, 0, 0], [63, 0, 63]), Some(([0, 0, 0], [63, 0, 63])));
        assert_eq!(fill_box([0, 0, 0], [64, 0, 0]), None, "a side of 65");
        assert_eq!(fill_box([i32::MIN, 0, 0], [i32::MAX, 0, 0]), None);
        assert_eq!(fill_box([i32::MAX, 0, 0], [i32::MIN, 0, 0]), None);
    }

    #[test]
    fn fill_too_big_is_refused_first() {
        let plots: [PlotArea; 0] = [];
        let guest = fill_ctx(Role::Editor, None, &plots);
        // a bad block and a guest do not matter once the size is wrong
        assert_eq!(check_fill(&guest, [0, 0, 0], [64, 0, 0], 99, FillMode::Solid), Err(EntityWhy::TooBig));
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(check_fill(&c, [i32::MIN; 3], [i32::MAX; 3], 1, FillMode::Solid), Err(EntityWhy::TooBig));
        assert_eq!(check_fill(&c, [0, 0, 0], [63, 0, 63], 1, FillMode::Solid).map(|r| r.2), Ok(64 * 64));
    }

    #[test]
    fn fill_block_ids_are_checked() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(check_fill(&c, [0, 0, 0], [1, 0, 0], 6, FillMode::Solid), Err(EntityWhy::Invalid));
        assert_eq!(check_fill(&c, [0, 0, 0], [1, 0, 0], 5, FillMode::Solid).map(|r| r.2), Ok(2));
        assert_eq!(check_fill(&c, [0, 0, 0], [1, 0, 0], 0, FillMode::Solid).map(|r| r.2), Ok(2), "air clears");
        let replace = |from: u16, block: u16| check_fill(&c, [0, 0, 0], [1, 0, 0], block, FillMode::Replace { from });
        assert_eq!(replace(6, 1), Err(EntityWhy::Invalid), "from not in the palette");
        assert_eq!(replace(2, 6), Err(EntityWhy::Invalid), "block not in the palette");
        assert_eq!(replace(3, 3), Err(EntityWhy::Invalid), "replacing a block with itself");
        assert_eq!(replace(2, 1).map(|r| r.2), Ok(2));
    }

    #[test]
    fn fill_outside_the_world_is_refused() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(check_fill(&c, [511, 0, 0], [512, 0, 0], 1, FillMode::Solid), Err(EntityWhy::Outside));
        assert_eq!(check_fill(&c, [511, 0, 0], [511, 0, 0], 1, FillMode::Solid).map(|r| r.2), Ok(1));
        // bounds come before rights: a guest outside the world is Outside
        let guest = fill_ctx(Role::Editor, None, &plots);
        assert_eq!(check_fill(&guest, [511, 0, 0], [512, 0, 0], 1, FillMode::Solid), Err(EntityWhy::Outside));
    }

    #[test]
    fn fill_guest_is_not_yours() {
        let plots = [plot(&[7])];
        let guest = fill_ctx(Role::Builder, None, &plots);
        assert_eq!(check_fill(&guest, [0, 0, 0], [1, 0, 1], 1, FillMode::Solid), Err(EntityWhy::NotYours));
        let editor = fill_ctx(Role::Editor, None, &plots);
        assert_eq!(check_fill(&editor, [0, 0, 0], [1, 0, 1], 1, FillMode::Solid), Err(EntityWhy::NotYours));
    }

    #[test]
    fn fill_builder_outside_their_plot_is_not_yours() {
        let plots = [plot(&[7])];
        let c = fill_ctx(Role::Builder, Some(7), &plots);
        assert_eq!(check_fill(&c, [0, 0, 0], [1, 0, 1], 1, FillMode::Solid).map(|r| r.2), Ok(4));
        // the plot is 0..10 on x and z: column (10, 10) is out
        assert_eq!(check_fill(&c, [9, 0, 9], [10, 0, 10], 1, FillMode::Solid), Err(EntityWhy::NotYours));
        // a plot where someone else builds
        let other = fill_ctx(Role::Builder, Some(8), &plots);
        assert_eq!(check_fill(&other, [0, 0, 0], [1, 0, 1], 1, FillMode::Solid), Err(EntityWhy::NotYours));
    }

    #[test]
    fn fill_builder_may_span_two_touching_own_plots() {
        let both = [
            PlotArea { x0: 0, z0: 0, x1: 5, z1: 10, builders: vec![7] },
            PlotArea { x0: 5, z0: 0, x1: 10, z1: 10, builders: vec![7] },
        ];
        let c = fill_ctx(Role::Builder, Some(7), &both);
        assert_eq!(check_fill(&c, [3, 0, 2], [7, 2, 4], 1, FillMode::Solid), Ok(([3, 0, 2], [7, 2, 4], 45)));
        // the second plot is someone else's: the box is then not all theirs
        let first_only = [
            PlotArea { x0: 0, z0: 0, x1: 5, z1: 10, builders: vec![7] },
            PlotArea { x0: 5, z0: 0, x1: 10, z1: 10, builders: vec![8] },
        ];
        let c = fill_ctx(Role::Builder, Some(7), &first_only);
        assert_eq!(check_fill(&c, [3, 0, 2], [7, 2, 4], 1, FillMode::Solid), Err(EntityWhy::NotYours));
    }

    #[test]
    fn fill_editor_may_fill_anywhere_in_the_world() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        let far = check_fill(&c, [-500, -60, -500], [-437, -60, -437], 1, FillMode::Solid);
        assert_eq!(far.map(|r| r.2), Ok(64 * 64));
    }

    #[test]
    fn fill_reversed_corners_are_ordered() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(check_fill(&c, [3, 0, 3], [1, 0, 1], 1, FillMode::Solid), Ok(([1, 0, 1], [3, 0, 3], 9)));
    }

    #[test]
    fn fill_cells_run_x_then_z_then_y() {
        let cells: Vec<Cell> = fill_cells([0, 0, 0], [1, 1, 1], FillMode::Solid).map(|(c, _)| c).collect();
        assert_eq!(
            cells,
            vec![
                [0, 0, 0], [0, 1, 0], [0, 0, 1], [0, 1, 1],
                [1, 0, 0], [1, 1, 0], [1, 0, 1], [1, 1, 1],
            ]
        );
    }

    #[test]
    fn fill_hollow_clears_only_the_inside() {
        let cells: Vec<(Cell, bool)> = fill_cells([0, 0, 0], [2, 2, 2], FillMode::Hollow).collect();
        assert_eq!(cells.len(), 27);
        let air: Vec<Cell> = cells.iter().filter(|(_, shell)| !shell).map(|(c, _)| *c).collect();
        assert_eq!(air, vec![[1, 1, 1]]);
    }

    #[test]
    fn fill_walls_leave_the_middle_column_and_the_top_and_bottom_alone() {
        let cells: Vec<(Cell, bool)> = fill_cells([0, 0, 0], [2, 2, 2], FillMode::Walls).collect();
        assert_eq!(cells.len(), 24);
        assert!(cells.iter().all(|(_, shell)| *shell));
        assert!(cells.iter().all(|(c, _)| !(c[0] == 1 && c[2] == 1)));
    }

    #[test]
    fn fill_count_matches_fill_cells_for_every_mode() {
        let modes = [FillMode::Solid, FillMode::Hollow, FillMode::Walls, FillMode::Replace { from: 2 }];
        // 1 x 1 x 1, 3 x 3 x 3, and 2 x 5 x 4 (x, y, z sides)
        let boxes = [([0, 0, 0], [0, 0, 0]), ([0, 0, 0], [2, 2, 2]), ([-1, 4, 7], [0, 8, 10])];
        for (a, b) in boxes {
            let (min, max) = fill_box(a, b).unwrap();
            for mode in modes {
                assert_eq!(
                    fill_count(min, max, mode) as usize,
                    fill_cells(min, max, mode).count(),
                    "{mode:?} over {a:?}..{b:?}"
                );
            }
        }
        assert_eq!(fill_count([0, 0, 0], [63, 63, 63], FillMode::Solid), MAX_FILL_CELLS);
    }

    /// A trigger on the box at (5, 0, 5), the cell every trigger test's editor reaches.
    fn trig(owner: Option<u64>, enabled: bool) -> Trigger {
        use crate::trigger::{On, Watch};
        Trigger {
            name: "altar".into(),
            watch: Watch::Box { min: [5, 0, 5], max: [5, 0, 5] },
            on: vec![On::Enter],
            script: [7; 16],
            func: "on_enter".into(),
            params: "{}".into(),
            owner,
            enabled,
            off: None,
        }
    }

    #[test]
    fn trigger_builder_is_refused() {
        let plots = [plot(&[7])];
        let c = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let t = Component::Trigger(trig(Some(7), true));
        assert_eq!(check_put(&c, None, &t), Err(EntityWhy::NotYours));
        assert_eq!(check_remove(&c, &t), Err(EntityWhy::NotYours));
    }

    #[test]
    fn trigger_editor_put_is_ok() {
        let plots = [plot(&[])];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let t = Component::Trigger(trig(Some(1), true));
        assert_eq!(check_put(&c, None, &t), Ok(()));
        assert_eq!(check_remove(&c, &t), Ok(()));
        // a new trigger must name the placer: nobody else, and not nobody
        let other = Component::Trigger(trig(Some(2), true));
        assert_eq!(check_put(&c, None, &other), Err(EntityWhy::NotYours));
        let nobody = Component::Trigger(trig(None, true));
        assert_eq!(check_put(&c, None, &nobody), Err(EntityWhy::NotYours));
    }

    #[test]
    fn trigger_edit_of_a_level_trigger_re_owns_it() {
        let plots = [plot(&[])];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Trigger(trig(None, true));
        let mut edited = trig(Some(1), true);
        edited.params = r#"{"bell":true}"#.into();
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(edited.clone())), Ok(()));
        // keeping the level's owner (None) after a change is refused
        let kept_none = Trigger { owner: None, ..edited.clone() };
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(kept_none)), Err(EntityWhy::NotYours));
        // so is naming another editor
        let theirs = Trigger { owner: Some(2), ..edited };
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(theirs)), Err(EntityWhy::NotYours));
    }

    #[test]
    fn trigger_edit_by_another_editor_re_owns_it() {
        let plots = [plot(&[])];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Trigger(trig(Some(2), true));
        let mut edited = trig(Some(1), true);
        edited.func = "on_leave".into();
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(edited)), Ok(()));
    }

    #[test]
    fn trigger_re_enable_re_owns_it() {
        let plots = [plot(&[])];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Trigger(trig(Some(2), false));
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(Some(1), true))), Ok(()));
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(Some(2), true))), Err(EntityWhy::NotYours));
    }

    #[test]
    fn trigger_pause_keeps_the_owner() {
        let plots = [plot(&[])];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        // another editor's trigger: pausing it keeps its owner, so the pauser does not take it over
        let old = Component::Trigger(trig(Some(2), true));
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(Some(2), false))), Ok(()));
        // a pause that drops the owner is a change other than pausing, and names no editor
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(None, false))), Err(EntityWhy::NotYours));
        // a pause that names the pauser changes the owner, so it is an edit that re-owns it
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(Some(1), false))), Ok(()));
        // a level trigger stays unowned when paused
        let level = Component::Trigger(trig(None, true));
        assert_eq!(check_put(&c, Some(&level), &Component::Trigger(trig(None, false))), Ok(()));
        // pausing and changing anything else at once is an edit, so it re-owns
        let mut paused_and_edited = trig(Some(1), false);
        paused_and_edited.func = "on_leave".into();
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(paused_and_edited)), Ok(()));
        let mut paused_and_edited_kept = trig(Some(2), false);
        paused_and_edited_kept.func = "on_leave".into();
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(paused_and_edited_kept)), Err(EntityWhy::NotYours));
    }

    #[test]
    fn agent_is_placed_by_an_editor_and_not_a_builder() {
        use crate::agent::Agent;
        let plots = [plot(&[7])];
        let a = Component::Agent(Agent { def: "guard".into(), home: [5.0, 0.0, 5.0], leash_m: 8.0, params: "{}".into() });
        let builder = ctx(Role::Builder, Some(7), Some([5.0, 0.0, 5.0]), &plots, &floor);
        assert_eq!(check_put(&builder, None, &a), Err(EntityWhy::NotYours));
        assert_eq!(check_remove(&builder, &a), Err(EntityWhy::NotYours));
        let editor = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        assert_eq!(check_put(&editor, None, &a), Ok(()));
        assert_eq!(check_remove(&editor, &a), Ok(()));
    }

    #[test]
    fn trigger_put_that_changes_nothing_keeps_the_owner() {
        let plots = [plot(&[])];
        let c = ctx(Role::Editor, Some(1), Some([5.0, 0.0, 5.0]), &plots, &floor);
        let old = Component::Trigger(trig(Some(2), true));
        assert_eq!(check_put(&c, Some(&old), &old), Ok(()));
        // dropping the owner in a Put that changes nothing else is refused
        assert_eq!(check_put(&c, Some(&old), &Component::Trigger(trig(None, true))), Err(EntityWhy::NotYours));
    }

    /// The mirror of a cell along x, for a box of `size`: the reference the mirror-first rule is
    /// tested against.
    fn flip_x(size: [u8; 3], cell: [u8; 3]) -> [u8; 3] {
        [size[0] - 1 - cell[0], cell[1], cell[2]]
    }

    /// Every cell of a box of `size`, in clipboard order.
    fn cells_of(size: [u8; 3]) -> Vec<[u8; 3]> {
        let mut out = Vec::new();
        for x in 0..size[0] {
            for z in 0..size[2] {
                for y in 0..size[1] {
                    out.push([x, y, z]);
                }
            }
        }
        out
    }

    #[test]
    fn copy_editor_may_copy_anywhere() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        let far = check_copy(&c, [-500, -60, -500], [-437, -60, -437]);
        assert_eq!(far, Ok(([-500, -60, -500], [-437, -60, -437], 64 * 64)));
        // a box over someone else's plot too
        let plots = [plot(&[7])];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(check_copy(&c, [0, 0, 0], [1, 0, 1]).map(|r| r.2), Ok(4));
    }

    #[test]
    fn copy_guest_is_not_yours() {
        let plots = [plot(&[])];
        let guest = fill_ctx(Role::Editor, None, &plots);
        assert_eq!(check_copy(&guest, [20, 0, 20], [21, 0, 21]), Err(EntityWhy::NotYours));
        let guest = fill_ctx(Role::Builder, None, &plots);
        assert_eq!(check_copy(&guest, [0, 0, 0], [1, 0, 1]), Err(EntityWhy::NotYours));
    }

    #[test]
    fn copy_builder_reads_open_ground_and_own_plot() {
        let plots = [plot(&[7])];
        let c = fill_ctx(Role::Builder, Some(7), &plots);
        assert_eq!(check_copy(&c, [0, 0, 0], [1, 0, 1]).map(|r| r.2), Ok(4), "own plot");
        assert_eq!(check_copy(&c, [20, 0, 20], [21, 0, 21]).map(|r| r.2), Ok(4), "open ground");
        // columns 8 and 9 are in the plot, 10 and 11 are open ground
        assert_eq!(check_copy(&c, [8, 0, 0], [11, 0, 1]).map(|r| r.2), Ok(8), "own plot and open ground");
    }

    #[test]
    fn copy_builder_over_a_foreign_plot_is_not_yours() {
        let plots = [plot(&[8])];
        let c = fill_ctx(Role::Builder, Some(7), &plots);
        assert_eq!(check_copy(&c, [0, 0, 0], [1, 0, 1]), Err(EntityWhy::NotYours));
        // half in the foreign plot, half on open ground: still refused
        assert_eq!(check_copy(&c, [9, 0, 0], [10, 0, 0]), Err(EntityWhy::NotYours));
    }

    #[test]
    fn copy_side_of_65_is_too_big() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(check_copy(&c, [0, 0, 0], [64, 0, 0]), Err(EntityWhy::TooBig));
        assert_eq!(check_copy(&c, [i32::MIN; 3], [i32::MAX; 3]), Err(EntityWhy::TooBig));
    }

    #[test]
    fn copy_outside_the_world_is_refused_before_rights() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(check_copy(&c, [511, 0, 0], [512, 0, 0]), Err(EntityWhy::Outside));
        assert_eq!(check_copy(&c, [i32::MAX, 0, 0], [i32::MAX, 0, 0]), Err(EntityWhy::Outside));
        let guest = fill_ctx(Role::Editor, None, &plots);
        assert_eq!(check_copy(&guest, [511, 0, 0], [512, 0, 0]), Err(EntityWhy::Outside));
    }

    #[test]
    fn paste_editor_may_paste_anywhere() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(
            check_paste(&c, [-500, -60, -500], [64, 64, 64], 0),
            Ok(([-500, -60, -500], [-437, 3, -437], 64 * 64 * 64)),
        );
    }

    #[test]
    fn paste_turned_size_decides_the_box() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        // 20 long along x, turned, runs along z
        assert_eq!(check_paste(&c, [500, 0, 0], [20, 1, 1], 1), Ok(([500, 0, 0], [500, 0, 19], 20)));
        // the same box unturned runs past the world's edge at 511
        assert_eq!(check_paste(&c, [500, 0, 0], [20, 1, 1], 0), Err(EntityWhy::Outside));
        assert_eq!(check_paste(&c, [0, 0, 500], [1, 1, 20], 0), Err(EntityWhy::Outside));
    }

    #[test]
    fn paste_builder_over_own_plots_only() {
        let plots = [plot(&[7])];
        let c = fill_ctx(Role::Builder, Some(7), &plots);
        assert_eq!(check_paste(&c, [0, 0, 0], [2, 1, 2], 0).map(|r| r.2), Ok(4), "own plot");
        assert_eq!(check_paste(&c, [0, 0, 0], [2, 1, 2], 1).map(|r| r.2), Ok(4), "own plot, turned");
        // open ground is refused for a paste (copy would allow it)
        assert_eq!(check_paste(&c, [20, 0, 20], [2, 1, 2], 0), Err(EntityWhy::NotYours));
        // the plot is 0..10 on x and z: the box's last column is out
        assert_eq!(check_paste(&c, [9, 0, 9], [2, 1, 2], 0), Err(EntityWhy::NotYours));
        // someone else's plot
        let other = [plot(&[8])];
        let c = fill_ctx(Role::Builder, Some(7), &other);
        assert_eq!(check_paste(&c, [0, 0, 0], [2, 1, 2], 0), Err(EntityWhy::NotYours));
    }

    #[test]
    fn paste_guest_is_not_yours() {
        let plots = [plot(&[7])];
        let guest = fill_ctx(Role::Editor, None, &plots);
        assert_eq!(check_paste(&guest, [0, 0, 0], [1, 1, 1], 0), Err(EntityWhy::NotYours));
    }

    #[test]
    fn paste_bad_size_and_turn_are_refused() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(check_paste(&c, [0, 0, 0], [65, 1, 1], 0), Err(EntityWhy::TooBig));
        assert_eq!(check_paste(&c, [0, 0, 0], [1, 0, 1], 0), Err(EntityWhy::TooBig), "a side of 0");
        assert_eq!(check_paste(&c, [0, 0, 0], [1, 1, 1], 4), Err(EntityWhy::Invalid));
        // size is checked before the turn, the turn before the world
        assert_eq!(check_paste(&c, [i32::MAX, 0, 0], [65, 1, 1], 4), Err(EntityWhy::TooBig));
    }

    #[test]
    fn paste_extreme_coordinates_do_not_overflow() {
        let plots: [PlotArea; 0] = [];
        let c = fill_ctx(Role::Editor, Some(1), &plots);
        assert_eq!(check_paste(&c, [i32::MAX, 0, 0], [2, 1, 1], 0), Err(EntityWhy::Outside));
        assert_eq!(check_paste(&c, [i32::MAX - 1, 0, 0], [1, 1, 1], 0), Err(EntityWhy::Outside));
        assert_eq!(check_paste(&c, [i32::MIN, 0, 0], [1, 1, 1], 0), Err(EntityWhy::Outside));
        assert_eq!(check_paste(&c, [i32::MIN; 3], [64, 64, 64], 3), Err(EntityWhy::Outside));
    }

    #[test]
    fn paste_turn_cell_maps_each_turn_and_mirror_to_its_own_box() {
        let size = [2u8, 3, 4];
        for turn in 0..4u8 {
            for mirror in [false, true] {
                let turned = turn_size(size, turn);
                let mut got: Vec<[u8; 3]> = cells_of(size).into_iter().map(|c| turn_cell(size, c, turn, mirror)).collect();
                // every cell lands in the turned box, and no two land on the same cell
                assert!(got.iter().all(|c| (0..3).all(|i| c[i] < turned[i])), "turn {turn} mirror {mirror}");
                got.sort_unstable();
                got.dedup();
                assert_eq!(got.len(), 24, "turn {turn} mirror {mirror}");
            }
        }
    }

    #[test]
    fn paste_turn_cell_known_cells() {
        let size = [2u8, 3, 4];
        // north (z = 0) becomes east (x = the new width - 1)
        assert_eq!(turn_cell(size, [0, 0, 0], 1, false), [3, 0, 0]);
        assert_eq!(turn_cell(size, [1, 0, 0], 1, false), [3, 0, 1]);
        assert_eq!(turn_cell(size, [0, 2, 3], 1, false), [0, 2, 0]);
        assert_eq!(turn_cell(size, [0, 0, 0], 2, false), [1, 0, 3]);
        assert_eq!(turn_cell(size, [0, 0, 0], 3, false), [0, 0, 1]);
        // a mirror is along x, first
        assert_eq!(turn_cell(size, [0, 0, 0], 0, true), [1, 0, 0]);
        assert_eq!(turn_cell(size, [0, 1, 2], 0, true), [1, 1, 2]);
    }

    #[test]
    fn paste_four_turns_and_two_mirrors_are_the_identity() {
        let size = [2u8, 3, 4];
        for c in cells_of(size) {
            let (mut cell, mut s) = (c, size);
            for _ in 0..4 {
                cell = turn_cell(s, cell, 1, false);
                s = turn_size(s, 1);
            }
            assert_eq!(cell, c);
            assert_eq!(turn_cell(size, turn_cell(size, c, 0, true), 0, true), c);
            assert_eq!(turn_cell(size, c, 4, false), c);
        }
    }

    #[test]
    fn paste_mirror_is_applied_before_the_turn() {
        let size = [2u8, 3, 4];
        for c in cells_of(size) {
            for t in 0..4u8 {
                // the other order: turn by the opposite amount, then mirror in the turned box
                let other = flip_x(turn_size(size, t), turn_cell(size, c, (4 - t) % 4, false));
                assert_eq!(turn_cell(size, c, t, true), other, "cell {c:?} turn {t}");
            }
        }
    }

    #[test]
    fn paste_clip_index_follows_fill_cells_order() {
        let size = [2u8, 3, 4];
        let (min, max) = ([0, 0, 0], [1, 2, 3]);
        let mut seen = 0usize;
        for (i, (cell, _)) in fill_cells(min, max, FillMode::Solid).enumerate() {
            assert_eq!(clip_index(size, cell.map(|v| v as u8)), i);
            seen += 1;
        }
        assert_eq!(seen, 24);
        let mut all: Vec<usize> = cells_of(size).into_iter().map(|c| clip_index(size, c)).collect();
        all.sort_unstable();
        assert_eq!(all, (0..24).collect::<Vec<usize>>());
    }
}
