//! The world thread's state at work: joining and leaving, messages, edits and their checks,
//! the weather, plots and portals from the directory, saving to SQLite.

#[allow(unused_imports)]
use super::*;
use crate::decay;
use crate::entities::{self, Entities};
use crate::flora;
use crate::ghosts;
use crate::light;
use crate::neighbours;
use crate::props;
use crate::reactions;
use crate::sim;
use crate::snow;
use crate::wants;
use crate::wet;
use crate::water;
use crate::works;
use vox_core::world::Cell;
use vox_core::edit::{self, Ctx, PlotArea, Role};
use vox_core::entity::{Axis, Component, Dest, EntityWhy, Portal, Prop, Settings, Spawn, prop_cell};
use vox_core::portal::Door;
use vox_core::circuit;
use vox_core::state::{ChunkStates, Kind, StateChange};
use vox_core::travel::{DoorState, Frame, Motion};
use crate::scripting::{Deadline, cpu_now};
mod consts;
use self::consts::*;
use vox_core::wire::{EntityChange, View};
use crate::interest::{self, Interest};
use crate::far::{self, FarInterest};
use vox_core::octree::TileKey;
mod open_helpers;
pub(crate) use self::open_helpers::*;
mod owners;
pub(crate) use self::owners::*;
mod audit;
use self::audit::*;
mod edit_helpers;
pub(crate) use self::edit_helpers::*;
mod circuits;
use self::circuits::*;
mod margin;
use self::margin::*;
mod far_build;
use self::far_build::*;
mod weather;
use self::weather::*;
mod tables;
use self::tables::*;
mod lightning;
use self::lightning::*;
mod flora_heat;
use self::flora_heat::*;
mod settings_rules;
use self::settings_rules::*;
mod voice;
pub(crate) use self::voice::*;
mod resume;
pub(crate) use self::resume::*;
mod script_view;
pub(crate) use self::script_view::*;
mod open;
mod persist;
mod entities_sync;
mod join;
mod health;
pub(crate) use self::health::Vitals;
pub(crate) mod combat;
mod sim_tick;
mod entity_edits;
mod builds;
mod templates;
mod laws;
mod edits;
mod message;
mod scripts;
mod stream;
mod far_send;
mod lighting;
mod neighbours_io;
mod crossing;
mod stats;
pub(crate) mod encounters;
pub(crate) mod fast;
pub(crate) mod governor;
pub(crate) mod replicate;
pub(crate) mod walk;
pub(crate) mod walk_blocks;
pub(crate) mod waypoints;
pub use self::stats::{LightStats, PlayerStats, Stats};
use self::governor::{Step, Stepper};
use self::stats::Publish;

/// Drop a removed content pack's range from a world (closed): its cells become air for good
/// (`--drop-pack`, docs/design/content-packs.md, d). The work is `WorldState::drop_pack`.
pub fn drop_pack(cfg: Config, id: &str) -> Result<String, String> {
    WorldState::open(cfg)?.drop_pack(id)
}

impl WorldState {
    /// The players a world reports to the directory, one entry per signed-in account (its
    /// connections together): where it stands (an active connection's position, else any), the
    /// blocks it added net since the last report (`Net::pay`: a debt stays, to be paid off by later
    /// placements), and whether it moved since the last report (`active` if any connection did:
    /// presence pays only for that).
    fn report_players(&mut self) -> Vec<serde_json::Value> {
        let mut seen: HashMap<u64, (Option<[f32; 3]>, bool)> = HashMap::new();
        for p in self.players.values_mut() {
            // a witness is a test presence: nothing is paid for it and the directory never hears of it
            // (witness.md section 3)
            if p.witness {
                continue;
            }
            let Some(a) = p.account else { continue };
            // the first report after joining has nothing to compare with: not active yet
            let moved_now = match (p.at, p.reported_at) {
                (Some(now), Some(before)) => moved(before, now),
                _ => false,
            };
            p.reported_at = p.at;
            let (at, active) = seen.entry(a).or_insert((None, false));
            if moved_now || at.is_none() {
                *at = p.at;
            }
            *active |= moved_now;
        }
        seen.into_iter()
            .map(|(a, (at, active))| {
                let edits = self.net.pay(a);
                serde_json::json!({ "account": a, "at": at, "edits": edits, "active": active })
            })
            .collect()
    }

    /// The run loop. `published` is where the stats go every ten seconds for readers on other threads
    /// (`Server::stats`).
    pub(super) fn run(mut self, mut rx: mpsc::Receiver<Event>, published: Arc<Mutex<Option<Stats>>>) {
        let mut publish = Publish::new(published);
        let mut fast_at = Instant::now();
        while let Some(ev) = rx.blocking_recv() {
            match ev {
                Event::Join { conn, tx, protocol, name, avatar, account, arrive, motion, view, witness, resume } => {
                    self.admit(conn, tx, protocol, name, avatar, account, arrive, motion, view, witness, resume);
                }
                Event::Msg { conn, msg } => self.message(conn, msg),
                Event::Watch { conn, tx, protocol, view } => self.watch(conn, tx, protocol, view),
                Event::Promote { conn, protocol, name, avatar, account, arrive, motion, witness } => {
                    self.admit_promoted(conn, protocol, name, avatar, account, arrive, motion, witness);
                }
                Event::Leave { conn } => self.leave(conn),
                Event::Fast(_pending) => {
                    let t = Instant::now();
                    let dt = fast::fast_dt(fast_at, t);
                    fast_at = t;
                    self.fast_step(dt);
                    publish.record_fast(t.elapsed().as_secs_f32() * 1000.0);
                }
                Event::Tick(_pending) => {
                    let tick_at = Instant::now();
                    // the governor's budget follows the settings; the switches are read where they apply
                    self.governor.set_budget(tick_budget_ms(&self.applied));
                    let switches = sim_switches(&self.applied);
                    let shed = self.governor.shedding();
                    let mut steps = Stepper::new(tick_at);
                    self.send_border_edits();
                    self.export_air();
                    self.export_ghosts();
                    self.ghosts_expire(Instant::now());
                    steps.lap(Step::Rest);
                    // the weather's clock is kept even while shedding (the sim reads it); its keyframes are not
                    if switches.weather {
                        let behind = self.weather_at.elapsed().as_secs_f32();
                        if behind >= WEATHER_STEP {
                            if let Some(w) = &mut self.weather {
                                w.step(behind.min(5.0));
                            }
                            self.weather_at = Instant::now();
                        }
                        if !shed && self.weather.is_some() && self.keyframe_at.elapsed().as_secs_f32() >= KEYFRAME_EVERY {
                            self.send_weather();
                        }
                    }
                    steps.lap(Step::Weather);
                    if self.last_flush.elapsed() >= self.cfg.flush_every {
                        self.save();
                    }
                    self.build_step();
                    steps.lap(Step::Rest);
                    if switches.light && !shed {
                        self.light_step();
                    }
                    steps.lap(Step::Light);
                    self.sim_step();
                    steps.lap(Step::Sim);
                    self.script_step();
                    steps.lap(Step::Script);
                    self.agent_step();
                    self.record_agents();
                    self.agent_send();
                    steps.lap(Step::Agent);
                    self.talk_check();
                    self.owner_step(Instant::now());
                    steps.lap(Step::Rest);
                    if !switches.light {
                        // nothing will light or send: the queues and the light held are dropped (`light_switched_off`)
                        self.light_switched_off();
                    } else if !shed {
                        // the light follows the tick's edits: one drain, after all of them (light.md 2.4)
                        self.light_drain();
                        // twice on purpose: each call sends up to `EDIT_SENDS_PER_TICK` edit chunks and
                        // `LIGHT_SENDS_PER_TICK` fill chunks, and the pacing constants are sized for two a tick
                        self.light_send_step();
                        self.light_send_step();
                    }
                    steps.lap(Step::Light);
                    self.broadcast_states();
                    steps.lap(Step::Rest);
                    self.stream_step();
                    steps.lap(Step::Stream);
                    self.limbo_step();
                    self.health_step();
                    self.health_flush();
                    if self.doors_at.elapsed() >= DOOR_CHECK {
                        self.doors_at = Instant::now();
                        self.check_doors();
                        self.send_held();
                        self.check_prepare();
                        self.check_warm();
                    }
                    if self.resume_at.elapsed() >= RESUME_EVERY {
                        self.resume_at = Instant::now();
                        self.resume_step();
                    }
                    if self.plan_at.elapsed() >= PLAN_EVERY {
                        self.send_plan();
                    }
                    // a refund that could not be queued is tried once more, here
                    for (account, key) in std::mem::take(&mut self.refunds_due) {
                        if !self.ask_refund(account, key) {
                            tracing::warn!("couldn't refund portal {key} to account {account}: the directory's queue is full twice");
                        }
                    }
                    // the tick's time up to here: the stats are made at its end, so this is the work above
                    steps.lap(Step::Rest);
                    let sim_ms = tick_at.elapsed().as_secs_f32() * 1000.0;
                    publish.record(sim_ms, &steps.ms);
                    match self.governor.observe(sim_ms) {
                        governor::Change::Entered => tracing::warn!(
                            "world {}: ticks over {:.0} ms for {} in a row (last {sim_ms:.1} ms); skipping the optional steps (weather keyframes, light, fire, snow, wet, decay, water) until it is quiet",
                            self.cfg.name,
                            self.governor.budget_ms,
                            governor::ENTER_AFTER,
                        ),
                        governor::Change::Left => tracing::info!("world {}: ticks are quiet again; the optional steps run", self.cfg.name),
                        governor::Change::None => {}
                    }
                    publish.step(Instant::now(), |window| self.stats(sim_ms, window));
                }
                Event::Status(reply) => {
                    let players = self.player_names();
                    let _ = reply.send(Status {
                        world: self.cfg.name.clone(),
                        players,
                        blocks: self.world.count(),
                        seq: self.seq,
                        watchers: self.watchers.len(),
                        witnesses: self.players.len() - self.players_here(),
                    });
                }
                Event::Report(reply) => {
                    let players = self.report_players();
                    let _ = reply.send(serde_json::json!({
                        "world": self.cfg.name, "level": self.cfg.level, "spawn": self.spawn, "players": players,
                    }));
                }
                Event::Rules(plots, portals, parties, ways, started) => {
                    self.set_plots(plots);
                    // an answer that came without the directory's `ways` (an older one) is no answer
                    if let Some(ways) = ways {
                        self.remote = Some((started, ways));
                    }
                    // a list fetched before this world last changed a keyed portal predates that
                    // change, and would undo it: it is not applied, and the fetch the change woke
                    // brings the portals up to date
                    if !self.last_keyed_commit.is_some_and(|t| started < t) {
                        let changes = self.reconcile_portals(&portals);
                        self.broadcast_entities(changes);
                    }
                    // Parties come from the directory's rules, fetched every `rules_every` (default
                    // 30 s), so a new party can take up to that long to be able to talk.
                    self.set_parties(&parties);
                }
                Event::Ticket { conn, url, ticket, arrive, motion, frame, door, refused } => self.ticket_answered(conn, (url, ticket, arrive, motion, frame), door, refused),
                Event::Editor { conn, account, editor } => self.editor_answer(conn, account, editor),
                Event::Owner { account, editor } => self.owner_answer(account, editor),
                Event::Quest(answer) => self.quest_answer(answer),
                Event::Portal { conn, account, id, call, status, body } => self.portal_answer(conn, account, id, call, status, body),
                Event::FarBuilt { key, made: Some(made) } => {
                    let tick = self.far.current_tick();
                    let now = self.started.elapsed().as_secs_f64();
                    let dists = self.far_dists();
                    self.far.insert_remote(key, made, tick, now, far::MAX_REMOTE_BYTES, &dists);
                }
                Event::ColumnLit { pass, col, chunks, ok } => self.column_lit(pass, col, chunks, ok),
                Event::FarBuilt { key, made: None } => {
                    tracing::warn!("far tile {key:?}: its build panicked; it is not asked for again for a minute");
                    let now = self.started.elapsed().as_secs_f64();
                    self.far.build_failed(key, now);
                }
                Event::Border { from, border } => self.border_in(from, border),
                Event::LinkUp { id } => self.link_up(id),
                Event::Ghosts { from, ghosts } => self.ghosts_in(from, ghosts),
                Event::LinkDown { id } => {
                    // a neighbour that went away asks for nothing (`want_in`)
                    self.want_from.remove(&id);
                    self.ghosts_link_down(id)
                }
                Event::LinkVoice { from, voice } => self.ghost_voice_in(from, voice),
                Event::Want { from, want } => self.want_in(from, want),
                Event::Air { from, air } => self.air_in(from, air),
                Event::Shutdown => break,
            }
        }
        for p in self.players.values() {
            let _ = p.tx.try_send(Message::Binary(wire::encode(&ToClient::Bye { why: "the world is closing".into() }).into()));
        }
        self.save();
        // closing: always a snapshot of what was built
        if let Err(e) = self.snapshot() {
            tracing::warn!("couldn't take a snapshot: {e}");
        }
    }

    /// Tells a player to go to `at` (`ToClient::Correct`): the one place a `Correct` is sent. Their
    /// position history is emptied, so a rewind never interpolates across the jump, and their walk
    /// starts again from there with nothing queued. A player who has left is skipped.
    pub(super) fn correct(&mut self, conn: u64, at: [f32; 3]) {
        let Some(p) = self.players.get_mut(&conn) else { return };
        let _ = Self::send_to(&p.tx, &ToClient::Correct { at });
        p.history.clear();
        if let Some(w) = p.walk.as_mut() {
            w.place(at);
        }
    }

    /// Queue a message for one player; a player who can't keep up with reliable messages
    /// is dropped. Returns false if they were.
    pub(super) fn send_to(tx: &mpsc::Sender<Message>, m: &ToClient) -> bool {
        let bytes = wire::encode(m);
        // postcard writes an enum's variant index as a varint, which is its first byte while
        // ToClient has fewer than 128 variants, so the kind of a message can be read back from
        // its encoding; an empty message has no kind (0)
        let kind = bytes.first().copied().unwrap_or(0);
        match tx.try_send(Message::Binary(bytes.into())) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                // a dropped Pose or Weather is made up by the next one; anything else is lost
                // for good (and a caller that checks the result drops the player), so the log
                // says why
                if !m.droppable() {
                    tracing::warn!("a client fell behind: its queue of {} is full; a message of kind {kind} was lost", tx.max_capacity());
                }
                m.droppable()
            }
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        }
    }

    pub(super) fn broadcast(&mut self, m: &ToClient, except: Option<u64>) {
        let mut gone = Vec::new();
        for (conn, p) in &self.players {
            if Some(*conn) != except && !Self::send_to(&p.tx, m) {
                gone.push(*conn);
            }
        }
        // watchers see everything players see, but not who anyone is
        let anonymous;
        let w = match m {
            ToClient::Joined { player, avatar, .. } => {
                anonymous = ToClient::Joined { player: *player, name: String::new(), avatar: avatar.clone() };
                &anonymous
            }
            _ => m,
        };
        for (conn, tx) in &self.watchers {
            if !Self::send_to(tx, w) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// Who is in which raid party, from the directory's list: rebuilt whole, so a party it dropped
    /// stops applying. An account listed twice is in the first party that lists it, which is why
    /// the directory lists an instance's own party first.
    pub(crate) fn set_parties(&mut self, parties: &[Vec<u64>]) {
        self.party_of.clear();
        for (i, party) in parties.iter().enumerate() {
            for &account in party {
                self.party_of.entry(account).or_insert(i as u32);
            }
        }
    }

    /// Someone stands at the objective, or a script completes it: it's reached (once), everyone here
    /// is told, and the directory hears who was here. `name` is the script's name for it, which wins
    /// over the entity's; with neither there is nothing to reach.
    pub(super) fn reach(&mut self, name: Option<&str>) {
        let Some(name) = name.map(str::to_owned).or_else(|| self.objective.as_ref().map(|o| o.name.clone())) else { return };
        self.reached = true;
        self.quest_objective(&name, &self.quest_accounts());
        let mut c = name.chars();
        let name = c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
        tracing::info!("{name} reached");
        self.broadcast(&ToClient::Notice { text: format!("{name}: reached") }, None);
        // a witness's account is not one of the goals' (witness.md section 3)
        let here: Vec<u64> = self.players.values().filter(|p| !p.witness).filter_map(|p| p.account).collect();
        if let Some(goals) = &self.goals
            && !here.is_empty()
        {
            let _ = goals.try_send(here);
        }
    }

    /// The settings a new arrival gets: the world's Settings entity (its portals and objective
    /// are entities of their own, sent with the rest).
    pub(super) fn settings_now(&self) -> String {
        let json = self
            .entities
            .map
            .values()
            .find_map(|(_, c)| match c {
                Component::Settings(s) => Some(s.json.as_str()),
                _ => None,
            })
            .unwrap_or("{}");
        let mut s: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(obj) = s.as_object_mut() {
            // how far nearby voice carries here, so clients fade voices over the same distance
            obj.insert("voice_radius".into(), serde_json::json!(self.cfg.voice_radius));
        }
        s.to_string()
    }

    /// The `Event::Join` arm: whoever the new connection replaces is told and dropped first, then it
    /// joins. A witness replaces its account's live witness (a guest's, of its name); a signed-in player
    /// replaces its account's other player connection, so one account holds one player here. Neither
    /// replaces the other kind (a witness never stands in for a player, nor a player for a witness). A connection on another protocol replaces no one:
    /// it is refused by `join_as`, and must not drop the player it would have displaced.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn admit(&mut self, conn: u64, tx: mpsc::Sender<Message>, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, motion: Option<vox_core::travel::Motion>, view: Option<vox_core::wire::View>, witness: bool, resume: Option<vox_core::resume::ResumeBody>) {
        // a resume the world admits starts the player where the token says (resume.rs); the
        // connection task already made sure it is this account's and this world's
        let resumed = self.accept_resume(protocol, account, witness, resume);
        let (arrive, motion) = match &resumed {
            Some(r) => (Some(r.at), Some(r.motion)),
            None => (self.arrival(arrive), motion),
        };
        self.replace_older(protocol, &name, account, witness);
        self.join_as(conn, tx, protocol, name, avatar, account, arrive, view, witness);
        self.arrive_moving(conn, motion);
        if let Some(r) = resumed
            && self.players.contains_key(&conn)
        {
            self.resumes.take(r.account);
        }
        self.issue_resume(conn);
    }

    /// The `Event::Promote` arm: a watcher's socket becomes a player, replacing whom a join would.
    /// A connection that is not a watcher (a player already, or none at all) is left alone, and
    /// replaces no one.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn admit_promoted(&mut self, conn: u64, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, motion: Option<vox_core::travel::Motion>, witness: bool) {
        if !self.watchers.contains_key(&conn) {
            tracing::debug!("[conn {conn}] promote on a connection that is not a watcher: ignored");
            return;
        }
        self.replace_older(protocol, &name, account, witness);
        let arrive = self.arrival(arrive);
        self.promote(conn, protocol, name, avatar, account, arrive, motion, witness);
        self.issue_resume(conn);
    }

    /// The connections a new one replaces (see [`Self::admit`]), told and dropped.
    fn replace_older(&mut self, protocol: u32, name: &str, account: Option<u64>, witness: bool) {
        if protocol == PROTOCOL {
            // a witness is never refused: a new connection of its account replaces the live one
            if witness {
                let old: Vec<u64> = self
                    .players
                    .iter()
                    .filter(|(_, p)| p.witness && p.account == account && (account.is_some() || p.name == name))
                    .map(|(c, _)| *c)
                    .collect();
                self.replace(old);
            } else if let Some(a) = account {
                let old: Vec<u64> = self.players.iter().filter(|(_, p)| !p.witness && p.account == Some(a)).map(|(c, _)| *c).collect();
                self.replace(old);
            }
        }
    }

    /// Tells each connection in `old` that another connection has replaced it, then drops it. `leave`
    /// does the rest, as for any leave: `Left` is told to the others and kept builds wait for the account.
    fn replace(&mut self, old: Vec<u64>) {
        for c in old {
            if let Some(p) = self.players.get(&c) {
                let _ = p.tx.try_send(Message::Binary(wire::encode(&ToClient::Bye { why: "you joined again from another place".into() }).into()));
            }
            self.leave(c);
        }
    }

    pub(super) fn leave(&mut self, conn: u64) {
        // the player's inside-sets are not touched here: the next script step's box scan finds the
        // player missing from `players` and raises `leave` for each box they were told is theirs
        self.watchers.remove(&conn);
        self.watcher_interest.remove(&conn);
        self.watcher_far.remove(&conn);
        // a connection shown a ghost is no longer shown it once it has left (ghosts.rs)
        self.ghosts.leave(conn);
        self.laws_forget(conn);
        if let Some(mut p) = self.players.remove(&conn) {
            // their health and cooldowns wait a moment for them (before the agents forget those)
            self.keep_vitals(&p);
            // what they were told of the agents is forgotten (`agent_send`)
            self.agents.forget_player(p.id);
            // their quest book's last changes go out, and the book is dropped here (quests.rs)
            self.agents.quests.leave(p.account, p.witness);
            // a witness's leaving is written to its own audit log; the count is of players (witness.md section 3)
            if p.witness {
                audit_flush(&mut p);
                audit(&p.name, p.account, "left");
            } else {
                tracing::info!("{} left ({} here)", p.name, self.players_here());
            }
            // a signed-in player's kept builds wait for their account: a reconnect can undo them
            if let Some(account) = p.account {
                let mut list = self.take_away(account);
                for k in std::mem::take(&mut p.kept) {
                    Self::put_kept(&mut list, k);
                }
                self.keep_away(account, list);
            }
            // a witness's leaving is told to the others as a player's is: they drop its ghost (section 4)
            self.broadcast(&ToClient::Left { player: p.id }, None);
        }
    }
}

/// Who makes a block edit, as the block step needs them: the log keeps `name` and `account`; the
/// broadcast names `player` and the player's own number for the edit, `request`.
pub(super) struct Editor {
    pub name: String,
    pub account: Option<u64>,
    pub player: u32,
    pub request: u32,
}

/// What a block edit leaves for the caller once the player is no longer borrowed: the block that
/// was there, a block that held something (`drop_unsupported`), and a fire block placed
/// (`ignite_around`).
pub(super) struct BlockEffects {
    pub old: u16,
    pub broke: Option<(String, Option<u64>, [i32; 3])>,
    pub lit_by: Option<([i32; 3], Option<u64>)>,
}

/// The chunk heights a world's bounds cover (lo inclusive, hi exclusive, in blocks).
fn chunk_y(bounds: Bounds) -> std::ops::RangeInclusive<i32> {
    let c = vox_core::world::CHUNK;
    bounds.lo[1].div_euclid(c)..=(bounds.hi[1] - 1).div_euclid(c)
}

#[cfg(test)]
thread_local! {
    /// A test's sky for the planet tiles it opens (see `planet_sky`).
    static TEST_SKY: std::cell::RefCell<Option<std::sync::Arc<dyn vox_core::planet::PlanetWeather>>> = const { std::cell::RefCell::new(None) };
}

/// The seconds `weather_from` settles the air for: `VOX_WEATHER_PRESTEP`, 120 when unset or not
/// a number, held to 0 to 3600 (an hour). The step runs once, when the world starts, so the
/// cap keeps a typo from holding up the first connection (`vox-host` starts worlds lazily).
fn prestep_secs() -> f32 {
    parse_prestep(std::env::var("VOX_WEATHER_PRESTEP").ok().as_deref())
}

/// [`prestep_secs`]'s reading of the variable's text (`None` when unset).
fn parse_prestep(text: Option<&str>) -> f32 {
    text.and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map_or(120.0, |v| v.clamp(0.0, 3600.0))
}


// The world thread's tests, a file each, beside this module (vox-21n.18).
#[cfg(test)]
mod tests;
