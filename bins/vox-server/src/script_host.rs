//! The host side of a trigger's call (scripting.md, "Host API" and "The call"): the `Host` trait the
//! world implements for the reads, the per-call `vox` table that `Lua::scope` lends to the script,
//! the `ev` and `ctx` tables, the check of `ctx.state` after the call, and the seeded generator
//! behind `vox.random`, and the actions: each action function appends to the call's buffer, and
//! `vox.after` and `vox.log` are kept for the caller. When the call returns `Ok`, the buffer is
//! judged as one batch (`Host::judge`) and its rate asked once (`Host::spend`). Nothing is applied
//! here: `Done` hands the judged actions back, so a refused call applies none of them.
//!
//! Each read charges the call's points for the work it stands for (a box's cells, the entities a
//! search scans) and refuses what the design caps. Script tables are read raw (`raw_get`,
//! `pairs`), and a table with a metatable is refused, so no script code runs from a read.

use std::cell::RefCell;
use std::collections::HashMap;

use mlua::{Lua, Scope, Table, Value};
use vox_core::entity::{EntityId, EntityWhy};
use vox_core::trigger::{
    Action, Authority, Denied, MAX_FILL_CALL, MAX_FUNC, MAX_PER_CALL, MAX_STATE_KEYS,
    MAX_STATE_STR, check_params, check_state_json,
};
use vox_core::health::{SCRIPT_MAX, SCRIPT_MIN};
use vox_core::world::Cell;

use crate::scripting::{Deadline, Failure, Instance, Outcome, Points, Vm, freeze_deep};
use crate::sim::mix;

/// Cells a call may read in all, every count added up (scripting.md, Budgets and caps).
pub(crate) const MAX_CELLS: u64 = 65_536;

/// Cells per point a `count` charges (scripting.md, Budgets and caps).
const CELLS_PER_POINT: u64 = 256;

/// Entities per point a search charges, for the entities it scanned (scripting.md, Budgets).
const ENTITIES_PER_POINT: u64 = 16;

/// Most players or props one read returns (scripting.md, Host API).
const MAX_RESULTS: usize = 64;

/// Most blocks from the centre a search reaches: `in_blocks(32.0)` (32 m), scripting.md.
const MAX_RADIUS: f64 = 128.0;

/// Largest `hi - lo` that `vox.random.int` takes (scripting.md, Host API).
const MAX_SPAN: i128 = 1 << 31;

/// The largest whole number a script may pass: 2^53, where every whole number is exact as a Luau
/// number.
const MAX_WHOLE: f64 = 9_007_199_254_740_992.0;

/// The same bound for an integer value (`Value::Integer`), so a Rust-made integer is held to it too.
const MAX_WHOLE_INT: i64 = 1 << 53;

/// Most actions one call may buffer, `vox.after` included (scripting.md, Limits: 32 a call).
const MAX_ACTIONS: usize = 32;

/// Most block cells one call may ask to set: a `set` is one cell, a `fill` its box (scripting.md:
/// "block cells 512"). It must be the same as `MAX_FILL_CALL`, the judge's own cap on a fill.
pub(crate) const MAX_BLOCK_CELLS: u64 = 512;
const _: () = assert!(MAX_BLOCK_CELLS as i64 == MAX_FILL_CALL);

/// Most `vox.log` lines one call keeps, and the most characters of each (scripting.md, Limits).
const MAX_LOG_LINES: usize = 8;
const MAX_LOG_CHARS: usize = 200;

/// `vox.after`'s delay, in seconds (scripting.md, Host API: 0.1 to 3600).
const MIN_AFTER_S: f64 = 0.1;
const MAX_AFTER_S: f64 = 3600.0;

/// Most bytes of `vox.after`'s string argument (scripting.md, Host API).
const MAX_AFTER_ARG: usize = 64;

/// Most `vox.after` calls pending for one trigger, and for one world (scripting.md, Limits).
pub(crate) const MAX_AFTER_TRIGGER: usize = 8;
pub(crate) const MAX_AFTER_WORLD: usize = 256;

/// A player as a script sees one: no account id (scripting.md, The call). `at` is in blocks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlayerInfo {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) at: [f64; 3],
}

/// A prop as a script sees one (`vox.props.get`, `vox.props.find`). `at` is in blocks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PropInfo {
    pub(crate) id: u32,
    pub(crate) state: u8,
    pub(crate) variant: u8,
    pub(crate) channel: Option<u16>,
    pub(crate) at: [f64; 3],
}

/// `vox.props.find`'s filter once checked: a channel, and a sphere (centre and radius in blocks).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PropFilter {
    pub(crate) channel: Option<u16>,
    pub(crate) near: Option<([f64; 3], f64)>,
}

/// The world, as a call may read it (scripting.md, Host API). The world implements it; the
/// reads are the only way a script sees the world, and the call holds it read-only. Positions are
/// in blocks. A search returns at most what the caller caps, sorted by id by the caller.
pub(crate) trait Host {
    /// The script tick (`vox.world.tick()`).
    fn tick(&self) -> u64;
    /// The hour of the day, 0 to 24 (`vox.world.time_of_day()`).
    fn time_of_day(&self) -> f64;
    /// The name of the block at `at`, or `None` outside the world.
    fn block(&self, at: Cell) -> Option<String>;
    /// How many cells of the box `min..=max` hold the block `name`. Called only for a box with at
    /// least one cell, and after its cells are charged and capped.
    fn count(&self, min: Cell, max: Cell, name: &str) -> u64;
    /// The players inside the trigger's box (`{}` for a trigger that has no box).
    fn players_inside(&self) -> Vec<PlayerInfo>;
    /// The players within `radius` of `at`.
    fn players_near(&self, at: [f64; 3], radius: f64) -> Vec<PlayerInfo>;
    /// How many players a player search scans (`players.inside` and `players.near`). Charged before
    /// the scan runs, so one scan is the most a call can overrun by.
    fn players_scan(&self) -> u64;
    /// The prop with this id, if there is one.
    fn prop(&self, id: u32) -> Option<PropInfo>;
    /// The props the filter keeps.
    fn props_find(&self, filter: &PropFilter) -> Vec<PropInfo>;
    /// How many entities `props_find` scans. Charged before the scan runs, as `players_scan` is.
    fn entities_scan(&self) -> u64;
    /// Phase one of a call's actions (scripting.md, Host API): judges the whole batch in order under
    /// `auth` with `check_batch`, over an `ActionCtx` the world builds from its own state. The
    /// ctx's `rate_ok` says yes, because the rate is asked once for the batch by `spend`. The `Err`
    /// is the index of the first refused action and its reason.
    fn judge(&self, auth: &Authority, actions: &[Action]) -> Result<(), (usize, Denied)>;
    /// The rate limits, asked once for a judged batch before any of it is applied (`Denied::Rate`
    /// refuses the call). The world keeps its buckets behind this call, so it may charge them here;
    /// a refused batch charges none of them.
    fn spend(&self, spend: &Spend) -> Result<(), Denied>;
}

/// What a judged batch asks of the rate limits, summed over the batch (see `Host::spend`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spend {
    /// the block cells the batch changes (a cell that already holds the block is not one)
    pub(crate) cells: u64,
    /// one entry per notice: the player it names, or `None` for the crowd inside a box
    pub(crate) notices: Vec<Option<u32>>,
}

/// What a trigger is called for (scripting.md, `ev.kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Enter,
    Leave,
    // use and state events are not called yet (the world does not call them), so nothing builds these
    #[allow(dead_code)]
    Use,
    #[allow(dead_code)]
    State,
    Signal,
    Tick,
    After,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Enter => "enter",
            Kind::Leave => "leave",
            Kind::Use => "use",
            Kind::State => "state",
            Kind::Signal => "signal",
            Kind::Tick => "tick",
            Kind::After => "after",
        }
    }
}

/// `ev.arg`: a boolean, a number or a string (`vox.after`'s argument, scripting.md).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Arg {
    Bool(bool),
    Number(f64),
    Text(String),
}

/// One event a call is made for: `ev` in the script (scripting.md, The call).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Event {
    pub(crate) kind: Kind,
    pub(crate) tick: u64,
    pub(crate) player: Option<PlayerInfo>,
    pub(crate) prop: Option<u32>,
    pub(crate) state: Option<u8>,
    pub(crate) channel: Option<u16>,
    pub(crate) arg: Option<Arg>,
}

/// What one call is made from: the function to call, the trigger's name and key, its params and
/// saved state (both JSON object text), the event, and the seed's other inputs: the world's
/// `sim_seed` and the event's enqueue sequence number (scripting.md, Determinism).
#[derive(Clone, Copy)]
pub(crate) struct Input<'a> {
    pub(crate) func: &'a str,
    pub(crate) name: &'a str,
    pub(crate) key: &'a str,
    pub(crate) params: &'a str,
    pub(crate) state: &'a str,
    pub(crate) event: &'a Event,
    pub(crate) sim_seed: u32,
    pub(crate) sequence: u64,
    /// whose rights judge the call's actions (scripting.md, Authority)
    pub(crate) auth: &'a Authority,
    /// the `vox.after` calls already pending from the caller's queue, for this trigger and the world
    pub(crate) queued: Queued,
}

/// The `vox.after` calls the caller's queue already holds (scripting.md, Limits).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Queued {
    pub(crate) trigger: usize,
    pub(crate) world: usize,
}

/// A `vox.after` request, for the caller to queue with its due time (scripting.md, Host API).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct After {
    /// the delay in seconds, 0.1 to 3600
    pub(crate) seconds: f64,
    /// the global function of this script to call when due
    pub(crate) func: String,
    pub(crate) arg: Option<Arg>,
}

/// A call that returned `Ok`: its actions, judged and rate-checked, in the order to apply them (the
/// caller applies them; a call that fails hands back nothing), its `vox.after` requests and its
/// `vox.log` lines, and the state it leaves, checked, as JSON text.
#[derive(Debug, PartialEq)]
pub(crate) struct Done {
    pub(crate) actions: Vec<Action>,
    pub(crate) after: Vec<After>,
    pub(crate) logs: Vec<String>,
    pub(crate) state: String,
}

/// The seeded generator's start for a call (scripting.md, Determinism): the world's seed, a hash
/// of the trigger key, the script tick and the event's sequence number, folded through `mix` one
/// after another as `sim::roll` folds its inputs. A zero state never moves, so it becomes a fixed
/// non-zero one.
pub(crate) fn seed(sim_seed: u32, key: &str, tick: u64, sequence: u64) -> u64 {
    let mut h = mix(u64::from(sim_seed));
    h = mix(h ^ key_hash(key));
    h = mix(h ^ tick);
    h = mix(h ^ sequence);
    if h == 0 { 0x9E37_79B9_7F4A_7C15 } else { h }
}

/// A hash of a trigger key: its length, then each byte through `mix`.
fn key_hash(key: &str) -> u64 {
    let mut h = mix(key.len() as u64);
    for b in key.bytes() {
        h = mix(h ^ u64::from(b));
    }
    h
}

/// The next value of xorshift64*, the generator behind `vox.random` (scripting.md, Determinism).
fn next_u64(state: &std::cell::Cell<u64>) -> u64 {
    let mut x = state.get();
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    state.set(x);
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// What the functions of one call share: the host, the run's points, the generator, the cells
/// read so far, the block cells asked to change, what the queue holds, and what the call has
/// asked for: its actions, its `vox.after` requests and its log lines.
struct Call<'a> {
    host: &'a dyn Host,
    points: Points<'a>,
    rng: std::cell::Cell<u64>,
    cells: std::cell::Cell<u64>,
    block_cells: std::cell::Cell<u64>,
    queued: Queued,
    actions: RefCell<Vec<Action>>,
    after: RefCell<Vec<After>>,
    logs: RefCell<Vec<String>>,
}

/// Runs one call of the instance's function for `input` (scripting.md, The call), with at most
/// `budget` points and until `deadline`. The `vox` table is set for the call and removed after
/// it, on success and on failure. On success the state is read back and checked, and the actions
/// judged and their rate asked, while the budget is still armed. Nothing is applied here: a call
/// that fails hands back no actions, and the caller applies `Done.actions` only on `Ok`.
pub(crate) fn call(
    inst: &Instance,
    vm: &Vm,
    host: &dyn Host,
    input: &Input<'_>,
    budget: u64,
    deadline: Deadline,
) -> Result<(Done, Outcome), Failure> {
    let rng = seed(input.sim_seed, input.key, input.event.tick, input.sequence);
    inst.call_with(
        vm,
        input.func,
        budget,
        deadline,
        |lua, env, func, points| {
            let call = Call {
                host,
                points,
                rng: std::cell::Cell::new(rng),
                cells: std::cell::Cell::new(0),
                block_cells: std::cell::Cell::new(0),
                queued: input.queued,
                actions: RefCell::new(Vec::new()),
                after: RefCell::new(Vec::new()),
                logs: RefCell::new(Vec::new()),
            };
            lua.scope(|scope| {
                let vox = vox_table(lua, scope, &call)?;
                let ev = event_table(lua, input.event)?;
                let (ctx, state) = ctx_table(lua, input)?;
                set_vox(env, Value::Table(vox))?;
                let out = func
                    .call::<()>((ev, ctx))
                    .and_then(|()| read_state(&state))
                    .and_then(|state| {
                        // Judged before anything is handed back: a refusal leaves nothing to apply.
                        let actions = call.actions.take();
                        judge_and_spend(host, input.auth, &actions)?;
                        Ok(Done {
                            actions,
                            after: call.after.take(),
                            logs: call.logs.take(),
                            state,
                        })
                    });
                // The script may have failed partway: `vox` is removed either way, and the first
                // error is the one reported.
                let removed = set_vox(env, Value::Nil);
                out.and_then(|done| removed.map(|()| done))
            })
        },
    )
}

/// Sets (or removes) `vox` in the instance's environment. The environment is frozen, so its own
/// read-only flag is cleared for the write and set again, and nothing else's is touched.
fn set_vox(env: &Table, vox: Value) -> mlua::Result<()> {
    env.set_readonly(false);
    let set = env.raw_set("vox", vox);
    env.set_readonly(true);
    set
}

/// Phase one for a call's actions: the host judges the whole batch, then asks the rate once for
/// it. The first refusal fails the call, and the message names that action's function.
fn judge_and_spend(host: &dyn Host, auth: &Authority, actions: &[Action]) -> mlua::Result<()> {
    if let Err((i, why)) = host.judge(auth, actions) {
        let what = actions.get(i).map_or("vox", describe);
        return Err(refused(what, &why.to_string()));
    }
    host.spend(&spend_of(host, actions))
        .map_err(|why| refused("vox", &why.to_string()))
}

/// What a judged batch asks of the rate: the block cells it changes, judged in order over the
/// call's own earlier changes (as `check_batch` does), and the player of each notice.
fn spend_of(host: &dyn Host, actions: &[Action]) -> Spend {
    let mut spend = Spend::default();
    let mut pending: HashMap<Cell, String> = HashMap::new();
    for a in actions {
        match a {
            Action::SetBlock { cell, name } => {
                set_change(host, &mut pending, &mut spend, *cell, name);
            }
            Action::Fill { min, max, name } => {
                for x in min[0]..=max[0] {
                    for y in min[1]..=max[1] {
                        for z in min[2]..=max[2] {
                            set_change(host, &mut pending, &mut spend, [x, y, z], name);
                        }
                    }
                }
            }
            Action::Notice { player, .. } => spend.notices.push(*player),
            _ => {}
        }
    }
    spend
}

/// Counts one cell a batch would change, unless it already holds the block by then.
fn set_change(
    host: &dyn Host,
    pending: &mut HashMap<Cell, String>,
    spend: &mut Spend,
    at: Cell,
    name: &str,
) {
    let now = pending.get(&at).cloned().or_else(|| host.block(at));
    if now.as_deref() != Some(name) {
        spend.cells += 1;
    }
    pending.insert(at, name.to_owned());
}

/// The function a judged action came from, for a refusal's message.
fn describe(a: &Action) -> &'static str {
    match a {
        Action::SetBlock { .. } => "vox.blocks.set",
        Action::Fill { .. } => "vox.blocks.fill",
        Action::SetPropState { .. } => "vox.props.set_state",
        Action::ChannelSend { .. } => "vox.channel.send",
        Action::Notice { .. } => "vox.notice",
        Action::Move { .. } => "vox.players.move",
        Action::Through { .. } => "vox.players.send_through",
        Action::ObjectiveComplete { .. } => "vox.objective.complete",
        Action::ObjectiveReset => "vox.objective.reset",
        Action::Damage { .. } => "vox.players.damage",
        Action::Heal { .. } => "vox.players.heal",
    }
}

/// The caps every action shares: 32 a call, `vox.after` included. Asked before an action is
/// buffered, so an action past the cap fails the call (scripting.md, Limits).
fn room(call: &Call<'_>, what: &str) -> mlua::Result<()> {
    if call.actions.borrow().len() + call.after.borrow().len() >= MAX_ACTIONS {
        return Err(refused(what, "more than 32 actions in one call"));
    }
    Ok(())
}

/// Buffers one action, after the caps for it: the room, and 4 notices, moves, doorways, damages or
/// heals a call (each kind its own 4, as the judge counts them).
fn buffer(call: &Call<'_>, what: &str, a: Action) -> mlua::Result<()> {
    room(call, what)?;
    if matches!(
        a,
        Action::Notice { .. }
            | Action::Move { .. }
            | Action::Through { .. }
            | Action::Damage { .. }
            | Action::Heal { .. }
    ) {
        let same = std::mem::discriminant(&a);
        let held = call
            .actions
            .borrow()
            .iter()
            .filter(|x| std::mem::discriminant(*x) == same)
            .count();
        if held >= MAX_PER_CALL {
            let why = format!("more than {MAX_PER_CALL} of this action in one call");
            return Err(refused(what, &why));
        }
    }
    call.actions.borrow_mut().push(a);
    Ok(())
}

/// Charges `n` block cells against the call's 512, before the action that asks for them.
fn block_cells(call: &Call<'_>, what: &str, n: u64) -> mlua::Result<()> {
    let total = call.block_cells.get().saturating_add(n);
    if total > MAX_BLOCK_CELLS {
        return Err(refused(what, "more than 512 block cells in one call"));
    }
    call.block_cells.set(total);
    Ok(())
}

/// A refusal: the message names the function, so the script's error says which call failed.
fn refused(what: &str, why: &str) -> mlua::Error {
    mlua::Error::runtime(format!("{what}: {why}"))
}

/// A table argument that a script gave: refused when it has a metatable, so that no script code
/// runs from reading it (scripting.md, "Rust reads script tables raw").
fn plain(t: &Table, what: &str) -> mlua::Result<()> {
    if t.metatable().is_some() {
        return Err(refused(what, "a table with a metatable"));
    }
    Ok(())
}

/// The table in `v`, which must be a plain table.
fn table_arg(v: &Value, what: &str) -> mlua::Result<Table> {
    let Value::Table(t) = v else {
        return Err(refused(what, "expected a table"));
    };
    plain(t, what)?;
    Ok(t.clone())
}

/// A real number: a finite number, not a string.
fn real(v: &Value, what: &str) -> mlua::Result<f64> {
    let x = match v {
        Value::Number(n) => *n,
        Value::Integer(i) => *i as f64,
        _ => return Err(refused(what, "expected a number")),
    };
    if !x.is_finite() {
        return Err(refused(what, "expected a finite number"));
    }
    Ok(x)
}

/// A whole number, up to 2^53 in size.
fn whole(v: &Value, what: &str) -> mlua::Result<i64> {
    match v {
        Value::Integer(i) if (-MAX_WHOLE_INT..=MAX_WHOLE_INT).contains(i) => Ok(*i),
        Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n.abs() <= MAX_WHOLE => {
            Ok(*n as i64)
        }
        _ => Err(refused(what, "expected a whole number")),
    }
}

/// A whole number of blocks, as one axis of a `Cell`.
fn axis(v: &Value, what: &str) -> mlua::Result<i32> {
    i32::try_from(whole(v, what)?).map_err(|_| refused(what, "a whole number of blocks"))
}

/// A `Cell` from three values, each a whole number of blocks.
fn cell3(x: &Value, y: &Value, z: &Value, what: &str) -> mlua::Result<Cell> {
    Ok([axis(x, what)?, axis(y, what)?, axis(z, what)?])
}

/// A `Cell` from a script's `{ x, y, z }` table, read raw.
fn cell_arg(v: &Value, what: &str) -> mlua::Result<Cell> {
    let t = table_arg(v, what)?;
    cell3(
        &t.raw_get::<Value>("x")?,
        &t.raw_get::<Value>("y")?,
        &t.raw_get::<Value>("z")?,
        what,
    )
}

/// A `Vec3` from a script's `{ x, y, z }` table, read raw, as finite numbers.
fn vec3_arg(v: &Value, what: &str) -> mlua::Result<[f64; 3]> {
    let t = table_arg(v, what)?;
    Ok([
        real(&t.raw_get::<Value>("x")?, what)?,
        real(&t.raw_get::<Value>("y")?, what)?,
        real(&t.raw_get::<Value>("z")?, what)?,
    ])
}

/// A search radius in blocks: from 0 to `MAX_RADIUS`.
fn radius_arg(v: &Value, what: &str) -> mlua::Result<f64> {
    let r = real(v, what)?;
    if !(0.0..=MAX_RADIUS).contains(&r) {
        return Err(refused(what, "a radius from 0 to 128 blocks"));
    }
    Ok(r)
}

/// An id: a whole number from 0 to 2^32 - 1.
fn id_arg(v: &Value, what: &str) -> mlua::Result<u32> {
    u32::try_from(whole(v, what)?).map_err(|_| refused(what, "an id from 0 to 4294967295"))
}

/// Half-hearts for `vox.players.damage` and `heal`: a whole number from `SCRIPT_MIN` to `SCRIPT_MAX`
/// (vox_core::health). The judge checks the same range; this refuses it before the call is buffered.
fn half_hearts_arg(v: &Value, what: &str) -> mlua::Result<u8> {
    let n = whole(v, what)?;
    u8::try_from(n)
        .ok()
        .filter(|n| (SCRIPT_MIN..=SCRIPT_MAX).contains(n))
        .ok_or_else(|| refused(what, &format!("expected {SCRIPT_MIN} to {SCRIPT_MAX} half-hearts")))
}

/// A channel: a whole number from 0 to 65535.
fn channel_arg(v: &Value, what: &str) -> mlua::Result<u16> {
    u16::try_from(whole(v, what)?).map_err(|_| refused(what, "a channel from 0 to 65535"))
}

/// The longest string an action takes (in bytes).
const MAX_NAME_ARG: usize = 1024;

/// A string argument, read as text.
fn name_arg(v: &Value, what: &str) -> mlua::Result<String> {
    let Value::String(s) = v else {
        return Err(refused(what, "expected a string"));
    };
    // no block, portal or objective name or notice (140 characters) is longer than this: the
    // length is checked before the bytes are copied out of the VM
    if s.as_bytes().len() > MAX_NAME_ARG {
        return Err(refused(what, "too long"));
    }
    let text = s
        .to_str()
        .map_err(|_| refused(what, "expected a UTF-8 string"))?;
    Ok(String::from(&*text))
}

/// The number of cells in the box `lo..=hi`, or `None` when it is empty (on some axis `hi` is
/// below `lo`). The product saturates: a box that big is refused by the cap anyway.
fn box_cells(lo: Cell, hi: Cell) -> Option<u64> {
    let mut n: u64 = 1;
    for (l, h) in lo.iter().zip(hi.iter()) {
        if h < l {
            return None;
        }
        let span = (i64::from(*h) - i64::from(*l) + 1) as u64;
        n = n.saturating_mul(span);
    }
    Some(n)
}

/// The `vox` table for one call: its functions are made in `scope`, so they expire when the
/// scope ends (a kept reference fails on the next call). It is frozen as it is made.
fn vox_table<'s, 'e: 's>(
    lua: &Lua,
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<Table> {
    let vox = lua.create_table()?;
    vox.raw_set("blocks", blocks_table(lua, scope, call)?)?;
    vox.raw_set("players", players_table(lua, scope, call)?)?;
    vox.raw_set("props", props_table(lua, scope, call)?)?;
    vox.raw_set("world", world_table(lua, scope, call)?)?;
    vox.raw_set("random", random_table(lua, scope, call)?)?;
    vox.raw_set("channel", channel_table(lua, scope, call)?)?;
    vox.raw_set("objective", objective_table(lua, scope, call)?)?;

    let notice = scope.create_function(move |_: &Lua, (text, player): (Value, Value)| {
        let what = "vox.notice";
        let text = name_arg(&text, what)?;
        let player = match player {
            Value::Nil => None,
            v => Some(id_arg(&v, what)?),
        };
        buffer(call, what, Action::Notice { text, player })
    })?;
    vox.raw_set("notice", notice)?;

    let after = scope.create_function(
        move |_: &Lua, (seconds, func, arg): (Value, Value, Value)| {
            let what = "vox.after";
            let seconds = real(&seconds, what)?;
            if !(MIN_AFTER_S..=MAX_AFTER_S).contains(&seconds) {
                return Err(refused(what, "seconds from 0.1 to 3600"));
            }
            let func = name_arg(&func, what)?;
            if func.is_empty() || func.len() > MAX_FUNC {
                return Err(refused(what, "a function name of 1 to 32 bytes"));
            }
            let arg = match arg {
                Value::Nil => None,
                Value::Boolean(b) => Some(Arg::Bool(b)),
                v @ (Value::Number(_) | Value::Integer(_)) => Some(Arg::Number(real(&v, what)?)),
                Value::String(s) => {
                    if s.as_bytes().len() > MAX_AFTER_ARG {
                        return Err(refused(what, "an argument over 64 bytes"));
                    }
                    let text = s
                        .to_str()
                        .map_err(|_| refused(what, "an argument that is not UTF-8"))?;
                    Some(Arg::Text(String::from(&*text)))
                }
                _ => {
                    return Err(refused(
                        what,
                        "an argument that is a boolean, a number or a string",
                    ));
                }
            };
            // Refused past the queue's room: 8 for this trigger, 256 for the world, counting the
            // requests this call has made already (scripting.md, Limits).
            let mine = call.after.borrow().len();
            if call.queued.trigger + mine >= MAX_AFTER_TRIGGER {
                return Err(refused(what, "8 pending for this trigger"));
            }
            if call.queued.world + mine >= MAX_AFTER_WORLD {
                return Err(refused(what, "256 pending in the world"));
            }
            room(call, what)?;
            call.after.borrow_mut().push(After { seconds, func, arg });
            Ok(())
        },
    )?;
    vox.raw_set("after", after)?;

    // Cut and kept, never refused: control characters go, a line past 200 characters is cut, and
    // lines past 8 a call are dropped (scripting.md, Limits).
    let log = scope.create_function(move |_: &Lua, text: Value| {
        let text = name_arg(&text, "vox.log")?;
        let line: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_LOG_CHARS)
            .collect();
        let mut logs = call.logs.borrow_mut();
        if logs.len() < MAX_LOG_LINES {
            logs.push(line);
        }
        Ok(())
    })?;
    vox.raw_set("log", log)?;

    freeze_deep(&vox)?;
    Ok(vox)
}

/// `vox.channel`: `send`.
fn channel_table<'s, 'e: 's>(
    lua: &Lua,
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let send = scope.create_function(move |_: &Lua, (channel, state): (Value, Value)| {
        let what = "vox.channel.send";
        let channel = channel_arg(&channel, what)?;
        let state = whole(&state, what)?;
        buffer(call, what, Action::ChannelSend { channel, state })
    })?;
    t.raw_set("send", send)?;
    Ok(t)
}

/// `vox.objective`: `complete` and `reset`.
fn objective_table<'s, 'e: 's>(
    lua: &Lua,
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let complete = scope.create_function(move |_: &Lua, name: Value| {
        let what = "vox.objective.complete";
        let name = match name {
            Value::Nil => None,
            v => Some(name_arg(&v, what)?),
        };
        buffer(call, what, Action::ObjectiveComplete { name })
    })?;
    t.raw_set("complete", complete)?;
    let reset = scope.create_function(move |_: &Lua, _: ()| {
        buffer(call, "vox.objective.reset", Action::ObjectiveReset)
    })?;
    t.raw_set("reset", reset)?;
    Ok(t)
}

/// `vox.blocks`: `get` and `count`.
fn blocks_table<'s, 'e: 's>(
    lua: &Lua,
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let get = scope.create_function(move |lua: &Lua, (x, y, z): (Value, Value, Value)| {
        let at = cell3(&x, &y, &z, "vox.blocks.get")?;
        match call.host.block(at) {
            Some(name) => Ok(Value::String(lua.create_string(&name)?)),
            None => Ok(Value::Nil),
        }
    })?;
    t.raw_set("get", get)?;
    let count =
        scope.create_function(move |_: &Lua, (min, max, name): (Value, Value, Value)| {
            let what = "vox.blocks.count";
            let lo = cell_arg(&min, what)?;
            let hi = cell_arg(&max, what)?;
            let name = name_arg(&name, what)?;
            // An empty box holds no cells and does no work.
            let Some(cells) = box_cells(lo, hi) else {
                return Ok(0.0);
            };
            // The cap is checked before the work and its charge, so a refused count does not run.
            let read = call.cells.get().saturating_add(cells);
            if read > MAX_CELLS {
                return Err(refused(what, "more than 65,536 cells read in one call"));
            }
            call.cells.set(read);
            call.points.charge(cells / CELLS_PER_POINT)?;
            Ok(call.host.count(lo, hi, &name) as f64)
        })?;
    t.raw_set("count", count)?;
    let set = scope.create_function(
        move |_: &Lua, (x, y, z, name): (Value, Value, Value, Value)| {
            let what = "vox.blocks.set";
            let cell = cell3(&x, &y, &z, what)?;
            let name = name_arg(&name, what)?;
            block_cells(call, what, 1)?;
            buffer(call, what, Action::SetBlock { cell, name })
        },
    )?;
    t.raw_set("set", set)?;
    let fill = scope.create_function(move |_: &Lua, (min, max, name): (Value, Value, Value)| {
        let what = "vox.blocks.fill";
        let lo = cell_arg(&min, what)?;
        let hi = cell_arg(&max, what)?;
        let name = name_arg(&name, what)?;
        let Some(cells) = box_cells(lo, hi) else {
            return Err(refused(what, "min is above max"));
        };
        block_cells(call, what, cells)?;
        buffer(
            call,
            what,
            Action::Fill {
                min: lo,
                max: hi,
                name,
            },
        )
    })?;
    t.raw_set("fill", fill)?;
    Ok(t)
}

/// `vox.players`: `inside` and `near`.
fn players_table<'s, 'e: 's>(
    lua: &Lua,
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let inside = scope
        .create_function(move |lua: &Lua, _: ()| {
            call.points.charge(call.host.players_scan() / ENTITIES_PER_POINT)?;
            players_out(lua, call.host.players_inside())
        })?;
    t.raw_set("inside", inside)?;
    let near = scope.create_function(
        move |lua: &Lua, (x, y, z, r): (Value, Value, Value, Value)| {
            let what = "vox.players.near";
            let at = [real(&x, what)?, real(&y, what)?, real(&z, what)?];
            let r = radius_arg(&r, what)?;
            call.points.charge(call.host.players_scan() / ENTITIES_PER_POINT)?;
            players_out(lua, call.host.players_near(at, r))
        },
    )?;
    t.raw_set("near", near)?;
    let mv = scope.create_function(
        move |_: &Lua, (player, x, y, z): (Value, Value, Value, Value)| {
            let what = "vox.players.move";
            let player = id_arg(&player, what)?;
            let at = [
                real(&x, what)? as f32,
                real(&y, what)? as f32,
                real(&z, what)? as f32,
            ];
            // A finite f64 can be an infinite f32, so the check is made on the f32.
            if !at.iter().all(|v| v.is_finite()) {
                return Err(refused(what, "expected a finite number"));
            }
            buffer(call, what, Action::Move { player, at })
        },
    )?;
    t.raw_set("move", mv)?;
    let through = scope.create_function(move |_: &Lua, (player, portal): (Value, Value)| {
        let what = "vox.players.send_through";
        let player = id_arg(&player, what)?;
        let portal = name_arg(&portal, what)?;
        buffer(call, what, Action::Through { player, portal })
    })?;
    t.raw_set("send_through", through)?;
    let damage = scope.create_function(move |_: &Lua, (player, n): (Value, Value)| {
        let what = "vox.players.damage";
        let player = id_arg(&player, what)?;
        let half_hearts = half_hearts_arg(&n, what)?;
        buffer(call, what, Action::Damage { player, half_hearts })
    })?;
    t.raw_set("damage", damage)?;
    let heal = scope.create_function(move |_: &Lua, (player, n): (Value, Value)| {
        let what = "vox.players.heal";
        let player = id_arg(&player, what)?;
        let half_hearts = half_hearts_arg(&n, what)?;
        buffer(call, what, Action::Heal { player, half_hearts })
    })?;
    t.raw_set("heal", heal)?;
    Ok(t)
}

/// `vox.props`: `get` and `find`.
fn props_table<'s, 'e: 's>(
    lua: &Lua,
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let get = scope.create_function(move |lua: &Lua, id: Value| {
        let id = id_arg(&id, "vox.props.get")?;
        match call.host.prop(id) {
            Some(p) => Ok(Value::Table(prop_table(lua, &p)?)),
            None => Ok(Value::Nil),
        }
    })?;
    t.raw_set("get", get)?;
    let find = scope.create_function(move |lua: &Lua, f: Value| {
        let what = "vox.props.find";
        let f = table_arg(&f, what)?;
        let channel = match f.raw_get::<Value>("channel")? {
            Value::Nil => None,
            v => Some(channel_arg(&v, what)?),
        };
        let near = match f.raw_get::<Value>("near")? {
            Value::Nil => None,
            v => Some(vec3_arg(&v, what)?),
        };
        let radius = match f.raw_get::<Value>("radius")? {
            Value::Nil => None,
            v => Some(radius_arg(&v, what)?),
        };
        // A sphere needs both its centre and its radius; the search is never unbounded.
        let near = match (near, radius) {
            (None, None) => None,
            (Some(at), Some(r)) => Some((at, r)),
            (Some(_), None) => return Err(refused(what, "near needs a radius")),
            (None, Some(_)) => return Err(refused(what, "a radius needs near")),
        };
        call.points.charge(call.host.entities_scan() / ENTITIES_PER_POINT)?;
        props_out(lua, call.host.props_find(&PropFilter { channel, near }))
    })?;
    t.raw_set("find", find)?;
    let set_state = scope.create_function(move |_: &Lua, (id, state): (Value, Value)| {
        let what = "vox.props.set_state";
        let id = id_arg(&id, what)?;
        let state = whole(&state, what)?;
        buffer(
            call,
            what,
            Action::SetPropState {
                prop: EntityId(id),
                state,
            },
        )
    })?;
    t.raw_set("set_state", set_state)?;
    Ok(t)
}

/// `vox.world`: `tick` and `time_of_day`.
fn world_table<'s, 'e: 's>(
    lua: &Lua,
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let tick = scope.create_function(move |_: &Lua, _: ()| Ok(call.host.tick() as f64))?;
    t.raw_set("tick", tick)?;
    let time = scope.create_function(move |_: &Lua, _: ()| Ok(call.host.time_of_day()))?;
    t.raw_set("time_of_day", time)?;
    Ok(t)
}

/// `vox.random`: `float` and `int`, from the call's seeded generator.
fn random_table<'s, 'e: 's>(
    lua: &Lua,
    scope: &'s Scope<'s, 'e>,
    call: &'e Call<'e>,
) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let float = scope.create_function(move |_: &Lua, _: ()| {
        // The top 53 bits, scaled into [0, 1).
        let bits = next_u64(&call.rng) >> 11;
        Ok(bits as f64 / MAX_WHOLE)
    })?;
    t.raw_set("float", float)?;
    let int = scope.create_function(move |_: &Lua, (lo, hi): (Value, Value)| {
        let what = "vox.random.int";
        let lo = whole(&lo, what)?;
        let hi = whole(&hi, what)?;
        if hi < lo {
            return Err(refused(what, "hi is below lo"));
        }
        // Both ends count, as Luau's `math.random(lo, hi)` does.
        let span = i128::from(hi) - i128::from(lo);
        if span > MAX_SPAN {
            return Err(refused(what, "hi - lo is more than 2^31"));
        }
        let n = span as u64 + 1;
        let offset = (next_u64(&call.rng) % n) as i64;
        Ok((lo + offset) as f64)
    })?;
    t.raw_set("int", int)?;
    Ok(t)
}

/// A player's table: `{ id, name, x, y, z }`, with no account id (scripting.md, The call).
fn player_table(lua: &Lua, p: &PlayerInfo) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.raw_set("id", f64::from(p.id))?;
    t.raw_set("name", lua.create_string(&p.name)?)?;
    t.raw_set("x", p.at[0])?;
    t.raw_set("y", p.at[1])?;
    t.raw_set("z", p.at[2])?;
    Ok(t)
}

/// A prop's table: `{ id, state, variant, channel?, x, y, z }` (`vox.props.get`).
fn prop_table(lua: &Lua, p: &PropInfo) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.raw_set("id", f64::from(p.id))?;
    t.raw_set("state", f64::from(p.state))?;
    t.raw_set("variant", f64::from(p.variant))?;
    if let Some(c) = p.channel {
        t.raw_set("channel", f64::from(c))?;
    }
    t.raw_set("x", p.at[0])?;
    t.raw_set("y", p.at[1])?;
    t.raw_set("z", p.at[2])?;
    Ok(t)
}

/// A list of players, sorted by id and cut to `MAX_RESULTS`, as an array table. The sort makes
/// the answer the same whatever order the host gave them in.
fn players_out(lua: &Lua, mut found: Vec<PlayerInfo>) -> mlua::Result<Table> {
    found.sort_by_key(|p| p.id);
    found.truncate(MAX_RESULTS);
    let out = lua.create_table()?;
    for (i, p) in found.iter().enumerate() {
        out.raw_set(i + 1, player_table(lua, p)?)?;
    }
    Ok(out)
}

/// A list of props, sorted by id and cut to `MAX_RESULTS`, as an array table.
fn props_out(lua: &Lua, mut found: Vec<PropInfo>) -> mlua::Result<Table> {
    found.sort_by_key(|p| p.id);
    found.truncate(MAX_RESULTS);
    let out = lua.create_table()?;
    for (i, p) in found.iter().enumerate() {
        out.raw_set(i + 1, prop_table(lua, p)?)?;
    }
    Ok(out)
}

/// The `ev` table: `{ kind, tick, player?, prop?, state?, channel?, arg? }`, frozen.
fn event_table(lua: &Lua, e: &Event) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.raw_set("kind", e.kind.as_str())?;
    t.raw_set("tick", e.tick as f64)?;
    if let Some(p) = &e.player {
        t.raw_set("player", player_table(lua, p)?)?;
    }
    if let Some(p) = e.prop {
        t.raw_set("prop", f64::from(p))?;
    }
    if let Some(s) = e.state {
        t.raw_set("state", f64::from(s))?;
    }
    if let Some(c) = e.channel {
        t.raw_set("channel", f64::from(c))?;
    }
    match &e.arg {
        None => {}
        Some(Arg::Bool(b)) => t.raw_set("arg", *b)?,
        Some(Arg::Number(n)) => t.raw_set("arg", *n)?,
        Some(Arg::Text(s)) => t.raw_set("arg", lua.create_string(s)?)?,
    }
    freeze_deep(&t)?;
    Ok(t)
}

/// The `ctx` table: `{ trigger, params (frozen), state }`, with `ctx` itself frozen and `state`
/// left writable. Returns `ctx` and `state`. The params and the state are checked first; the
/// state is copied from its saved JSON.
fn ctx_table(lua: &Lua, input: &Input<'_>) -> mlua::Result<(Table, Table)> {
    check_params(input.params).map_err(|why| match why {
        EntityWhy::TooBig => refused("ctx.params", "too big"),
        _ => refused("ctx.params", "not a JSON object"),
    })?;
    let params_json: serde_json::Value =
        serde_json::from_str(input.params).map_err(|_| refused("ctx.params", "not JSON"))?;
    let params = json_value(lua, &params_json)?;
    let Value::Table(params) = params else {
        return Err(refused("ctx.params", "not a JSON object"));
    };
    freeze_deep(&params)?;

    check_state_json(input.state).map_err(|why| match why {
        EntityWhy::TooBig => refused("ctx.state", "too big"),
        _ => refused(
            "ctx.state",
            "not a flat table of names to numbers, booleans and strings",
        ),
    })?;
    let state_json: serde_json::Value =
        serde_json::from_str(input.state).map_err(|_| refused("ctx.state", "not JSON"))?;
    let state = lua.create_table()?;
    if let serde_json::Value::Object(map) = &state_json {
        for (k, v) in map {
            state.raw_set(k.as_str(), json_value(lua, v)?)?;
        }
    }

    let ctx = lua.create_table()?;
    ctx.raw_set("trigger", lua.create_string(input.name)?)?;
    ctx.raw_set("params", params)?;
    ctx.raw_set("state", state.clone())?;
    // Only `ctx` itself: its `state` stays writable, and nothing else is frozen with it.
    ctx.set_readonly(true);
    Ok((ctx, state))
}

/// A JSON value as a Luau value: objects and arrays as tables (arrays from 1), `null` as nil.
fn json_value(lua: &Lua, v: &serde_json::Value) -> mlua::Result<Value> {
    Ok(match v {
        serde_json::Value::Null => Value::Nil,
        serde_json::Value::Bool(b) => Value::Boolean(*b),
        serde_json::Value::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
        serde_json::Value::String(s) => Value::String(lua.create_string(s)?),
        serde_json::Value::Array(items) => {
            let t = lua.create_table()?;
            for (i, item) in items.iter().enumerate() {
                t.raw_set(i + 1, json_value(lua, item)?)?;
            }
            Value::Table(t)
        }
        serde_json::Value::Object(map) => {
            let t = lua.create_table()?;
            for (k, item) in map {
                t.raw_set(k.as_str(), json_value(lua, item)?)?;
            }
            Value::Table(t)
        }
    })
}

/// Reads `ctx.state` back, raw, into checked JSON text (scripting.md, The call). A table with a
/// metatable, a nested table, a non-string key or a value that is not a number, boolean or string
/// is refused, and so is anything `check_state_json` refuses. At most 33 keys are read: the 33rd
/// is the refusal, so a huge state costs no more than the cap.
fn read_state(state: &Table) -> mlua::Result<String> {
    plain(state, "ctx.state")?;
    let mut map = serde_json::Map::new();
    for pair in state.pairs::<Value, Value>() {
        let (key, value) = pair?;
        if map.len() >= MAX_STATE_KEYS {
            return Err(refused("ctx.state", "over 32 keys"));
        }
        let Value::String(key) = key else {
            return Err(refused("ctx.state", "a key that is not a name"));
        };
        // The length is read before the text is converted, so a long key costs no copy.
        if key.as_bytes().len() > MAX_FUNC {
            return Err(refused("ctx.state", "a name that is not a Luau name"));
        }
        let key = key
            .to_str()
            .map(|text| String::from(&*text))
            .map_err(|_| refused("ctx.state", "a key that is not a name"))?;
        let value = match value {
            Value::Boolean(b) => serde_json::Value::Bool(b),
            Value::Integer(i) => serde_json::Value::from(i),
            // A whole number is saved as an integer, so `3` is not kept as `3.0`.
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < MAX_WHOLE => {
                serde_json::Value::from(n as i64)
            }
            Value::Number(n) => match serde_json::Number::from_f64(n) {
                Some(n) => serde_json::Value::Number(n),
                None => return Err(refused("ctx.state", "a number that is not finite")),
            },
            Value::String(s) => {
                if s.as_bytes().len() > MAX_STATE_STR {
                    return Err(refused("ctx.state", "a string over 256 bytes"));
                }
                let text = s
                    .to_str()
                    .map_err(|_| refused("ctx.state", "a string that is not UTF-8"))?;
                serde_json::Value::String(String::from(&*text))
            }
            _ => {
                return Err(refused(
                    "ctx.state",
                    "a value that is not a number, boolean or string",
                ));
            }
        };
        map.insert(key, value);
    }
    let json = serde_json::Value::Object(map).to_string();
    check_state_json(&json).map_err(|why| match why {
        EntityWhy::TooBig => refused("ctx.state", "too big"),
        _ => refused("ctx.state", "a name that is not a Luau name"),
    })?;
    Ok(json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::{FailureKind, WORLD_MEMORY};
    use std::collections::{BTreeSet, HashMap};
    use std::time::Duration;
    use vox_core::trigger::{ActionCtx, PropSpot, check_batch};
    use vox_core::world::Bounds;

    const BUDGET: u64 = 1_000_000;

    /// A host with what the tests need: blocks by cell, players, props and their scan sizes.
    #[derive(Default)]
    struct FakeHost {
        tick: u64,
        time: f64,
        blocks: HashMap<Cell, String>,
        players: Vec<PlayerInfo>,
        props: Vec<PropInfo>,
        scanned: u64,
        box_trigger: bool,
        /// the block cells a batch may change, or `None` for no limit
        cell_room: Option<u64>,
        /// the notices a batch may send, or `None` for no limit
        notice_room: Option<usize>,
    }

    fn in_box(at: Cell, lo: Cell, hi: Cell) -> bool {
        at.iter()
            .zip(lo.iter().zip(hi.iter()))
            .all(|(a, (l, h))| a >= l && a <= h)
    }

    fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
        a.iter().zip(b.iter()).map(|(x, y)| (x - y) * (x - y)).sum()
    }

    impl Host for FakeHost {
        fn tick(&self) -> u64 {
            self.tick
        }
        fn time_of_day(&self) -> f64 {
            self.time
        }
        fn block(&self, at: Cell) -> Option<String> {
            self.blocks.get(&at).cloned()
        }
        fn count(&self, min: Cell, max: Cell, name: &str) -> u64 {
            self.blocks
                .iter()
                .filter(|(at, n)| in_box(**at, min, max) && n.as_str() == name)
                .count() as u64
        }
        fn players_inside(&self) -> Vec<PlayerInfo> {
            self.players.clone()
        }
        fn players_near(&self, at: [f64; 3], radius: f64) -> Vec<PlayerInfo> {
            self.players
                .iter()
                .filter(|p| dist2(p.at, at) <= radius * radius)
                .cloned()
                .collect()
        }
        fn players_scan(&self) -> u64 {
            self.scanned
        }
        fn prop(&self, id: u32) -> Option<PropInfo> {
            self.props.iter().find(|p| p.id == id).cloned()
        }
        fn props_find(&self, filter: &PropFilter) -> Vec<PropInfo> {
            self.props
                .iter()
                .filter(|p| filter.channel.is_none_or(|c| p.channel == Some(c)))
                .filter(|p| filter.near.is_none_or(|(at, r)| dist2(p.at, at) <= r * r))
                .cloned()
                .collect()
        }
        fn entities_scan(&self) -> u64 {
            self.scanned
        }

        fn judge(&self, auth: &Authority, actions: &[Action]) -> Result<(), (usize, Denied)> {
            // Blocks not set are air; the ground is what is set and not air.
            let block_at = |c: Cell| {
                self.blocks
                    .get(&c)
                    .cloned()
                    .unwrap_or_else(|| "air".to_owned())
            };
            let ground = |c: Cell| self.blocks.get(&c).is_some_and(|n| n != "air");
            let solid = |n: &str| n != "air";
            let prop = |id: EntityId| {
                self.props.iter().find(|p| p.id == id.0).map(|p| PropSpot {
                    at: p.at.map(|v| v as f32),
                    only_pack: false,
                })
            };
            let player = |id: u32| {
                self.players
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.at.map(|v| v as f32))
            };
            let block_defined = |_: &str| true;
            let portal = |_: &str| true;
            let rate_ok = |_: &Action| true;
            let ctx = ActionCtx {
            scale: vox_core::Scale::Quarter,
                bounds: Bounds::default(),
                plots: &[],
                block_defined: &block_defined,
                ground: &ground,
                block_at: &block_at,
                solid: &solid,
                prop: &prop,
                anchor: None,
                player: &player,
                portal: &portal,
                box_trigger: self.box_trigger,
                rate_ok: &rate_ok,
            };
            check_batch(auth, actions, &ctx)
        }
        fn spend(&self, s: &Spend) -> Result<(), Denied> {
            let cells = self.cell_room.is_some_and(|room| s.cells > room);
            let notices = self.notice_room.is_some_and(|room| s.notices.len() > room);
            if cells || notices {
                return Err(Denied::Rate);
            }
            Ok(())
        }
    }

    fn far() -> Deadline {
        Deadline::after(Duration::from_secs(3600))
    }

    /// Loads `source` as its own instance (its text is its hash).
    fn load(vm: &Vm, source: &str) -> Instance {
        Instance::load(vm, source, source, BUDGET, far())
            .expect("the script loads")
            .0
    }

    fn event(kind: Kind, tick: u64) -> Event {
        Event {
            kind,
            tick,
            player: None,
            prop: None,
            state: None,
            channel: None,
            arg: None,
        }
    }

    /// Who a call is for: the host, the authority that judges it, and what the queue holds.
    struct Who<'a> {
        host: &'a dyn Host,
        auth: &'a Authority,
        queued: Queued,
    }

    /// Calls `func` of `inst` for `who` with `state` and `event`, under `budget` points.
    fn run_as(
        vm: &Vm,
        inst: &Instance,
        who: &Who<'_>,
        func: &str,
        state: &str,
        ev: &Event,
        budget: u64,
    ) -> Result<(Done, Outcome), Failure> {
        let input = Input {
            func,
            name: "trigger one",
            key: "key-1",
            params: r#"{"door":"north","n":3,"list":[1,"a"]}"#,
            state,
            event: ev,
            sim_seed: 7,
            sequence: 11,
            auth: who.auth,
            queued: who.queued,
        };
        call(inst, vm, who.host, &input, budget, far())
    }

    /// Calls `func` of `inst` as the World, with nothing queued.
    fn run(
        vm: &Vm,
        inst: &Instance,
        host: &dyn Host,
        func: &str,
        state: &str,
        ev: &Event,
        budget: u64,
    ) -> Result<(Done, Outcome), Failure> {
        let who = Who {
            host,
            auth: &Authority::World,
            queued: Queued::default(),
        };
        run_as(vm, inst, &who, func, state, ev, budget)
    }

    /// The call's result when it must succeed.
    fn ok(vm: &Vm, inst: &Instance, host: &dyn Host, func: &str, state: &str) -> Done {
        run(vm, inst, host, func, state, &event(Kind::Tick, 5), BUDGET)
            .expect("the call succeeds")
            .0
    }

    /// The text of a call's failure.
    fn fails(vm: &Vm, inst: &Instance, host: &dyn Host, func: &str, state: &str) -> String {
        run(vm, inst, host, func, state, &event(Kind::Tick, 5), BUDGET)
            .expect_err("the call fails")
            .to_string()
    }

    fn state_of(done: &Done) -> serde_json::Value {
        serde_json::from_str(&done.state).expect("the state is JSON")
    }

    fn fake_vm() -> Vm {
        Vm::new(WORLD_MEMORY).expect("a VM")
    }

    #[test]
    fn script_host_block_get_reads_the_world() {
        let vm = fake_vm();
        let mut host = FakeHost::default();
        host.blocks.insert([1, 2, 3], "stone".to_owned());
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             ctx.state.a = vox.blocks.get(1, 2, 3)\n\
             ctx.state.b = vox.blocks.get(9, 9, 9) == nil\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(
            state_of(&done),
            serde_json::json!({"a": "stone", "b": true})
        );
    }

    #[test]
    fn script_host_block_get_refuses_fractions() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(&vm, "function f(ev, ctx) vox.blocks.get(1.5, 0, 0) end");
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("vox.blocks.get"));
    }

    #[test]
    fn script_host_count_reads_the_box_and_charges_cells() {
        let vm = fake_vm();
        let mut host = FakeHost::default();
        host.blocks.insert([0, 0, 0], "gold".to_owned());
        host.blocks.insert([3, 0, 0], "gold".to_owned());
        host.blocks.insert([9, 0, 0], "gold".to_owned());
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             ctx.state.n = vox.blocks.count({x=0,y=0,z=0}, {x=3,y=0,z=0}, \"gold\")\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(state_of(&done)["n"], 2);
    }

    #[test]
    fn script_host_count_charges_one_point_per_256_cells() {
        let vm = fake_vm();
        let host = FakeHost::default();
        // A 64 x 64 x 16 box is 65,536 cells: 256 points, the most a call may read.
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             vox.blocks.count({x=0,y=0,z=0}, {x=63,y=63,z=15}, \"gold\")\n\
             end",
        );
        let (_, out) = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 1), BUDGET)
            .expect("65,536 cells are allowed");
        assert!(out.points >= 256, "charged {} points", out.points);
        // The same box with a 64-point budget is an overrun: the charge is made before the work.
        let err = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 1), 64)
            .expect_err("the budget is too small");
        assert_eq!(err.kind, FailureKind::Overrun);
    }

    #[test]
    fn script_host_count_caps_cells_per_call() {
        let vm = fake_vm();
        let host = FakeHost::default();
        // Two boxes of 40,000 cells each: the second is over the 65,536 a call may read.
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             vox.blocks.count({x=0,y=0,z=0}, {x=99,y=99,z=3}, \"a\")\n\
             vox.blocks.count({x=0,y=0,z=0}, {x=99,y=99,z=3}, \"a\")\n\
             end",
        );
        let msg = fails(&vm, &inst, &host, "f", "{}");
        assert!(msg.contains("65,536"), "{msg}");
    }

    #[test]
    fn script_host_count_of_an_empty_box_is_zero() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             ctx.state.n = vox.blocks.count({x=5,y=0,z=0}, {x=0,y=0,z=0}, \"a\")\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(state_of(&done)["n"], 0);
    }

    #[test]
    fn script_host_players_inside_and_near_read_players() {
        let vm = fake_vm();
        let host = FakeHost {
            players: vec![
                PlayerInfo {
                    id: 9,
                    name: "Ann".to_owned(),
                    at: [1.0, 0.0, 0.0],
                },
                PlayerInfo {
                    id: 2,
                    name: "Bo".to_owned(),
                    at: [0.0, 0.0, 0.0],
                },
                PlayerInfo {
                    id: 5,
                    name: "Cy".to_owned(),
                    at: [100.0, 0.0, 0.0],
                },
            ],
            ..FakeHost::default()
        };
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             local inside = vox.players.inside()\n\
             ctx.state.inside = #inside\n\
             ctx.state.first = inside[1].name\n\
             local near = vox.players.near(0, 0, 0, 5)\n\
             ctx.state.near = #near\n\
             ctx.state.id = near[1].id\n\
             ctx.state.nofrom = near[2].name\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        let s = state_of(&done);
        assert_eq!(s["inside"], 3);
        assert_eq!(s["first"], "Bo");
        assert_eq!(s["near"], 2);
        assert_eq!(s["id"], 2);
        assert_eq!(s["nofrom"], "Ann");
    }

    #[test]
    fn script_host_players_near_refuses_a_radius_over_128() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx) vox.players.near(0, 0, 0, 129) end",
        );
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("radius"));
    }

    #[test]
    fn script_host_players_near_charges_the_scan() {
        let vm = fake_vm();
        // 1,600 entities scanned is 100 points: more than a 50-point budget.
        let host = FakeHost {
            scanned: 1600,
            ..FakeHost::default()
        };
        let inst = load(&vm, "function f(ev, ctx) vox.players.near(0, 0, 0, 4) end");
        let err = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 1), 50)
            .expect_err("the scan is over budget");
        assert_eq!(err.kind, FailureKind::Overrun);
    }

    #[test]
    fn script_host_props_get_and_find_read_props() {
        let vm = fake_vm();
        let host = FakeHost {
            props: vec![
                PropInfo {
                    id: 4,
                    state: 1,
                    variant: 2,
                    channel: Some(7),
                    at: [0.0, 1.0, 0.0],
                },
                PropInfo {
                    id: 1,
                    state: 0,
                    variant: 0,
                    channel: None,
                    at: [50.0, 0.0, 0.0],
                },
                PropInfo {
                    id: 3,
                    state: 2,
                    variant: 0,
                    channel: Some(7),
                    at: [2.0, 0.0, 0.0],
                },
            ],
            ..FakeHost::default()
        };
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             local p = vox.props.get(4)\n\
             ctx.state.state = p.state\n\
             ctx.state.channel = p.channel\n\
             ctx.state.missing = vox.props.get(99) == nil\n\
             local found = vox.props.find({channel = 7})\n\
             ctx.state.found = #found\n\
             ctx.state.first = found[1].id\n\
             local near = vox.props.find({near = {x=0,y=0,z=0}, radius = 4})\n\
             ctx.state.near = #near\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        let s = state_of(&done);
        assert_eq!(s["state"], 1);
        assert_eq!(s["channel"], 7);
        assert_eq!(s["missing"], true);
        assert_eq!(s["found"], 2);
        assert_eq!(s["first"], 3);
        assert_eq!(s["near"], 2);
    }

    #[test]
    fn script_host_props_find_needs_near_and_radius_together() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx) vox.props.find({near = {x=0,y=0,z=0}}) end",
        );
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("needs a radius"));
        let inst = load(&vm, "function g(ev, ctx) vox.props.find({radius = 4}) end");
        assert!(fails(&vm, &inst, &host, "g", "{}").contains("needs near"));
    }

    #[test]
    fn script_host_props_find_charges_the_scan() {
        let vm = fake_vm();
        // 3,200 entities scanned is 200 points.
        let host = FakeHost {
            scanned: 3200,
            ..FakeHost::default()
        };
        let inst = load(&vm, "function f(ev, ctx) vox.props.find({channel = 1}) end");
        let err = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 1), 100)
            .expect_err("the scan is over budget");
        assert_eq!(err.kind, FailureKind::Overrun);
    }

    #[test]
    fn script_host_world_reads_tick_and_time() {
        let vm = fake_vm();
        let host = FakeHost {
            tick: 42,
            time: 15.5,
            ..FakeHost::default()
        };
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             ctx.state.tick = vox.world.tick()\n\
             ctx.state.time = vox.world.time_of_day()\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(
            state_of(&done),
            serde_json::json!({"tick": 42, "time": 15.5})
        );
    }

    #[test]
    fn script_host_random_is_deterministic_for_the_same_inputs() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             ctx.state.a = vox.random.int(0, 1000000000)\n\
             ctx.state.b = vox.random.int(0, 1000000000)\n\
             end",
        );
        let first = ok(&vm, &inst, &host, "f", "{}");
        let second = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(first.state, second.state);
    }

    #[test]
    fn script_host_random_differs_across_ticks() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx) ctx.state.a = vox.random.int(0, 1000000000) end",
        );
        let a = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 5), BUDGET)
            .expect("tick 5")
            .0;
        let b = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 6), BUDGET)
            .expect("tick 6")
            .0;
        assert_ne!(a.state, b.state);
    }

    #[test]
    fn script_host_seed_folds_each_input() {
        let base = seed(7, "key", 5, 11);
        assert_eq!(base, seed(7, "key", 5, 11));
        assert_ne!(base, seed(8, "key", 5, 11));
        assert_ne!(base, seed(7, "kex", 5, 11));
        assert_ne!(base, seed(7, "key", 6, 11));
        assert_ne!(base, seed(7, "key", 5, 12));
        assert_ne!(seed(0, "", 0, 0), 0);
    }

    #[test]
    fn script_host_random_float_is_in_the_unit_interval() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx) ctx.state.x = vox.random.float() end",
        );
        for tick in 0..20 {
            let (done, _) = run(
                &vm,
                &inst,
                &host,
                "f",
                "{}",
                &event(Kind::Tick, tick),
                BUDGET,
            )
            .expect("the call succeeds");
            let x = state_of(&done)["x"].as_f64().expect("a number");
            assert!((0.0..1.0).contains(&x), "{x}");
        }
    }

    #[test]
    fn script_host_random_int_is_inclusive_and_refuses_a_wide_span() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             ctx.state.same = vox.random.int(5, 5)\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(state_of(&done)["same"], 5);
        let inst = load(&vm, "function g(ev, ctx) vox.random.int(2, 1) end");
        assert!(fails(&vm, &inst, &host, "g", "{}").contains("hi is below lo"));
        let inst = load(&vm, "function h(ev, ctx) vox.random.int(0, 2147483649) end");
        assert!(fails(&vm, &inst, &host, "h", "{}").contains("2^31"));
    }

    #[test]
    fn script_host_vox_is_gone_after_the_call() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(&vm, "function f(ev, ctx) ctx.state.n = 1 end");
        ok(&vm, &inst, &host, "f", "{}");
        assert!(inst.env().raw_get::<Value>("vox").expect("a read").is_nil());
        assert!(inst.env().is_readonly(), "the environment is frozen again");
        // A call that fails removes it as well.
        let bad = load(
            &vm,
            "function g(ev, ctx) vox.blocks.get(0, 0, 0) error('no') end",
        );
        assert!(fails(&vm, &bad, &host, "g", "{}").contains("no"));
        assert!(bad.env().raw_get::<Value>("vox").expect("a read").is_nil());
    }

    #[test]
    fn script_host_vox_is_read_only_during_a_call() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(&vm, "function f(ev, ctx) vox.blocks.get = nil end");
        let msg = fails(&vm, &inst, &host, "f", "{}");
        assert!(msg.contains("readonly"), "{msg}");
    }

    #[test]
    fn script_host_scoped_functions_expire() {
        let vm = fake_vm();
        let mut host = FakeHost::default();
        host.blocks.insert([0, 0, 0], "stone".to_owned());
        let inst = load(
            &vm,
            "local kept\n\
             function grab(ev, ctx) kept = vox.blocks.get end\n\
             function read_later(ev, ctx) ctx.state.v = kept(0, 0, 0) end",
        );
        ok(&vm, &inst, &host, "grab", "{}");
        // The reference kept from an earlier call is dead: an error, not a read of the world.
        assert!(!fails(&vm, &inst, &host, "read_later", "{}").is_empty());
    }

    #[test]
    fn script_host_ev_and_ctx_carry_the_call() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             ctx.state.kind = ev.kind\n\
             ctx.state.name = ctx.trigger\n\
             ctx.state.who = ev.player.name\n\
             ctx.state.door = ctx.params.door\n\
             ctx.state.second = ctx.params.list[2]\n\
             ctx.state.ch = ev.channel\n\
             end",
        );
        let mut ev = event(Kind::Enter, 3);
        ev.player = Some(PlayerInfo {
            id: 1,
            name: "Ann".to_owned(),
            at: [0.0; 3],
        });
        ev.channel = Some(4);
        let (done, _) = run(&vm, &inst, &host, "f", "{}", &ev, BUDGET).expect("the call succeeds");
        assert_eq!(
            state_of(&done),
            serde_json::json!({
                "kind": "enter",
                "name": "trigger one",
                "who": "Ann",
                "door": "north",
                "second": "a",
                "ch": 4
            })
        );
    }

    #[test]
    fn script_host_params_are_frozen() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(&vm, "function f(ev, ctx) ctx.params.door = 'south' end");
        assert!(!fails(&vm, &inst, &host, "f", "{}").is_empty());
        let inst = load(&vm, "function g(ev, ctx) ctx.params.list[1] = 0 end");
        assert!(!fails(&vm, &inst, &host, "g", "{}").is_empty());
    }

    #[test]
    fn script_host_state_round_trips() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             ctx.state.n = ctx.state.n + 1\n\
             ctx.state.on = true\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", r#"{"n":1,"s":"x"}"#);
        assert_eq!(
            state_of(&done),
            serde_json::json!({"n": 2, "s": "x", "on": true})
        );
        // The saved text is the checked text, and it reads back the same way next time.
        let again = ok(&vm, &inst, &host, "f", &done.state);
        assert_eq!(state_of(&again)["n"], 3);
    }

    #[test]
    fn script_host_state_refuses_a_nested_table() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(&vm, "function f(ev, ctx) ctx.state.t = {1} end");
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("ctx.state"));
    }

    #[test]
    fn script_host_state_refuses_a_metatable() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx) setmetatable(ctx.state, {__index = function() return 1 end}) end",
        );
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("metatable"));
    }

    #[test]
    fn script_host_state_refuses_too_many_keys() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             for i = 1, 33 do ctx.state['k' .. i] = i end\n\
             end",
        );
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("32 keys"));
    }

    #[test]
    fn script_host_state_refuses_a_long_string() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx) ctx.state.s = string.rep('a', 300) end",
        );
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("256"));
    }

    #[test]
    fn script_host_state_refuses_a_bad_name() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(&vm, "function f(ev, ctx) ctx.state['2x'] = 1 end");
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("ctx.state"));
    }

    #[test]
    fn script_host_state_is_not_saved_on_failure() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(&vm, "function f(ev, ctx) ctx.state.n = 9 error('stop') end");
        let err = run(
            &vm,
            &inst,
            &host,
            "f",
            r#"{"n":1}"#,
            &event(Kind::Tick, 1),
            BUDGET,
        );
        assert!(err.is_err());
    }

    /// A host with a block, a player to move and a prop to set, for the action tests.
    fn action_host() -> FakeHost {
        let mut blocks = HashMap::new();
        blocks.insert([6, 0, 6], "stone".to_owned());
        FakeHost {
            blocks,
            players: vec![PlayerInfo {
                id: 3,
                name: "Ann".to_owned(),
                at: [6.0, 1.0, 5.0],
            }],
            props: vec![PropInfo {
                id: 4,
                state: 0,
                variant: 0,
                channel: Some(7),
                at: [0.0, 1.0, 0.0],
            }],
            ..FakeHost::default()
        }
    }

    #[test]
    fn script_host_actions_buffer_their_fields() {
        let vm = fake_vm();
        let host = action_host();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             vox.props.set_state(4, 2)\n\
             vox.channel.send(7, 1)\n\
             vox.notice('hi', 3)\n\
             vox.players.move(3, 6.5, 1, 6.5)\n\
             vox.players.send_through(3, 'north')\n\
             vox.objective.complete('boss')\n\
             vox.objective.reset()\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(
            done.actions,
            vec![
                Action::SetPropState {
                    prop: EntityId(4),
                    state: 2
                },
                Action::ChannelSend {
                    channel: 7,
                    state: 1
                },
                Action::Notice {
                    text: "hi".to_owned(),
                    player: Some(3)
                },
                Action::Move {
                    player: 3,
                    at: [6.5, 1.0, 6.5]
                },
                Action::Through {
                    player: 3,
                    portal: "north".to_owned()
                },
                Action::ObjectiveComplete {
                    name: Some("boss".to_owned())
                },
                Action::ObjectiveReset,
            ]
        );
    }

    #[test]
    fn script_host_set_and_fill_buffer_their_boxes() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             vox.blocks.set(1, 2, 3, 'stone')\n\
             vox.blocks.fill({x=0,y=0,z=0}, {x=1,y=0,z=0}, 'gold')\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(
            done.actions,
            vec![
                Action::SetBlock {
                    cell: [1, 2, 3],
                    name: "stone".to_owned()
                },
                Action::Fill {
                    min: [0, 0, 0],
                    max: [1, 0, 0],
                    name: "gold".to_owned()
                },
            ]
        );
    }

    #[test]
    fn script_host_actions_refuse_bad_arguments() {
        let vm = fake_vm();
        let host = action_host();
        let cases = [
            ("vox.blocks.set(1.5, 0, 0, 'a')", "vox.blocks.set"),
            (
                "vox.blocks.fill({x=2,y=0,z=0}, {x=1,y=0,z=0}, 'a')",
                "above",
            ),
            ("vox.props.set_state(-1, 1)", "vox.props.set_state"),
            ("vox.channel.send(70000, 1)", "vox.channel.send"),
            ("vox.players.move(3, 0/0, 1, 1)", "finite"),
            ("vox.notice(5)", "vox.notice"),
            ("vox.objective.complete(5)", "vox.objective.complete"),
        ];
        for (i, (src, want)) in cases.iter().enumerate() {
            let inst = load(&vm, &format!("function f(ev, ctx) {src} end"));
            let msg = fails(&vm, &inst, &host, "f", "{}");
            assert!(msg.contains(want), "case {i}: {msg}");
        }
    }

    #[test]
    fn script_host_judge_refusal_applies_nothing() {
        let vm = fake_vm();
        let host = action_host();
        // The third of four actions names a prop that is not there, so the call fails and hands
        // back no actions: the first two are not applied either.
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             vox.blocks.set(1, 0, 0, 'stone')\n\
             vox.blocks.set(2, 0, 0, 'stone')\n\
             vox.props.set_state(99, 1)\n\
             vox.blocks.set(3, 0, 0, 'stone')\n\
             end",
        );
        let msg = fails(&vm, &inst, &host, "f", "{}");
        assert!(msg.contains("vox.props.set_state"), "{msg}");
        assert!(msg.contains("no such prop"), "{msg}");
        let res = run(&vm, &inst, &host, "f", "{}", &event(Kind::Tick, 5), BUDGET);
        assert!(res.is_err(), "a refused batch is not handed back");
    }

    #[test]
    fn script_host_pack_refuses_block_edits() {
        let vm = fake_vm();
        let host = action_host();
        let auth = Authority::Pack {
            pack: "pack-a".to_owned(),
        };
        let who = Who {
            host: &host,
            auth: &auth,
            queued: Queued::default(),
        };
        for src in [
            "function f(ev, ctx) vox.blocks.set(1, 0, 0, 'stone') end",
            "function f(ev, ctx) vox.blocks.fill({x=0,y=0,z=0}, {x=1,y=0,z=0}, 'stone') end",
        ] {
            let inst = load(&vm, src);
            let err = run_as(&vm, &inst, &who, "f", "{}", &event(Kind::Tick, 5), BUDGET)
                .expect_err("a pack may not edit blocks")
                .to_string();
            assert!(err.contains("not allowed"), "{err}");
        }
    }

    #[test]
    fn script_host_rate_refusal_applies_nothing() {
        let vm = fake_vm();
        let mut host = action_host();
        host.cell_room = Some(2);
        // Three cells would change and the room is two: the whole batch is refused.
        let inst = load(
            &vm,
            "function f(ev, ctx) vox.blocks.fill({x=0,y=0,z=0}, {x=2,y=0,z=0}, 'gold') end",
        );
        let msg = fails(&vm, &inst, &host, "f", "{}");
        assert!(msg.contains("rate limit"), "{msg}");
        // A set that changes nothing is no change, so it is not charged and succeeds.
        let same = load(
            &vm,
            "function g(ev, ctx) vox.blocks.set(6, 0, 6, 'stone') end",
        );
        let done = ok(&vm, &same, &host, "g", "{}");
        assert_eq!(done.actions.len(), 1);
    }

    #[test]
    fn script_host_notice_rate_refusal_applies_nothing() {
        let vm = fake_vm();
        let mut host = action_host();
        host.notice_room = Some(0);
        let inst = load(&vm, "function f(ev, ctx) vox.notice('hi', 3) end");
        let msg = fails(&vm, &inst, &host, "f", "{}");
        assert!(msg.contains("rate limit"), "{msg}");
    }

    #[test]
    fn script_host_actions_cap_32_a_call() {
        let vm = fake_vm();
        let host = action_host();
        let inst = load(
            &vm,
            "function f(ev, ctx) for i = 1, 32 do vox.channel.send(7, 1) end end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(done.actions.len(), 32);
        let inst = load(
            &vm,
            "function g(ev, ctx) for i = 1, 33 do vox.channel.send(7, 1) end end",
        );
        let msg = fails(&vm, &inst, &host, "g", "{}");
        assert!(msg.contains("32 actions"), "{msg}");
    }

    #[test]
    fn script_host_block_cells_cap_512_a_call() {
        let vm = fake_vm();
        let host = FakeHost::default();
        // A 8 x 8 x 8 box is 512 cells: the most a call may ask to change.
        let inst = load(
            &vm,
            "function f(ev, ctx) vox.blocks.fill({x=0,y=0,z=0}, {x=7,y=7,z=7}, 'gold') end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(done.actions.len(), 1);
        // One more cell is past the cap, whether it is a set or part of a larger fill.
        let inst = load(
            &vm,
            "function g(ev, ctx)\n\
             vox.blocks.fill({x=0,y=0,z=0}, {x=7,y=7,z=7}, 'gold')\n\
             vox.blocks.set(0, 0, 0, 'gold')\n\
             end",
        );
        let msg = fails(&vm, &inst, &host, "g", "{}");
        assert!(msg.contains("512"), "{msg}");
        let inst = load(
            &vm,
            "function h(ev, ctx) vox.blocks.fill({x=0,y=0,z=0}, {x=5,y=9,z=9}, 'gold') end",
        );
        assert!(fails(&vm, &inst, &host, "h", "{}").contains("512"));
    }

    #[test]
    fn script_host_notices_moves_and_doorways_cap_4_a_call() {
        let vm = fake_vm();
        let host = action_host();
        for (src, what) in [
            ("vox.notice('a', 3)", "vox.notice"),
            ("vox.players.move(3, 6.5, 1, 6.5)", "vox.players.move"),
            (
                "vox.players.send_through(3, 'north')",
                "vox.players.send_through",
            ),
            ("vox.players.damage(3, 5)", "vox.players.damage"),
            ("vox.players.heal(3, 5)", "vox.players.heal"),
        ] {
            // Four are a call's most; the fifth is refused as it is asked for.
            let inst = load(
                &vm,
                &format!("function g(ev, ctx) for i = 1, 5 do {src} end end"),
            );
            let msg = fails(&vm, &inst, &host, "g", "{}");
            assert!(
                msg.contains("4 of this action") && msg.contains(what),
                "{what}: {msg}"
            );
        }
    }

    #[test]
    fn health_script_damage_and_heal_buffer_their_amounts() {
        let vm = fake_vm();
        let host = action_host();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             vox.players.damage(3, 5)\n\
             vox.players.heal(3, 2.0)\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(
            done.actions,
            vec![
                Action::Damage {
                    player: 3,
                    half_hearts: 5
                },
                Action::Heal {
                    player: 3,
                    half_hearts: 2
                },
            ]
        );
        // four of each kind in one call are both allowed: each kind has its own 4
        let inst = load(
            &vm,
            "function f(ev, ctx) for i = 1, 4 do vox.players.damage(3, 1) vox.players.heal(3, 1) end end",
        );
        assert_eq!(ok(&vm, &inst, &host, "f", "{}").actions.len(), 8);
        for (src, want) in [
            ("vox.players.damage(3, 0)", "1 to 20"),
            ("vox.players.heal(3, 21)", "1 to 20"),
            ("vox.players.damage(3, 2.5)", "whole number"),
            ("vox.players.heal(-1, 2)", "vox.players.heal"),
        ] {
            let inst = load(&vm, &format!("function f(ev, ctx) {src} end"));
            let msg = fails(&vm, &inst, &host, "f", "{}");
            assert!(msg.contains(want), "{src}: {msg}");
        }
    }

    #[test]
    fn health_script_pack_may_not_hurt_or_heal() {
        let vm = fake_vm();
        let host = action_host();
        let auth = Authority::Pack {
            pack: "pack-a".to_owned(),
        };
        let who = Who {
            host: &host,
            auth: &auth,
            queued: Queued::default(),
        };
        for src in [
            "function f(ev, ctx) vox.players.damage(3, 5) end",
            "function f(ev, ctx) vox.players.heal(3, 5) end",
        ] {
            let inst = load(&vm, src);
            let err = run_as(&vm, &inst, &who, "f", "{}", &event(Kind::Tick, 5), BUDGET)
                .expect_err("a pack may not hurt or heal")
                .to_string();
            assert!(err.contains("not allowed"), "{err}");
        }
    }

    #[test]
    fn script_host_after_buffers_its_requests() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             vox.after(1.5, 'later', 'x')\n\
             vox.after(2, 'again')\n\
             vox.after(3, 'flag', true)\n\
             vox.after(4, 'count', 7)\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(
            done.after,
            vec![
                After {
                    seconds: 1.5,
                    func: "later".to_owned(),
                    arg: Some(Arg::Text("x".to_owned())),
                },
                After {
                    seconds: 2.0,
                    func: "again".to_owned(),
                    arg: None,
                },
                After {
                    seconds: 3.0,
                    func: "flag".to_owned(),
                    arg: Some(Arg::Bool(true)),
                },
                After {
                    seconds: 4.0,
                    func: "count".to_owned(),
                    arg: Some(Arg::Number(7.0)),
                },
            ]
        );
    }

    #[test]
    fn script_host_after_refuses_bad_requests() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let cases = [
            ("vox.after(0.05, 'f')", "seconds"),
            ("vox.after(3601, 'f')", "seconds"),
            ("vox.after(1, '')", "function name"),
            ("vox.after(1, 'f', string.rep('a', 65))", "64 bytes"),
            ("vox.after(1, 'f', {})", "boolean, a number or a string"),
        ];
        for (i, (src, want)) in cases.iter().enumerate() {
            let inst = load(&vm, &format!("function f(ev, ctx) {src} end"));
            let msg = fails(&vm, &inst, &host, "f", "{}");
            assert!(msg.contains(want), "case {i}: {msg}");
        }
    }

    #[test]
    fn script_host_after_caps_the_queue_per_trigger_and_per_world() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx) vox.after(1, 'a') vox.after(1, 'a') end",
        );
        // Seven pending for this trigger leave one room: the second request is refused.
        let seven = Who {
            host: &host,
            auth: &Authority::World,
            queued: Queued {
                trigger: 7,
                world: 7,
            },
        };
        let msg = run_as(&vm, &inst, &seven, "f", "{}", &event(Kind::Tick, 5), BUDGET)
            .expect_err("the trigger's queue is full")
            .to_string();
        assert!(msg.contains("8 pending"), "{msg}");
        // Two pending for the world with 255 pending leave one room: the second is refused.
        let full = Who {
            host: &host,
            auth: &Authority::World,
            queued: Queued {
                trigger: 0,
                world: 255,
            },
        };
        let msg = run_as(&vm, &inst, &full, "f", "{}", &event(Kind::Tick, 5), BUDGET)
            .expect_err("the world's queue is full")
            .to_string();
        assert!(msg.contains("256 pending"), "{msg}");
        // With room to spare, both requests are kept.
        let room = Who {
            host: &host,
            auth: &Authority::World,
            queued: Queued {
                trigger: 6,
                world: 254,
            },
        };
        let (done, _) = run_as(&vm, &inst, &room, "f", "{}", &event(Kind::Tick, 5), BUDGET)
            .expect("two requests fit");
        assert_eq!(done.after.len(), 2);
    }

    #[test]
    fn script_host_log_keeps_8_lines_of_200_characters() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx)\n\
             vox.log(string.rep('a', 300))\n\
             for i = 1, 8 do vox.log('b') end\n\
             end",
        );
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(done.logs.len(), 8);
        assert_eq!(done.logs[0].chars().count(), 200);
        assert_eq!(done.logs[1], "b");
    }

    #[test]
    fn script_host_log_strips_control_characters() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(&vm, "function f(ev, ctx) vox.log('a\\nb\\tc') end");
        let done = ok(&vm, &inst, &host, "f", "{}");
        assert_eq!(done.logs, vec!["abc".to_owned()]);
        let bad = load(&vm, "function g(ev, ctx) vox.log(5) end");
        assert!(fails(&vm, &bad, &host, "g", "{}").contains("expected a string"));
    }

    #[test]
    fn script_host_vox_is_not_left_by_load() {
        let vm = fake_vm();
        let inst = load(&vm, "function f(ev, ctx) end");
        assert!(inst.env().raw_get::<Value>("vox").expect("a read").is_nil());
    }

    #[test]
    fn script_host_whole_numbers_stop_at_2_to_the_53() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx) vox.props.get(9007199254740994) end",
        );
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("whole number"));
    }

    #[test]
    fn script_host_state_refuses_a_long_name_before_copying_it() {
        let vm = fake_vm();
        let host = FakeHost::default();
        let inst = load(
            &vm,
            "function f(ev, ctx) ctx.state[string.rep('k', 33)] = 1 end",
        );
        assert!(fails(&vm, &inst, &host, "f", "{}").contains("Luau name"));
    }

    /// The function paths a definition file declares under `declare vox`, as `group.name` (a
    /// function at the top is just `name`). Read line by line: `name: (` is a function, `name: {`
    /// opens a table, and braces are counted, so a type inside a signature closes nothing early.
    fn declared_paths(src: &str) -> Result<BTreeSet<String>, String> {
        let mut out = BTreeSet::new();
        let mut groups: Vec<String> = Vec::new();
        let mut depth: i64 = 0;
        let mut started = false;
        for raw in src.lines() {
            // A `--` comment ends a line; no declaration has `--` in it.
            let line = raw.split("--").next().unwrap_or("").trim();
            if !started {
                if line.starts_with("declare vox:") {
                    started = true;
                } else {
                    continue;
                }
            }
            if let Some((name, rest)) = line.split_once(':') {
                let name = name.trim();
                let rest = rest.trim();
                let plain = !name.is_empty()
                    && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
                if plain {
                    if rest.starts_with('(') {
                        let mut path = groups.join(".");
                        if !groups.is_empty() {
                            path.push('.');
                        }
                        path.push_str(name);
                        out.insert(path);
                    } else if rest.starts_with('{') {
                        groups.push(name.to_owned());
                    }
                }
            }
            depth += line.matches('{').count() as i64 - line.matches('}').count() as i64;
            // A table's group ends when its brace closes.
            while !groups.is_empty() && groups.len() as i64 >= depth {
                groups.pop();
            }
            if started && depth == 0 {
                break;
            }
        }
        if !started || depth != 0 {
            return Err("no closed `declare vox` table".to_owned());
        }
        Ok(out)
    }

    #[test]
    fn script_host_definition_file_matches() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/scripting/vox.d.luau");
        let src = std::fs::read_to_string(path).expect("the definition file is read");
        let declared = declared_paths(&src).expect("the definition file parses");
        assert!(declared.contains("blocks.set") && declared.contains("log"));

        // A script walks the `vox` table with pairs during a call and writes each entry to its
        // state as "path:type", under keys p1, p2, ... (names the state accepts).
        let vm = fake_vm();
        let inst = load(
            &vm,
            "function walk(ev, ctx)\n\
             local n = 0\n\
             for group, entry in pairs(vox) do\n\
             if type(entry) == 'table' then\n\
             for name, f in pairs(entry) do\n\
             n = n + 1\n\
             ctx.state['p' .. n] = group .. '.' .. name .. ':' .. type(f)\n\
             end\n\
             else\n\
             n = n + 1\n\
             ctx.state['p' .. n] = group .. ':' .. type(entry)\n\
             end\n\
             end\n\
             end",
        );
        let done = ok(&vm, &inst, &FakeHost::default(), "walk", "{}");
        let state = state_of(&done);
        let mut registered = BTreeSet::new();
        for entry in state.as_object().expect("a state object").values() {
            let text = entry.as_str().expect("a string");
            let (name, kind) = text.split_once(':').expect("path:type");
            assert_eq!(kind, "function", "vox.{name} is not a function");
            registered.insert(name.to_owned());
        }
        assert!(registered.contains("blocks.set") && registered.contains("log"));
        let only_declared: Vec<&String> = declared.difference(&registered).collect();
        let only_registered: Vec<&String> = registered.difference(&declared).collect();
        assert!(
            only_declared.is_empty() && only_registered.is_empty(),
            "declared but not registered: {only_declared:?}; registered but not declared: {only_registered:?}"
        );
    }
}
