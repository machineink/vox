//! The scripts' view of the world: budgets and caps, ScriptView and its host API, buckets, and the helpers the script calls use (moved verbatim from world.rs, G2).

use super::*;

/// Thread CPU time the scripts may take in one tick, shared by all its calls (scripting.md, Budgets).
pub(super) const SCRIPT_TICK_BUDGET: std::time::Duration = std::time::Duration::from_millis(2);

/// The budget the tests that are not about timing give their world (`WorldState::script_budget`):
/// a debug build can spend more than 2 ms of CPU on a first compile, which says nothing about a trigger.
#[cfg(test)]
pub(super) const ROOMY_BUDGET: std::time::Duration = std::time::Duration::from_secs(5);
/// Most triggers one zone holds, and most in the world (scripting.md, Where it lives).
pub(super) const MAX_TRIGGERS_PER_ZONE: usize = 64;
pub(super) const MAX_TRIGGERS_PER_WORLD: usize = 256;
/// Most of the world's triggers that are timers (scripting.md, Budgets).
pub(super) const MAX_TIMERS_PER_WORLD: usize = 64;
/// Most players or props one host read returns (scripting.md, Host API).
pub(super) const MAX_HOST_RESULTS: usize = 64;
/// How often refused script events are logged.
pub(super) const SCRIPT_LOG_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// Rate buckets kept at once: one per authority for block cells. A new key past the cap is refused
/// while every kept bucket still owes tokens; a bucket that has refilled is dropped first (it is the
/// same as a fresh one), so the map does not stay full for good.
pub(super) const MAX_SCRIPT_BUCKETS: usize = 256;
/// Notice buckets kept at once: one per player who has been sent a script's notice. Pruned as
/// `MAX_SCRIPT_BUCKETS` is.
pub(super) const MAX_NOTICE_BUCKETS: usize = 256;

/// The world as a script call reads it (scripting.md, Host API). It borrows the world for one call:
/// the reads, the judge of a call's actions, and the rate buckets `spend` takes from. The actions a
/// call asks for are not in here.
pub(super) struct ScriptView<'a> {
    pub(super) world: &'a World,
    /// the world itself, for what the judge takes from it (packs, props, plots, portals, buckets)
    pub(super) state: &'a WorldState,
    pub(super) players: &'a [(script_host::PlayerInfo, Option<[f32; 3]>)],
    pub(super) entities: &'a Entities,
    /// whose rights judge the call's actions (scripting.md, Authority)
    pub(super) auth: &'a vox_core::trigger::Authority,
    pub(super) tick: u64,
    pub(super) time: f64,
    /// the box of the trigger being called, if it watches one
    pub(super) boxed: Option<([i32; 3], [i32; 3])>,
    /// the bound prop's position, for a pack trigger: its 16 m rule is measured from it
    pub(super) anchor: Option<[f32; 3]>,
}

impl ScriptView<'_> {
    /// The name of block `id`. Block 0 is air, and `names[i]` is block `i + 1`; a hole in the merged
    /// palette (an empty name) is no block.
    pub(super) fn block_name(&self, id: u16) -> Option<&str> {
        if id == 0 {
            return Some("air");
        }
        self.state
            .block_names()
            .get(usize::from(id) - 1)
            .map(String::as_str)
            .filter(|n| !n.is_empty())
    }

    /// The id of the block called `name`: the inverse of `block_name`.
    pub(super) fn block_id(&self, name: &str) -> Option<u16> {
        self.state.block_of(name)
    }

    /// A prop as the judge sees it: its position in blocks, and whether only a pack defines it.
    pub(super) fn prop_spot(
        &self,
        id: vox_core::entity::EntityId,
    ) -> Option<vox_core::trigger::PropSpot> {
        match self.entities.map.get(&id) {
            Some((_, Component::Prop(p))) => {
                let per = f64::from(vox_core::entity::PROP_UNITS_PER_BLOCK);
                // only the Pack authority's own pack counts: a prop only another pack defines is not
                // one this pack's trigger may watch
                let only_pack = matches!(self.auth, vox_core::trigger::Authority::Pack { pack }
                    if self.state.props.pack_only(&p.prop) == Some(pack.as_str()));
                Some(vox_core::trigger::PropSpot {
                    at: p.at.map(|c| (f64::from(c) / per) as f32),
                    only_pack,
                })
            }
            _ => None,
        }
    }
}

/// The rate buckets the scripts draw on (scripting.md, Block edits and Notices): one per authority
/// for block cells (`None` is the World's), one world-wide for cells, and one per player for notices.
/// They are sized as a player's own, so a script cannot outrun a player.
#[derive(Default)]
pub(crate) struct ScriptBuckets {
    pub(crate) authority: std::collections::BTreeMap<Option<u64>, Kept>,
    pub(crate) world: Option<Kept>,
    pub(crate) notices: std::collections::BTreeMap<u32, Kept>,
}

/// A rate bucket, when it was last taken from, and how long it takes to refill to its burst. Once
/// `refill` seconds have passed since `last`, it holds its burst: the same as a fresh one.
#[derive(Clone)]
pub(crate) struct Kept {
    pub(super) bucket: Bucket,
    pub(super) last: f64,
    pub(super) refill: f64,
}

impl Kept {
    pub(super) fn new(bucket: Bucket, refill: f64) -> Kept {
        Kept {
            bucket,
            last: f64::NEG_INFINITY,
            refill,
        }
    }

    /// Whether it still owes tokens at `now` (so it must be kept in its map).
    pub(super) fn owing(&self, now: f64) -> bool {
        now - self.last < self.refill
    }

    /// Takes `n` tokens at `now`, all or none, as `Bucket::take_n` does.
    pub(super) fn take_n(&mut self, now: f64, n: f32) -> bool {
        self.last = now;
        self.bucket.take_n(now, n)
    }
}

impl ScriptBuckets {
    /// Takes `cells` block cells from `who`'s bucket and the world's, and `notices` (a count per
    /// player) from each player's. All or none: when any bucket lacks the room, nothing is taken.
    pub(crate) fn take(
        &mut self,
        now: f64,
        who: Option<u64>,
        cells: u64,
        notices: &std::collections::BTreeMap<u32, u32>,
    ) -> Result<(), vox_core::trigger::Denied> {
        use vox_core::trigger::Denied;
        // a bucket that has refilled is the same as a fresh one, so it goes first: a full map then
        // holds only buckets that still owe tokens
        self.authority.retain(|_, k| k.owing(now));
        self.notices.retain(|_, k| k.owing(now));
        // copies, kept only once every one of them has had the room
        let mut kept_cells = None;
        if cells > 0 {
            let new_key = usize::from(!self.authority.contains_key(&who));
            if self.authority.len() + new_key > MAX_SCRIPT_BUCKETS {
                return Err(Denied::Rate);
            }
            let mut auth = self
                .authority
                .get(&who)
                .cloned()
                .unwrap_or_else(cell_bucket);
            let mut world = self.world.clone().unwrap_or_else(cell_bucket);
            let n = cells as f32;
            if !auth.take_n(now, n) || !world.take_n(now, n) {
                return Err(Denied::Rate);
            }
            kept_cells = Some((auth, world));
        }
        // every player not yet in the map needs a new key, counted before any is made
        let new_people = notices
            .keys()
            .filter(|id| !self.notices.contains_key(id))
            .count();
        if self.notices.len() + new_people > MAX_NOTICE_BUCKETS {
            return Err(Denied::Rate);
        }
        let mut people = Vec::with_capacity(notices.len());
        for (&id, &n) in notices {
            let mut b = self.notices.get(&id).cloned().unwrap_or_else(notice_bucket);
            if !b.take_n(now, n as f32) {
                return Err(Denied::Rate);
            }
            people.push((id, b));
        }
        if let Some((auth, world)) = kept_cells {
            self.authority.insert(who, auth);
            self.world = Some(world);
        }
        self.notices.extend(people);
        Ok(())
    }
}

/// Block cells: a player's fill rate and burst (`FILL_CELLS_PER_MINUTE`, `MAX_FILL_CELLS`). The
/// bucket is full again `burst / rate` seconds after its last take.
pub(super) fn cell_bucket() -> Kept {
    let rate = FILL_CELLS_PER_MINUTE as f32 / 60.0;
    Kept::new(
        Bucket::new(rate, MAX_FILL_CELLS as f32),
        f64::from(MAX_FILL_CELLS as f32) / f64::from(rate),
    )
}

/// Notices: 2 a second to any one player, all scripts together (scripting.md, Limits). Its burst is
/// 2, so it is full again 1 second after its last take.
pub(super) fn notice_bucket() -> Kept {
    Kept::new(Bucket::new(2.0, 2.0), 1.0)
}

/// A `vox.after` call waiting for its due tick (scripting.md, The tick, item 1). Kept in the world
/// only: a restart drops it, as the document says.
pub(crate) struct ScriptAfter {
    pub(crate) trigger: EntityId,
    /// the script tick it is called at, or after
    pub(crate) due: u64,
    /// the enqueue sequence number: the second part of its order, and part of its seed
    pub(crate) seq: u64,
    /// the event's depth: one deeper than the call that asked for it
    pub(crate) depth: u8,
    /// the global function of the trigger's script to call (`vox.after`'s `fn`)
    pub(crate) func: String,
    pub(crate) arg: Option<script_host::Arg>,
}

/// What one call is made for: the trigger, the event's sequence number and depth, the function to
/// call (`None`: the trigger's own) and the event.
pub(super) struct Call {
    pub(super) trigger: EntityId,
    pub(super) seq: u64,
    pub(super) depth: u8,
    pub(super) func: Option<String>,
    pub(super) event: script_host::Event,
}

impl script_host::Host for ScriptView<'_> {
    fn tick(&self) -> u64 {
        self.tick
    }

    fn time_of_day(&self) -> f64 {
        self.time
    }

    fn block(&self, at: vox_core::world::Cell) -> Option<String> {
        if !self.world.bounds.contains(at) {
            return None;
        }
        self.block_name(self.world.get(at)).map(str::to_owned)
    }

    fn count(&self, min: vox_core::world::Cell, max: vox_core::world::Cell, name: &str) -> u64 {
        let mut n = 0;
        for x in min[0]..=max[0] {
            for y in min[1]..=max[1] {
                for z in min[2]..=max[2] {
                    let c = [x, y, z];
                    if self.world.bounds.contains(c)
                        && self.block_name(self.world.get(c)) == Some(name)
                    {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn players_inside(&self) -> Vec<script_host::PlayerInfo> {
        let Some((min, max)) = self.boxed else {
            return Vec::new();
        };
        // a witness is never listed to a script (witness.md section 3); its box events may still
        // fire under `witness_triggers`, which is why it can be in `players` at all
        let witnesses = self.state.witnesses();
        self.players
            .iter()
            .filter(|(p, at)| {
                !witnesses.contains(&p.id) && at.is_some_and(|at| cell_in_box(at, min, max))
            })
            .take(MAX_HOST_RESULTS)
            .map(|(p, _)| p.clone())
            .collect()
    }

    fn players_near(&self, at: [f64; 3], radius: f64) -> Vec<script_host::PlayerInfo> {
        let r2 = radius * radius;
        let witnesses = self.state.witnesses();
        self.players
            .iter()
            .filter(|(pi, p)| {
                !witnesses.contains(&pi.id) && p.is_some_and(|p| dist2(p.map(f64::from), at) <= r2)
            })
            .take(MAX_HOST_RESULTS)
            .map(|(p, _)| p.clone())
            .collect()
    }

    fn players_scan(&self) -> u64 {
        self.players.len() as u64
    }

    fn prop(&self, id: u32) -> Option<script_host::PropInfo> {
        match self.entities.map.get(&vox_core::entity::EntityId(id)) {
            Some((_, Component::Prop(p))) => Some(prop_info(id, p)),
            _ => None,
        }
    }

    fn props_find(&self, filter: &script_host::PropFilter) -> Vec<script_host::PropInfo> {
        self.entities
            .map
            .iter()
            .filter_map(|(id, (_, c))| match c {
                Component::Prop(p) => Some(prop_info(id.0, p)),
                _ => None,
            })
            .filter(|p| filter.channel.is_none_or(|ch| p.channel == Some(ch)))
            .filter(|p| filter.near.is_none_or(|(c, r)| dist2(p.at, c) <= r * r))
            .take(MAX_HOST_RESULTS)
            .collect()
    }

    fn entities_scan(&self) -> u64 {
        self.entities.map.len() as u64
    }

    /// `vox.rules.ask`: the laws' verdict for the player where they stand (`world/laws.rs`).
    fn ask_law(&self, verb: &str, player: u32) -> Option<(String, String)> {
        let verb = vox_core::rules::Verb::from_name(verb)?;
        let p = self.state.players.values().find(|p| p.id == player)?;
        let at = p.at?.map(|v| v.floor() as i64);
        let editor = p.account.map_or(self.state.cfg.editors_all, |a| {
            self.state.role_of(a) == Some(Role::Editor)
        });
        let v = self.state.laws.check(
            &vox_core::rules::Actor {
                account: p.account,
                editor,
                ..Default::default()
            },
            verb,
            at,
        );
        let effect = match v.effect {
            vox_core::rules::Effect::Allow => "allow",
            vox_core::rules::Effect::Refuse => "refuse",
            vox_core::rules::Effect::Warn(_) => "warn",
            vox_core::rules::Effect::Fine { .. } => "fine",
            vox_core::rules::Effect::Flag(_) => "flag",
            vox_core::rules::Effect::Eject => "eject",
        };
        Some((effect.to_string(), v.reason))
    }

    /// `vox.rules.owed`: the fines the player owes in `currency` (`world/laws.rs`).
    fn owed(&self, player: u32, currency: &str) -> u64 {
        let Some(conn) = self
            .state
            .players
            .iter()
            .find(|(_, p)| p.id == player)
            .map(|(c, _)| *c)
        else {
            return 0;
        };
        let Some(key) = self.state.standing_key_of(conn) else {
            return 0;
        };
        self.state
            .standing_peek(key)
            .owed
            .get(currency)
            .copied()
            .unwrap_or(0)
    }

    /// Phase one (scripting.md, Host API): the whole batch judged under `auth` by `check_batch`, over
    /// the world's own state. The rate is asked by `spend`, so `rate_ok` says yes here.
    fn judge(
        &self,
        auth: &vox_core::trigger::Authority,
        actions: &[vox_core::trigger::Action],
    ) -> Result<(), (usize, vox_core::trigger::Denied)> {
        let plots: Vec<vox_core::edit::PlotArea> =
            self.state.plots.iter().map(Plot::area).collect();
        let block_defined = |name: &str| {
            self.block_id(name)
                .is_some_and(|id| self.state.block_defined(id))
        };
        // standing room reads any block but air as solid, as the entity judge does (`WorldState::judge`):
        // glass and water count too, so standing room here is never looser than the server's own check
        let ground =
            |c: vox_core::world::Cell| self.world.bounds.contains(c) && self.world.get(c) != 0;
        let block_at =
            |c: vox_core::world::Cell| self.block_name(self.world.get(c)).unwrap_or("").to_owned();
        let solid = |name: &str| self.block_id(name).is_some_and(|id| id != 0);
        let prop = |id: vox_core::entity::EntityId| self.prop_spot(id);
        let player = |id: u32| {
            self.players
                .iter()
                .find(|(p, _)| p.id == id)
                .and_then(|(_, at)| *at)
        };
        let portal = |name: &str| {
            self.entities.map.values().any(|(_, c)| matches!(c, Component::Portal(p) if p.name == name && self.state.portal_leads(p)))
        };
        let rate_ok = |_: &vox_core::trigger::Action| true;
        let ctx = vox_core::trigger::ActionCtx {
            scale: self.state.cfg.scale(),
            bounds: self.world.bounds,
            plots: &plots,
            block_defined: &block_defined,
            ground: &ground,
            block_at: &block_at,
            solid: &solid,
            prop: &prop,
            // an entity's trigger is bound to no prop (its anchor is None); a pack's call has its prop's
            anchor: self.anchor,
            player: &player,
            portal: &portal,
            box_trigger: self.boxed.is_some(),
            rate_ok: &rate_ok,
        };
        vox_core::trigger::check_batch(auth, actions, &ctx)
    }

    /// Phase two: the rate asked once for a judged batch, all or none (`Denied::Rate` refuses it, and
    /// charges nothing). A crowd notice (no player) is one for each player inside the box.
    fn spend(&self, spend: &script_host::Spend) -> Result<(), vox_core::trigger::Denied> {
        use vox_core::trigger::{Authority, Denied};
        let who = match self.auth {
            Authority::World => None,
            Authority::Account(id) => Some(*id),
            // a pack edits no blocks, so a judged batch from it has no cells to charge
            Authority::Pack { .. } if spend.cells > 0 => return Err(Denied::NotAllowed),
            Authority::Pack { .. } => None,
        };
        let mut to: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
        for n in &spend.notices {
            match n {
                Some(id) => *to.entry(*id).or_insert(0) += 1,
                None => {
                    let Some((min, max)) = self.boxed else {
                        return Err(Denied::NoPlayer);
                    };
                    for (p, at) in self.players {
                        if at.is_some_and(|at| cell_in_box(at, min, max)) {
                            *to.entry(p.id).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
        let now = self.state.started.elapsed().as_secs_f64();
        self.state
            .script_buckets
            .borrow_mut()
            .take(now, who, spend.cells, &to)
    }
}

/// A prop as a script sees it: its position in blocks (the entity keeps 5 cm units).
pub(super) fn prop_info(id: u32, p: &Prop) -> script_host::PropInfo {
    let per = f64::from(vox_core::entity::PROP_UNITS_PER_BLOCK);
    script_host::PropInfo {
        id,
        state: p.state,
        variant: p.variant,
        channel: p.channel,
        at: p.at.map(|c| f64::from(c) / per),
    }
}

/// Whether a player's checked position is inside `min..=max` in blocks (scripting.md: `min <=
/// floor(at) <= max`). A position that is not finite is outside.
pub(super) fn cell_in_box(at: [f32; 3], min: [i32; 3], max: [i32; 3]) -> bool {
    (0..3).all(|i| {
        let a = f64::from(at[i]);
        a.is_finite() && {
            let f = a.floor();
            f >= f64::from(min[i]) && f <= f64::from(max[i])
        }
    })
}

pub(super) fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// The box a trigger watches, if it watches one.
pub(super) fn box_of(t: &vox_core::trigger::Trigger) -> Option<([i32; 3], [i32; 3])> {
    match t.watch {
        vox_core::trigger::Watch::Box { min, max } => Some((min, max)),
        _ => None,
    }
}

/// The player number of the edits a script makes: `wire::SCRIPT_PLAYER`, apart from every other
/// reserved number (fire, circuits, reactions, watchers).
pub(super) const SCRIPT_PLAYER: u32 = wire::SCRIPT_PLAYER;

/// The block ids by palette name, the first id for a name. A hole (an empty name) is no block.
pub(super) fn block_ids_of(names: &[String]) -> HashMap<String, u16> {
    let mut ids = HashMap::new();
    for (i, n) in names.iter().enumerate() {
        if let (false, Ok(id)) = (n.is_empty(), u16::try_from(i + 1)) {
            ids.entry(n.clone()).or_insert(id);
        }
    }
    ids
}

/// A prop or channel state a script gave, as a prop's code: 0 to `MAX_PROP_CODE`, or none.
pub(super) fn prop_code(state: i64) -> Option<u8> {
    u8::try_from(state)
        .ok()
        .filter(|s| *s <= vox_core::entity::MAX_PROP_CODE)
}

/// The cells of a fill's box, each with whether it gets the block (solid mode, as the judge reads
/// them). A box that is not valid is refused.
pub(super) fn script_fill_cells(
    min: [i32; 3],
    max: [i32; 3],
) -> Result<Vec<([i32; 3], bool)>, String> {
    let (lo, hi) =
        vox_core::edit::fill_box(min, max).ok_or_else(|| "a fill's box is not valid".to_owned())?;
    Ok(vox_core::edit::fill_cells(lo, hi, vox_core::edit::FillMode::Solid).collect())
}

/// A switch-off's reason: `head`, and the message in brackets when there is one. The message is cut
/// first, so the whole stays within `MAX_OFF` characters (scripting.md, Failure and switch-off), and
/// control characters are left out, as the trigger's own text may not have them.
pub(super) fn switch_reason(head: &str, message: Option<&str>) -> String {
    let Some(message) = message else {
        return head.to_owned();
    };
    let message: String = message.chars().filter(|c| !c.is_control()).collect();
    let room = vox_core::trigger::MAX_OFF.saturating_sub(head.chars().count() + " ()".len());
    let cut: String = message.chars().take(room).collect();
    format!("{head} ({cut})")
}

/// How far a call ended past its tick's deadline (scripting.md, Budgets: "too slow"). A
/// straight-line stretch has no interrupt point, so the meter cannot stop it; this bounds what it
/// may cost. A call only a little over is the hog rule's business (`triggers::Index::hogged`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Overran {
    No,
    /// more than ten budgets past (20 ms at 2 ms): a strike (`triggers::Strikes`)
    Badly,
    /// more than a hundred budgets past (200 ms): "too slow" at once
    Far,
}

/// The most owners whose strikes are kept at once (`script_too_slow`).
pub(super) const SLOW_MAP_CAP: usize = 1024;

pub(super) fn overran(past: std::time::Duration, budget: std::time::Duration) -> Overran {
    if past > budget.saturating_mul(100) {
        Overran::Far
    } else if past > budget.saturating_mul(10) {
        Overran::Badly
    } else {
        Overran::No
    }
}

/// Whether a call ended badly past its deadline (more than ten budgets).
#[cfg(test)]
pub(super) fn overran_badly(past: std::time::Duration, budget: std::time::Duration) -> bool {
    overran(past, budget) != Overran::No
}

/// A failure a call did not get to run into: a load that could not start, or no script.
pub(super) fn script_failure(msg: &str) -> crate::scripting::Failure {
    crate::scripting::Failure {
        kind: crate::scripting::FailureKind::Error(msg.to_owned()),
        gc: std::time::Duration::ZERO,
    }
}
