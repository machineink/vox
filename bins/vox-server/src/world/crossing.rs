//! Doorways, tile edges and the way down: where a crossing leads, holding a player at a waking world, and sending them on (moved verbatim from world.rs, G2 B9).

use super::*;

impl WorldState {
    /// The address a doorway leads to, as the level or the directory gives it. `Err` is where it
    /// leads when that isn't an address (here, a dungeon, a route the directory hasn't given or
    /// gave as nowhere).
    pub(crate) fn door_target(&self, p: &Portal) -> Result<String, doors::Dest> {
        match &p.to {
            Dest::Here { .. } => Err(doors::Dest::Here),
            Dest::Dungeon { .. } => Err(doors::Dest::Dungeon),
            Dest::Url { url, .. } => Ok(url.clone()),
            Dest::World { .. } | Dest::Pair { .. } => match p.key.and_then(|k| self.portal_routes.get(&k)) {
                None => Err(doors::Dest::Unrouted),
                Some(r) => match &r.url {
                    None => Err(doors::Dest::Nowhere),
                    Some(u) => Ok(u.clone()),
                },
            },
        }
    }

    /// Where a doorway leads, as far as this world knows ([`doors::Dest`]). An address on this
    /// host (`":7781"`, `"/w/<id>/ws"`) is asked of the host; one on another host is what the
    /// directory said of it (unknown until it has said).
    pub(crate) fn door_dest(&self, p: &Portal) -> doors::Dest {
        match self.door_target(p) {
            Ok(url) => self.url_dest(&url),
            Err(dest) => dest,
        }
    }

    /// Where an address leads, as `door_dest` says (the edges' and the way down's are asked this way too).
    pub(crate) fn url_dest(&self, url: &str) -> doors::Dest {
        if url.starts_with(':') || url.starts_with('/') {
            return doors::name_of(url).map_or(doors::Dest::Unrouted, doors::Dest::World);
        }
        let fresh = self.remote.as_ref().filter(|(at, _)| at.elapsed() < REMOTE_STALE);
        match fresh.and_then(|(_, ways)| ways.get(url)) {
            Some(r) => doors::Dest::Remote(*r),
            None => doors::Dest::Unrouted,
        }
    }

    /// Hands the directory the whole addresses the doorways here lead to, when they change, and
    /// has the rules fetched at once so the answer on them comes soon (see `WorldState::door_urls`).
    pub(crate) fn share_door_urls(&mut self) {
        let Some(shared) = self.door_urls.clone() else { return };
        let mut urls: Vec<String> = self
            .entities
            .map
            .values()
            .filter_map(|(_, c)| match c {
                Component::Portal(p) => self.door_target(p).ok(),
                _ => None,
            })
            .filter(|u| !u.starts_with(':') && !u.starts_with('/') && u.len() <= DOOR_URL_MAX)
            .collect();
        urls.sort();
        urls.dedup();
        urls.truncate(DOOR_URLS_MAX);
        let mut held = shared.lock().unwrap_or_else(|e| e.into_inner());
        if *held == urls {
            return;
        }
        *held = urls;
        drop(held);
        if let Some(rules_now) = &self.rules_now {
            rules_now.notify_one();
        }
    }

    /// The doorway a trip names: the portal entity with that name, when it leads to another world
    /// (`travel` says which). A doorway within this world is no trip, and neither is one whose way
    /// is not known yet.
    pub(crate) fn trip_door(&self, portal: &str) -> Option<Door> {
        self.entities.map.values().find_map(|(_, c)| match c {
            Component::Portal(p) if p.name == portal => self.travel_of(p).filter(|(url, _)| url.is_some()).map(|(url, arrive)| Door::from_portal(p, url, arrive)),
            _ => None,
        })
    }

    /// Sends `conn` through `door`, from `at` on `side` (the side they are on), moving as `motion`,
    /// once they are in the doorway (or a script has put them there). What the doorway shows decides
    /// whether it lets them through now (decision 4); a world still waking holds them (`held`).
    pub(crate) fn go_through(&mut self, conn: u64, door: &Door, at: [f32; 3], side: f32, motion: Motion) {
        let Some((account, tx)) = self.players.get(&conn).map(|p| (p.account, p.tx.clone())) else { return };
        let arrive = door.carry(at, side);
        let frame = door.frame(side);
        let url = door.url.clone().unwrap_or_default();
        let dest = self.entities.map.values().find_map(|(_, c)| match c {
            Component::Portal(p) if p.name == door.name => Some(self.door_dest(p)),
            _ => None,
        });
        let who = self.who(account);
        let state = dest.as_ref().map_or(DoorState::Unknown, |d| doors::state(d, who, self.cfg.directory.is_some(), self.cfg.ways.as_deref()));
        match (state, dest) {
            (DoorState::Waking, Some(doors::Dest::World(name))) => {
                let text = state.line(&door.name).unwrap_or_default();
                let _ = Self::send_to(&tx, &ToClient::Notice { text });
                self.held.retain(|h| h.conn != conn);
                self.held.push(Held { conn, name, door: door.name.clone(), sill: door.at, reach: self.blocks(HOLD_NEAR_M).max(door.size[0] * 0.5 + self.blocks(1.0)), url, arrive, motion: motion.through(&frame), frame, since: Instant::now() });
            }
            (s, _) if !s.lets_through() => {
                let text = s.line(&door.name).unwrap_or_default();
                let _ = Self::send_to(&tx, &ToClient::Notice { text });
                // and the state itself, so the client stops waiting for an answer
                self.tell_door(conn, &door.name, s);
            }
            _ => self.send_on_door(conn, account, &tx, Some(&door.name), url, arrive, motion.through(&frame), frame),
        }
    }

    /// The directory's answer for a trip: the player goes on (`Travel`), unless it refused them (not a
    /// party, too many copies, can't open), in which case they stay, hear why, and the doorway they
    /// asked at shows closed so the client stops waiting at it.
    pub(crate) fn ticket_answered(&mut self, conn: u64, (url, ticket, arrive, motion, frame): (String, Option<String>, [f32; 3], Motion, Frame), door: Option<String>, refused: Option<String>) {
        if let (None, Some(text)) = (&ticket, refused) {
            if let Some(p) = self.players.get(&conn) {
                let _ = Self::send_to(&p.tx, &ToClient::Notice { text });
            }
            if let Some(door) = door {
                self.tell_door(conn, &door, DoorState::Unlinked);
            }
        } else if let Some(p) = self.players.get(&conn) {
            let _ = Self::send_to(&p.tx, &ToClient::Travel { url, ticket, arrive, motion, frame, packs: Vec::new() });
        }
    }

    /// Who a player is, for what doorways show them. With `--solo-dungeons` a signed-in player counts
    /// as able to enter a dungeon without a party: the directory makes theirs when the trip is asked,
    /// so refusing here would stop it before it is ever asked (it still refuses witnesses and caps copies).
    pub(crate) fn who(&self, account: Option<u64>) -> doors::Who {
        doors::Who { signed_in: account.is_some(), in_party: account.is_some_and(|a| self.cfg.solo_dungeons || self.party_of.contains_key(&a)) }
    }

    /// Every player near a doorway is told what it shows, when that changes (ADR 0004 decision
    /// 12). Run every [`DOOR_CHECK`].
    pub(crate) fn check_doors(&mut self) {
        self.share_door_urls();
        self.check_edge_doors();
        let near: Vec<(String, [f32; 3], doors::Dest)> = self
            .entities
            .map
            .values()
            .filter_map(|(_, c)| match c {
                Component::Portal(p) => Some((p.name.clone(), p.at, self.door_dest(p))),
                _ => None,
            })
            .collect();
        if near.is_empty() {
            return;
        }
        let sign_in = self.cfg.directory.is_some();
        let ways = self.cfg.ways.clone();
        let whos: HashMap<u64, doors::Who> = self.players.iter().map(|(c, p)| (*c, self.who(p.account))).collect();
        let door_near = self.blocks(DOOR_NEAR_M);
        for (conn, p) in self.players.iter_mut() {
            let Some(at) = p.at else { continue };
            let who = whos[conn];
            for (name, door_at, dest) in &near {
                let d2: f32 = (0..3).map(|i| (at[i] - door_at[i]).powi(2)).sum();
                if d2 > door_near * door_near {
                    continue;
                }
                let state = doors::state(dest, who, sign_in, ways.as_deref());
                if p.doors.get(name) != Some(&state) {
                    p.doors.insert(name.clone(), state);
                    let _ = Self::send_to(&p.tx, &ToClient::DoorState { portal: name.clone(), state });
                }
            }
        }
    }

    /// Tell `conn` what the doorway called `door` shows now, and remember it as sent.
    pub(crate) fn tell_door(&mut self, conn: u64, door: &str, state: DoorState) {
        if let Some(p) = self.players.get_mut(&conn) {
            p.doors.insert(door.to_string(), state);
            let _ = Self::send_to(&p.tx, &ToClient::DoorState { portal: door.to_string(), state });
        }
    }

    /// A held player's wait is over without a way: told so (the crossing's name as `shown_name` gives it).
    pub(crate) fn give_up(&mut self, h: &Held, tx: &mpsc::Sender<Message>) {
        let text = DoorState::Unlinked.line(shown_name(&h.door)).unwrap_or_default();
        let _ = Self::send_to(tx, &ToClient::Notice { text });
        self.tell_door(h.conn, &h.door, DoorState::Unlinked);
    }

    /// Whether a held player has walked off their crossing (`send_held`). A doorway's reach is from its
    /// sill in any direction. The way down's is up and down only: the client holds the height while it
    /// waits, so a sideways drift is no walk-off. An edge's is across it, from where they stood: a walk
    /// along the edge is no walk-off. It is measured from the sill, not the edge's line, because a witness
    /// is not checked for its position and may cross from well off the line. No position is walked off.
    pub(crate) fn walked_off(&self, h: &Held, at: Option<[f32; 3]>) -> bool {
        let Some(at) = at else { return true };
        if h.door == "edge:down" {
            return (at[1] - h.sill[1]).abs() > h.reach;
        }
        if let Some(edge) = h.door.strip_prefix("edge:") {
            let axis = if matches!(edge, "east" | "west") { 0 } else { 2 };
            return (at[axis] - h.sill[axis]).abs() > h.reach;
        }
        (0..3).map(|i| (at[i] - h.sill[i]).powi(2)).sum::<f32>() > h.reach * h.reach
    }

    /// Where the crossing `key` (`edge:<side>` or `edge:down`) leads, as far as this world knows. None
    /// for no such crossing, or one this world has closed.
    pub(crate) fn edge_dest(&self, key: &str) -> Option<doors::Dest> {
        if key == "edge:down" {
            let settings = serde_json::from_str::<serde_json::Value>(&self.settings_now()).unwrap_or_default();
            let (url, _) = down_of(&settings)?;
            return Some(self.url_dest(&url));
        }
        let edge = key.strip_prefix("edge:")?;
        let (_, d) = vox_core::terrain::EDGES.iter().find(|(n, _)| *n == edge)?;
        let next = self.cfg.tile.as_ref()?.next(*d)?;
        if !self.edge_open(edge) {
            return None;
        }
        Some(self.url_dest(&format!("/w/{}/ws", next.id())))
    }

    /// Tells a player again what a crossing shows once the world there is up. A crossing (an edge or
    /// the way down) is not a doorway in the entities, so `check_doors` never looks at it: after a walk
    /// off, its `Unlinked` would stay, and the client would read the next try as closed. An `Unlinked`
    /// or a `Waking` (the way a near player was told is opening, `check_warm`) is refreshed, and only
    /// to a state that lets through (open, or unknown with no host).
    pub(crate) fn check_edge_doors(&mut self) {
        let ways = self.cfg.ways.clone();
        let sign_in = self.cfg.directory.is_some();
        let mut tell: Vec<(u64, String, DoorState)> = Vec::new();
        for (conn, p) in self.players.iter() {
            let who = self.who(p.account);
            for (key, state) in p.doors.iter() {
                if !matches!(state, DoorState::Unlinked | DoorState::Waking) || !key.starts_with("edge:") {
                    continue;
                }
                let Some(dest) = self.edge_dest(key) else { continue };
                let now = doors::state(&dest, who, sign_in, ways.as_deref());
                if now.lets_through() {
                    tell.push((*conn, key.clone(), now));
                }
            }
        }
        for (conn, key, state) in tell {
            self.tell_door(conn, &key, state);
        }
    }

    /// Players held at a waking doorway (or an edge, or the way down): sent on once the world there
    /// is up, or told the way closed if it went away or took too long. A way that is up sends them
    /// on at once, even if they have walked off in the meantime: that is a world that came up on
    /// this tick, and the trip was asked for. Otherwise a player who walked off is no longer waiting,
    /// and is told so (the state the client needs to stop waiting is `Unlinked`, which it reads as
    /// no longer waiting; a doorway shows its true state again at the next check if still near).
    pub(crate) fn send_held(&mut self) {
        if self.held.is_empty() {
            return;
        }
        let ways = self.cfg.ways.clone();
        for h in std::mem::take(&mut self.held) {
            let Some(p) = self.players.get(&h.conn) else { continue };
            let (at, account, tx) = (p.at, p.account, p.tx.clone());
            let way = ways.as_deref().map_or(doors::Way::Running, |w| w.way(&h.name));
            if way == doors::Way::Running {
                tracing::info!("held {} {} ms", h.door, h.since.elapsed().as_millis());
                self.send_on_door(h.conn, account, &tx, Some(&h.door), h.url, h.arrive, h.motion, h.frame);
                continue;
            }
            if self.walked_off(&h, at) {
                self.tell_door(h.conn, &h.door, DoorState::Unlinked);
                continue;
            }
            match way {
                // gone, or too long: the way is closed (told as the doorway's state too, which
                // ends the client's wait)
                doors::Way::Absent => self.give_up(&h, &tx),
                _ if h.since.elapsed() >= HOLD_MOST => self.give_up(&h, &tx),
                // stopped: its start failed, or nothing has woken it since. Woken again (the host lets a
                // wake through only now and then, so asking each second costs next to nothing)
                doors::Way::Stopped => {
                    if let Some(w) = ways.as_deref() {
                        w.wake(&h.name);
                    }
                    self.held.push(h);
                }
                _ => self.held.push(h),
            }
        }
    }

    /// Sends `conn` on by a way that is not a doorway (`portal` is `edge:<side>` or `edge:down`) to
    /// `url`, as `go_through` does for a doorway: a world that is up takes them at once; a stopped
    /// one is woken, and a starting one (or one just woken) holds them at `sill` (`Held`, `reach`
    /// blocks) until it is up, told as the doorway's state `Waking` so the client waits. A world
    /// that is absent here, or an address on another host, is sent on as it always was.
    pub(crate) fn cross(&mut self, conn: u64, portal: &str, (sill, reach): ([f32; 3], f32), (url, arrive, motion, frame): (String, [f32; 3], Motion, Frame)) {
        let Some(p) = self.players.get(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        let name = local_name(&url);
        let ways = self.cfg.ways.clone();
        let way = match (name.as_deref(), ways.as_deref()) {
            (Some(name), Some(ways)) => match ways.way(name) {
                doors::Way::Stopped => {
                    ways.wake(name);
                    doors::Way::Starting
                }
                way => way,
            },
            _ => doors::Way::Running,
        };
        match name {
            Some(name) if way == doors::Way::Starting => {
                let text = DoorState::Waking.line(shown_name(portal)).unwrap_or_default();
                let _ = Self::send_to(&tx, &ToClient::Notice { text });
                self.tell_door(conn, portal, DoorState::Waking);
                self.held.retain(|h| h.conn != conn);
                self.held.push(Held { conn, name, door: portal.to_string(), sill, reach, url, arrive, motion, frame, since: Instant::now() });
            }
            _ => self.send_on_door(conn, account, &tx, Some(portal), url, arrive, motion, frame),
        }
    }

    /// Off this tile's `edge` (`east`, `west`, `south`, `north`) onto the next tile of the
    /// atlas, if there is one that way and they're really at that edge: they come out at the
    /// same place on the map, just inside the next tile, standing on its ground.
    pub(crate) fn over_edge(&mut self, conn: u64, edge: &str, motion: Motion) {
        let Some((_, d)) = vox_core::terrain::EDGES.iter().find(|(n, _)| *n == edge) else { return };
        let Some(p) = self.players.get(&conn) else { return };
        let Some(at) = p.at else { return };
        let witness = p.witness;
        let b = self.cfg.bounds;
        let (lo, hi) = ([b.lo[0] as f32, b.lo[2] as f32], [b.hi[0] as f32, b.hi[2] as f32]);
        let near = match d {
            [1, 0] => at[0] >= hi[0] - self.blocks(THROUGH_SLACK_M),
            [-1, 0] => at[0] <= lo[0] + self.blocks(THROUGH_SLACK_M),
            [0, 1] => at[2] >= hi[1] - self.blocks(THROUGH_SLACK_M),
            _ => at[2] <= lo[1] + self.blocks(THROUGH_SLACK_M),
        };
        if !self.cfg.trust_moves && !witness && !near {
            return;
        }
        let Some((url, arrive, frame)) = self.edge_way(edge, at) else { return };
        // an edge is a whole side: a held player is held until they step self.blocks(EDGE_HOLD_NEAR_M) across it from
        // where they stood (the client does not pin them there, as it does at the bottom)
        self.cross(conn, &format!("edge:{edge}"), (at, self.blocks(EDGE_HOLD_NEAR_M)), (url, arrive, motion, frame));
    }

    /// The crossing off this tile's `edge` from `at`: the next tile's address, the arrival point on it
    /// (the same place on the map, a step inside, on its ground) and the frame between the tiles. None
    /// when there is no tile that way, or the edge is closed.
    pub(crate) fn edge_way(&self, edge: &str, at: [f32; 3]) -> Option<(String, [f32; 3], Frame)> {
        let tile = self.cfg.tile.as_ref()?;
        let (_, d) = vox_core::terrain::EDGES.iter().find(|(n, _)| *n == edge)?;
        let next = tile.next(*d)?;
        if !self.edge_open(edge) {
            return None;
        }
        let b = self.cfg.bounds;
        let (lo, hi) = ([b.lo[0] as f32, b.lo[2] as f32], [b.hi[0] as f32, b.hi[2] as f32]);
        // a step (a metre) inside the next tile
        let t = vox_core::terrain::TILE as f32;
        let step = vox_core::in_blocks(1.0);
        let mut x = (at[0] - d[0] as f32 * t).clamp(lo[0] + step, hi[0] - step);
        let mut z = (at[2] - d[1] as f32 * t).clamp(lo[1] + step, hi[1] - step);
        if !x.is_finite() || !z.is_finite() {
            (x, z) = (0.5, 0.5);
        }
        let ground = next.height(x.floor() as i32, z.floor() as i32).max(vox_core::terrain::SEA) + 1;
        // the tiles share the map's heights and lie a tile apart: moved, not turned
        let frame = Frame::moved([-(d[0] as f32) * t, 0.0, -(d[1] as f32) * t]);
        Some((format!("/w/{}/ws", next.id()), [x, ground as f32, z], frame))
    }

    /// Off the bottom of this world (`edge:down`, ADR 0004 decision 8): the settings name the world
    /// below and the height there (`"down": {"url", "y"}`), and you arrive over the same place,
    /// still falling. Only near the bottom, unless this world takes positions on trust.
    pub(crate) fn over_down(&mut self, conn: u64, motion: Motion) {
        let settings = serde_json::from_str::<serde_json::Value>(&self.settings_now()).unwrap_or_default();
        let Some((url, y)) = down_of(&settings) else { return };
        let Some(p) = self.players.get(&conn) else { return };
        let Some(at) = p.at else { return };
        let witness = p.witness;
        if !at.iter().all(|v| v.is_finite()) {
            return;
        }
        let near = at[1] <= self.cfg.bounds.lo[1] as f32 + self.blocks(DOWN_SLACK_M).max(self.blocks(THROUGH_SLACK_M));
        if !self.cfg.trust_moves && !witness && !near {
            return;
        }
        let (arrive, frame) = down_way(y, at);
        // a falling player is held at the bottom, a block above it (`hold_for_answer` in the client),
        // so the hold's reach must cover the whole drop from the sill to there, and a walk-off from it;
        // a hold dropped mid-fall would send the crossing nowhere
        let reach = (at[1] - self.cfg.bounds.lo[1] as f32).max(0.0) + self.blocks(HOLD_NEAR_M);
        self.cross(conn, "edge:down", (at, reach), (url, arrive, motion.through(&frame), frame));
    }

    /// Tells each player who is about to reach a crossing to prepare it (ADR 0004 decision 1): a
    /// doorway with an address, an open atlas edge, or the way down, at most [`PREPARE_SECS`] away at
    /// their pace. The destination on this host is woken too, if it is stopped. Run with the door
    /// checks, once a second.
    pub(crate) fn check_prepare(&mut self) {
        let now = self.started.elapsed().as_secs_f64();
        self.check_prepare_at(now);
    }

    /// [`Self::check_prepare`] at `now`, seconds since the world started: the same clock the poses'
    /// times are on (`message_at`), so a test can step both.
    pub(crate) fn check_prepare_at(&mut self, now: f64) {
        let settings = serde_json::from_str::<serde_json::Value>(&self.settings_now()).unwrap_or_default();
        let down = down_of(&settings);
        let b = self.cfg.bounds;
        // doorways with an address they would be taken to (not a dungeon: that needs a ticket)
        let crossings: Vec<(String, String, Door)> = self
            .entities
            .map
            .values()
            .filter_map(|(_, c)| match c {
                Component::Portal(p) => {
                    let (url, arrive) = self.travel_of(p)?;
                    let url = url.filter(|u| !u.starts_with("dungeon:"))?;
                    Some((p.name.clone(), url.clone(), Door::from_portal(p, Some(url), arrive)))
                }
                _ => None,
            })
            .collect();
        // (player, what it is, the address, the frame), for those due now
        let mut orders: Vec<(u64, String, String, Frame)> = Vec::new();
        for (conn, p) in self.players.iter() {
            let Some(at) = p.at else { continue };
            if !at.iter().all(|v| v.is_finite()) {
                continue;
            }
            // a pose more than a second old says nothing about where they are heading now
            let v = match p.last_pose {
                Some((_, t)) if now - t <= POSE_STALE => p.velocity,
                _ => [0.0; 3],
            };
            let mut due: Vec<(String, String, Frame)> = Vec::new();
            for (name, url, door) in &crossings {
                let side = if door.side_of(at) < 0.0 { -1.0 } else { 1.0 };
                let across = if door.along_x { at[2] - door.at[2] } else { at[0] - door.at[0] };
                if across.abs() > door.size[0] * 0.5 + self.blocks(PREPARE_SIDE_M) {
                    continue;
                }
                let normal = if door.along_x { v[0] } else { v[2] };
                let eta = seconds_to(door.side_of(at).abs(), on_foot(-side * normal, self.cfg.scale()));
                if eta.is_some_and(|s| s < PREPARE_SECS) {
                    due.push((format!("portal:{name}"), url.clone(), door.frame(side)));
                }
            }
            // the atlas's open edges: the line of the tile's edge, a whole side
            if self.cfg.tile.is_some() {
                for (edge, d) in vox_core::terrain::EDGES {
                    let (dist, closing) = match d {
                        [1, 0] => (b.hi[0] as f32 - at[0], v[0]),
                        [-1, 0] => (at[0] - b.lo[0] as f32, -v[0]),
                        [0, 1] => (b.hi[2] as f32 - at[2], v[2]),
                        _ => (at[2] - b.lo[2] as f32, -v[2]),
                    };
                    let eta = seconds_to(dist, on_foot(closing, self.cfg.scale()));
                    if eta.is_some_and(|s| s < PREPARE_SECS)
                        && let Some((url, _, frame)) = self.edge_way(edge, at)
                    {
                        due.push((format!("edge:{edge}"), url, frame));
                    }
                }
            }
            // the way down: the bottom of the world, falling at the fall's speed
            if let Some((url, y)) = &down {
                let eta = seconds_to(at[1] - b.lo[1] as f32, -v[1]);
                if eta.is_some_and(|s| s < PREPARE_SECS) {
                    let (_, frame) = down_way(*y, at);
                    due.push(("edge:down".into(), url.clone(), frame));
                }
            }
            orders.extend(due.into_iter().map(|(key, url, frame)| (*conn, key, url, frame)));
        }
        for (conn, key, url, frame) in orders {
            let Some(p) = self.players.get_mut(&conn) else { continue };
            if p.prepared.get(&key).is_some_and(|t| now - t < PREPARE_EVERY.as_secs_f64()) {
                continue;
            }
            p.prepared.insert(key, now);
            let _ = Self::send_to(&p.tx, &ToClient::Prepare { url: url.clone(), ticket: None, frame, packs: Vec::new() });
            self.wake_on_host(&url);
        }
    }

    /// Warms the tiles across the edges a player is near (`WARM_NEAR_M`), before they reach them: each
    /// such neighbour is kept started and leased (`Ways::warm`). A player near an edge whose neighbour
    /// is not running yet is told that way is opening (`Waking`), and `check_edge_doors` shows it open
    /// once the neighbour is up. Where two edges of a corner are both near, the tile on the corner is
    /// warmed too, so a walk round it finds that tile up. Run with the door checks, once a second.
    pub(crate) fn check_warm(&mut self) {
        let (Some(tile), Some(ways)) = (self.cfg.tile.clone(), self.cfg.ways.clone()) else { return };
        let near_m = self.blocks(WARM_NEAR_M);
        let b = self.cfg.bounds;
        let (lo, hi) = ([b.lo[0] as f32, b.lo[2] as f32], [b.hi[0] as f32, b.hi[2] as f32]);
        let own = tile.id();
        // the open edges, read once for this call (the settings are parsed per read), and only when
        // someone is here. A witness warms too: the lease is short and the warm ring is what its
        // crossings test (tools/witness/edge-walk.witness); it still never keeps a world awake itself
        let open_edges: Vec<&'static str> = if !self.players.is_empty() {
            vox_core::terrain::EDGES.iter().map(|(edge, _)| *edge).filter(|edge| self.edge_open(edge)).collect()
        } else {
            Vec::new()
        };
        // per player: the near edges that have a neighbour, with its id
        let mut near_of: Vec<(u64, Vec<(&'static str, String)>)> = Vec::new();
        let mut warm: Vec<String> = Vec::new();
        for (conn, p) in self.players.iter() {
            let Some(at) = p.at else { continue };
            if !at.iter().all(|v| v.is_finite()) {
                continue;
            }
            // (edge, its step, the neighbour's id), for the edges near this player
            let mut near: Vec<(&'static str, [i32; 2], String)> = Vec::new();
            for (edge, d) in vox_core::terrain::EDGES {
                let dist = match d {
                    [1, 0] => hi[0] - at[0],
                    [-1, 0] => at[0] - lo[0],
                    [0, 1] => hi[1] - at[2],
                    _ => at[2] - lo[1],
                };
                if dist > near_m || !open_edges.contains(&edge) {
                    continue;
                }
                if let Some(next) = tile.next(d) {
                    near.push((edge, d, next.id()));
                }
            }
            // a corner: two perpendicular near edges (one east or west, one north or south)
            for (i, a) in near.iter().enumerate() {
                for other in near.iter().skip(i + 1) {
                    if (a.1[0] == 0) != (other.1[0] == 0)
                        && let Some(diag) = tile.next([a.1[0] + other.1[0], a.1[1] + other.1[1]])
                    {
                        warm.push(diag.id());
                    }
                }
            }
            warm.extend(near.iter().map(|(_, _, id)| id.clone()));
            near_of.push((*conn, near.into_iter().map(|(edge, _, id)| (edge, id)).collect()));
        }
        warm.retain(|id| *id != own);
        warm.sort();
        warm.dedup();
        for id in &warm {
            ways.warm(id);
        }
        // told once, until the way is up: a neighbour that is not on this host is Absent, and nothing
        // is starting for it, so it is not called opening
        let mut tell: Vec<(u64, String)> = Vec::new();
        for (conn, edges) in &near_of {
            for (edge, id) in edges {
                if matches!(ways.way(id), doors::Way::Running | doors::Way::Absent) {
                    continue;
                }
                let key = format!("edge:{edge}");
                if self.players.get(conn).is_some_and(|p| p.doors.get(&key) == Some(&DoorState::Waking)) {
                    continue;
                }
                tell.push((*conn, key));
            }
        }
        for (conn, key) in tell {
            self.tell_door(conn, &key, DoorState::Waking);
        }
    }

    /// Starts the world at `url` when it is on this host and stopped (`Ways::wake`), so its start
    /// hides behind the approach (ADR 0004 decision 1). Nothing for an address on another host, or
    /// with no host to ask.
    pub(crate) fn wake_on_host(&self, url: &str) {
        let Some(ways) = self.cfg.ways.as_deref() else { return };
        let Some(name) = local_name(url) else { return };
        if ways.way(&name) == doors::Way::Stopped {
            ways.wake(&name);
        }
    }

    /// Is this tile's `edge` open? An edge the Settings entity no longer lists is closed; a world
    /// whose settings say nothing about edges stays open, as every world was before this rule.
    pub(crate) fn edge_open(&self, edge: &str) -> bool {
        let closed = serde_json::from_str::<serde_json::Value>(&self.settings_now())
            .ok()
            .and_then(|s| s["atlas"]["edges"].as_array().map(|e| !e.iter().any(|x| x.as_str() == Some(edge))))
            .unwrap_or(false);
        !closed
    }
}
