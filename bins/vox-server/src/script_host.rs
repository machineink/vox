//! The host side of a trigger's call (scripting.md, "Host API" and "The call"): the `Host` trait the
//! world implements for the reads, the per-call `vox` table that `Lua::scope` lends to the script,
//! the `ev` and `ctx` tables, the check of `ctx.state` after the call, the seeded generator behind
//! `vox.random`, and the actions: each appends to the call's buffer, and `vox.after` and `vox.log`
//! are kept for the caller. On `Ok` the buffer is judged as one batch (`Host::judge`) and its rate
//! asked once (`Host::spend`). Nothing is applied here: `Done` hands the judged actions back.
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

/// Cells a call may read in all, every count added up; the cells per point a `count` charges; the
/// entities per point a search charges for those it scanned (scripting.md, Budgets and caps).
pub(crate) const MAX_CELLS: u64 = 65_536;
const CELLS_PER_POINT: u64 = 256;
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

/// `vox.after`'s delay in seconds (0.1 to 3600) and the most bytes of its string argument
/// (scripting.md, Host API).
const MIN_AFTER_S: f64 = 0.1;
const MAX_AFTER_S: f64 = 3600.0;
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
    /// What the world's laws say of `verb` for a player: (effect, reason). `vox.rules.ask`.
    fn ask_law(&self, _verb: &str, _player: u32) -> Option<(String, String)> { None }
    /// What a player owes in a currency (`vox.rules.owed`): fines the laws recorded and nothing paid.
    fn owed(&self, _player: u32, _currency: &str) -> u64 { 0 }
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
    Verb, // a law's hook is asked (`verdict.rs`)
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
            Kind::Verb => "verb",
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
    pub(crate) verdict: Option<verdict::HookVerdict>,
    pub(crate) settles: Vec<(u32, String, u64)>,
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
    verdict: RefCell<Option<verdict::HookVerdict>>,
    settles: RefCell<Vec<(u32, String, u64)>>,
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
                verdict: RefCell::new(None),
                settles: RefCell::new(Vec::new()),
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
                            verdict: call.verdict.take(),
                            settles: call.settles.take(),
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
    vox.raw_set("verdict", verdict::function(scope, call)?)?;
    vox.raw_set("rules", verdict::rules_table(lua, scope, call)?)?;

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

pub(crate) mod verdict;

#[cfg(test)]
mod tests;
