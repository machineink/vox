//! Health and Limbo: damage, death, healing, and the way to Limbo (moved verbatim from world.rs, G2).

use super::*;

/// How long (s) what a player had is kept after they leave a world alive: long enough for a dropped
/// link, a restarted client or a step through a doorway and back, so none of those heals; short
/// enough that someone who really went away comes back fresh.
pub(crate) const KEPT_VITALS_S: f64 = 60.0;

/// The most accounts kept at once; past it the one that left longest ago is forgotten.
pub(crate) const MAX_KEPT_VITALS: usize = 4096;

/// What a signed-in player had when they left. Its times are this world's own clocks, so the
/// combat cooldowns and stamina go on by themselves while the player is away.
pub(crate) struct Vitals {
    /// when they left, seconds on the server's clock
    pub(super) left: f64,
    health: vox_core::health::Health,
    pub(super) breath: vox_core::health::Breath,
    combat: Option<combat::PlayerCombat>,
}

impl Vitals {
    pub(super) fn health(&self) -> vox_core::health::Health {
        self.health
    }

    pub(super) fn into_combat(self) -> Option<combat::PlayerCombat> {
        self.combat
    }
}

impl WorldState {
    /// Keeps what a leaving player had, so leaving and coming back heals nothing (health.md,
    /// "Leaving and coming back"). Only a signed-in player alive in a world with damage on: a guest
    /// has no account to know them by, a witness takes no damage, and the dead keep nothing (their
    /// death has had its way with them, and a kept 0 would hold them dead).
    pub(super) fn keep_vitals(&mut self, p: &Player) {
        let (Some(account), false) = (p.account, p.witness) else { return };
        let now = self.started.elapsed().as_secs_f64();
        self.kept_vitals.retain(|_, v| now - v.left <= KEPT_VITALS_S);
        let Some(health) = p.health.filter(|h| !p.dead && h.hp() > 0 && self.damage_here()) else {
            self.kept_vitals.remove(&account);
            return;
        };
        if self.kept_vitals.len() >= MAX_KEPT_VITALS
            && !self.kept_vitals.contains_key(&account)
            && let Some(oldest) = self.kept_vitals.iter().min_by(|a, b| a.1.left.total_cmp(&b.1.left)).map(|(a, _)| *a)
        {
            self.kept_vitals.remove(&oldest);
        }
        let combat = self.agents.combat.players.remove(&p.id);
        self.kept_vitals.insert(account, Vitals { left: now, health, breath: p.breath, combat });
    }

    /// What `account` had when it left, if that was within [`KEPT_VITALS_S`]. It is taken: a join
    /// gets it once.
    pub(super) fn take_vitals(&mut self, account: u64) -> Option<Vitals> {
        let now = self.started.elapsed().as_secs_f64();
        self.kept_vitals.remove(&account).filter(|v| now - v.left <= KEPT_VITALS_S)
    }

    /// Send `conn` on to Limbo (`cfg.limbo`), arriving at its floor: a respawn from elsewhere, or a
    /// fall out of the world. Nothing when this world has no Limbo.
    pub(super) fn to_limbo(&self, conn: u64, account: Option<u64>, tx: &mpsc::Sender<Message>) {
        if let Some(url) = self.cfg.limbo.clone() {
            self.send_on(conn, account, tx, url, [0.0; 3], Motion::still(0.0), Frame::SAME);
        }
    }

    /// In Limbo, sends on each player who has waited `auto_s` since joining and has not been sent
    /// yet (ADR 0008 decision 15). Looked at once a second, so it costs next to nothing between.
    pub(super) fn limbo_step(&mut self) {
        if self.limbo_at.elapsed().as_secs_f32() < 1.0 {
            return;
        }
        self.limbo_at = Instant::now();
        if !is_limbo(&self.applied) {
            return;
        }
        let r = respawn_of(&self.applied);
        let Some(url) = r.url.clone() else { return };
        let now = self.started.elapsed().as_secs_f64();
        let due: Vec<(u64, Option<u64>, mpsc::Sender<Message>)> = self
            .players
            .iter()
            .filter(|(_, p)| !p.auto_sent && now - p.joined_at >= r.auto_s)
            .map(|(conn, p)| (*conn, p.account, p.tx.clone()))
            .collect();
        for (conn, account, tx) in due {
            // marked first: the trip is asked once, whatever the directory's answer
            if let Some(p) = self.players.get_mut(&conn) {
                p.auto_sent = true;
            }
            self.send_on(conn, account, &tx, url.clone(), r.arrive, Motion::still(r.yaw), Frame::SAME);
        }
    }

    /// Whether damage is on here: the world's `"damage": true`, and not a Limbo (a Limbo never
    /// hurts, whatever its settings say, health.md section b).
    pub(super) fn damage_here(&self) -> bool {
        vox_core::health::damage_on(&self.applied) && !is_limbo(&self.applied)
    }

    /// Takes `n` half-hearts from a player. Nothing when damage is off here or they have no health.
    /// Sends nothing: `health_flush` sends the change once a tick, so a burst of hits is one message.
    /// At 0 they die, once (`health_died`).
    pub(super) fn hurt(&mut self, conn: u64, n: u8) {
        if self.laws_forbid_harm(conn) {
            return;
        }
        self.hurt_now(conn, n);
    }

    /// `hurt` once the laws have said yes (a guard's blow is asked of the laws as a guard, `agent_strikes`).
    pub(super) fn hurt_now(&mut self, conn: u64, n: u8) {
        if !self.damage_here() {
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get_mut(&conn) else { return };
        // a dead player takes no more hits until they are back (health.md d.1): a second hit in the
        // same tick does not send them again
        if p.dead {
            return;
        }
        let Some(h) = p.health.as_mut() else { return };
        h.hurt(n, now);
        if h.hp() > 0 {
            return;
        }
        p.dead = true;
        self.health_died(conn);
    }

    /// A player at 0 half-hearts goes the way a fall out of the world goes: to Limbo where this
    /// world has one (health.md d.2), or back to the spawn where it has none, at full health (d.3).
    pub(super) fn health_died(&mut self, conn: u64) {
        // a resume token from before the death would put them back where they died, at full health and
        // without the trip: it is no longer the newest. First of all, since the flush below drops a
        // player whose link is gone
        if let Some(account) = self.players.get(&conn).and_then(|p| p.account) {
            self.resumes.revoke(account);
        }
        if let Some(id) = self.players.get(&conn).map(|p| p.id) {
            self.agents.combat.drop_windups(vox_core::combat::Who::Player(id));
        }
        // the 0 goes out first, so the client shows it before the trip or the respawn (d.1)
        self.health_flush();
        if self.cfg.limbo.is_some() {
            if let Some(p) = self.players.get(&conn) {
                let (account, tx) = (p.account, p.tx.clone());
                self.to_limbo(conn, account, &tx);
            }
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        let spawn = self.spawn;
        let Some(p) = self.players.get_mut(&conn) else { return };
        p.moves.start(spawn, now);
        p.at = Some(spawn);
        p.fall.reset();
        p.dead = false;
        p.breath = vox_core::health::Breath::full();
        if let Some(h) = p.health.as_mut() {
            h.heal(vox_core::health::MAX_HP);
        }
        self.correct(conn, spawn);
        // back at full health: sent now, not at the next tick
        self.health_flush();
        // and a token that names the spawn, for a link that drops now
        self.issue_resume(conn);
    }

    /// Gives `n` half-hearts back to a player, up to full. Nothing when damage is off here or they
    /// have no health. Sends nothing (see `hurt`).
    pub(super) fn heal(&mut self, conn: u64, n: u8) {
        if !self.damage_here() {
            return;
        }
        if let Some(h) = self.players.get_mut(&conn).and_then(|p| p.health.as_mut()) {
            h.heal(n);
        }
    }

    /// Once a second: the heat hurts each player standing in it (`in_heat`, health.md section c), then
    /// the breath of each player with their head under water runs down (`Breath::step`), and each
    /// player regenerates (`Health::regen`: after a quiet time, then one half-heart a few seconds).
    /// Looked at once a second, as `limbo_step` is; each step counts as one second.
    pub(super) fn health_step(&mut self) {
        if self.health_at.elapsed().as_secs_f32() < 1.0 {
            return;
        }
        self.health_at = Instant::now();
        if !self.damage_here() {
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        // who is in heat is worked out first: a hurt can send someone to Limbo (`health_died`), which
        // changes `players`
        let mut hot = Vec::new();
        for (conn, p) in self.players.iter() {
            let Some(at) = p.at else { continue };
            if p.health.is_some() && in_heat(&self.world, &self.rules, &mut self.flora, &self.cfg.palette, at, vox_core::body::Player::at(self.cfg.scale())) {
                hot.push(*conn);
            }
        }
        for conn in hot {
            self.hurt(conn, vox_core::health::HEAT_PER_SECOND);
        }
        // the head cell is 0.9 of a player's height above the feet (health.md section c). A player
        // out of breath loses the same half-heart a second as one in heat.
        let mut drowning = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let Some(at) = p.at else { continue };
            if p.health.is_none() {
                continue;
            }
            let head = [at[0].floor() as i32, (at[1] + vox_core::body::Player::at(self.cfg.scale()).height * 0.9).floor() as i32, at[2].floor() as i32];
            let wet = self.rules.is_water(self.world.get(head));
            if p.breath.step(wet, 1.0) {
                drowning.push(*conn);
            }
        }
        for conn in drowning {
            self.hurt(conn, vox_core::health::HEAT_PER_SECOND);
        }
        for p in self.players.values_mut() {
            if let Some(h) = p.health.as_mut() {
                h.regen(now);
            }
        }
    }

    /// Sends each player whose half-hearts changed since they were last told one `Health` message
    /// (health.md section g). Called every tick, so a player is sent at most one a tick.
    pub(super) fn health_flush(&mut self) {
        let mut gone = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let Some(h) = p.health else { continue };
            let hp = h.hp();
            if hp == p.health_told {
                continue;
            }
            p.health_told = hp;
            if !Self::send_to(&p.tx, &ToClient::Health { hp, max: vox_core::health::MAX_HP }) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }
}
