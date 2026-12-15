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

mod hand;
pub mod shapes;
pub use hand::{HAND_FILL_REACH, drag_box, hand_fill, owns_box, stamp_in_reach};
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
    /// The player's feet, for the hand rule ([`hand_fill`]); None where it does not apply
    pub feet: Option<[f32; 3]>,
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
    // outside their plots a builder may fill only by hand: a solid row or plane in reach
    let by_hand = || mode == FillMode::Solid && c.feet.is_some_and(|f| hand_fill(f, min, max));
    if c.role == Role::Builder && !owns_box(c.plots, account, min, max) && !by_hand() {
        return Err(EntityWhy::NotYours);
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
    // outside their plots a builder may paste only a blueprint stamped by hand, in reach (`c.feet`)
    let by_hand = || c.feet.is_some_and(|f| hand::stamp_in_reach(f, min, max));
    if c.role == Role::Builder && !owns_box(c.plots, account, min, max) && !by_hand() {
        return Err(EntityWhy::NotYours);
    }
    Ok((min, max, fill_count(min, max, FillMode::Solid)))
}

#[cfg(test)]
mod tests;
