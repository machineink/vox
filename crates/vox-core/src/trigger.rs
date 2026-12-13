//! Triggers: the entities that say when a script runs (docs/design/scripting.md, Data model).
//! A trigger names a script by its hash, a global function in it, what makes it run (a box a
//! player steps into, a prop they use, a channel, a timer) and the JSON parameters it is given.
//! This module holds the values and checks them. Whether an editor may place one is a rule for
//! the edit that places it (`edit.rs`); running the script is the server's job.
//!
//! As with the other entities, the variant order of [`Watch`] and [`On`] is part of the format:
//! add new ones at the end.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::edit::{FillMode, PlotArea, fill_box, fill_cells, standing_room};
use crate::entity::{EntityId, EntityWhy, MAX_NAME, MAX_PROP_CODE, MAX_PROP_TEXT, strip_control, text};
use crate::world::{Bounds, Cell};

/// Most characters in a script's function name (its first character plus 31 more).
pub const MAX_FUNC: usize = 32;
/// Most bytes of a trigger's parameters (JSON text).
pub const MAX_PARAMS: usize = 4096;
/// Deepest a trigger's parameters may nest, counting the outer object as 1: a Lua table of
/// tables, not a document.
pub const MAX_PARAMS_DEPTH: usize = 8;
/// Most characters in the reason a trigger was switched off.
pub const MAX_OFF: usize = 160;
/// How far from the origin a box's corner may be, in blocks (1,048,576 either way). A proposal
/// (scripting.md); unlike `entity::MAX_PAINT_CELL`, this is measured in blocks, not cells.
pub const MAX_TRIGGER_COORD: i32 = 1 << 20;
/// Most cells along one side of a box watch.
pub const MAX_BOX_SIDE: i32 = 64;
/// Longest a timer watch waits, in seconds.
pub const MAX_EVERY_S: u16 = 3600;

/// A script trigger (docs/design/scripting.md). Placed like a doorway; its position is the
/// `min` corner of a box, and it has no position otherwise.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Trigger {
    /// shown in the editor and the log: at most [`MAX_NAME`] characters, no control characters
    pub name: String,
    pub watch: Watch,
    /// which events it wants: a non-empty, duplicate-free subset of what `watch` allows
    pub on: Vec<On>,
    /// the script: the first 16 bytes of the BLAKE3 of its source
    pub script: [u8; 16],
    /// a global function of that script: `[A-Za-z_][A-Za-z0-9_]{0,31}`
    pub func: String,
    /// a JSON object as text, at most [`MAX_PARAMS`] bytes (postcard cannot carry a
    /// `serde_json::Value`, so this is text, as `Settings` is)
    pub params: String,
    /// the editor who last changed it (anything but pausing it); `None`: it came from a level
    /// file and nobody has changed it since
    pub owner: Option<u64>,
    /// false: never called. The runtime sets it false on switch-off; an editor sets it to pause
    pub enabled: bool,
    /// why the runtime switched it off, at most [`MAX_OFF`] characters; `None` while enabled
    pub off: Option<String>,
}

impl Trigger {
    pub const VERSION: u16 = 1;

    /// Strips control characters from the text fields (`name`, `func`, `off`), as the other
    /// components' `tidy` does. For authored input only; call [`Trigger::validate`] on anything
    /// from the network.
    pub fn tidy(&mut self) {
        self.name = strip_control(&self.name);
        self.func = strip_control(&self.func);
        if let Some(off) = &mut self.off {
            *off = strip_control(off.as_str());
        }
    }

    /// Checks every value against its cap (see the constants above), the watch's box or timer,
    /// and the events against what the watch allows.
    pub fn validate(&self) -> Result<(), EntityWhy> {
        text(&self.name, MAX_NAME)?;
        if self.func.len() > MAX_FUNC {
            return Err(EntityWhy::TooBig);
        }
        if !is_func(&self.func) {
            return Err(EntityWhy::Invalid);
        }
        check_params(&self.params)?;
        if let Some(off) = &self.off {
            text(off, MAX_OFF)?;
        }
        // a trigger that is switched off is disabled; one that is enabled has no reason to give
        if self.enabled && self.off.is_some() {
            return Err(EntityWhy::Invalid);
        }
        self.watch.validate()?;
        if self.on.is_empty() {
            return Err(EntityWhy::Invalid);
        }
        for (i, on) in self.on.iter().enumerate() {
            if !self.watch.allows(*on) || self.on[..i].contains(on) {
                return Err(EntityWhy::Invalid);
            }
        }
        Ok(())
    }
}

/// What a trigger watches.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Watch {
    /// the cells `min..=max`, each side 1 to [`MAX_BOX_SIDE`] cells (`min <= max` per axis)
    Box { min: [i32; 3], max: [i32; 3] },
    /// one placed prop; it is checked when placed, and if it is later removed the trigger
    /// simply never fires
    Prop { prop: EntityId },
    Channel { channel: u16 },
    /// every `every_s` seconds, 1 to [`MAX_EVERY_S`]
    Timer { every_s: u16 },
}

impl Watch {
    /// Checks the box's corners and sides, or the timer's period.
    fn validate(&self) -> Result<(), EntityWhy> {
        match self {
            Watch::Box { min, max } => {
                // checked before any subtraction, so the sides below cannot overflow
                if min.iter().chain(max.iter()).any(|c| !(-MAX_TRIGGER_COORD..=MAX_TRIGGER_COORD).contains(c)) {
                    return Err(EntityWhy::Invalid);
                }
                for axis in 0..3 {
                    if min[axis] > max[axis] {
                        return Err(EntityWhy::Invalid);
                    }
                    let side = max[axis] - min[axis] + 1;
                    if !(1..=MAX_BOX_SIDE).contains(&side) {
                        return Err(EntityWhy::TooBig);
                    }
                }
                Ok(())
            }
            Watch::Prop { .. } | Watch::Channel { .. } => Ok(()),
            Watch::Timer { every_s } => {
                if (1..=MAX_EVERY_S).contains(every_s) { Ok(()) } else { Err(EntityWhy::Invalid) }
            }
        }
    }

    /// Whether this watch may listen to `on` (the table in scripting.md, Data model).
    pub fn allows(&self, on: On) -> bool {
        match self {
            Watch::Box { .. } => matches!(on, On::Enter | On::Leave),
            Watch::Prop { .. } => matches!(on, On::Use | On::State),
            Watch::Channel { .. } => matches!(on, On::Signal),
            Watch::Timer { .. } => matches!(on, On::Tick),
        }
    }
}

/// The events a trigger may run on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// a player's checked position moves into the box
    Enter,
    /// a player's checked position moves out of the box, or the player leaves the world
    Leave,
    /// a player uses the prop (`ToServer::Use`)
    Use,
    /// the prop's state changed, for any cause
    State,
    /// `vox.channel.send` on the watch's channel
    Signal,
    /// a script tick, every `every_s` seconds
    Tick,
}

/// Whether `s` is a Luau identifier of the kind a trigger may call: `[A-Za-z_][A-Za-z0-9_]*`,
/// at most [`MAX_FUNC`] characters (checked by the caller, which reports the length first).
fn is_func(s: &str) -> bool {
    let mut b = s.bytes();
    matches!(b.next(), Some(c) if c.is_ascii_alphabetic() || c == b'_') && b.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// How deeply a JSON value nests: a scalar is 0, an array or object is one more than its
/// deepest child. Parsing already refuses nesting past serde_json's own limit, so this
/// recursion is bounded.
fn depth(v: &serde_json::Value) -> usize {
    match v {
        serde_json::Value::Array(a) => 1 + a.iter().map(depth).max().unwrap_or(0),
        serde_json::Value::Object(o) => 1 + o.values().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// Checks a trigger's parameters: a JSON object of at most [`MAX_PARAMS`] bytes, nested at most
/// [`MAX_PARAMS_DEPTH`] deep. Unlike a state, they may hold lists and objects (`ctx.params`).
pub fn check_params(params: &str) -> Result<(), EntityWhy> {
    if params.len() > MAX_PARAMS {
        return Err(EntityWhy::TooBig);
    }
    match serde_json::from_str::<serde_json::Value>(params) {
        Ok(v @ serde_json::Value::Object(_)) => {
            if depth(&v) > MAX_PARAMS_DEPTH {
                return Err(EntityWhy::TooBig);
            }
            Ok(())
        }
        _ => Err(EntityWhy::Invalid),
    }
}

/// Most keys a script's `ctx.state` may hold.
pub const MAX_STATE_KEYS: usize = 32;
/// Most bytes of a string in a script's state.
pub const MAX_STATE_STR: usize = 256;
/// Most bytes of a trigger's saved state (JSON text).
pub const MAX_STATE: usize = 4096;

/// Checks a trigger's saved state (scripting.md, the state rule): a JSON object, flat, of at most
/// [`MAX_STATE_KEYS`] keys, each a Luau identifier of at most [`MAX_FUNC`] characters, whose
/// values are finite numbers, booleans or strings of at most [`MAX_STATE_STR`] bytes (no lists,
/// objects or nulls), and at most [`MAX_STATE`] bytes in all. A state that breaks it fails the
/// call that tried to save it.
pub fn check_state_json(json: &str) -> Result<(), EntityWhy> {
    if json.len() > MAX_STATE {
        return Err(EntityWhy::TooBig);
    }
    let serde_json::Value::Object(map) = serde_json::from_str::<serde_json::Value>(json).map_err(|_| EntityWhy::Invalid)? else {
        return Err(EntityWhy::Invalid);
    };
    if map.len() > MAX_STATE_KEYS {
        return Err(EntityWhy::TooBig);
    }
    for (key, value) in &map {
        if key.len() > MAX_FUNC {
            return Err(EntityWhy::TooBig);
        }
        if !is_func(key) {
            return Err(EntityWhy::Invalid);
        }
        match value {
            serde_json::Value::Bool(_) => {}
            serde_json::Value::Number(n) if n.as_f64().is_some_and(f64::is_finite) => {}
            serde_json::Value::String(s) if s.len() <= MAX_STATE_STR => {}
            serde_json::Value::String(_) => return Err(EntityWhy::TooBig),
            _ => return Err(EntityWhy::Invalid),
        }
    }
    Ok(())
}

/// Whose rights judge a script's actions (scripting.md, Authority).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Authority {
    /// a trigger from the world's own level file, unchanged since (no owner): an editor's rights,
    /// never revoked
    World,
    /// a trigger an editor placed: that account's editor rights
    Account(u64),
    /// a pack's trigger: the restricted rights
    Pack { pack: String },
}

/// One action a script asks for: the action rows of the Host API (scripting.md). A call's actions
/// are judged before any is applied. `vox.after` and `vox.log` are not here: they are not judged
/// against the world.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// `vox.blocks.set`
    SetBlock { cell: Cell, name: String },
    /// `vox.blocks.fill`: every cell of `min..=max`
    Fill { min: Cell, max: Cell, name: String },
    /// `vox.props.set_state`; `state` as the script gave it, so it is checked here
    SetPropState { prop: EntityId, state: i64 },
    /// `vox.channel.send`; `state` as the script gave it, so it is checked here
    ChannelSend { channel: u16, state: i64 },
    /// `vox.notice`; with no `player` it goes to the players inside a box trigger
    Notice { text: String, player: Option<u32> },
    /// `vox.players.move`: where the player's feet should be
    Move { player: u32, at: [f32; 3] },
    /// `vox.players.send_through`
    Through { player: u32, portal: String },
    /// `vox.objective.complete`; `None` is the objective's own name
    ObjectiveComplete { name: Option<String> },
    /// `vox.objective.reset`
    ObjectiveReset,
    /// `vox.players.damage`: hurts a player by `half_hearts`, [`crate::health::SCRIPT_MIN`] to
    /// [`crate::health::SCRIPT_MAX`]
    Damage { player: u32, half_hearts: u8 },
    /// `vox.players.heal`: gives a player back `half_hearts`, judged as `Damage`
    Heal { player: u32, half_hearts: u8 },
}

/// A prop as the judge sees it: where it stands, and whether its hash is defined by the Pack
/// authority's pack alone (always false for other authorities; see scripting.md, Prop identity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropSpot {
    pub at: [f32; 3],
    pub only_pack: bool,
}

/// What judging an action reads. The caller gathers it from the world; nothing here does I/O or
/// reads a clock, so the judge stays pure and wasm-safe (as `edit::Ctx` does).
#[derive(Clone, Copy)]
pub struct ActionCtx<'a> {
    /// the blocks a world may use: lo inclusive, hi exclusive
    pub bounds: Bounds,
    /// the plots: an Account may not edit a cell in someone else's plot
    pub plots: &'a [PlotArea],
    /// whether a block name is in the world's palette and defined by its packs
    pub block_defined: &'a dyn Fn(&str) -> bool,
    /// whether a cell is solid (see `edit::standing_room`)
    pub ground: &'a dyn Fn(Cell) -> bool,
    /// the name of the block at a cell inside the bounds; the caller answers from the world. A
    /// block edit that asks for the block already there is no change, so it is not refused.
    pub block_at: &'a dyn Fn(Cell) -> String,
    /// whether a block name is solid: a move's standing room reads the ground through it, so a
    /// block set earlier in the same call counts
    pub solid: &'a dyn Fn(&str) -> bool,
    /// a prop by id, or `None` if there is no such prop
    pub prop: &'a dyn Fn(EntityId) -> Option<PropSpot>,
    /// the trigger's own bound prop's position: a Pack's 16 m rule is measured from it. `None`
    /// for a trigger that is not bound to a prop
    pub anchor: Option<[f32; 3]>,
    /// a player's feet by id, or `None` if no such player is in the world
    pub player: &'a dyn Fn(u32) -> Option<[f32; 3]>,
    /// whether a portal of that name exists and leads somewhere
    pub portal: &'a dyn Fn(&str) -> bool,
    /// whether the trigger is a box trigger (its notices with no player go to the players inside)
    pub box_trigger: bool,
    /// whether the rate limits have room for this action now (the caller's buckets). Asked only
    /// of an action that would change a cell or send a notice; a fill's action carries its whole
    /// box, so the caller counts the cells it would change itself.
    pub rate_ok: &'a dyn Fn(&Action) -> bool,
    /// the world's block size: the metre limits below are held in its blocks
    pub scale: crate::Scale,
}

/// Why an action was refused. A refused action fails the whole call, which then applies nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    /// this authority may not do this kind of action at all (a Pack edits no blocks and moves
    /// no one)
    NotAllowed,
    /// a cell or point outside the world's bounds
    Outside,
    /// a point that is not finite
    NotFinite,
    /// a block name the world does not define
    Undefined,
    /// a cell in someone else's plot
    NotYours,
    /// no prop with that id, or one this authority may not change
    NoProp,
    /// a state outside 0 to [`crate::entity::MAX_PROP_CODE`]
    BadState,
    /// too far: a Pack's 16 m from its prop, or a move past [`MAX_MOVE`]
    TooFar,
    /// no standing room at the point
    Blocked,
    /// a damage or heal amount outside [`crate::health::SCRIPT_MIN`] to [`crate::health::SCRIPT_MAX`]
    Amount,
    /// no portal of that name, or one that leads nowhere
    NoPortal,
    /// notice text empty or past [`crate::entity::MAX_PROP_TEXT`] characters
    Text,
    /// no such player, or a notice with no player from a trigger that is not a box
    NoPlayer,
    /// an objective name past [`MAX_NAME`] characters
    Name,
    /// the rate limit (notices, block cells) has no room now
    Rate,
    /// more than one call may hold: a fill past [`MAX_FILL_CALL`] cells, or more than
    /// [`MAX_PER_CALL`] notices, moves, throughs, damages or heals of one kind in one call
    TooBig,
}

impl std::fmt::Display for Denied {
    /// A short reason for the log and for `trigger_state.last_error`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let why = match self {
            Denied::NotAllowed => "not allowed for this trigger",
            Denied::Outside => "outside the world",
            Denied::NotFinite => "not a finite position",
            Denied::Undefined => "unknown block",
            Denied::NotYours => "in someone else's plot",
            Denied::NoProp => "no such prop",
            Denied::BadState => "state out of range",
            Denied::TooFar => "too far",
            Denied::Blocked => "no room to stand",
            Denied::Amount => "amount out of range",
            Denied::NoPortal => "no such portal",
            Denied::Text => "bad text length",
            Denied::NoPlayer => "no such player",
            Denied::Name => "name too long",
            Denied::Rate => "rate limit",
            Denied::TooBig => "too big for one call",
        };
        f.write_str(why)
    }
}

/// How far a script may move a player from where the player is: 128 m.
pub const MAX_MOVE_M: f32 = 128.0;
/// How far a pack's trigger reaches from its bound prop: 16 m.
pub const PACK_REACH_M: f32 = 16.0;
/// [`MAX_MOVE_M`] in blocks at [`crate::Scale::Quarter`], for tests and tools.
pub const MAX_MOVE: f32 = crate::in_blocks(MAX_MOVE_M);
/// [`PACK_REACH_M`] in blocks at [`crate::Scale::Quarter`], for tests and tools.
pub const PACK_REACH: f32 = crate::in_blocks(PACK_REACH_M);
/// Most cells one `vox.blocks.fill` may touch (scripting.md: "at most 512 cells a call").
pub const MAX_FILL_CALL: i64 = 512;
/// Most notices, moves or throughs one call may make (scripting.md: "4 a call").
pub const MAX_PER_CALL: usize = 4;

/// Judges one action under an authority (scripting.md, Authority and the Host API). Nothing is
/// applied. The build switch is not in [`ActionCtx`], so it is never consulted: a world that stops
/// players building still lets its own scripts rebuild it.
pub fn check_action(auth: &Authority, a: &Action, w: &ActionCtx) -> Result<(), Denied> {
    let pack = matches!(auth, Authority::Pack { .. });
    // a plot is someone else's unless the account builds in it; the World has no account, so every
    // plot is someone else's (the same `claimed` rule the server uses for a player's edit)
    let account = match auth {
        Authority::Account(id) => Some(*id),
        Authority::World | Authority::Pack { .. } => None,
    };
    match a {
        Action::SetBlock { cell, name } => {
            if pack {
                return Err(Denied::NotAllowed);
            }
            if judge_cell(account, *cell, name, w)? && !(w.rate_ok)(a) {
                return Err(Denied::Rate);
            }
            Ok(())
        }
        Action::Fill { min, max, name } => {
            if pack {
                return Err(Denied::NotAllowed);
            }
            let (lo, hi) = fill_box(*min, *max).ok_or(Denied::TooBig)?;
            let cells: i64 = (0..3).map(|i| i64::from(hi[i]) - i64::from(lo[i]) + 1).product();
            if cells > MAX_FILL_CALL {
                return Err(Denied::TooBig);
            }
            // a cell that already holds the block is skipped, not refused, so a fill over part
            // of a box that is already built still passes
            let mut changed = false;
            for (cell, _) in fill_cells(lo, hi, FillMode::Solid) {
                changed |= judge_cell(account, cell, name, w)?;
            }
            if changed && !(w.rate_ok)(a) {
                return Err(Denied::Rate);
            }
            Ok(())
        }
        Action::SetPropState { prop, state } => {
            let spot = (w.prop)(*prop).ok_or(Denied::NoProp)?;
            // a pack changes only props whose hash its own pack defines
            if pack && !spot.only_pack {
                return Err(Denied::NoProp);
            }
            check_code(*state)?;
            if pack {
                near_anchor(w, spot.at)?;
            }
            Ok(())
        }
        Action::ChannelSend { state, .. } => {
            if pack {
                return Err(Denied::NotAllowed);
            }
            check_code(*state)
        }
        Action::Notice { text: raw, player } => {
            // control characters are stripped before the length is judged, as the notice is shown
            let body = strip_control(raw);
            if body.is_empty() || body.chars().count() > MAX_PROP_TEXT {
                return Err(Denied::Text);
            }
            match player {
                Some(p) => {
                    let feet = (w.player)(*p).ok_or(Denied::NoPlayer)?;
                    if pack {
                        near_anchor(w, feet)?;
                    }
                }
                // with no player, only a box trigger has a crowd inside it to speak to
                None => {
                    if pack || !w.box_trigger {
                        return Err(Denied::NoPlayer);
                    }
                }
            }
            if !(w.rate_ok)(a) {
                return Err(Denied::Rate);
            }
            Ok(())
        }
        Action::Move { player, at } => {
            if pack {
                return Err(Denied::NotAllowed);
            }
            let feet = (w.player)(*player).ok_or(Denied::NoPlayer)?;
            if !at.iter().all(|v| v.is_finite()) {
                return Err(Denied::NotFinite);
            }
            let cell = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
            if !w.bounds.contains(cell) {
                return Err(Denied::Outside);
            }
            standing_room(w.ground, *at, w.scale).map_err(|_| Denied::Blocked)?;
            if dist2(feet, *at) > w.scale.blocks(MAX_MOVE_M).powi(2) {
                return Err(Denied::TooFar);
            }
            Ok(())
        }
        Action::Through { player, portal } => {
            if pack {
                return Err(Denied::NotAllowed);
            }
            if (w.player)(*player).is_none() {
                return Err(Denied::NoPlayer);
            }
            if !(w.portal)(portal.as_str()) {
                return Err(Denied::NoPortal);
            }
            Ok(())
        }
        Action::ObjectiveComplete { name } => {
            if pack {
                return Err(Denied::NotAllowed);
            }
            if name.as_ref().is_some_and(|n| n.chars().count() > MAX_NAME) {
                return Err(Denied::Name);
            }
            Ok(())
        }
        Action::ObjectiveReset => {
            if pack {
                return Err(Denied::NotAllowed);
            }
            Ok(())
        }
        Action::Damage { player, half_hearts } | Action::Heal { player, half_hearts } => {
            if pack {
                return Err(Denied::NotAllowed);
            }
            if (w.player)(*player).is_none() {
                return Err(Denied::NoPlayer);
            }
            if !(crate::health::SCRIPT_MIN..=crate::health::SCRIPT_MAX).contains(half_hearts) {
                return Err(Denied::Amount);
            }
            Ok(())
        }
    }
}

/// Judges a whole call's actions, in order, as the two-phase rule says (scripting.md, Host API):
/// each is judged against the start state plus the earlier actions of the call, and a refusal
/// anywhere refuses the call, with the index of the first refused action. Nothing is applied here;
/// the caller applies the actions only on `Ok`.
pub fn check_batch(auth: &Authority, actions: &[Action], w: &ActionCtx) -> Result<(), (usize, Denied)> {
    // the block changes the earlier actions would make; later actions see them as applied
    let mut pending: HashMap<Cell, String> = HashMap::new();
    // each kind has its own count: four damages and four heals in one call are both allowed
    let (mut notices, mut moves, mut throughs) = (0usize, 0usize, 0usize);
    let (mut damages, mut heals) = (0usize, 0usize);
    for (i, a) in actions.iter().enumerate() {
        {
            let block_at = |c: Cell| pending.get(&c).cloned().unwrap_or_else(|| (w.block_at)(c));
            let ground = |c: Cell| pending.get(&c).map_or_else(|| (w.ground)(c), |n| (w.solid)(n.as_str()));
            let ctx = ActionCtx { block_at: &block_at, ground: &ground, ..*w };
            check_action(auth, a, &ctx).map_err(|d| (i, d))?;
        }
        let per_call = match a {
            Action::Notice { .. } => Some(&mut notices),
            Action::Move { .. } => Some(&mut moves),
            Action::Through { .. } => Some(&mut throughs),
            Action::Damage { .. } => Some(&mut damages),
            Action::Heal { .. } => Some(&mut heals),
            _ => None,
        };
        if let Some(n) = per_call {
            *n += 1;
            if *n > MAX_PER_CALL {
                return Err((i, Denied::TooBig));
            }
        }
        match a {
            Action::SetBlock { cell, name } => {
                pending.insert(*cell, name.clone());
            }
            Action::Fill { min, max, name } => {
                if let Some((lo, hi)) = fill_box(*min, *max) {
                    for (cell, _) in fill_cells(lo, hi, FillMode::Solid) {
                        pending.insert(cell, name.clone());
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Judges one cell of a block edit: `Ok(false)` when the cell already holds the block (no change,
/// which is no refusal: `World::check`'s `Why::NoChange`), `Ok(true)` when it would change.
fn judge_cell(account: Option<u64>, cell: Cell, name: &str, w: &ActionCtx) -> Result<bool, Denied> {
    if !w.bounds.contains(cell) {
        return Err(Denied::Outside);
    }
    if !(w.block_defined)(name) {
        return Err(Denied::Undefined);
    }
    if (w.block_at)(cell) == name {
        return Ok(false);
    }
    let theirs = w
        .plots
        .iter()
        .any(|p| p.holds(cell[0], cell[2]) && !account.is_some_and(|a| p.builders.contains(&a)));
    if theirs {
        return Err(Denied::NotYours);
    }
    Ok(true)
}

/// A pack's reach: within [`PACK_REACH_M`] of its bound prop. A trigger with no bound prop reaches
/// nothing, so it fails closed.
fn near_anchor(w: &ActionCtx, at: [f32; 3]) -> Result<(), Denied> {
    match w.anchor {
        Some(anchor) if dist2(anchor, at) <= w.scale.blocks(PACK_REACH_M).powi(2) => Ok(()),
        _ => Err(Denied::TooFar),
    }
}

/// Squared distance between two points, in blocks.
fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// A prop state or channel state must be 0 to [`MAX_PROP_CODE`].
fn check_code(state: i64) -> Result<(), Denied> {
    if (0..=i64::from(MAX_PROP_CODE)).contains(&state) { Ok(()) } else { Err(Denied::BadState) }
}

/// Most triggers a level file may declare in `world.triggers` (scripting.md, Level files).
pub const MAX_LEVEL_TRIGGERS: usize = 64;

/// A trigger as a level file declares it. It names its script by file stem; the level's loader
/// turns the stem into the script's hash (`level::entities_with`), since this crate reads no files.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelTrigger {
    pub name: String,
    pub watch: Watch,
    pub on: Vec<On>,
    /// a file stem, `[a-z0-9_]{1,32}`, naming `<level>.scripts/<stem>.luau`
    pub script: String,
    /// the global function of the script to call
    pub func: String,
    /// a JSON object as text (`{}` when the level gives none)
    pub params: String,
}

/// Whether `s` is a script's file stem: `[a-z0-9_]`, 1 to 32 characters.
pub fn is_stem(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// Parses a level's `world.triggers`: a list of at most [`MAX_LEVEL_TRIGGERS`] objects. Each has
/// `name`, `script` (a stem), `fn` and `watch` (one of `{"box": {"from", "to"}}`,
/// `{"channel": n}`, `{"timer": {"every_s": n}}`), and optionally `on` (a list of `enter`,
/// `leave`, `signal`, `tick`; by default the events the watch gives) and `params` (an object).
/// Any other key is an error, so a typo cannot quietly turn a trigger into nothing. The values
/// are checked later, by [`Trigger::validate`], once the script's hash is known.
pub fn parse_level(list: &serde_json::Value) -> Result<Vec<LevelTrigger>, String> {
    let serde_json::Value::Array(items) = list else {
        return Err("world.triggers must be a list".into());
    };
    if items.len() > MAX_LEVEL_TRIGGERS {
        return Err(format!("a level has at most {MAX_LEVEL_TRIGGERS} triggers"));
    }
    items.iter().enumerate().map(|(i, t)| parse_one(t).map_err(|why| format!("trigger {}: {why}", i + 1))).collect()
}

fn parse_one(t: &serde_json::Value) -> Result<LevelTrigger, String> {
    use serde_json::Value;
    let Value::Object(map) = t else {
        return Err("it must be an object".into());
    };
    only_keys(map, &["name", "script", "fn", "watch", "on", "params"], "a trigger")?;
    let name = map.get("name").and_then(Value::as_str).ok_or("it needs a name, as text")?;
    let script = map.get("script").and_then(Value::as_str).ok_or("it needs a script, a file stem")?;
    if !is_stem(script) {
        return Err(format!("script `{script}` is not a file stem ([a-z0-9_], 1 to 32 characters)"));
    }
    let func = map.get("fn").and_then(Value::as_str).ok_or("it needs fn, the script's function, as text")?;
    let watch = parse_watch(map.get("watch").ok_or("it needs a watch")?)?;
    let on = match map.get("on") {
        None => default_on(&watch),
        Some(Value::Array(list)) if list.is_empty() => return Err("on must name at least one event".into()),
        Some(Value::Array(list)) => list.iter().map(parse_on).collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("on must be a list of event names".into()),
    };
    let params = match map.get("params") {
        None => "{}".to_string(),
        Some(v @ Value::Object(_)) => v.to_string(),
        Some(_) => return Err("params must be an object".into()),
    };
    Ok(LevelTrigger { name: name.into(), watch, on, script: script.into(), func: func.into(), params })
}

fn parse_watch(w: &serde_json::Value) -> Result<Watch, String> {
    use serde_json::Value;
    let Value::Object(map) = w else {
        return Err("watch must be an object".into());
    };
    let mut entries = map.iter();
    let (Some((kind, body)), None) = (entries.next(), entries.next()) else {
        return Err("watch needs exactly one of box, channel or timer".into());
    };
    match kind.as_str() {
        "box" => {
            let Value::Object(b) = body else {
                return Err("box must be an object with from and to".into());
            };
            only_keys(b, &["from", "to"], "box")?;
            Ok(Watch::Box { min: cell(b.get("from"), "box from")?, max: cell(b.get("to"), "box to")? })
        }
        "channel" => Ok(Watch::Channel { channel: int(body, "channel")? }),
        "timer" => {
            let Value::Object(t) = body else {
                return Err("timer must be an object with every_s".into());
            };
            only_keys(t, &["every_s"], "timer")?;
            let every = t.get("every_s").ok_or("timer needs every_s")?;
            Ok(Watch::Timer { every_s: int(every, "every_s")? })
        }
        "prop" => Err("a level cannot watch a prop: levels declare no props".into()),
        other => Err(format!("unknown watch `{other}`")),
    }
}

/// The events a watch gives when a level does not name them.
fn default_on(w: &Watch) -> Vec<On> {
    match w {
        Watch::Box { .. } => vec![On::Enter, On::Leave],
        Watch::Channel { .. } => vec![On::Signal],
        Watch::Timer { .. } => vec![On::Tick],
        // a level makes no prop watch (`parse_watch` refuses one)
        Watch::Prop { .. } => Vec::new(),
    }
}

fn parse_on(v: &serde_json::Value) -> Result<On, String> {
    match v.as_str() {
        Some("enter") => Ok(On::Enter),
        Some("leave") => Ok(On::Leave),
        Some("use") => Ok(On::Use),
        Some("state") => Ok(On::State),
        Some("signal") => Ok(On::Signal),
        Some("tick") => Ok(On::Tick),
        _ => Err(format!("unknown event {v}")),
    }
}

/// Refuses any key of `map` not in `allowed`.
fn only_keys(map: &serde_json::Map<String, serde_json::Value>, allowed: &[&str], what: &str) -> Result<(), String> {
    match map.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("unknown key `{k}` in {what}")),
        None => Ok(()),
    }
}

/// A whole number that fits `T`, else an error naming `what`.
fn int<T: TryFrom<i64>>(v: &serde_json::Value, what: &str) -> Result<T, String> {
    v.as_i64().and_then(|n| T::try_from(n).ok()).ok_or_else(|| format!("{what} must be a whole number in range"))
}

/// Three whole numbers, a cell, else an error naming `what`.
fn cell(v: Option<&serde_json::Value>, what: &str) -> Result<[i32; 3], String> {
    let a = v
        .and_then(serde_json::Value::as_array)
        .filter(|a| a.len() == 3)
        .ok_or_else(|| format!("{what} must be three whole numbers"))?;
    Ok([int(&a[0], what)?, int(&a[1], what)?, int(&a[2], what)?])
}

/// Largest `triggers.json` a content pack may carry, in bytes (content-packs.md, l). Checked
/// before the file is parsed, so a huge file costs nothing to refuse.
pub const MAX_PACK_TRIGGERS_FILE: usize = 64 * 1024;

/// Most triggers a content pack's `triggers.json` may declare (content-packs.md, l).
pub const MAX_PACK_TRIGGERS: usize = 64;

/// A content pack's `triggers.json` (content-packs.md, l; scripting.md, "Example content pack").
/// A pack trigger is bound by the world to the props of the pack's own catalogue, so it watches a
/// prop by hash and nothing else: a pack knows no coordinates and no channels.
#[derive(Clone, Debug, PartialEq)]
pub struct PackTriggers {
    pub triggers: Vec<PackTrigger>,
}

/// One trigger of a content pack.
#[derive(Clone, Debug, PartialEq)]
pub struct PackTrigger {
    /// 1 to [`MAX_NAME`] characters, no control characters; unique in the pack, since the
    /// saved state is kept per (pack, name)
    pub name: String,
    /// the 16-byte hash of a prop in the pack's own catalogue (32 hex digits in the file)
    pub prop: [u8; 16],
    /// `Use`, `State` or both: what a prop watch may listen to
    pub on: Vec<On>,
    /// a file stem, `[a-z0-9_]{1,32}`, naming `scripts/<stem>.luau` in the pack
    pub script: String,
    /// the global function of the script to call
    pub func: String,
    /// a JSON object as text, at most [`MAX_PARAMS`] bytes (`{}` when the file gives none)
    pub params: String,
}

impl PackTriggers {
    /// Parses a pack's `triggers.json`: an object whose only key is `triggers`, a list of at most
    /// [`MAX_PACK_TRIGGERS`] triggers, in a file of at most [`MAX_PACK_TRIGGERS_FILE`] bytes.
    /// Each trigger has `name`, `script` (a stem), `fn`, `watch` (exactly `{"prop": hash}`), `on`
    /// (a non-empty, duplicate-free list of `use` and `state`) and optionally `params`. Any other
    /// key is an error. The file is untrusted: it is checked here, before it is used.
    pub fn parse(bytes: &[u8]) -> Result<PackTriggers, String> {
        if bytes.len() > MAX_PACK_TRIGGERS_FILE {
            return Err(format!("triggers.json is larger than {MAX_PACK_TRIGGERS_FILE} bytes"));
        }
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| format!("triggers.json is not JSON: {e}"))?;
        let serde_json::Value::Object(map) = &value else {
            return Err("triggers.json must be an object with a triggers list".into());
        };
        only_keys(map, &["triggers"], "triggers.json")?;
        let Some(serde_json::Value::Array(items)) = map.get("triggers") else {
            return Err("triggers.json needs a triggers list".into());
        };
        if items.len() > MAX_PACK_TRIGGERS {
            return Err(format!("a pack has at most {MAX_PACK_TRIGGERS} triggers"));
        }
        let triggers = items
            .iter()
            .enumerate()
            .map(|(i, t)| parse_pack_one(t).map_err(|why| format!("trigger {}: {why}", i + 1)))
            .collect::<Result<Vec<_>, _>>()?;
        for (i, t) in triggers.iter().enumerate() {
            if triggers[..i].iter().any(|earlier| earlier.name == t.name) {
                return Err(format!("trigger {}: its name is used by an earlier trigger", i + 1));
            }
        }
        Ok(PackTriggers { triggers })
    }
}

fn parse_pack_one(t: &serde_json::Value) -> Result<PackTrigger, String> {
    use serde_json::Value;
    let Value::Object(map) = t else {
        return Err("it must be an object".into());
    };
    only_keys(map, &["name", "script", "fn", "watch", "on", "params"], "a trigger")?;
    let name = map.get("name").and_then(Value::as_str).ok_or("it needs a name, as text")?;
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(format!("name must be 1 to {MAX_NAME} characters, with no control characters"));
    }
    // the name is a part of the saved state's key `p<pack>/<name>/<prop>`, so a '/' could make two
    // triggers' keys the same
    if name.contains('/') {
        return Err("name must not contain '/' (the saved state is keyed by it)".into());
    }
    let script = map.get("script").and_then(Value::as_str).ok_or("it needs a script, a file stem")?;
    if !is_stem(script) {
        return Err("script must be a file stem ([a-z0-9_], 1 to 32 characters)".into());
    }
    let func = map.get("fn").and_then(Value::as_str).ok_or("it needs fn, the script's function, as text")?;
    if func.len() > MAX_FUNC || !is_func(func) {
        return Err(format!("fn must be a Luau name ([A-Za-z_][A-Za-z0-9_]*, at most {MAX_FUNC} characters)"));
    }
    let prop = parse_pack_watch(map.get("watch").ok_or("it needs a watch")?)?;
    let on = match map.get("on") {
        None => return Err("it needs on: [\"use\"], [\"state\"] or both".into()),
        Some(Value::Array(list)) if list.is_empty() => return Err("on must name at least one event".into()),
        Some(Value::Array(list)) => list.iter().map(parse_pack_on).collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("on must be a list of event names".into()),
    };
    if on.iter().enumerate().any(|(i, o)| on[..i].contains(o)) {
        return Err("on names an event twice".into());
    }
    let params = match map.get("params") {
        None => "{}".to_string(),
        Some(v @ Value::Object(_)) => v.to_string(),
        Some(_) => return Err("params must be an object".into()),
    };
    check_params(&params).map_err(|_| {
        format!("params must be a JSON object of at most {MAX_PARAMS} bytes, nested at most {MAX_PARAMS_DEPTH} deep")
    })?;
    Ok(PackTrigger { name: name.into(), prop, on, script: script.into(), func: func.into(), params })
}

/// The watch of a pack trigger: exactly `{"prop": "<32 hex digits>"}`. Nothing else may be
/// watched (content-packs.md, l).
fn parse_pack_watch(w: &serde_json::Value) -> Result<[u8; 16], String> {
    use serde_json::Value;
    let Value::Object(map) = w else {
        return Err("watch must be an object with prop".into());
    };
    only_keys(map, &["prop"], "watch (a pack may only watch a prop)")?;
    let hash = map.get("prop").and_then(Value::as_str).ok_or("watch needs prop, the hash of a prop")?;
    hash16(hash).ok_or_else(|| "watch.prop must be 32 hex digits".into())
}

fn parse_pack_on(v: &serde_json::Value) -> Result<On, String> {
    match v.as_str() {
        Some("use") => Ok(On::Use),
        Some("state") => Ok(On::State),
        _ => Err("on takes use or state for a prop watch".into()),
    }
}

/// Sixteen bytes from exactly 32 hex digits (either case), else `None`. Only ASCII hex is
/// accepted, as `vox_dist` does: `from_str_radix` alone would take a leading `+`.
fn hash16(s: &str) -> Option<[u8; 16]> {
    if s.len() != 32 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::Component;
    use crate::wire::{decode, encode};

    fn level(json: &str) -> Result<Vec<LevelTrigger>, String> {
        parse_level(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn trigger_level_parses_the_design_example() {
        let got = level(
            r#"[{ "name": "altar", "script": "altar", "fn": "on_enter",
                "watch": { "box": { "from": [-6, 0, -22], "to": [6, 6, -10] } },
                "on": ["enter"], "params": { "message": "The altar hums." } }]"#,
        )
        .unwrap();
        assert_eq!(
            got,
            vec![LevelTrigger {
                name: "altar".into(),
                watch: Watch::Box { min: [-6, 0, -22], max: [6, 6, -10] },
                on: vec![On::Enter],
                script: "altar".into(),
                func: "on_enter".into(),
                params: r#"{"message":"The altar hums."}"#.into(),
            }]
        );
        // no list at all is no triggers
        assert_eq!(level("[]").unwrap(), Vec::new());
    }

    #[test]
    fn trigger_level_on_and_params_have_defaults() {
        let box_ = level(r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"box": {"from": [0,0,0], "to": [1,1,1]}}}]"#).unwrap();
        assert_eq!(box_[0].on, vec![On::Enter, On::Leave]);
        assert_eq!(box_[0].params, "{}");
        let channel = level(r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 3}}]"#).unwrap();
        assert_eq!(channel[0].watch, Watch::Channel { channel: 3 });
        assert_eq!(channel[0].on, vec![On::Signal]);
        let timer = level(r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"timer": {"every_s": 5}}}]"#).unwrap();
        assert_eq!(timer[0].watch, Watch::Timer { every_s: 5 });
        assert_eq!(timer[0].on, vec![On::Tick]);
    }

    #[test]
    fn trigger_level_names_a_script_by_stem() {
        assert!(is_stem("altar"));
        assert!(is_stem("a_2"));
        assert!(is_stem(&"a".repeat(32)));
        assert!(!is_stem(""));
        assert!(!is_stem(&"a".repeat(33)));
        assert!(!is_stem("Altar"));
        assert!(!is_stem("altar.luau"));
        assert!(!is_stem("a-b"));
    }

    #[test]
    fn trigger_level_refuses_bad_shapes() {
        let ok = |extra: &str| format!(r#"[{{"name": "a", "script": "a", "fn": "f", "watch": {{"channel": 1}}{extra}}}]"#);
        assert!(level(&ok("")).is_ok());
        let bad = [
            r#"{"name": "a"}"#,                                                       // not a list
            r#"[1]"#,                                                                     // not an object
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "enabled": true}]"#, // unknown key
            r#"[{"script": "a", "fn": "f", "watch": {"channel": 1}}]"#,              // no name
            r#"[{"name": "a", "script": "Altar", "fn": "f", "watch": {"channel": 1}}]"#, // bad stem
            r#"[{"name": "a", "script": "altar.luau", "fn": "f", "watch": {"channel": 1}}]"#,
            r#"[{"name": "a", "script": "a", "watch": {"channel": 1}}]"#,                 // no fn
            r#"[{"name": "a", "script": "a", "fn": "f"}]"#,                              // no watch
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1, "timer": {"every_s": 1}}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"prop": {"id": 1}}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"radius": 3}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": -1}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 70000}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"box": {"from": [0, 0], "to": [1, 1, 1]}}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"box": {"from": [0, 0, 0.5], "to": [1, 1, 1]}}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"box": {"from": [0, 0, 0], "to": [1, 1, 1], "size": 2}}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"timer": {"every_s": 1, "x": 2}}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"timer": 5}}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "on": []}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "on": "signal"}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "on": ["touch"]}]"#,
            r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}, "params": [1]}]"#,
        ];
        for text in bad {
            assert!(level(text).is_err(), "should refuse {text}");
        }
    }

    #[test]
    fn trigger_level_refuses_more_than_64() {
        let one = r#"{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}}"#;
        let many = |n: usize| format!("[{}]", vec![one; n].join(","));
        assert_eq!(level(&many(MAX_LEVEL_TRIGGERS)).unwrap().len(), MAX_LEVEL_TRIGGERS);
        let err = level(&many(MAX_LEVEL_TRIGGERS + 1)).unwrap_err();
        assert!(err.contains("at most 64"), "{err}");
    }

    #[test]
    fn trigger_level_names_the_trigger_in_its_error() {
        let err = level(r#"[{"name": "a", "script": "a", "fn": "f", "watch": {"channel": 1}}, {"name": "b", "script": "Bad", "fn": "f", "watch": {"channel": 1}}]"#).unwrap_err();
        assert!(err.starts_with("trigger 2:"), "{err}");
    }

    fn trigger(watch: Watch, on: Vec<On>) -> Trigger {
        Trigger {
            name: "altar".into(),
            watch,
            on,
            script: [7; 16],
            func: "on_enter".into(),
            params: r#"{"bell":true}"#.into(),
            owner: None,
            enabled: true,
            off: None,
        }
    }

    fn boxed(min: [i32; 3], max: [i32; 3]) -> Trigger {
        trigger(Watch::Box { min, max }, vec![On::Enter])
    }

    #[test]
    fn trigger_postcard_round_trip_of_every_watch() {
        let all = vec![
            Component::Trigger(boxed([-4, 0, 2], [3, 1, 9])),
            Component::Trigger(trigger(Watch::Prop { prop: EntityId(12) }, vec![On::Use, On::State])),
            Component::Trigger(Trigger { owner: Some(7), enabled: false, off: Some("owner is no longer an editor".into()), ..trigger(Watch::Channel { channel: 9 }, vec![On::Signal]) }),
            Component::Trigger(trigger(Watch::Timer { every_s: 60 }, vec![On::Tick])),
        ];
        for c in all {
            let back: Component = decode(&encode(&c)).expect("decodes");
            assert_eq!(back, c);
            assert_eq!(c.validate(), Ok(()));
        }
    }

    #[test]
    fn trigger_first_byte_of_the_component_is_seven() {
        let c = Component::Trigger(boxed([0; 3], [0; 3]));
        assert_eq!(encode(&c)[0], 7);
        assert_eq!(c.name(), "vox::Trigger");
        assert_eq!(c.version(), 1);
    }

    #[test]
    fn trigger_caps_are_checked() {
        assert_eq!(boxed([0; 3], [0; 3]).validate(), Ok(()));
        // name: 32 characters is fine, 33 is too long, a control character is invalid
        assert_eq!(Trigger { name: "a".repeat(MAX_NAME), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
        assert_eq!(Trigger { name: "a".repeat(MAX_NAME + 1), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
        assert_eq!(Trigger { name: "a\u{7}b".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
        // function: a Luau identifier, at most 32 characters
        assert_eq!(Trigger { func: "_on2".into(), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
        assert_eq!(Trigger { func: "2on".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
        assert_eq!(Trigger { func: "".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
        assert_eq!(Trigger { func: "a-b".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
        assert_eq!(Trigger { func: "f".repeat(MAX_FUNC + 1), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
        // parameters: an object, at most 4096 bytes, nested at most 8 deep
        assert_eq!(Trigger { params: "[1]".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
        assert_eq!(Trigger { params: "{".into(), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
        let pad = format!(r#"{{"s":"{}"}}"#, "x".repeat(MAX_PARAMS - 8));
        assert_eq!(pad.len(), MAX_PARAMS);
        assert_eq!(Trigger { params: pad.clone(), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
        assert_eq!(Trigger { params: format!("{pad} "), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
        // n objects, one inside the other
        let deep = |n: usize| format!("{}1{}", r#"{"a":"#.repeat(n), "}".repeat(n));
        assert_eq!(Trigger { params: deep(MAX_PARAMS_DEPTH), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
        assert_eq!(Trigger { params: deep(MAX_PARAMS_DEPTH + 1), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
        // off: at most 160 characters, and never with enabled
        assert_eq!(Trigger { enabled: false, off: Some("o".repeat(MAX_OFF)), ..boxed([0; 3], [0; 3]) }.validate(), Ok(()));
        assert_eq!(Trigger { enabled: false, off: Some("o".repeat(MAX_OFF + 1)), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
        assert_eq!(Trigger { off: Some("gone".into()), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::Invalid));
        // box corners within MAX_TRIGGER_COORD, sides 1 to 64, min <= max
        let edge = MAX_TRIGGER_COORD;
        assert_eq!(boxed([-edge, 0, 0], [-edge + 63, 0, 0]).validate(), Ok(()));
        assert_eq!(boxed([edge, 0, 0], [edge, 0, 0]).validate(), Ok(()));
        assert_eq!(boxed([edge + 1, 0, 0], [edge + 1, 0, 0]).validate(), Err(EntityWhy::Invalid));
        assert_eq!(boxed([i32::MIN, 0, 0], [0, 0, 0]).validate(), Err(EntityWhy::Invalid));
        assert_eq!(boxed([0, 0, 0], [63, 0, 0]).validate(), Ok(()));
        assert_eq!(boxed([0, 0, 0], [64, 0, 0]).validate(), Err(EntityWhy::TooBig));
        assert_eq!(boxed([0, 0, 1], [0, 0, 0]).validate(), Err(EntityWhy::Invalid));
        // timer: 1 to 3600 seconds
        assert_eq!(trigger(Watch::Timer { every_s: 1 }, vec![On::Tick]).validate(), Ok(()));
        assert_eq!(trigger(Watch::Timer { every_s: 3600 }, vec![On::Tick]).validate(), Ok(()));
        assert_eq!(trigger(Watch::Timer { every_s: 0 }, vec![On::Tick]).validate(), Err(EntityWhy::Invalid));
        assert_eq!(trigger(Watch::Timer { every_s: 3601 }, vec![On::Tick]).validate(), Err(EntityWhy::Invalid));
    }

    #[test]
    fn trigger_watch_and_on_matrix() {
        let watches = [Watch::Box { min: [0; 3], max: [0; 3] }, Watch::Prop { prop: EntityId(1) }, Watch::Channel { channel: 2 }, Watch::Timer { every_s: 5 }];
        let ons = [On::Enter, On::Leave, On::Use, On::State, On::Signal, On::Tick];
        for w in &watches {
            for on in ons {
                let ok = trigger(w.clone(), vec![on]).validate().is_ok();
                assert_eq!(ok, w.allows(on), "{w:?} with {on:?}");
            }
            assert_eq!(trigger(w.clone(), vec![]).validate(), Err(EntityWhy::Invalid), "{w:?} with no events");
        }
        // the table: each watch allows exactly its own events
        let allowed = |w: &Watch| ons.iter().filter(|on| w.allows(**on)).count();
        assert_eq!(allowed(&watches[0]), 2);
        assert_eq!(allowed(&watches[1]), 2);
        assert_eq!(allowed(&watches[2]), 1);
        assert_eq!(allowed(&watches[3]), 1);
        // every allowed event at once is fine; a duplicate is not
        let both = trigger(Watch::Prop { prop: EntityId(1) }, vec![On::Use, On::State]);
        assert_eq!(both.validate(), Ok(()));
        let twice = trigger(Watch::Prop { prop: EntityId(1) }, vec![On::Use, On::Use]);
        assert_eq!(twice.validate(), Err(EntityWhy::Invalid));
    }

    #[test]
    fn trigger_tidy_strips_control_characters() {
        let mut t = Trigger { name: "al\ttar".into(), func: "on\u{0}_enter".into(), off: Some("gone\n".into()), enabled: false, ..boxed([0; 3], [0; 3]) };
        t.tidy();
        assert_eq!(t.name, "altar");
        assert_eq!(t.func, "on_enter");
        assert_eq!(t.off.as_deref(), Some("gone"));
        assert_eq!(t.validate(), Ok(()));
    }

    #[test]
    fn trigger_settings_refuses_a_triggers_key() {
        let s = Component::Settings(crate::entity::Settings { json: r#"{"triggers":[]}"#.into() });
        assert_eq!(s.validate(), Err(EntityWhy::Invalid));
    }

    #[test]
    fn trigger_rescale_scales_the_box_and_clamps_it() {
        let c = Component::Trigger(boxed([-3, 0, 5], [10, 0, 5]));
        // corners double, like Node.at
        assert_eq!(crate::rescale::component(&c, 2), Component::Trigger(boxed([-6, 0, 10], [20, 0, 10])));
        // a side that doubles past 64 cells is clamped to 64: 40 cells become 80, so 63 after
        let long = Component::Trigger(boxed([0, 0, 0], [39, 0, 0]));
        let Component::Trigger(t) = crate::rescale::component(&long, 2) else { panic!() };
        assert_eq!(t.watch, Watch::Box { min: [0, 0, 0], max: [63, 0, 0] });
        assert_eq!(t.validate(), Ok(()));
        // corners stop at MAX_TRIGGER_COORD, and the side is still clamped near the cap
        let far = Component::Trigger(boxed([MAX_TRIGGER_COORD / 2 + 1, 0, 0], [MAX_TRIGGER_COORD / 2 + 1, 0, 0]));
        let Component::Trigger(t) = crate::rescale::component(&far, 2) else { panic!() };
        assert_eq!(t.watch, Watch::Box { min: [MAX_TRIGGER_COORD, 0, 0], max: [MAX_TRIGGER_COORD, 0, 0] });
        assert_eq!(t.validate(), Ok(()));
        // the other watches are unchanged
        let timer = Component::Trigger(trigger(Watch::Timer { every_s: 9 }, vec![On::Tick]));
        assert_eq!(crate::rescale::component(&timer, 2), timer);
    }

    #[test]
    fn trigger_state_flat_table_rule() {
        assert_eq!(check_state_json("{}"), Ok(()));
        assert_eq!(check_state_json(r#"{"done":true,"uses":3,"name":"bell","_x9":-1.5}"#), Ok(()));
        // not an object, or a list, object or null inside it
        assert_eq!(check_state_json("[]"), Err(EntityWhy::Invalid));
        assert_eq!(check_state_json("3"), Err(EntityWhy::Invalid));
        assert_eq!(check_state_json("{"), Err(EntityWhy::Invalid));
        assert_eq!(check_state_json(r#"{"a":[1]}"#), Err(EntityWhy::Invalid));
        assert_eq!(check_state_json(r#"{"a":{"b":1}}"#), Err(EntityWhy::Invalid));
        assert_eq!(check_state_json(r#"{"a":null}"#), Err(EntityWhy::Invalid));
        // keys: Luau identifiers, at most 32 characters
        assert_eq!(check_state_json(r#"{"2x":1}"#), Err(EntityWhy::Invalid));
        assert_eq!(check_state_json(r#"{"a-b":1}"#), Err(EntityWhy::Invalid));
        assert_eq!(check_state_json(r#"{"":1}"#), Err(EntityWhy::Invalid));
        let k32 = format!(r#"{{"{}":1}}"#, "k".repeat(MAX_FUNC));
        assert_eq!(check_state_json(&k32), Ok(()));
        let k33 = format!(r#"{{"{}":1}}"#, "k".repeat(MAX_FUNC + 1));
        assert_eq!(check_state_json(&k33), Err(EntityWhy::TooBig));
        // at most 32 keys
        let keys = |n: usize| format!("{{{}}}", (0..n).map(|i| format!("\"k{i}\":{i}")).collect::<Vec<_>>().join(","));
        assert_eq!(check_state_json(&keys(MAX_STATE_KEYS)), Ok(()));
        assert_eq!(check_state_json(&keys(MAX_STATE_KEYS + 1)), Err(EntityWhy::TooBig));
        // strings: at most 256 bytes
        let s = |n: usize| format!(r#"{{"s":"{}"}}"#, "x".repeat(n));
        assert_eq!(check_state_json(&s(MAX_STATE_STR)), Ok(()));
        assert_eq!(check_state_json(&s(MAX_STATE_STR + 1)), Err(EntityWhy::TooBig));
        // 4 KiB in all, with each string under 256 bytes: fifteen full strings and one short one
        let full: Vec<String> = (0..15).map(|i| format!("\"k{i}\":\"{}\"", "x".repeat(MAX_STATE_STR))).collect();
        let head = format!("{{{}", full.join(","));
        let rest = MAX_STATE - head.len() - r#","z":""}"#.len();
        let state = format!(r#"{head},"z":"{}"}}"#, "x".repeat(rest));
        assert_eq!(state.len(), MAX_STATE);
        assert_eq!(check_state_json(&state), Ok(()));
        assert_eq!(check_state_json(&state.replacen("\"z\":\"", "\"z\":\"xx", 1)), Err(EntityWhy::TooBig));
    }

    #[test]
    fn trigger_params_object_depth_and_size() {
        assert_eq!(check_params(r#"{"bell":true,"list":[1,2],"o":{"k":"v"}}"#), Ok(()));
        assert_eq!(check_params("{}"), Ok(()));
        assert_eq!(check_params("[1]"), Err(EntityWhy::Invalid));
        assert_eq!(check_params("\"text\""), Err(EntityWhy::Invalid));
        assert_eq!(check_params("{"), Err(EntityWhy::Invalid));
        // unlike a state, parameters may nest, up to MAX_PARAMS_DEPTH
        let deep = |n: usize| format!("{}1{}", r#"{"a":"#.repeat(n), "}".repeat(n));
        assert_eq!(check_params(&deep(MAX_PARAMS_DEPTH)), Ok(()));
        assert_eq!(check_params(&deep(MAX_PARAMS_DEPTH + 1)), Err(EntityWhy::TooBig));
        let pad = format!(r#"{{"s":"{}"}}"#, "x".repeat(MAX_PARAMS - 8));
        assert_eq!(check_params(&pad), Ok(()));
        assert_eq!(check_params(&format!("{pad} ")), Err(EntityWhy::TooBig));
        // validate uses the same rule
        assert_eq!(Trigger { params: deep(MAX_PARAMS_DEPTH + 1), ..boxed([0; 3], [0; 3]) }.validate(), Err(EntityWhy::TooBig));
    }

    #[test]
    fn trigger_authority_and_denied_are_plain_values() {
        let a = Authority::Pack { pack: "crypt-bell".into() };
        assert_ne!(a, Authority::Account(7));
        assert_ne!(Authority::World, Authority::Account(0));
        let reasons = [
            Denied::NotAllowed, Denied::Outside, Denied::NotFinite, Denied::Undefined, Denied::NotYours,
            Denied::NoProp, Denied::BadState, Denied::TooFar, Denied::Blocked, Denied::NoPortal,
            Denied::Text, Denied::NoPlayer, Denied::Name, Denied::Rate, Denied::TooBig, Denied::Amount,
        ];
        for r in reasons {
            assert!(!r.to_string().is_empty());
        }
        assert_eq!(Denied::Rate.to_string(), "rate limit");
        assert_eq!(Action::ObjectiveReset, Action::ObjectiveReset);
    }

    /// A world for the judge's tests: stone at y 0, air above, all in bounds. One plot (x and z 0
    /// to 15) that account 7 builds in. Prop 1 is the base's; prop 2 is the pack's alone; prop 3 is
    /// the pack's and 98 blocks from prop 2. Player 1 stands at (8, 1, 8) and player 2 at (-400, 1,
    /// 8). The portal "door" leads somewhere. Block names: stone, air, glass; lava is not defined.
    fn judge<R>(anchor: Option<[f32; 3]>, box_trigger: bool, rate: bool, f: impl FnOnce(&ActionCtx) -> R) -> R {
        let plots = [PlotArea { x0: 0, z0: 0, x1: 16, z1: 16, builders: vec![7] }];
        let block_defined = |n: &str| matches!(n, "stone" | "air" | "glass");
        let block_at = |c: Cell| String::from(if c[1] == 0 { "stone" } else { "air" });
        let ground = |c: Cell| c[1] == 0;
        let solid = |n: &str| n == "stone";
        let prop = |id: EntityId| match id.0 {
            1 => Some(PropSpot { at: [2.0, 1.0, 2.0], only_pack: false }),
            2 => Some(PropSpot { at: [2.0, 1.0, 2.0], only_pack: true }),
            3 => Some(PropSpot { at: [100.0, 1.0, 2.0], only_pack: true }),
            _ => None,
        };
        let player = |p: u32| match p {
            1 => Some([8.0, 1.0, 8.0]),
            2 => Some([-400.0, 1.0, 8.0]),
            _ => None,
        };
        let portal = |name: &str| name == "door";
        let rate_ok = |_: &Action| rate;
        let ctx = ActionCtx {
            bounds: Bounds::default(),
            plots: &plots[..],
            block_defined: &block_defined,
            block_at: &block_at,
            ground: &ground,
            solid: &solid,
            prop: &prop,
            anchor,
            player: &player,
            portal: &portal,
            box_trigger,
            scale: crate::Scale::Quarter,
            rate_ok: &rate_ok,
        };
        f(&ctx)
    }

    /// One action under a plain world: a box trigger, rates with room, no bound prop.
    fn check(auth: &Authority, a: &Action) -> Result<(), Denied> {
        judge(None, true, true, |c| check_action(auth, a, c))
    }

    fn check_in(auth: &Authority, a: &Action, anchor: Option<[f32; 3]>, box_trigger: bool, rate: bool) -> Result<(), Denied> {
        judge(anchor, box_trigger, rate, |c| check_action(auth, a, c))
    }

    fn batch(auth: &Authority, actions: &[Action]) -> Result<(), (usize, Denied)> {
        judge(None, true, true, |c| check_batch(auth, actions, c))
    }

    fn set(cell: Cell, name: &str) -> Action {
        Action::SetBlock { cell, name: name.into() }
    }

    fn fill(min: Cell, max: Cell, name: &str) -> Action {
        Action::Fill { min, max, name: name.into() }
    }

    fn notice(text: &str, player: Option<u32>) -> Action {
        Action::Notice { text: text.into(), player }
    }

    fn mv(player: u32, at: [f32; 3]) -> Action {
        Action::Move { player, at }
    }

    #[test]
    fn trigger_check_action_each_row_under_each_authority() {
        // the pack's anchor is the prop at (2, 1, 2); every row is judged with a box trigger
        let anchor = Some([2.0, 1.0, 2.0]);
        let auths = [Authority::World, Authority::Account(7), Authority::Account(8), Authority::Pack { pack: "bell".into() }];
        let rows: Vec<(Action, [Result<(), Denied>; 4])> = vec![
            // blocks: outside every plot, World and both accounts may; a pack may not
            (set([20, 1, 20], "glass"), [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
            (fill([20, 1, 20], [21, 1, 21], "glass"), [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
            // inside plot 7: the World has no account, so every plot is someone else's
            (set([3, 1, 3], "glass"), [Err(Denied::NotYours), Ok(()), Err(Denied::NotYours), Err(Denied::NotAllowed)]),
            // props: the base's prop is not a pack's to change; the pack's own prop is
            (Action::SetPropState { prop: EntityId(1), state: 3 }, [Ok(()), Ok(()), Ok(()), Err(Denied::NoProp)]),
            (Action::SetPropState { prop: EntityId(2), state: 3 }, [Ok(()), Ok(()), Ok(()), Ok(())]),
            (Action::ChannelSend { channel: 4, state: 3 }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
            (notice("hi", Some(1)), [Ok(()), Ok(()), Ok(()), Ok(())]),
            (mv(1, [9.5, 1.0, 9.5]), [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
            (Action::Through { player: 1, portal: "door".into() }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
            (Action::ObjectiveComplete { name: None }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
            (Action::ObjectiveReset, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
            (Action::Damage { player: 1, half_hearts: 5 }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
            (Action::Heal { player: 1, half_hearts: 5 }, [Ok(()), Ok(()), Ok(()), Err(Denied::NotAllowed)]),
        ];
        for (a, expect) in &rows {
            for (auth, want) in auths.iter().zip(expect) {
                let got = judge(anchor, true, true, |c| check_action(auth, a, c));
                assert_eq!(&got, want, "{a:?} under {auth:?}");
            }
        }
    }

    #[test]
    fn trigger_check_action_damage_and_heal_amounts_and_players() {
        let w = Authority::World;
        let hurt = |player: u32, n: u8| Action::Damage { player, half_hearts: n };
        let heal = |player: u32, n: u8| Action::Heal { player, half_hearts: n };
        // 1 to 20 half-hearts, to a player in the world
        assert_eq!(check(&w, &hurt(1, 1)), Ok(()));
        assert_eq!(check(&w, &hurt(1, 20)), Ok(()));
        assert_eq!(check(&w, &hurt(1, 0)), Err(Denied::Amount));
        assert_eq!(check(&w, &hurt(1, 21)), Err(Denied::Amount));
        assert_eq!(check(&w, &hurt(9, 5)), Err(Denied::NoPlayer));
        assert_eq!(check(&w, &heal(1, 1)), Ok(()));
        assert_eq!(check(&w, &heal(1, 20)), Ok(()));
        assert_eq!(check(&w, &heal(1, 0)), Err(Denied::Amount));
        assert_eq!(check(&w, &heal(1, 21)), Err(Denied::Amount));
        assert_eq!(check(&w, &heal(9, 5)), Err(Denied::NoPlayer));
    }

    #[test]
    fn trigger_check_action_block_refusals_and_no_change() {
        // outside the world, an undefined name, and a plot that is not the account's
        assert_eq!(check(&Authority::World, &set([600, 1, 0], "glass")), Err(Denied::Outside));
        assert_eq!(check(&Authority::World, &set([20, 1, 20], "lava")), Err(Denied::Undefined));
        assert_eq!(check(&Authority::Account(7), &set([20, 1, 20], "lava")), Err(Denied::Undefined));
        assert_eq!(check(&Authority::Account(8), &set([3, 1, 3], "glass")), Err(Denied::NotYours));
        // a cell that already holds the block is not a refusal, even in someone else's plot
        assert_eq!(check(&Authority::Account(8), &set([3, 0, 3], "stone")), Ok(()));
        assert_eq!(check(&Authority::World, &set([20, 0, 20], "stone")), Ok(()));
        // the rate limit: a change needs room, no change does not
        assert_eq!(check_in(&Authority::World, &set([20, 1, 20], "glass"), None, true, false), Err(Denied::Rate));
        assert_eq!(check_in(&Authority::World, &set([20, 0, 20], "stone"), None, true, false), Ok(()));
        // a notice's rate is the same room
        assert_eq!(check_in(&Authority::World, &notice("hi", Some(1)), None, true, false), Err(Denied::Rate));
    }

    #[test]
    fn trigger_check_action_fill_skips_unchanged_cells_and_caps_the_box() {
        // a fill of what is already there changes nothing: it passes even in someone else's plot
        assert_eq!(check(&Authority::Account(8), &fill([0, 0, 0], [1, 0, 1], "stone")), Ok(()));
        // a fill that changes a cell in that plot is refused; the same fill passes for its builder
        assert_eq!(check(&Authority::Account(8), &fill([0, 0, 0], [1, 1, 1], "glass")), Err(Denied::NotYours));
        assert_eq!(check(&Authority::Account(7), &fill([0, 0, 0], [1, 1, 1], "glass")), Ok(()));
        // the rate is asked once, and only when a cell would change
        assert_eq!(check_in(&Authority::Account(7), &fill([0, 0, 0], [1, 1, 1], "glass"), None, true, false), Err(Denied::Rate));
        assert_eq!(check_in(&Authority::Account(7), &fill([0, 0, 0], [1, 0, 1], "stone"), None, true, false), Ok(()));
        // 512 cells in one call is the most: 8 x 8 x 8 passes, 9 x 9 x 9 does not
        assert_eq!(check(&Authority::World, &fill([20, 1, 20], [27, 8, 27], "glass")), Ok(()));
        assert_eq!(check(&Authority::World, &fill([20, 1, 20], [28, 9, 28], "glass")), Err(Denied::TooBig));
        // a side past 64 blocks is too big before any cell is judged
        assert_eq!(check(&Authority::World, &fill([0, 1, 0], [64, 1, 0], "glass")), Err(Denied::TooBig));
        // a box outside the world is refused by its cells
        assert_eq!(check(&Authority::World, &fill([-600, 1, 0], [-590, 1, 0], "glass")), Err(Denied::Outside));
    }

    #[test]
    fn trigger_check_action_props_and_channels() {
        let state = |prop: u32, state: i64| Action::SetPropState { prop: EntityId(prop), state };
        assert_eq!(check(&Authority::World, &state(1, 3)), Ok(()));
        assert_eq!(check(&Authority::World, &state(1, 7)), Ok(()));
        assert_eq!(check(&Authority::World, &state(9, 3)), Err(Denied::NoProp));
        assert_eq!(check(&Authority::World, &state(1, 8)), Err(Denied::BadState));
        assert_eq!(check(&Authority::World, &state(1, -1)), Err(Denied::BadState));
        // the pack's own prop, within 16 m of its bound prop; a prop with no bound prop is too far
        let pack = Authority::Pack { pack: "bell".into() };
        assert_eq!(check_in(&pack, &state(2, 3), Some([2.0, 1.0, 2.0]), false, true), Ok(()));
        assert_eq!(check_in(&pack, &state(2, 3), None, false, true), Err(Denied::TooFar));
        assert_eq!(check_in(&pack, &state(3, 3), Some([2.0, 1.0, 2.0]), false, true), Err(Denied::TooFar));
        assert_eq!(check_in(&pack, &state(1, 3), Some([2.0, 1.0, 2.0]), false, true), Err(Denied::NoProp));
        // channels: any channel, state 0 to 7
        let send = |state: i64| Action::ChannelSend { channel: 9, state };
        assert_eq!(check(&Authority::Account(7), &send(0)), Ok(()));
        assert_eq!(check(&Authority::World, &send(7)), Ok(()));
        assert_eq!(check(&Authority::World, &send(8)), Err(Denied::BadState));
    }

    #[test]
    fn trigger_check_action_notice_text_player_and_box() {
        let w = Authority::World;
        // with a player, or with no player from a box trigger
        assert_eq!(check(&w, &notice("hi", None)), Ok(()));
        assert_eq!(check_in(&w, &notice("hi", None), None, false, true), Err(Denied::NoPlayer));
        assert_eq!(check_in(&w, &notice("hi", Some(1)), None, false, true), Ok(()));
        assert_eq!(check(&w, &notice("hi", Some(9))), Err(Denied::NoPlayer));
        // text: empty (after stripping) or past 140 characters is refused; control characters go
        assert_eq!(check(&w, &notice("", Some(1))), Err(Denied::Text));
        assert_eq!(check(&w, &notice("\u{7}", Some(1))), Err(Denied::Text));
        assert_eq!(check(&w, &notice("a\u{7}b", Some(1))), Ok(()));
        assert_eq!(check(&w, &notice(&"x".repeat(MAX_PROP_TEXT), Some(1))), Ok(()));
        assert_eq!(check(&w, &notice(&"x".repeat(MAX_PROP_TEXT + 1), Some(1))), Err(Denied::Text));
        // a pack's notice reaches players within 16 m of its prop only; with no player it has no crowd
        let pack = Authority::Pack { pack: "bell".into() };
        let anchor = Some([2.0, 1.0, 2.0]);
        assert_eq!(check_in(&pack, &notice("hi", Some(1)), anchor, false, true), Ok(()));
        assert_eq!(check_in(&pack, &notice("hi", Some(2)), anchor, false, true), Err(Denied::TooFar));
        assert_eq!(check_in(&pack, &notice("hi", None), anchor, false, true), Err(Denied::NoPlayer));
    }

    #[test]
    fn trigger_check_action_move_room_and_reach() {
        let w = Authority::World;
        assert_eq!(check(&w, &mv(1, [9.5, 1.0, 9.5])), Ok(()));
        assert_eq!(check(&w, &mv(9, [9.5, 1.0, 9.5])), Err(Denied::NoPlayer));
        assert_eq!(check(&w, &mv(1, [f32::NAN, 1.0, 9.5])), Err(Denied::NotFinite));
        // feet at y 0 would stand on air at y -1, which is not solid
        assert_eq!(check(&w, &mv(1, [9.5, 0.0, 9.5])), Err(Denied::Blocked));
        assert_eq!(check(&w, &mv(1, [600.0, 1.0, 8.0])), Err(Denied::Outside));
        // 392 blocks is inside 128 m (512 blocks); player 2 is 800 blocks from the far side
        assert_eq!(check(&w, &mv(1, [400.0, 1.0, 8.0])), Ok(()));
        assert_eq!(check(&w, &mv(2, [400.0, 1.0, 8.0])), Err(Denied::TooFar));
    }

    #[test]
    fn trigger_check_action_through_and_objective() {
        let w = Authority::World;
        let through = |player: u32, portal: &str| Action::Through { player, portal: portal.into() };
        assert_eq!(check(&w, &through(1, "door")), Ok(()));
        assert_eq!(check(&w, &through(1, "nowhere")), Err(Denied::NoPortal));
        assert_eq!(check(&w, &through(9, "door")), Err(Denied::NoPlayer));
        let complete = |name: Option<String>| Action::ObjectiveComplete { name };
        assert_eq!(check(&w, &complete(None)), Ok(()));
        assert_eq!(check(&w, &complete(Some("a".repeat(MAX_NAME)))), Ok(()));
        assert_eq!(check(&w, &complete(Some("a".repeat(MAX_NAME + 1)))), Err(Denied::Name));
        assert_eq!(check(&w, &Action::ObjectiveReset), Ok(()));
    }

    #[test]
    fn trigger_check_action_pack_limits_hold() {
        let pack = Authority::Pack { pack: "bell".into() };
        let anchor = Some([2.0, 1.0, 2.0]);
        // no block edits anywhere, not even outside every plot
        for a in [set([20, 1, 20], "glass"), fill([20, 1, 20], [20, 1, 20], "glass")] {
            assert_eq!(check_in(&pack, &a, anchor, true, true), Err(Denied::NotAllowed));
        }
        // no moves, doorways, channels or objectives
        assert_eq!(check_in(&pack, &mv(1, [9.5, 1.0, 9.5]), anchor, true, true), Err(Denied::NotAllowed));
        assert_eq!(check_in(&pack, &Action::Through { player: 1, portal: "door".into() }, anchor, true, true), Err(Denied::NotAllowed));
        assert_eq!(check_in(&pack, &Action::ChannelSend { channel: 1, state: 0 }, anchor, true, true), Err(Denied::NotAllowed));
        assert_eq!(check_in(&pack, &Action::ObjectiveReset, anchor, true, true), Err(Denied::NotAllowed));
        assert_eq!(check_in(&pack, &Action::Damage { player: 1, half_hearts: 5 }, anchor, true, true), Err(Denied::NotAllowed));
        assert_eq!(check_in(&pack, &Action::Heal { player: 1, half_hearts: 5 }, anchor, true, true), Err(Denied::NotAllowed));
        // 16 m is 64 blocks from the bound prop: 63 blocks is in reach, 65 is not
        assert_eq!(crate::in_blocks(16.0), 64.0);
        assert_eq!(check_in(&pack, &state_of(2, 1), Some([65.0, 1.0, 2.0]), false, true), Ok(()));
        assert_eq!(check_in(&pack, &state_of(2, 1), Some([67.0, 1.0, 2.0]), false, true), Err(Denied::TooFar));
    }

    fn state_of(prop: u32, state: i64) -> Action {
        Action::SetPropState { prop: EntityId(prop), state }
    }

    #[test]
    fn trigger_check_batch_third_of_four_refused_refuses_the_call() {
        let four = [set([3, 1, 3], "glass"), set([4, 1, 3], "glass"), set([5, 1, 3], "lava"), set([6, 1, 3], "glass")];
        assert_eq!(batch(&Authority::Account(7), &four), Err((2, Denied::Undefined)));
        // the same four, with the third fine, pass
        let good = [set([3, 1, 3], "glass"), set([4, 1, 3], "glass"), set([5, 1, 3], "stone"), set([6, 1, 3], "glass")];
        assert_eq!(batch(&Authority::Account(7), &good), Ok(()));
        // a refusal in the first action is index 0; an empty call passes
        assert_eq!(batch(&Authority::World, &four), Err((0, Denied::NotYours)));
        assert_eq!(batch(&Authority::World, &[]), Ok(()));
    }

    #[test]
    fn trigger_check_batch_fill_over_unchanged_cells_passes() {
        // the bottom row is stone already; the row above is air, so the fill changes only that
        assert_eq!(batch(&Authority::Account(7), &[fill([0, 0, 0], [1, 1, 1], "stone")]), Ok(()));
        // all unchanged: nothing to refuse, even in someone else's plot
        assert_eq!(batch(&Authority::Account(8), &[fill([0, 0, 0], [1, 0, 1], "stone")]), Ok(()));
        assert_eq!(batch(&Authority::Account(8), &[fill([0, 0, 0], [1, 1, 1], "glass")]), Err((0, Denied::NotYours)));
    }

    #[test]
    fn trigger_check_batch_later_actions_see_earlier_ones() {
        // a block set in this call is solid for the move after it: no room to stand
        let blocked = [set([9, 1, 9], "stone"), mv(1, [9.5, 1.0, 9.5])];
        assert_eq!(batch(&Authority::Account(7), &blocked), Err((1, Denied::Blocked)));
        // a glass block is not solid, and the move alone has room
        let open = [set([9, 1, 9], "glass"), mv(1, [9.5, 1.0, 9.5])];
        assert_eq!(batch(&Authority::Account(7), &open), Ok(()));
        assert_eq!(batch(&Authority::Account(7), &[mv(1, [9.5, 1.0, 9.5])]), Ok(()));
        // a fill is overlaid the same way as a set
        let fill_then_move = [fill([9, 1, 9], [9, 1, 9], "stone"), mv(1, [9.5, 1.0, 9.5])];
        assert_eq!(batch(&Authority::Account(7), &fill_then_move), Err((1, Denied::Blocked)));
    }

    #[test]
    fn trigger_check_batch_per_call_caps() {
        let notices: Vec<Action> = (0..MAX_PER_CALL).map(|_| notice("hi", Some(1))).collect();
        assert_eq!(batch(&Authority::World, &notices), Ok(()));
        let mut five = notices.clone();
        five.push(notice("hi", Some(1)));
        assert_eq!(batch(&Authority::World, &five), Err((MAX_PER_CALL, Denied::TooBig)));
        // moves and throughs have their own count of four
        let moves: Vec<Action> = (0..=MAX_PER_CALL).map(|_| mv(1, [9.5, 1.0, 9.5])).collect();
        assert_eq!(batch(&Authority::World, &moves), Err((MAX_PER_CALL, Denied::TooBig)));
        let throughs: Vec<Action> = (0..=MAX_PER_CALL).map(|_| Action::Through { player: 1, portal: "door".into() }).collect();
        assert_eq!(batch(&Authority::World, &throughs), Err((MAX_PER_CALL, Denied::TooBig)));
        // damages and heals each have their own count of four: 4 + 4 passes, a fifth damage does not
        let hurts: Vec<Action> = (0..MAX_PER_CALL).map(|_| Action::Damage { player: 1, half_hearts: 5 }).collect();
        assert_eq!(batch(&Authority::World, &hurts), Ok(()));
        let mut five_hurts = hurts.clone();
        five_hurts.push(Action::Damage { player: 1, half_hearts: 5 });
        assert_eq!(batch(&Authority::World, &five_hurts), Err((MAX_PER_CALL, Denied::TooBig)));
        let mut four_and_four = hurts.clone();
        four_and_four.extend((0..MAX_PER_CALL).map(|_| Action::Heal { player: 1, half_hearts: 5 }));
        assert_eq!(batch(&Authority::World, &four_and_four), Ok(()));
    }

    const HASH: &str = "241fdaa00ada20a4caa7f179bcd42612";

    /// One pack trigger as the file gives it, with `extra` added to its object.
    fn pack_one(extra: &str) -> String {
        format!(r#"{{"name": "count-uses", "script": "count", "fn": "on_use", "on": ["use"], "watch": {{"prop": "{HASH}"}}{extra}}}"#)
    }

    fn pack(list: &str) -> Result<PackTriggers, String> {
        PackTriggers::parse(format!(r#"{{"triggers": [{list}]}}"#).as_bytes())
    }

    /// An object nested `depth` deep: `{}` is 1, `{"a": {}}` is 2.
    fn nested(depth: usize) -> String {
        let mut s = "{}".to_string();
        for _ in 1..depth {
            s = format!(r#"{{"a": {s}}}"#);
        }
        s
    }

    #[test]
    fn trigger_pack_parses_the_design_example() {
        let got = PackTriggers::parse(
            format!(
                r#"{{ "triggers": [
                  {{ "name": "count-uses", "script": "count", "fn": "on_use", "on": ["use"],
                    "watch": {{ "prop": "{HASH}" }}, "params": {{ "limit": 5 }} }} ] }}"#
            )
            .as_bytes(),
        )
        .unwrap();
        let mut prop = [0u8; 16];
        for (i, b) in prop.iter_mut().enumerate() {
            *b = u8::from_str_radix(&HASH[2 * i..2 * i + 2], 16).unwrap();
        }
        assert_eq!(
            got.triggers,
            vec![PackTrigger {
                name: "count-uses".into(),
                prop,
                on: vec![On::Use],
                script: "count".into(),
                func: "on_use".into(),
                params: r#"{"limit":5}"#.into(),
            }]
        );
    }

    #[test]
    fn trigger_pack_both_events_and_default_params() {
        let got = pack(r#"{"name": "a", "script": "a", "fn": "f", "on": ["state", "use"], "watch": {"prop": "00000000000000000000000000000001"}}"#).unwrap();
        assert_eq!(got.triggers[0].on, vec![On::State, On::Use]);
        assert_eq!(got.triggers[0].params, "{}");
        assert_eq!(got.triggers[0].prop[15], 1);
        // an empty list is no triggers
        assert_eq!(pack("").unwrap().triggers, Vec::new());
        assert_eq!(PackTriggers::parse(br#"{"triggers": []}"#).unwrap().triggers.len(), 0);
    }

    #[test]
    fn trigger_pack_refuses_bad_top_level() {
        let bad: [&[u8]; 6] = [
            b"not json",
            b"[]",
            b"{}",
            br#"{"triggers": 1}"#,
            br#"{"triggers": [], "extra": 1}"#,
            &[0xff, 0xfe, b'{', b'}'],
        ];
        for text in bad {
            assert!(PackTriggers::parse(text).is_err(), "should refuse {text:?}");
        }
    }

    #[test]
    fn trigger_pack_refuses_unknown_keys() {
        assert!(pack(&pack_one("")).is_ok());
        assert!(pack(&pack_one(r#", "enabled": true"#)).unwrap_err().contains("unknown key `enabled`"));
        let watch_extra = format!(r#"{{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {{"prop": "{HASH}", "radius": 3}}}}"#);
        assert!(pack(&watch_extra).is_err());
    }

    #[test]
    fn trigger_pack_watches_a_prop_only() {
        let other = [
            r#"{"box": {"from": [0, 0, 0], "to": [1, 1, 1]}}"#,
            r#"{"channel": 3}"#,
            r#"{"timer": {"every_s": 5}}"#,
            r#"{"prop": "241fdaa00ada20a4caa7f179bcd42612", "channel": 3}"#,
            r#"{}"#,
            r#"[]"#,
            r#""241fdaa00ada20a4caa7f179bcd42612""#,
        ];
        for watch in other {
            let text = format!(r#"{{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {watch}}}"#);
            assert!(pack(&text).is_err(), "should refuse watch {watch}");
        }
    }

    #[test]
    fn trigger_pack_prop_hash_is_32_hex_digits() {
        let with = |h: &str| format!(r#"{{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {{"prop": "{h}"}}}}"#);
        assert!(pack(&with(HASH)).is_ok());
        assert!(pack(&with(&HASH.to_uppercase())).is_ok());
        let short = HASH[1..].to_string();
        let long = format!("{HASH}0");
        let plus = format!("+{}", &HASH[1..]);
        let not_hex = HASH.replace('2', "g");
        for h in [String::new(), "241fdaa0".to_string(), short, long, plus, not_hex] {
            assert!(pack(&with(&h)).is_err(), "should refuse hash {h:?}");
        }
    }

    #[test]
    fn trigger_pack_on_is_use_or_state() {
        let with = |on: &str| format!(r#"{{"name": "a", "script": "a", "fn": "f", "watch": {{"prop": "{HASH}"}}{on}}}"#);
        assert!(pack(&with(r#", "on": ["use"]"#)).is_ok());
        assert!(pack(&with(r#", "on": ["state"]"#)).is_ok());
        assert!(pack(&with(r#", "on": ["use", "state"]"#)).is_ok());
        let bad = [
            "",
            r#", "on": []"#,
            r#", "on": "use""#,
            r#", "on": ["enter"]"#,
            r#", "on": ["signal"]"#,
            r#", "on": ["tick"]"#,
            r#", "on": ["use", "use"]"#,
            r#", "on": ["use", 1]"#,
        ];
        for on in bad {
            assert!(pack(&with(on)).is_err(), "should refuse {on}");
        }
    }

    #[test]
    fn trigger_pack_refuses_bad_trigger_shapes() {
        let bad = [
            r#"1"#,
            r#"{"script": "a", "fn": "f", "on": ["use"], "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}}"#,
            r#"{"name": "a", "fn": "f", "on": ["use"], "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}}"#,
            r#"{"name": "a", "script": "a", "on": ["use"], "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}}"#,
            r#"{"name": "a", "script": "a", "fn": "f", "on": ["use"]}"#,
            r#"{"name": "a", "script": "a", "fn": "f", "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}}"#,
            r#"{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {"prop": "241fdaa00ada20a4caa7f179bcd42612"}, "params": [1]}"#,
        ];
        for t in bad {
            assert!(pack(t).is_err(), "should refuse {t}");
        }
    }

    #[test]
    fn trigger_pack_script_and_fn_rules() {
        let with = |script: &str, func: &str| format!(r#"{{"name": "a", "script": "{script}", "fn": "{func}", "on": ["use"], "watch": {{"prop": "{HASH}"}}}}"#);
        assert!(pack(&with("count", "on_use")).is_ok());
        assert!(pack(&with("Count", "on_use")).is_err());
        assert!(pack(&with("count.luau", "on_use")).is_err());
        assert!(pack(&with("scripts/count", "on_use")).is_err());
        assert!(pack(&with("", "on_use")).is_err());
        assert!(pack(&with(&"a".repeat(33), "on_use")).is_err());
        assert!(pack(&with("count", "1st")).is_err());
        assert!(pack(&with("count", "on-use")).is_err());
        assert!(pack(&with("count", "")).is_err());
        assert!(pack(&with("count", &"f".repeat(33))).is_err());
        assert!(pack(&with(&"a".repeat(32), &"f".repeat(32))).is_ok());
    }

    #[test]
    fn trigger_pack_name_rules() {
        let with = |name: &str| format!(r#"{{"name": "{name}", "script": "a", "fn": "f", "on": ["use"], "watch": {{"prop": "{HASH}"}}}}"#);
        assert!(pack(&with(&"n".repeat(32))).is_ok());
        assert!(pack(&with(&"n".repeat(33))).is_err());
        assert!(pack(&with("")).is_err());
        assert!(pack(&with("a\\nb")).is_err());
        assert!(pack(&with("a\\u0007b")).is_err());
        // a '/' would make two triggers' saved keys the same (`trigger` names are keys' parts)
        assert!(pack(&with("a/b")).unwrap_err().contains("'/'"));
        assert!(pack(&with("/")).is_err());
        // 32 characters of two bytes each are still 32 characters
        assert!(pack(&with(&"é".repeat(32))).is_ok());
        assert!(pack(&with(&"é".repeat(33))).is_err());
        // two triggers may not share a name: their saved state is kept per name
        let twice = format!("{}, {}", with("same"), with("same"));
        assert!(pack(&twice).unwrap_err().starts_with("trigger 2:"));
        let distinct = format!("{}, {}", with("one"), with("two"));
        assert_eq!(pack(&distinct).unwrap().triggers.len(), 2);
    }

    #[test]
    fn trigger_pack_params_are_an_object_within_the_cap() {
        let with = |params: &str| format!(r#"{{"name": "a", "script": "a", "fn": "f", "on": ["use"], "watch": {{"prop": "{HASH}"}}, "params": {params}}}"#);
        assert!(pack(&with("[1]")).is_err());
        assert!(pack(&with("5")).is_err());
        assert!(pack(&with("null")).is_err());
        // the stored text is compact JSON, so the cap is on that: 4096 bytes is in, 4097 is out
        let at_cap = format!(r#"{{"s":"{}"}}"#, "a".repeat(MAX_PARAMS - 8));
        assert_eq!(at_cap.len(), MAX_PARAMS);
        assert_eq!(pack(&with(&at_cap)).unwrap().triggers[0].params.len(), MAX_PARAMS);
        let over = format!(r#"{{"s":"{}"}}"#, "a".repeat(MAX_PARAMS - 7));
        assert!(pack(&with(&over)).is_err());
        // nesting 8 deep is in, 9 is out
        assert!(pack(&with(&nested(MAX_PARAMS_DEPTH))).is_ok());
        assert!(pack(&with(&nested(MAX_PARAMS_DEPTH + 1))).is_err());
    }

    #[test]
    fn trigger_pack_caps_at_the_boundary() {
        // distinct names, so only the count is tested
        let named = |n: usize| {
            (0..n).map(|i| pack_one("").replace("count-uses", &format!("t{i}"))).collect::<Vec<_>>().join(",")
        };
        assert_eq!(pack(&named(MAX_PACK_TRIGGERS)).unwrap().triggers.len(), MAX_PACK_TRIGGERS);
        let err = pack(&named(MAX_PACK_TRIGGERS + 1)).unwrap_err();
        assert!(err.contains("at most 64"), "{err}");
        // the same name twice is refused
        assert!(pack(&format!("{}, {}", pack_one(""), pack_one(""))).is_err());
    }

    #[test]
    fn trigger_pack_file_cap_at_the_boundary() {
        let head = br#"{"triggers": []}"#;
        let mut at_cap = head.to_vec();
        at_cap.resize(MAX_PACK_TRIGGERS_FILE, b' ');
        assert_eq!(PackTriggers::parse(&at_cap).unwrap().triggers.len(), 0);
        let mut over = head.to_vec();
        over.resize(MAX_PACK_TRIGGERS_FILE + 1, b' ');
        assert!(PackTriggers::parse(&over).unwrap_err().contains("larger than"));
        // refused on size before any parsing: this is not JSON at all
        let junk = vec![b'x'; MAX_PACK_TRIGGERS_FILE + 1];
        assert!(PackTriggers::parse(&junk).unwrap_err().contains("larger than"));
    }

    #[test]
    fn trigger_pack_error_names_the_trigger() {
        let err = pack(&format!("{}, {{\"name\": \"b\"}}", pack_one(""))).unwrap_err();
        assert!(err.starts_with("trigger 2:"), "{err}");
    }
}
