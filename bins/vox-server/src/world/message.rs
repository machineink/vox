//! The dispatch of a player's messages to the world (moved verbatim from world.rs, G2; to be split by family later).

use super::*;

/// What a player asked of their bag and equipment.
enum ItemAct {
    Equip(String),
    Unequip(u8),
    Use(String),
}

impl WorldState {
    /// Equip, unequip or use an item, judged as an edit is: a signed-in player (a guest has no bag)
    /// within their edit rate, on what the message's fields allow. The change is one transaction in
    /// the shared bag (`inventory::Store`), and the player is then sent their bag, whatever came of
    /// it, so a client that asked for something it cannot have corrects itself. A refusal changes
    /// nothing. A message over the rate is dropped with no reply, so a flood buys no traffic.
    /// A healing item is used only where damage is on and the player is hurt and alive; the
    /// half-hearts go to `heal`, and the health flush sends them with the tick.
    fn item_act(&mut self, conn: u64, now: f64, act: ItemAct) {
        let Some(p) = self.players.get_mut(&conn) else { return };
        let Some(account) = p.account else { return };
        if !p.bucket.take(now) {
            return;
        }
        let tx = p.tx.clone();
        let hurt = !p.dead && p.health.is_some_and(|h| h.hp() < vox_core::health::MAX_HP);
        let hurt = hurt && self.damage_here();
        let Some(store) = crate::inventory::Store::open(&self.cfg, &self.db) else { return };
        let mut healed = None;
        match act {
            ItemAct::Equip(id) => {
                if wire::sane_item_id(&id) {
                    store.equip_item(account, &id);
                }
            }
            ItemAct::Unequip(code) => {
                if wire::sane_slot(code)
                    && let Some(slot) = vox_core::gear::Slot::from_code(code)
                {
                    store.unequip_item(account, slot);
                }
            }
            ItemAct::Use(id) => {
                if wire::sane_item_id(&id) {
                    healed = store.use_heal(account, &id, hurt);
                }
            }
        }
        let snapshot = store.snapshot_message(account);
        drop(store);
        if let Some(n) = healed {
            self.heal(conn, n);
        }
        if let Some(msg) = snapshot
            && !Self::send_to(&tx, &msg)
        {
            self.leave(conn);
        }
    }

    pub(crate) fn message(&mut self, conn: u64, msg: ToServer) {
        let now = self.started.elapsed().as_secs_f64();
        self.message_at(conn, msg, now);
    }

    /// [`Self::message`] at `now`, seconds since the world started. The run loop reads the clock;
    /// a test gives the time itself, so what depends on when a pose came (a velocity, a rate
    /// bucket) can be stepped without waiting.
    pub(crate) fn message_at(&mut self, conn: u64, msg: ToServer, now: f64) {
        // the world's laws first (`laws.rs`): a refused message is answered there and goes no further
        if !self.laws_gate(conn, &msg) {
            return;
        }
        let Some(p) = self.players.get_mut(&conn) else { return };
        // a witness is a test presence (witness.md section 3): an allow-list, so a message kind not
        // named here is dropped; each kind is counted, and logged on its first drop. A trip to a
        // waypoint (`GoTo`, `GoToFar`) is allowed: `go_to` and `go_to_far` let a witness go to any
        // waypoint, and a dropped one would leave that rule dead.
        if p.witness
            && !matches!(
                msg,
                ToServer::Pose { .. } | ToServer::Through { .. } | ToServer::View(_) | ToServer::Respawn | ToServer::GoTo { .. } | ToServer::GoToFar { .. }
            )
        {
            let kind = to_server_kind(&msg);
            let n = p.witness_dropped.entry(kind).or_insert(0);
            *n += 1;
            if *n == 1 {
                audit(&p.name, p.account, &format!("{kind} dropped"));
            }
            return;
        }
        // a block that held something and was changed: who changed it, and where (props that
        // stood on it are dealt with once the player is no longer borrowed)
        let mut broke: Option<(String, Option<u64>, [i32; 3])> = None;
        // a fire block placed: the blocks round it are lit once the edit is made (`ignite_around`)
        let mut lit_by: Option<([i32; 3], Option<u64>)> = None;
        // an accepted pose: the waypoints near it are looked for once the player is no longer borrowed
        let mut found_at: Option<[f32; 3]> = None;
        match msg {
            ToServer::Hello { .. } | ToServer::Watch { .. } | ToServer::Promote { .. } => {}
            ToServer::UseBlock { id, cell } => {
                // a use takes the same rate budget as an edit
                let took = p.bucket.take(now);
                let (account, at) = (p.account, p.at);
                let done = if took { self.use_block(account, at, cell) } else { Err(Why::TooFast) };
                match done {
                    Err(why) => {
                        let sent = match self.players.get(&conn) {
                            Some(p) => Self::send_to(&p.tx, &ToClient::Refused { id: u32::from(id), why }),
                            None => true,
                        };
                        if !sent {
                            self.leave(conn);
                        }
                    }
                    Ok(applied) if !applied.is_empty() => self.broadcast_edits(applied),
                    Ok(_) => {}
                }
            }
            // a player uses a prop they aim at (protocol 17). It must be within reach of where the
            // player stands, as checked, and the player's own use rate must allow it; a refused Use
            // is dropped with no reply, as there is nothing for the client to fix. Reach is judged
            // first, so a far prop costs the player no token.
            ToServer::Use { prop } => {
                let spot = match self.entities.map.get(&prop) {
                    Some((_, Component::Prop(q))) => Some(q.at.map(|c| c as f32 / vox_core::entity::PROP_UNITS_PER_BLOCK as f32)),
                    _ => None,
                };
                let near = match (spot, p.at) {
                    (Some(s), Some(a)) => {
                        let scale = self.cfg.scale();
                        let eye = [a[0], a[1] + vox_core::body::Player::at(scale).eyes, a[2]];
                        let d2: f32 = (0..3).map(|i| (s[i] - eye[i]).powi(2)).sum();
                        d2 <= scale.blocks(edit::REACH_M).powi(2)
                    }
                    _ => false,
                };
                let mut used = false;
                if near && p.uses.take(now) {
                    self.script_index.use_prop(self.script_tick, prop, p.id);
                    used = true;
                }
                if used {
                    self.prop_used(conn, prop);
                }
            }
            ToServer::Put { id, entity, expect, component } => {
                self.entity_edit(conn, id, Edit::Put { entity, expect, component });
            }
            ToServer::Remove { id, entity, expect } => {
                self.entity_edit(conn, id, Edit::Remove { entity, expect });
            }
            ToServer::Build { id, node } => self.entity_edit(conn, id, Edit::Build { node }),
            // talking to an agent (docs/design/ai-navigation.md section 5): checked in agents/talk.rs
            ToServer::Talk { agent } => self.talk_start(conn, now, agent),
            ToServer::Choose { agent, choice } => self.talk_choose(conn, now, agent, choice),
            ToServer::TalkEnd { agent } => self.talk_close(conn, agent),
            // an editor's script (protocol 17): rate limited and judged as an edit, then kept by `store_script`
            ToServer::PutScript { id, source } => self.entity_edit(conn, id, Edit::Script { source }),
            // a copy (protocol 18, docs/design/copy-paste.md): judged and read by `start_copy`
            ToServer::Copy { id, min, max } => self.start_copy(conn, id, min, max),
            ToServer::Order { agent, order } => self.order_agent(conn, now, agent, order),
            ToServer::Ability { id, aim, target, seq } => self.ability_used(conn, now, id, aim, target, seq),
            // wearing, taking off and using a bag's items (docs/design/items.md): `item_act`
            ToServer::EquipItem { item } => self.item_act(conn, now, ItemAct::Equip(item)),
            ToServer::UnequipItem { slot } => self.item_act(conn, now, ItemAct::Unequip(slot)),
            ToServer::UseItem { item } => self.item_act(conn, now, ItemAct::Use(item)),
            // items on the floor (docs/design/items.md): judged and made in `drops.rs`
            ToServer::DropItem { item, count } => self.drop_item(conn, now, item, count),
            ToServer::Pickup { drop } => self.pickup(conn, now, drop),
            // move commands (protocol 22): read and run by the movement step, not yet handled here
            ToServer::Input { .. } => {}
            // the clipboard saved as a template folder (step 6 of world-generators.md): `save_template`
            ToServer::SaveTemplate { id, name, tags, ground, anchors } => self.save_template(conn, id, name, tags, ground, anchors),
            // a paste (protocol 18, docs/design/copy-paste.md): the sender's clipboard, written by `start_paste`
            ToServer::Paste { id, at, turn, mirror, air } => self.start_paste(conn, id, at, turn, mirror, air, None, false),
            ToServer::Stamp { id, blueprint, at, turn, mirror, slots, copies } => self.start_stamp(conn, id, &blueprint, at, turn, mirror, &slots, copies),
            ToServer::GoTo { to } => {
                if p.bucket.take(now) {
                    self.go_to(conn, to, now);
                }
            }
            ToServer::GoToFar { name } => {
                if p.bucket.take(now) {
                    self.go_to_far(conn, &name, now);
                }
            }
            ToServer::GoWorld { name } => {
                if p.bucket.take(now) {
                    self.go_world(conn, &name, now);
                }
            }
            ToServer::Unbuild { id, build } => self.start_unbuild(conn, id, build),
            // a box fill (protocol 14): judged and queued by `start_fill`
            ToServer::Fill { id, min, max, block, mode } => self.start_fill(conn, id, min, max, block, mode),
            // ask to respawn (protocol 16, ADR 0008): on from Limbo once its wait has passed, or from
            // any other world to Limbo; rate limited like a doorway
            ToServer::Respawn => {
                if !p.bucket.take(now) {
                    return;
                }
                let (account, tx, joined) = (p.account, p.tx.clone(), p.joined_at);
                if is_limbo(&self.applied) {
                    let r = respawn_of(&self.applied);
                    if now - joined >= r.wait_s
                        && let Some(url) = r.url
                    {
                        self.send_on(conn, account, &tx, url, r.arrive, Motion::still(r.yaw), Frame::SAME);
                    }
                } else if self.cfg.limbo.is_some() {
                    self.to_limbo(conn, account, &tx);
                } else {
                    // no Limbo here: back to the spawn, and the moves check starts from there
                    p.moves.start(self.spawn, now);
                    p.at = Some(self.spawn);
                    let _ = Self::send_to(&tx, &ToClient::Correct { at: self.spawn });
                    // a respawn is a fresh start: no fall in progress, not dead, and full health (health.md d.3);
                    // the tick's `health_flush` sends the health
                    p.fall.reset();
                    p.dead = false;
                    p.breath = vox_core::health::Breath::full();
                    if let Some(h) = p.health.as_mut() {
                        h.heal(vox_core::health::MAX_HP);
                    }
                }
            }
            // where they are and how far they see: what comes into view is queued, nearest first;
            // a player who starts streaming only now is sent what's in view again
            ToServer::View(v) => {
                let (limits, bounds) = (self.limits(), self.cfg.bounds);
                let far_bounds = self.far_bounds();
                let Some(p) = self.players.get_mut(&conn) else { return };
                let changed = match p.interest.as_mut() {
                    Some(i) => i.set_view(v, limits, bounds),
                    None => {
                        p.interest = Some(Interest::new(v, limits, bounds));
                        true
                    }
                };
                // the far tiles follow the same view
                match p.far.as_mut() {
                    Some(f) => {
                        f.set_view(v, limits, far_bounds);
                    }
                    None => p.far = Some(FarInterest::new(v, limits, far_bounds)),
                }
                // the same view again: nothing new to queue
                if changed && let Some(i) = p.interest.as_mut() {
                    i.queue(self.world.chunk_keys());
                }
            }
            ToServer::Through { portal, side, motion } => {
                // a witness's crossing, and where it stood, at most one line a second (witness.md section 6);
                // logged before the rate check, so a crossing the bucket refuses is in the log too
                if p.witness {
                    let at = p.at.map_or_else(|| "no place yet".to_string(), at_text);
                    audit_paced(p, now, &format!("through {} from {at}", audit_text(&portal)));
                }
                if !p.bucket.take(now) {
                    return;
                }
                // how they say they move, held to what a player can do here
                let motion = motion.sane(self.cfg.block_size);
                if portal == "edge:down" {
                    return self.over_down(conn, motion);
                }
                if let Some(edge) = portal.strip_prefix("edge:") {
                    return self.over_edge(conn, edge, motion);
                }
                let at = p.at;
                let witness = p.witness;
                // a doorway within this world (no url) is not a trip; a world or pair doorway is
                // resolved by the directory, and `trip_door` finds only those that lead somewhere
                let Some((door, at)) = self.trip_door(&portal).zip(at) else { return };
                // they must be in the doorway (or as good as: a pose or two behind), unless this
                // world takes positions on trust
                let side = if side < 0 { -1.0 } else { 1.0 };
                if !self.cfg.trust_moves && !witness && !(door.within(at) && door.side_of(at).abs() <= self.blocks(THROUGH_SLACK_M)) {
                    return;
                }
                self.go_through(conn, &door, at, side, motion);
            }
            ToServer::Climate(c) => {
                // no air here to change
                let Some(w) = &mut self.weather else { return };
                // a planet's tile takes its air from the planet's sky: a climate set here would not hold
                if w.forcing.is_some() {
                    return;
                }
                if !p.bucket.take(now) {
                    return;
                }
                let c = Climate { ground: w.climate.ground, ..c.sane() };
                tracing::info!("{} changed the weather", p.name);
                w.climate = c;
                if let Ok(j) = serde_json::to_string(&c) {
                    let _ = self.db.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('climate', ?1)", [j]);
                }
                self.send_weather();
            }
            ToServer::Pose { at, blob } => {
                let b = self.cfg.bounds;
                // a witness goes anywhere (witness.md section 3): its moves are not checked, and it
                // reaches no objective; the bounds and the fall to Limbo are the same for it
                let witness = p.witness;
                // a fall 64 blocks under the floor goes to Limbo, once per fall, where this world has
                // one (a Limbo itself has no fall to take). Once they are back in bounds the next
                // fall counts again; until then the pose is corrected as any out-of-bounds one is.
                if at.iter().all(|v| v.is_finite())
                    && at[1] < (b.lo[1] - 64) as f32
                    && self.cfg.limbo.is_some()
                    && !is_limbo(&self.applied)
                    && !p.fell
                {
                    p.fell = true;
                    let (account, tx) = (p.account, p.tx.clone());
                    return self.to_limbo(conn, account, &tx);
                }
                // where they say they are must be somewhere they could have got to
                let inside = at.iter().all(|v| v.is_finite())
                    && (at[0] as i32) > b.lo[0] - 64
                    && (at[0] as i32) < b.hi[0] + 64
                    && (at[2] as i32) > b.lo[2] - 64
                    && (at[2] as i32) < b.hi[2] + 64
                    && (at[1] as i32) > b.lo[1] - 64
                    && (at[1] as i32) < b.hi[1] + 128;
                let checked = if !inside {
                    Err(p.moves.last().unwrap_or(self.spawn))
                } else if self.cfg.trust_moves || witness {
                    Ok(())
                } else {
                    // the world's falling, from the settings it runs on (the same numbers the client's
                    // body falls with), so a world that lets people fall faster is checked the same way
                    p.moves.set_falling(vox_core::moves::Falling::from_settings(&self.applied));
                    p.moves.check(at, now, self.cfg.block_size, self.spawn)
                };
                match checked {
                    Ok(()) => {
                        // the velocity from a baseline pose at least VELOCITY_MIN_DT old (`check_prepare` reads
                        // it); the baseline stays until then. A pose that jumps farther than the fastest plausible
                        // speed over PREPARE_SECS is a teleport (a correction, a doorway), not a velocity: the
                        // baseline moves to it and the velocity is zero.
                        let scale = self.cfg.scale();
                        let fastest = scale.blocks(vox_core::moves::Falling::from_settings(&self.applied).max_fall).max(scale.blocks(FOOT_SPEED_M));
                        // a witness's teleport (witness.md section 6): a pose farther than a player could go over
                        // PREPARE_SECS from where it stood. Its moves are not checked, so this is only logged.
                        if let (true, Some(from)) = (witness, p.at) {
                            let jump = (0..3).map(|i| (at[i] - from[i]).powi(2)).sum::<f32>().sqrt();
                            if jump > fastest * PREPARE_SECS {
                                audit_paced(p, now, &format!("teleport from {} to {}", at_text(from), at_text(at)));
                            }
                        }
                        match p.last_pose {
                            Some((_, t)) if now - t < VELOCITY_MIN_DT => {}
                            Some((from, t)) => {
                                let dt = (now - t) as f32;
                                let jump = (0..3).map(|i| (at[i] - from[i]).powi(2)).sum::<f32>().sqrt();
                                p.velocity = if jump > fastest * PREPARE_SECS { [0.0; 3] } else { std::array::from_fn(|i| (at[i] - from[i]) / dt) };
                                p.last_pose = Some((at, now));
                            }
                            None => {
                                p.velocity = [0.0; 3];
                                p.last_pose = Some((at, now));
                            }
                        }
                        p.at = Some(at);
                        p.fell = false;
                        found_at = Some(at);
                        // kept on every world: the fast tick sends it to those it is for (`replicate::pose_flush`),
                        // and a planet tile's neighbours' ghosts read it too (ghosts.rs, export_ghosts). A pose that
                        // comes before the next flush replaces this one: the newest wins.
                        p.blob = blob;
                        p.pose_n += 1;
                        // a fall onto a floor hurts (health.md section c): the drop from the highest point since the
                        // last floor, read from the server's blocks under the feet, never from the pose's own flags.
                        // Only a player with health keeps a fall (not a witness, not in a world with damage off). The
                        // moves check is not what this reads, so `--trust-moves` falls are counted too (section h).
                        let fell_by = if p.health.is_some() { p.fall.step(at[1], ground_under(&self.world, &self.rules, &mut self.flora, &self.cfg.palette, at), self.cfg.block_size) } else { 0 };
                        // a witness's pose goes to the others as a player's does, in the flush; they draw it as a
                        // ghost (witness.md section 4)
                        if !witness && !self.reached && self.objective.as_ref().is_some_and(|o| o.holds(at)) {
                            self.reach(None);
                        }
                        // after the pose is kept and shown: a fatal fall sends them to Limbo or the spawn (health.md d)
                        if fell_by > 0 {
                            self.hurt(conn, fell_by);
                        }
                    }
                    Err(back) => {
                        // not shown to anyone; they're told to go back
                        if now - p.corrected_at >= 0.5 {
                            p.corrected_at = now;
                            let tx = p.tx.clone();
                            let _ = Self::send_to(&tx, &ToClient::Correct { at: back });
                        }
                    }
                }
            }
            ToServer::Voice(packet) => {
                // only joined players get here (watchers are not in `players`); the shape and
                // the rate are checked before anything else is looked at
                if !p.voice.take(now) || !packet.valid() {
                    return;
                }
                let Some(at) = p.at else { return };
                let witness = p.witness;
                let sender = VoiceWho { id: p.id, at, account: p.account };
                let others: Vec<VoiceWho> = self
                    .players
                    .iter()
                    .filter(|(c, o)| **c != conn && !o.witness)
                    .map(|(_, o)| VoiceWho { id: o.id, at: o.at.unwrap_or([f32::NAN; 3]), account: o.account })
                    .collect();
                let audience: HashSet<u32> = voice_audience(&sender, &others, self.cfg.voice_radius, &self.party_of, packet.channel).into_iter().collect();
                // a nearby packet also reaches the neighbours whose edge the speaker is near (E3); a party
                // packet is this world's only, and a witness's is never heard across an edge
                if !witness && packet.channel == wire::VOICE_NEARBY {
                    self.export_voice(sender.id, at, &packet);
                }
                if audience.is_empty() {
                    return;
                }
                // relayed as they are: never kept, never logged. Encoded once; each recipient
                // gets a cheap clone of the same frame.
                let frame = Message::Binary(wire::encode(&ToClient::Voice { player: sender.id, packet }).into());
                for (c, o) in &self.players {
                    // a full queue drops the packet; speech is never worth waiting for
                    if *c != conn && !o.witness && audience.contains(&o.id) {
                        let _ = o.tx.try_send(frame.clone());
                    }
                }
            }
            ToServer::Edit { id, cell, block } => {
                // a world that refuses building answers before anything else is judged, and the
                // player's edit budget is not spent (see `building_allowed`)
                let checked = if !building_allowed(&self.applied) {
                    Err(Why::Outside)
                } else if !p.bucket.take(now) {
                    Err(Why::TooFast)
                } else {
                    Ok(())
                };
                // the player's fields, copied out: the checks and the edit below borrow all of `self`
                let (tx, account, at) = (p.tx.clone(), p.account, p.at);
                let by = Editor { name: p.name.clone(), account, player: p.id, request: id };
                let checked = checked.and_then(|_| {
                    // flowing water and sources are for editors; a builder may place `water_8` only
                    // (docs/design/water.md, section 6). A guest is an editor only on an editors-all world.
                    let editor = match account {
                        Some(a) => self.role_of(a) == Some(Role::Editor),
                        None => self.cfg.editors_all,
                    };
                    // the world's own checks first (bounds, palette), then hand placing, reach, plots
                    let claimed = self.plots.iter().any(|pl| pl.holds(cell) && !account.is_some_and(|a| pl.builders.contains(&a)));
                    let hand_ok = editor || self.rules.hand_water(block);
                    self.block_known(cell, block).and_then(|_| {
                        if !hand_ok {
                            Err(Why::NoSuchBlock)
                        } else if !within_reach(at, cell, self.cfg.scale()) {
                            Err(Why::TooFar)
                        } else if claimed {
                            Err(Why::Claimed)
                        } else {
                            self.block_clear(cell, block)
                        }
                    })
                });
                match checked.and_then(|_| self.apply_block_edit(cell, block, by)) {
                    Err(why) => {
                        if !Self::send_to(&tx, &ToClient::Refused { id, why }) {
                            self.leave(conn);
                        }
                    }
                    Ok(fx) => {
                        if let Some(a) = account {
                            self.net.count(a, fx.old, block);
                        }
                        broke = fx.broke;
                        lit_by = fx.lit_by;
                    }
                }
            }
        }
        if let Some((by, account, cell)) = broke {
            self.drop_unsupported(&by, account, vec![cell]);
        }
        if let Some((cell, account)) = lit_by {
            self.ignite_around(cell, account);
        }
        if let Some(at) = found_at {
            self.find_waypoints(conn, at, now);
            self.quest_reach(conn, at, now);
            self.laws_flight(conn, at, now);
        }
    }
}
