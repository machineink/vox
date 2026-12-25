//! Joining and watching: what a newcomer is sent, admitting players and witnesses, who is here (moved verbatim from world.rs, G2).

use super::*;

impl WorldState {
    /// The world as a newcomer gets it: welcome, chunks, every entity (nearest `from` first),
    /// ready, weather, who's here. The entities come before `Ready` so a client has them all
    /// when it is told the world is complete. False if they couldn't keep up.
    /// With `interest` (a client that streams by view), only the chunks within its view, nearest
    /// first; without, every chunk, as before.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn send_world(&self, tx: &mpsc::Sender<Message>, you: u32, name: &str, names: bool, from: [f32; 3], interest: Option<&mut Interest>) -> bool {
        // a client that streams is told the radius it was granted, so it drops chunks where this
        // world forgets them
        let settings = match &interest {
            Some(i) => {
                let mut s: serde_json::Value = serde_json::from_str(&self.settings_now()).unwrap_or_else(|_| serde_json::json!({}));
                s["view_radius"] = serde_json::json!(i.radius());
                // the world's rings, not the view's: a client's rings can change later (its far
                // field is switched on), and what it was granted must still cover them
                s["view_rings"] = serde_json::json!(self.limits().rings.min(vox_core::wire::MAX_VIEW_RINGS));
                s.to_string()
            }
            None => self.settings_now(),
        };
        let mut ok = Self::send_to(
            tx,
            &ToClient::Welcome {
                you,
                world: self.cfg.name.clone(),
                palette: self.cfg.palette.clone(),
                block_size: self.cfg.block_size,
                bounds: self.cfg.bounds,
                spawn: self.spawn,
                settings,
                name: name.to_string(),
                // the world's resolved packs, as the client checks what it fetched against them
                // (packs.rs `to_use`; the list was checked when the world opened)
                signed_packs: self.signed_packs.iter().map(crate::signed_packs::to_use).collect(),
            },
        );
        // the packs' id ranges come before any chunk, so a client knows what a pack id is before it
        // meshes one. A world with no required pack sends nothing, as before packs existed.
        if let Some(a) = &self.packs {
            let required = a.refs();
            if !required.is_empty() {
                ok &= Self::send_to(tx, &ToClient::Packs { required });
            }
        }
        // the client stands where its doorway's ticket said, which a party's copy of a generated world could
        // not have told it: it is put at the entrance before `Ready`, so no pose comes from anywhere else
        if names && self.entrance_is_its_own() && from == self.spawn {
            let yaw = self.entities.map.values().find_map(|(_, c)| if let Component::Spawn(s) = c { Some(s.yaw) } else { None });
            ok &= Self::send_to(tx, &ToClient::Arrived { at: from, yaw: yaw.unwrap_or(0.0) });
        }
        // a client that streams gets the nearest chunks now and the rest paced (`stream_chunks`): a
        // whole view (a planet tile at 16 chunks is about 9,000 chunks, each with its light) would not
        // fit the connection's queue, and a client on a slow link was dropped as fallen behind
        let keys = match interest {
            Some(i) => {
                i.queue(self.world.chunk_keys());
                i.take_first(JOIN_CHUNKS)
            }
            None => self.world.keys(),
        };
        for k in keys {
            if let Some(m) = self.chunk_message(k) {
                // a chunk's light (protocol 18) and then its states (protocol 13) come right after it
                let light = self.chunk_light_message(k);
                let states = self.chunk_state_message(k);
                ok &= Self::send_chunk(tx, &m, light.as_ref(), states.as_ref());
            }
        }
        for batch in entities::batches(self.entities.all_from(from)) {
            ok &= Self::send_to(tx, &ToClient::Entities(batch));
        }
        ok &= Self::send_to(tx, &ToClient::Ready);
        if let Some(w) = &self.weather {
            ok &= Self::send_to(tx, &ToClient::Weather(Box::new(w.keyframe())));
        }
        for p in self.players.values() {
            // a witness comes as `WITNESS_NAME` and a ghost, as it is announced to the others (witness.md
            // section 4); watchers get no names at all, as before
            let name = if !names {
                String::new()
            } else if p.witness {
                WITNESS_NAME.to_string()
            } else {
                p.name.clone()
            };
            ok &= Self::send_to(tx, &ToClient::Joined { player: p.id, name, avatar: p.avatar.clone() });
            if p.witness {
                ok &= Self::send_to(tx, &ToClient::Ghost { player: p.id });
            }
        }
        ok
    }

    /// Someone watching without playing: the world and what happens in it, no names.
    pub(crate) fn watch(&mut self, conn: u64, tx: mpsc::Sender<Message>, protocol: u32, view: Option<View>) {
        let bye = |why: &str| {
            let _ = tx.try_send(Message::Binary(wire::encode(&ToClient::Bye { why: why.into() }).into()));
        };
        if protocol != PROTOCOL {
            return bye(&format!("this world speaks version {PROTOCOL}; please update"));
        }
        // a prepared crossing (ADR 0004 decision 1) opens a watcher link too, and the client cannot
        // mark it (no wire change): each player here may hold one on top of the viewers, so the cap
        // is max_watchers + max_players
        if self.watchers.len() >= self.cfg.max_watchers + self.cfg.max_players {
            return bye("too many watching; try again soon");
        }
        // no player has this number: the watcher's own poses never come back to it
        let from = self.spawn;
        // a watcher sees round the centre its view gives (a crossing being prepared watches round
        // its arrival; ADR 0004 decision 2), else round the spawn; it can't send another view to
        // move it. Interest holds the centre to the world's chunks and a radius round them.
        let centre = view.map_or_else(|| ChunkKey::of(from.map(|v| v.floor() as i32)), |v| v.centre);
        let mut interest = view.map(|v| Interest::new(View { centre, ..v }, self.limits(), self.cfg.bounds));
        let far = view.map(|v| FarInterest::new(View { centre, ..v }, self.limits(), self.far_bounds()));
        if self.send_world(&tx, u32::MAX, "", false, from, interest.as_mut()) {
            self.watchers.insert(conn, tx);
            if let Some(i) = interest {
                self.watcher_interest.insert(conn, i);
            }
            if let Some(f) = far {
                self.watcher_far.insert(conn, f);
            }
        }
    }

    /// A player's join (the tests' form; the event loop calls `join_as` with the admitted witness flag).
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn join(&mut self, conn: u64, tx: mpsc::Sender<Message>, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, view: Option<View>) {
        self.join_as(conn, tx, protocol, name, avatar, account, arrive, view, false);
    }

    /// Start a player who came through a crossing moving as their ticket says (`Ticket::motion`),
    /// held to the same limits as a move (`Motion::sane`). It runs after `join_as` has built the
    /// player, and nothing reads a player's velocity in between, so it is in place before the first
    /// frame. A player without a ticket keeps the still start.
    pub(crate) fn arrive_moving(&mut self, conn: u64, motion: Option<Motion>) {
        let Some(m) = motion else { return };
        let block_size = self.cfg.block_size;
        let gravity = vox_core::moves::Falling::from_settings(&self.applied).gravity;
        if let Some(p) = self.players.get_mut(&conn) {
            p.velocity = m.sane(block_size).velocity;
            // the walk falls on as the client does from its arrival
            if let Some(w) = p.walk.as_mut() {
                // the motion is what the client said at the doorway: a body the server owns rises no
                // faster than it could jump
                if w.owned {
                    let jump = (2.0 * gravity * vox_core::movement::Tuning::default().jump).sqrt() / block_size;
                    p.velocity[1] = p.velocity[1].min(jump);
                }
                w.state.vy = p.velocity[1];
            }
        }
    }

    /// `join`, or a witness's join (`witness`, witness.md section 3). A witness is announced to the
    /// others as `WITNESS_NAME` and a ghost (section 4), asks the directory for no rights, and counts
    /// against `max_witnesses`, not `max_players`.
    /// It is set before anything else reads the player, so no one sees it come in as a player.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn join_as(&mut self, conn: u64, tx: mpsc::Sender<Message>, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, view: Option<View>, witness: bool) {
        self.join_with(conn, tx, protocol, name, avatar, account, arrive, view, witness, None, None);
    }

    /// A watcher's socket becomes a player's (`ToServer::Promote`): it keeps its sender and the
    /// interests the watcher had, re-centred on where the player arrives, so the chunks and far
    /// tiles it was sent are not sent again (`Interest::queue` skips what is held). Everything else
    /// is a join (`join_with`: protocol, capacity and witness caps, `Welcome` with its real number,
    /// `Joined` to the others), then the light and states of the chunks it already held are sent
    /// again, nearest first, as far as the connection's queue has room (the rest are queued to be sent
    /// whole, paced, like any chunk the player lacks): the client has just been told the world anew.
    /// A connection that is not a watcher is left alone.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn promote(&mut self, conn: u64, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, motion: Option<Motion>, witness: bool) {
        let Some(tx) = self.watchers.remove(&conn) else { return };
        let mut interest = self.watcher_interest.remove(&conn);
        let mut far = self.watcher_far.remove(&conn);
        let from = arrive.unwrap_or(self.spawn);
        let centre = ChunkKey::of(from.map(|v| v.floor() as i32));
        let (limits, bounds, far_bounds) = (self.limits(), self.cfg.bounds, self.far_bounds());
        if let Some(i) = interest.as_mut() {
            i.set_view(View { centre, ..i.view() }, limits, bounds);
        }
        if let Some(f) = far.as_mut() {
            f.set_view(View { centre, ..f.view() }, limits, far_bounds);
        }
        let held = interest.as_ref().map(Interest::held_nearest).unwrap_or_default();
        self.join_with(conn, tx, protocol, name, avatar, account, arrive, None, witness, interest, far);
        self.arrive_moving(conn, motion);
        let Some(tx) = self.players.get(&conn).map(|p| p.tx.clone()) else { return };
        for (n, k) in held.iter().enumerate() {
            if tx.capacity() <= PROMOTE_QUEUE_RESERVE {
                // the queue is nearly full: this chunk and the rest come again through the paced stream
                // with their light and states (`stream_chunks`), so none is left without its light
                if let Some(i) = self.players.get_mut(&conn).and_then(|p| p.interest.as_mut()) {
                    for k in &held[n..] {
                        i.resend(*k);
                    }
                }
                break;
            }
            for m in [self.chunk_light_message(*k), self.chunk_state_message(*k)].into_iter().flatten() {
                let _ = Self::send_to(&tx, &m);
            }
        }
    }

    /// Where a ticket's arrival point puts a player: as given, except in a party's copy of a generated
    /// world, whose layout is its own (the doorway that led here could not know it): there a traveller
    /// starts at the world's spawn, where its generator put the entrance (`send_world` tells the client).
    /// Not for a resume, whose place is one the player had here.
    pub(crate) fn arrival(&self, arrive: Option<[f32; 3]>) -> Option<[f32; 3]> {
        arrive.map(|a| if self.entrance_is_its_own() { self.spawn } else { a })
    }

    /// Whether this is a party's copy of a generated world: see [`Self::arrival`].
    fn entrance_is_its_own(&self) -> bool {
        self.cfg.instance && self.cfg.seed_world.as_ref().is_some_and(|l| l.is_generated())
    }

    /// `join_as`, with the interests a watcher already had (`promote`) in place of new ones.
    #[allow(clippy::too_many_arguments)]
    fn join_with(&mut self, conn: u64, tx: mpsc::Sender<Message>, protocol: u32, name: String, avatar: Vec<u8>, account: Option<u64>, arrive: Option<[f32; 3]>, view: Option<View>, witness: bool, kept_interest: Option<Interest>, kept_far: Option<FarInterest>) {
        let bye = |why: &str| {
            let _ = tx.try_send(Message::Binary(wire::encode(&ToClient::Bye { why: why.into() }).into()));
        };
        if protocol != PROTOCOL {
            return bye(&format!("this world speaks version {PROTOCOL}; please update"));
        }
        if witness {
            if self.witnesses_here() >= self.cfg.max_witnesses {
                return bye("too many witnesses here");
            }
        } else if self.players_here() >= self.cfg.max_players {
            return bye("the world is full");
        }
        let id = conn as u32;
        // a world with no sign-in takes the name as it comes (`connection::admit`), so it is made
        // fit to show here: blank, all spaces or all control characters all become `player <id>`
        let name = crate::connection::clean(&name, 24);
        // the ids from GHOST_ID_BASE up are this world's ghosts' (ghosts.rs), so a connection that high
        // is refused rather than sharing an id with one
        if id >= vox_core::neighbour::GHOST_ID_BASE {
            return bye("this world is full");
        }
        let name = if name.is_empty() { format!("player {id}") } else { name };
        // the view is centred on where they really start (a fresh client guesses before it knows
        // the spawn), so what joining sends is what is round them
        let from = arrive.unwrap_or(self.spawn);
        let centre = ChunkKey::of(from.map(|v| v.floor() as i32));
        let mut interest = kept_interest.or_else(|| view.map(|v| Interest::new(View { centre, ..v }, self.limits(), self.cfg.bounds)));
        let far = kept_far.or_else(|| view.map(|v| FarInterest::new(View { centre, ..v }, self.limits(), self.far_bounds())));
        let ok = self.send_world(&tx, id, &name, true, from, interest.as_mut());
        if !ok {
            return;
        }
        // a player in a damage world starts at full health, or with what they had if they left it
        // alive a moment ago (`keep_vitals`), and is told before anyone hears of them (health.md
        // section g); a witness takes no damage (health.md, decisions for 0.5.0)
        let damaged = !witness && self.damage_here();
        let vitals = account.filter(|_| damaged).and_then(|a| self.take_vitals(a));
        let health = damaged.then(|| vitals.as_ref().map_or_else(|| vox_core::health::Health::full(self.started.elapsed().as_secs_f64()), Vitals::health));
        let breath = vitals.as_ref().map_or_else(vox_core::health::Breath::full, |v| v.breath);
        if let Some(h) = health {
            let _ = Self::send_to(&tx, &ToClient::Health { hp: h.hp(), max: vox_core::health::MAX_HP });
        }
        let health_told = health.map_or(0, |h| h.hp());
        // what a signed-in player has, from the shared bag (a guest has none, a witness takes none)
        if let Some(a) = account.filter(|_| !witness)
            && let Some(msg) = crate::inventory::Store::open(&self.cfg, &self.db).and_then(|s| s.snapshot_message(a))
        {
            let _ = Self::send_to(&tx, &msg);
        }
        if witness {
            // the others learn of it under `WITNESS_NAME`, never its real name, and draw it as a ghost
            // (witness.md section 4); the real name goes to the log only
            self.broadcast(&ToClient::Joined { player: id, name: WITNESS_NAME.to_string(), avatar: avatar.clone() }, None);
            self.broadcast(&ToClient::Ghost { player: id }, None);
            audit(&name, account, &format!("joined at {}", at_text(from)));
        } else {
            self.broadcast(&ToClient::Joined { player: id, name: name.clone(), avatar: avatar.clone() }, None);
            tracing::info!("{name} joined ({} here)", self.players_here() + 1);
        }
        let bucket = Bucket::new(self.cfg.edit_rate, self.cfg.edit_rate);
        // Where they start, as far as move checks go: a ticket's arrival point, or for someone
        // signed in without one the spawn (a signed-in player coming through a portal brings a
        // ticket). Guests, who can't get tickets, and worlds without sign-in take the first
        // position as it is, unless the server owns their place (`--authoritative-moves`): then it
        // starts at the spawn, never at their first pose.
        let owned = walk::owns(&self.cfg, account, witness);
        let mut moves = vox_core::moves::Moves::default();
        let now = self.started.elapsed().as_secs_f64();
        let start = arrive.or_else(|| (owned || account.is_some() && !self.cfg.trust_moves).then_some(self.spawn));
        if let Some(at) = start {
            moves.start(at, now);
        }
        let voice = Bucket::new(MAX_VOICE_PER_SECOND, VOICE_BURST);
        let edits = Bucket::new(EDIT_RATE, EDIT_RATE);
        let fill_cells = Bucket::new(FILL_CELLS_PER_MINUTE as f32 / 60.0, MAX_FILL_CELLS as f32);
        let uses = Bucket::new(USES_PER_SECOND, USES_PER_SECOND);
        // the builds this account kept before it left, if it is signed in and left with some
        let kept = match account {
            Some(a) => self.take_away(a),
            None => VecDeque::new(),
        };
        // the waypoints this account found here before (a guest starts with none)
        let found = waypoints::Found::new(
            account.map_or_else(BTreeSet::new, |a| waypoints::load_found(&self.db, a)),
            account.map_or_else(BTreeSet::new, |a| waypoints::load_planet_found(&self.cfg, a)),
        );
        // a signed-in player's quest book is read from the directory (quests.rs): the same book on a planet's
        // tiles and in a party's copy, since the directory is what they share
        self.agents.quests.join(account, witness);
        // a Limbo's way on is woken as a player arrives, so its respawn (`limbo_step`, `Respawn`) finds
        // the world up rather than stopped: those trips are sent at once, with no hold
        if is_limbo(&self.applied)
            && let Some(url) = respawn_of(&self.applied).url
        {
            self.wake_on_host(&url);
        }
        self.players.insert(conn, Player { id, name: name.clone(), avatar, tx, at: start, moves, corrected_at: -1.0, bucket, voice, account, witness, witness_dropped: HashMap::new(), audit: None, reported_at: None, edits, fill_cells, uses, pending: None, pending_fill: None, clipboard: None, kept, doors: HashMap::new(), interest, far, last_rights: None, joined_at: now, auto_sent: false, fell: false, struck_told: None, last_pose: None, velocity: [0.0; 3], prepared: HashMap::new(), health, health_told, fall: vox_core::health::Fall::default(), fly: Default::default(), dead: false, breath, blob: Vec::new(), pose_n: 0, found, walk: start.filter(|_| owned || self.cfg.shadow_walk).map(|at| walk::Walk::new(at, self.cfg.scale()).owned_by_server(owned)), history: Default::default() });
        // after `Welcome`: the stamina and cooldowns they left with
        if let Some(pc) = vitals.and_then(Vitals::into_combat) {
            self.restore_combat(conn, id, pc);
        }
        // a signed-in account that joins here for real is no ghost here any more (ghosts.rs): a crossing
        // does not show the same account twice
        if let Some(a) = account {
            self.ghosts_account_joined(a);
        }
        // their rights, after the world (so after `Welcome`). A signed-in account whose role is not
        // known is asked of the directory now, so the answer (`editor_answer`) comes soon.
        // a witness is no editor: no role is asked of the directory and no rights are sent
        if !witness {
            let ask = account.filter(|&a| self.role_of(a).is_none());
            if let (Some(a), Some(asks)) = (ask, &self.editors) {
                let _ = asks.try_send(Asking { conn, account: a });
            }
            self.send_rights(conn, false);
        }
        self.send_waypoints(conn);
        self.send_far_waypoints(conn);
    }

    /// The players here, not counting witnesses (witness.md section 3): what `max_players` and the
    /// logs count.
    pub(crate) fn players_here(&self) -> usize {
        self.players.values().filter(|p| !p.witness).count()
    }

    /// The names of the players here, sorted, for the status page. Witnesses are not named there
    /// (witness.md section 3).
    pub(crate) fn player_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.players.values().filter(|p| !p.witness).map(|p| p.name.clone()).collect();
        names.sort();
        names
    }

    /// The witnesses here, counted against `max_witnesses`.
    pub(super) fn witnesses_here(&self) -> usize {
        self.players.values().filter(|p| p.witness).count()
    }

    /// Send `conn` on to `url`, arriving at `arrive` moving as `motion` (both in the arriving
    /// world's frame) through `frame`: with a ticket from the directory when there is one.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_on(&self, conn: u64, account: Option<u64>, tx: &mpsc::Sender<Message>, url: String, arrive: [f32; 3], motion: Motion, frame: Frame) {
        self.send_on_door(conn, account, tx, None, url, arrive, motion, frame)
    }

    /// `send_on` through the doorway or crossing `door`: if the directory refuses the trip, that one is
    /// told closed, so the client stops waiting at it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_on_door(&self, conn: u64, account: Option<u64>, tx: &mpsc::Sender<Message>, door: Option<&str>, url: String, arrive: [f32; 3], motion: Motion, frame: Frame) {
        // (turned into the far frame it may have grown past a limit by rounding: held again)
        let motion = motion.sane(self.cfg.block_size);
        match (&self.trips, account) {
            (Some(trips), Some(account)) => {
                let trip = Trip { conn, account, to: url.clone(), arrive, motion, frame, door: door.map(String::from) };
                if trips.try_send(trip).is_err() {
                    // the directory is far behind: go on without a ticket (a dungeon's address is no place to dial)
                    let m = if url.starts_with("dungeon:") { ToClient::Notice { text: "The way is closed".into() } } else { ToClient::Travel { url, ticket: None, arrive, motion, frame, packs: Vec::new() } };
                    let _ = Self::send_to(tx, &m);
                } else if let (Some(door), true) = (door, url.starts_with("dungeon:")) {
                    // a dungeon's copy may be made and started for this trip, which takes longer than a client
                    // waits for an answer: it is told the way is opening, and waits as at a waking doorway
                    let _ = Self::send_to(tx, &ToClient::DoorState { portal: door.to_string(), state: DoorState::Waking });
                    let _ = Self::send_to(tx, &ToClient::Notice { text: DoorState::Waking.line(door).unwrap_or_default() });
                }
            }
            // no directory here, or a guest: no ticket to be had
            _ => {
                let _ = Self::send_to(tx, &ToClient::Travel { url, ticket: None, arrive, motion, frame, packs: Vec::new() });
            }
        }
    }
}
