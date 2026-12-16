//! The world's laws at work (`vox_core::rules`, steps 5 and 5b of docs/design/world-generators.md):
//! every message that does something a law can name is asked of the laws first ([`laws_gate`]),
//! whatever the law answers is carried out ([`apply`]), and the record of who broke what is kept
//! ([`Standing`], in the `meta` table). A world with no laws pays one `is_empty` test.
//!
//! Which message is which verb: `Edit` and `Fill` build or break (air), `Paste` and `Stamp` build,
//! `Through` enters, `Voice` and `Talk` speak, damage is harm (`hurt`), and scripts reach the rest
//! through hooks (`vox.verdict`, `script_host/verdict.rs`). Cast, summon, trade and take have no
//! message of their own yet.
//!
//! Consequences: a refusal or an eject stops the message (an eject also puts the player back at
//! the spawn), a warning is told to the player, a flag or a fine is told and recorded, and a player
//! with any flag is wanted: the guards in the world turn hostile (`agents/laws.rs`).

use super::*;
use crate::script_host::{self, verdict::HookVerdict};
use vox_core::rules::{Actor, Effect, Standing, Verb, Verdict};

/// A player is told of a refusal at most this often, in seconds.
const NOTICE_EVERY: f64 = 1.5;
/// How long a law's hook may run, of CPU time.
const HOOK_BUDGET: std::time::Duration = std::time::Duration::from_millis(3);

/// What a message asks of the laws: the verb, the box it touches, and whether the player is
/// told of a refusal.
struct Ask {
    verb: Verb,
    min: [i32; 3],
    max: [i32; 3],
    quiet: bool,
}

/// How far across an agent reaches to put a block down, in blocks (2 m).
const PLACE_REACH: f32 = 8.0;
/// How far up or down, in blocks.
const PLACE_REACH_Y: f32 = 3.0;

impl WorldState {
    /// The key a player's record is kept under: their account, or a guest's connection.
    fn standing_key(&self, conn: u64) -> Option<u64> {
        let p = self.players.get(&conn)?;
        Some(p.account.unwrap_or_else(|| guest_account(conn)))
    }

    /// Whether the laws let `msg` from `conn` go on. False: it was refused, and the sender has
    /// been answered (as that message is answered) and told why.
    pub(super) fn laws_gate(&mut self, conn: u64, msg: &ToServer) -> bool {
        if self.laws.is_empty() {
            return true;
        }
        let Some(p) = self.players.get(&conn) else {
            return true;
        };
        let Some(at) = p.at.map(|a| a.map(|v| v.floor() as i32)) else {
            return true;
        };
        let ask = match msg {
            ToServer::Edit { cell, block, .. } => Ask {
                verb: if *block == 0 {
                    Verb::Break
                } else {
                    Verb::Build
                },
                min: *cell,
                max: *cell,
                quiet: false,
            },
            ToServer::Fill {
                min, max, block, ..
            } => Ask {
                verb: if *block == 0 {
                    Verb::Break
                } else {
                    Verb::Build
                },
                min: *min,
                max: *max,
                quiet: false,
            },
            ToServer::Paste { at: to, .. } => {
                // turned or mirrored, the clipboard reaches as far along z as along x: the longer side
                let Some(c) = p.clipboard.as_ref() else {
                    return true;
                };
                let side = i32::from(c.size[0].max(c.size[2]));
                Ask {
                    verb: Verb::Build,
                    min: *to,
                    max: [
                        to[0] + side - 1,
                        to[1] + i32::from(c.size[1]) - 1,
                        to[2] + side - 1,
                    ],
                    quiet: false,
                }
            }
            ToServer::Stamp { at: to, .. } => Ask {
                verb: Verb::Build,
                min: *to,
                max: *to,
                quiet: false,
            },
            ToServer::Through { .. } => Ask {
                verb: Verb::Enter,
                min: at,
                max: at,
                quiet: false,
            },
            ToServer::Talk { .. } => Ask {
                verb: Verb::Speak,
                min: at,
                max: at,
                quiet: false,
            },
            ToServer::Voice(_) => Ask {
                verb: Verb::Speak,
                min: at,
                max: at,
                quiet: true,
            },
            _ => return true,
        };
        let Some(blocked) = self.laws_judge(conn, &ask) else {
            return true;
        };
        let Some(tx) = self.players.get(&conn).map(|p| p.tx.clone()) else {
            return false;
        };
        let answer = match msg {
            ToServer::Edit { id, .. } => Some(ToClient::Refused {
                id: *id,
                why: Why::Outside,
            }),
            ToServer::Fill { id, .. } | ToServer::Paste { id, .. } | ToServer::Stamp { id, .. } => {
                Some(ToClient::EntityRefused {
                    id: *id,
                    why: EntityWhy::NotYours,
                })
            }
            ToServer::Talk { agent } => Some(ToClient::DialogueEnd { agent: *agent }),
            _ => None,
        };
        if let Some(a) = answer {
            let _ = Self::send_to(&tx, &a);
        }
        if !ask.quiet && !blocked.is_empty() {
            self.law_notice(conn, blocked);
        }
        false
    }

    /// Asks the laws about `ask` for `conn`'s player, runs the law's hook, and carries out the
    /// effect. Some(reason) when the action is refused (the reason may be empty), None to go on.
    fn laws_judge(&mut self, conn: u64, ask: &Ask) -> Option<String> {
        let editor = self
            .players
            .get(&conn)?
            .account
            .map_or(self.cfg.editors_all, |a| {
                self.role_of(a) == Some(Role::Editor)
            });
        let actor = Actor {
            account: self.players.get(&conn)?.account,
            editor,
            ..Default::default()
        };
        let (lo, hi) = (ask.min.map(i64::from), ask.max.map(i64::from));
        let mut v = self.laws.check_box(&actor, ask.verb, lo, hi);
        if let Some(hook) = v.hook.clone() {
            v = self.run_hook(conn, &hook, ask.verb, v);
        }
        let blocked = v.blocks();
        let reason = v.reason.clone();
        self.apply(conn, v);
        blocked.then_some(reason)
    }

    /// Carries out a verdict that does not stop the action by itself: a warning is told, a flag or
    /// a fine is told and recorded, an eject sends the player to the spawn.
    fn apply(&mut self, conn: u64, v: Verdict) {
        match &v.effect {
            Effect::Allow | Effect::Refuse => {}
            Effect::Warn(_) => self.law_notice(conn, v.reason.clone()),
            Effect::Flag(_) | Effect::Fine { .. } => {
                self.law_notice(conn, v.reason.clone());
                self.record_breach(conn, &v.effect);
            }
            Effect::Eject => self.eject(conn),
        }
    }

    /// Puts the player back at the spawn (their moves restart there), as a death with no Limbo does.
    fn eject(&mut self, conn: u64) {
        let (spawn, now) = (self.spawn, self.started.elapsed().as_secs_f64());
        let Some(p) = self.players.get_mut(&conn) else {
            return;
        };
        p.moves.start(spawn, now);
        p.at = Some(spawn);
        let _ = Self::send_to(&p.tx, &ToClient::Correct { at: spawn });
        p.fall.reset();
    }

    /// Watches a pose for flight (`vox_core::rules::FlyWatch`): while the player has had nothing
    /// under their feet for longer than a jump and has not fallen, the laws are asked about
    /// `Verb::Fly` where they are. A refusal (or an eject, which `laws_judge` carries out itself)
    /// puts them back where they last stood on something. Costs a block read per pose, and only in
    /// a world that has laws.
    pub(super) fn laws_flight(&mut self, conn: u64, at: [f32; 3], now: f64) {
        if self.laws.is_empty() {
            return;
        }
        let airborne = vox_core::health::Ground::Air
            == super::flora_heat::ground_under(
                &self.world,
                &self.rules,
                &mut self.flora,
                &self.cfg.palette,
                at,
            );
        let block = self.cfg.block_size;
        let Some(p) = self.players.get_mut(&conn) else {
            return;
        };
        if p.witness {
            return;
        }
        if !airborne {
            p.fly.ground = Some(at);
        }
        if !p.fly.step(now, at[1], airborne, block) {
            return;
        }
        let here = at.map(|v| v.floor() as i32);
        let ask = Ask {
            verb: Verb::Fly,
            min: here,
            max: here,
            quiet: false,
        };
        // asked again only after another run of flight, so a warning, a flag or a fine counts once
        // for each stretch in the air, not for every pose
        let back = self.players.get_mut(&conn).and_then(|p| {
            p.fly.reset();
            p.fly.ground
        });
        if self.laws_judge(conn, &ask).is_some() {
            // told by the judge; put back on the ground, and the run starts over
            let spawn = self.spawn;
            let Some(p) = self.players.get_mut(&conn) else {
                return;
            };
            p.fly.reset();
            let to = back.unwrap_or(spawn);
            p.moves.start(to, now);
            p.at = Some(to);
            let _ = Self::send_to(&p.tx, &ToClient::Correct { at: to });
            p.fall.reset();
        }
    }

    /// Tells the player, no more than once in [`NOTICE_EVERY`] seconds (a held button must not flood).
    fn law_notice(&mut self, conn: u64, text: String) {
        if text.is_empty() {
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        if self
            .law_notices
            .get(&conn)
            .is_some_and(|last| now - last < NOTICE_EVERY)
        {
            return;
        }
        self.law_notices.insert(conn, now);
        if let Some(p) = self.players.get(&conn) {
            let _ = Self::send_to(&p.tx, &ToClient::Notice { text });
        }
    }

    /// The record of the player `key` names: from memory, or from the database for an account.
    /// A player's record as it is now, without making an entry for it (a read for scripts).
    pub(super) fn standing_peek(&self, key: u64) -> Standing {
        if let Some(s) = self.standing.get(&key) {
            return s.clone();
        }
        (key < u64::MAX / 2)
            .then(|| {
                self.db
                    .query_row(
                        "SELECT value FROM meta WHERE key = ?1",
                        [format!("standing:{key}")],
                        |r| r.get::<_, String>(0),
                    )
                    .ok()
            })
            .flatten()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default()
    }

    /// [`standing_key`] for callers outside this file.
    pub(super) fn standing_key_of(&self, conn: u64) -> Option<u64> {
        self.standing_key(conn)
    }

    /// Carries out a script's `vox.rules.settle` calls: each pays down what the player owes, writes
    /// the record and tells the player what was settled.
    pub(super) fn laws_settle(&mut self, list: &[(u32, String, u64)]) {
        for (player, currency, amount) in list {
            let Some(conn) = self
                .players
                .iter()
                .find(|(_, p)| p.id == *player)
                .map(|(c, _)| *c)
            else {
                continue;
            };
            let Some(key) = self.standing_key(conn) else {
                continue;
            };
            let paid = self.standing_get(key).pay(currency, *amount);
            if paid == 0 {
                continue;
            }
            if key < u64::MAX / 2
                && let Ok(j) = serde_json::to_string(self.standing_get(key))
            {
                let _ = self.db.execute(
                    "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
                    [format!("standing:{key}"), j],
                );
            }
            self.law_notice(conn, format!("{paid} {currency} of your fine is paid"));
            self.laws_refresh_wanted();
        }
    }

    pub(super) fn standing_get(&mut self, key: u64) -> &mut Standing {
        if !self.standing.contains_key(&key) {
            let stored = (key < u64::MAX / 2)
                .then(|| {
                    self.db
                        .query_row(
                            "SELECT value FROM meta WHERE key = ?1",
                            [format!("standing:{key}")],
                            |r| r.get::<_, String>(0),
                        )
                        .ok()
                })
                .flatten()
                .and_then(|j| serde_json::from_str(&j).ok());
            self.standing.insert(key, stored.unwrap_or_default());
        }
        self.standing.entry(key).or_default()
    }

    /// Notes a fine or a flag against the player, writes it (accounts only: a guest's record is
    /// not kept past their stay) and tells the guards whether anyone here is wanted.
    fn record_breach(&mut self, conn: u64, effect: &Effect) {
        let Some(key) = self.standing_key(conn) else {
            return;
        };
        let s = self.standing_get(key);
        if !s.record(effect) {
            return;
        }
        if key < u64::MAX / 2
            && let Ok(j) = serde_json::to_string(s)
        {
            let _ = self.db.execute(
                "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
                [format!("standing:{key}"), j],
            );
        }
        self.laws_refresh_wanted();
    }

    /// Lands the blows agents struck this tick (`Agents::take_strikes`): each hits the nearest player in
    /// its reach who is wanted, once the laws let that agent harm them where they stand (a guard is
    /// excepted where harm is refused, by the presets). Nobody who is not wanted is hit, and an agent
    /// with no exception, a shopkeeper or a mayor, is refused like anyone.
    pub(crate) fn agent_strikes(&mut self) {
        let strikes = self.agents.agents.take_strikes();
        self.land_strikes(strikes);
        let places = self.agents.agents.take_places();
        self.land_places(places);
    }

    /// Lands the blocks agents meant to put down (`Agents::take_places`): the cell must be within
    /// [`PLACE_REACH`] blocks across and [`PLACE_REACH_Y`] up or down of where the agent stands, the
    /// block must be in the palette, the cell must not already hold it, and the laws must let this
    /// agent build there (a world with no laws lets it). The change goes out as an edit of the
    /// circuit's system player, logged as "agent".
    pub(crate) fn land_places(&mut self, places: Vec<crate::agents::laws::Placing>) {
        let mut applied = Vec::new();
        for p in places {
            let d = [p.cell[0] as f32 + 0.5 - p.at[0], p.cell[1] as f32 - p.at[1], p.cell[2] as f32 + 0.5 - p.at[2]];
            if d[0].hypot(d[2]) > PLACE_REACH || d[1].abs() > PLACE_REACH_Y {
                continue;
            }
            let Some(id) = self.cfg.palette.iter().position(|n| *n == p.block).and_then(|i| u16::try_from(i + 1).ok()) else { continue };
            if self.world.get(p.cell) == id {
                continue;
            }
            let at = p.cell.map(i64::from);
            if !self.laws.is_empty() && self.laws.check(&p.actor, Verb::Build, at).blocks() {
                continue;
            }
            if let Some(a) = self.circuit_swap(p.cell, id) {
                applied.push(a);
            }
        }
        if !applied.is_empty() {
            self.broadcast_edits(applied);
        }
    }

    pub(crate) fn land_strikes(&mut self, strikes: Vec<crate::agents::laws::Strike>) {
        for s in strikes {
            let reach2 = (s.reach * s.reach) as f32;
            let near: Vec<(u64, [f32; 3], u64)> = self
                .players
                .iter()
                .filter_map(|(c, p)| Some((*c, p.at?, p.account.unwrap_or_else(|| guest_account(*c)))))
                .filter(|(_, at, _)| {
                    let d = [at[0] - s.at[0], at[1] - s.at[1], at[2] - s.at[2]];
                    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= reach2
                })
                .collect();
            let mut target = None;
            for (conn, at, key) in near {
                let d = (at[0] - s.at[0]).powi(2) + (at[2] - s.at[2]).powi(2);
                if self.standing_get(key).wanted() && target.is_none_or(|(_, _, best): (u64, [f32; 3], f32)| d < best) {
                    target = Some((conn, at, d));
                }
            }
            let Some((conn, at, _)) = target else { continue };
            let at = at.map(|v| v.floor() as i64);
            if self.laws.is_empty() || !self.laws.check(&s.actor, Verb::Harm, at).blocks() {
                self.hurt_now(conn, 1);
            }
        }
    }

    /// Tells the live guards whether any player in the world is wanted.
    pub(super) fn laws_refresh_wanted(&mut self) {
        if self.laws.is_empty() {
            return;
        }
        let keys: Vec<u64> = self
            .players
            .iter()
            .map(|(c, p)| p.account.unwrap_or_else(|| guest_account(*c)))
            .collect();
        let wanted = keys.into_iter().any(|k| self.standing_get(k).wanted());
        self.agents.agents.set_wanted(wanted);
    }

    /// Forgets a leaving guest's record and the notice pace of their connection.
    pub(super) fn laws_forget(&mut self, conn: u64) {
        self.standing.remove(&guest_account(conn));
        self.law_notices.remove(&conn);
    }

    /// What the laws say of `verb` for the agent `id` at `at`: the same question a player is asked,
    /// answered for the agent's roles and factions (`agents/laws.rs`). None for an agent not live.
    #[allow(dead_code)]
    pub(crate) fn agent_verdict(&self, id: EntityId, verb: Verb, at: [i64; 3]) -> Option<Verdict> {
        Some(self.laws.check(self.agents.agents.actor(id)?, verb, at))
    }

    /// The record of an account (a read for scripts and tools); a copy, never written.
    #[allow(dead_code)]
    pub(crate) fn standing_of(&mut self, account: u64) -> Standing {
        self.standing_get(account).clone()
    }

    /// Whether the laws refuse harm to this player where they stand (damage: `hurt`). Only a
    /// refusal or an eject counts: a fine or a flag has no meaning for an environmental hit.
    pub(super) fn laws_forbid_harm(&mut self, conn: u64) -> bool {
        if self.laws.is_empty() {
            return false;
        }
        let Some(p) = self.players.get(&conn) else {
            return false;
        };
        let Some(at) = p.at.map(|a| a.map(|v| v.floor() as i64)) else {
            return false;
        };
        let actor = Actor {
            account: p.account,
            ..Default::default()
        };
        self.laws.check(&actor, Verb::Harm, at).blocks()
    }

    /// Asks the law's hook, a world trigger of that name, what follows: it is called with
    /// `ev.kind == "verb"`, the player and `"<verb>|<zone>"` in `ev.arg`, and answers with
    /// `vox.verdict`. No such trigger, a trigger that is off, one that fails or says nothing leaves
    /// the law's own verdict.
    fn run_hook(&mut self, conn: u64, hook: &str, verb: Verb, v: Verdict) -> Verdict {
        let Some(id) = self
            .script_mirror
            .iter()
            .find(|(_, t)| t.enabled && t.name == hook)
            .map(|(id, _)| *id)
        else {
            return v;
        };
        let players = self.script_players();
        let Some(player) = self
            .players
            .get(&conn)
            .and_then(|p| players.iter().find(|(i, _)| i.id == p.id))
            .map(|(i, _)| i.clone())
        else {
            return v;
        };
        let arg = script_host::Arg::Text(format!("{verb:?}|{}", v.zone).to_lowercase());
        let event = script_host::Event {
            kind: script_host::Kind::Verb,
            tick: self.script_tick,
            player: Some(player),
            prop: None,
            state: None,
            channel: None,
            arg: Some(arg),
        };
        let call = script_view::Call {
            trigger: id,
            seq: 0,
            depth: 0,
            func: None,
            event,
        };
        self.hook_verdict = None;
        self.script_call_with(
            call,
            &players,
            crate::scripting::Deadline::after(HOOK_BUDGET),
            true,
        );
        match self.hook_verdict.take() {
            Some(h) => hooked(v, &h),
            None => v,
        }
    }
}

/// The verdict a hook's answer makes of `v`.
fn hooked(v: Verdict, h: &HookVerdict) -> Verdict {
    let place = if v.zone.is_empty() {
        "here".to_string()
    } else {
        v.zone.clone()
    };
    let said = |fallback: String| {
        if h.text.is_empty() {
            fallback
        } else {
            h.text.clone()
        }
    };
    match h.kind.as_str() {
        "allow" => v.with_effect(Effect::Allow, String::new()),
        "deny" => {
            let r = said(format!("not allowed in {place}"));
            v.with_effect(Effect::Refuse, r)
        }
        "warn" => {
            let r = said(format!("careful in {place}"));
            v.with_effect(Effect::Warn(r.clone()), r)
        }
        "flag" => {
            let f = said("noted".into());
            v.with_effect(Effect::Flag(f.clone()), format!("noted as {f}"))
        }
        "fine" => {
            let c = said("gold".into());
            let r = format!("a fine of {} {c}", h.amount);
            v.with_effect(
                Effect::Fine {
                    currency: c,
                    amount: h.amount,
                },
                r,
            )
        }
        "eject" => v.with_effect(Effect::Eject, format!("thrown out of {place}")),
        _ => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_answer_replaces_the_laws_effect() {
        let base = Verdict {
            effect: Effect::Refuse,
            zone: "keep".into(),
            reason: "no".into(),
            hook: Some("h".into()),
        };
        let hv = |kind: &str, text: &str, amount| HookVerdict {
            kind: kind.into(),
            text: text.into(),
            amount,
        };
        assert_eq!(
            hooked(base.clone(), &hv("allow", "", 0)).effect,
            Effect::Allow
        );
        assert_eq!(
            hooked(base.clone(), &hv("fine", "gold", 5)).effect,
            Effect::Fine {
                currency: "gold".into(),
                amount: 5
            }
        );
        assert_eq!(
            hooked(base.clone(), &hv("eject", "", 0)).effect,
            Effect::Eject
        );
        let d = hooked(base.clone(), &hv("deny", "closed for the night", 0));
        assert_eq!(
            (d.effect, d.reason.as_str(), d.hook),
            (Effect::Refuse, "closed for the night", None)
        );
        assert_eq!(hooked(base.clone(), &hv("nonsense", "", 0)), base);
    }
}
