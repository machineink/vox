//! Luau triggers on the world thread: syncing triggers, running calls within budget, applying what scripts asked, pack scripts and their owners (moved verbatim from world.rs, G2).

use super::*;

impl WorldState {
    /// The block names by id: the packs' merged palette when packs are active (its holes are empty),
    /// else the palette.
    pub(crate) fn block_names(&self) -> &[String] {
        self.packs.as_ref().map_or(self.cfg.palette.as_slice(), |p| p.merged.names.as_slice())
    }

    /// Whether a trip through this portal can go anywhere: its travel answer has a url, as a
    /// `Through` reads it.
    pub(crate) fn portal_leads(&self, p: &Portal) -> bool {
        self.travel_of(p).is_some_and(|(url, _)| url.is_some())
    }

    /// The ids of the witnesses in this world (witness.md section 3).
    pub(crate) fn witnesses(&self) -> HashSet<u32> {
        self.players.values().filter(|p| p.witness).map(|p| p.id).collect()
    }

    /// The view a call of a trigger owned by `auth` reads, with the players it is given.
    pub(super) fn script_view<'a>(&'a self, auth: &'a vox_core::trigger::Authority, players: &'a [(script_host::PlayerInfo, Option<[f32; 3]>)], boxed: Option<([i32; 3], [i32; 3])>) -> ScriptView<'a> {
        ScriptView { world: &self.world, state: self, players, entities: &self.entities, auth, tick: self.script_tick, time: self.script_time(), boxed, anchor: None }
    }

    /// The players as scripts see them, by id, each with its checked position (None until one is
    /// known).
    pub(crate) fn script_players(&self) -> Vec<(script_host::PlayerInfo, Option<[f32; 3]>)> {
        // a player with no known position yet is left out: a script would read it at the origin,
        // and the box scan counts it outside anyway
        // a witness is in this list only under `witness_triggers`, so that its box events and the
        // player they name can be found; the lists a script reads leave witnesses out (`players_inside`)
        let mut out: Vec<_> = self
            .players
            .values()
            .filter(|p| self.cfg.witness_triggers || !p.witness)
            .filter_map(|p| {
                let at = p.at?;
                // a witness is named `witness` to scripts too: under `witness_triggers` a script
                // can read its box events, but never the real name (witness.md section 4)
                let name = if p.witness { WITNESS_NAME.to_string() } else { p.name.clone() };
                Some((script_host::PlayerInfo { id: p.id, name, at: at.map(f64::from) }, Some(at)))
            })
            .collect();
        out.sort_by_key(|(p, _)| p.id);
        out
    }

    /// The time of day the world's `time` setting gives (15 when it has none), as the sun reads it.
    pub(crate) fn script_time(&self) -> f64 {
        settings_of(&self.entities).get("time").and_then(|v| v.as_f64()).unwrap_or(15.0)
    }

    /// Keeps the index in step with trigger `id` as the entities hold it now: added, replaced or
    /// removed. A trigger whose script changed loses its instance. Calls waiting for the trigger's
    /// old version are dropped with it.
    pub(crate) fn script_sync(&mut self, id: EntityId) {
        // a prop's pack bindings go first: they change even when the prop is no trigger
        self.pack_sync_prop(id);
        let new = match self.entities.map.get(&id) {
            Some((_, Component::Trigger(t))) => Some(t.clone()),
            _ => None,
        };
        let old = self.script_mirror.get(&id).cloned();
        if old == new {
            return;
        }
        if old.as_ref().map(|t| t.script) != new.as_ref().map(|t| t.script) {
            self.script_insts.remove(&id);
        }
        // a queued enter or leave survives an edit that leaves an enabled box (the index keeps them
        // too, since the players were already told); everything else queued for it was for what it was
        let boxed = |t: &vox_core::trigger::Trigger| t.enabled && matches!(t.watch, vox_core::trigger::Watch::Box { .. });
        let keeps = matches!((&old, &new), (Some(o), Some(n)) if boxed(o) && boxed(n));
        self.script_carry.retain(|e| e.trigger != id || (keeps && matches!(e.fire, crate::triggers::Fire::Enter | crate::triggers::Fire::Leave)));
        self.script_after.retain(|a| a.trigger != id);
        self.script_index.set_trigger(self.script_tick, id, new.as_ref());
        // an editor's Put that enables a switched-off trigger starts its failure window again, and a
        // removed trigger has none (scripting.md, Failure and switch-off)
        let reenabled = matches!((&old, &new), (Some(o), Some(n)) if !o.enabled && n.enabled);
        if reenabled || new.is_none() {
            self.script_index.forget_failures(id);
        }
        match new {
            Some(t) => {
                self.script_mirror.insert(id, t);
            }
            None => {
                // a removed trigger's failures go with it; a replaced one keeps its count
                self.script_failures.remove(&id);
                self.script_slow.remove(&id);
                self.script_mirror.remove(&id);
            }
        }
    }

    /// Brings every trigger into step with the entities: at open, and after a restore or a bulk
    /// change (`refresh_from_entities`). An instance whose script the world no longer holds is
    /// dropped, so it is never called again.
    pub(crate) fn script_sync_all(&mut self) {
        self.pack_load_check();
        let mut ids: std::collections::BTreeSet<EntityId> = self.script_mirror.keys().copied().collect();
        // props too: a pack trigger is bound to the props that match it, and one that is gone
        // loses its bindings (the bound props are listed as well)
        ids.extend(
            self.entities
                .map
                .iter()
                .filter(|(_, (_, c))| matches!(c, Component::Trigger(_) | Component::Prop(_)))
                .map(|(id, _)| *id),
        );
        ids.extend(self.packs.as_ref().map_or_else(Vec::new, |a| a.runtime.bindings.props()));
        for id in ids {
            self.script_sync(id);
        }
        let scripts = &self.scripts;
        self.script_insts.retain(|_, v| scripts.script(&v.0).is_some());
    }

    /// Checks a trigger's Put beyond its own values (scripting.md, Where it lives): its script is
    /// one the world holds, and the caps on triggers per zone, per world and on timers hold. `own`
    /// is the entity being replaced, which is not counted against itself.
    pub(crate) fn check_trigger(&self, own: Option<EntityId>, old: Option<&Component>, component: &Component, t: &vox_core::trigger::Trigger) -> Result<(), EntityWhy> {
        // a pause (the same trigger with `enabled` turned off, and nothing else) names the script it
        // already has, so the script is not checked again
        let pause = matches!(old, Some(Component::Trigger(o)) if o.enabled && !t.enabled && vox_core::trigger::Trigger { enabled: false, ..o.clone() } == *t);
        if !pause && self.scripts.script(&t.script).is_none() {
            return Err(EntityWhy::NoSuchScript);
        }
        let others: Vec<(&vox_core::trigger::Trigger, vox_format::ZoneKey)> = self
            .entities
            .map
            .iter()
            .filter(|(id, _)| Some(**id) != own)
            .filter_map(|(_, (_, c))| match c {
                Component::Trigger(o) => Some((o, entities::zone_key(c))),
                _ => None,
            })
            .collect();
        if others.len() >= MAX_TRIGGERS_PER_WORLD {
            return Err(EntityWhy::TooMany);
        }
        let zone = entities::zone_key(component);
        if others.iter().filter(|(_, z)| *z == zone).count() >= MAX_TRIGGERS_PER_ZONE {
            return Err(EntityWhy::TooMany);
        }
        let timers = |o: &vox_core::trigger::Trigger| matches!(o.watch, vox_core::trigger::Watch::Timer { .. });
        if timers(t) && others.iter().filter(|(o, _)| timers(o)).count() >= MAX_TIMERS_PER_WORLD {
            return Err(EntityWhy::TooMany);
        }
        Ok(())
    }

    /// Saves trigger `key`'s state: `data` when given (else the stored one) and `error` as its last
    /// error when given (else the stored one). Nothing is written when nothing changed, so a trigger
    /// that fails every tick does not dirty the store every tick.
    pub(crate) fn script_save(&mut self, key: &str, data: Option<&str>, error: Option<&str>) {
        let (old_data, old_error, off) = match self.scripts.state(key) {
            Some(s) => (Some(s.data.clone()), s.last_error.clone(), s.off.clone()),
            None => (None, None, None),
        };
        let data = data.map(str::to_owned).or(old_data).unwrap_or_else(|| "{}".to_owned());
        let error = error.map(str::to_owned).or(old_error);
        if self.scripts.state(key).is_some_and(|s| s.data == data && s.last_error == error) {
            return;
        }
        // counted, not logged per call: a full store would otherwise log on every tick (see script_step)
        if self.scripts.set_state(key, &data, error.as_deref(), off.as_deref()).is_err() {
            self.script_unsaved = self.script_unsaved.saturating_add(1);
        }
    }

    /// Makes trigger `id`'s instance from its script, and keeps it. The load runs under the tick's
    /// deadline like a call does.
    pub(crate) fn script_load(&mut self, id: EntityId, t: &vox_core::trigger::Trigger, deadline: Deadline) -> Result<(), crate::scripting::Failure> {
        let source = self.scripts.script(&t.script).ok_or_else(|| script_failure("no such script"))?;
        let hash: String = t.script.iter().map(|b| format!("{b:02x}")).collect();
        let (inst, _) = crate::scripting::Instance::load(&self.script_vm, &hash, source, crate::scripting::CALL_POINTS, deadline)?;
        self.script_insts.insert(id, (t.script, inst));
        Ok(())
    }

    /// The event a call is made for, or None when it can't be made (a player who is gone and no
    /// longer remembered). A player who has left is named from the last tick that saw them.
    pub(crate) fn script_event(&self, ev: &crate::triggers::Event, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)]) -> Option<script_host::Event> {
        // a signal names the channel its trigger watches, and the state it was sent with
        if let crate::triggers::Fire::Signal { state } = ev.fire {
            let channel = match self.script_mirror.get(&ev.trigger).map(|t| &t.watch) {
                Some(vox_core::trigger::Watch::Channel { channel }) => Some(*channel),
                _ => None,
            };
            return Some(script_host::Event { kind: script_host::Kind::Signal, tick: self.script_tick, player: None, prop: None, state: u8::try_from(state).ok(), channel, arg: None });
        }
        let who = |id: u32| {
            players
                .iter()
                .find(|(p, _)| p.id == id)
                .map(|(p, _)| p.clone())
                .or_else(|| self.script_seen.get(&id).cloned())
        };
        // a use names the prop it was raised for: the trigger's own watch (its prop)
        let prop = match (&ev.fire, self.script_mirror.get(&ev.trigger).map(|t| &t.watch)) {
            (crate::triggers::Fire::Use | crate::triggers::Fire::State { .. }, Some(vox_core::trigger::Watch::Prop { prop })) => Some(prop.0),
            // a pack's binding names the prop it is bound to
            (crate::triggers::Fire::Use | crate::triggers::Fire::State { .. }, None) => self.packs.as_ref().and_then(|a| a.runtime.bindings.pair(ev.trigger)).map(|(_, p)| p.0),
            _ => None,
        };
        let (kind, player) = match ev.fire {
            crate::triggers::Fire::Enter => (script_host::Kind::Enter, Some(who(ev.player?)?)),
            crate::triggers::Fire::Leave => (script_host::Kind::Leave, Some(who(ev.player?)?)),
            crate::triggers::Fire::Tick => (script_host::Kind::Tick, None),
            crate::triggers::Fire::Use => (script_host::Kind::Use, Some(who(ev.player?)?)),
            // a prop's state change names the state it changed to
            crate::triggers::Fire::State { to, .. } => {
                return Some(script_host::Event { kind: script_host::Kind::State, tick: self.script_tick, player: None, prop, state: Some(to), channel: None, arg: None });
            }
            // a signal was answered above
            crate::triggers::Fire::Signal { .. } => return None,
        };
        Some(script_host::Event { kind, tick: self.script_tick, player, prop, state: None, channel: None, arg: None })
    }

    /// Calls the trigger of `ev` (scripting.md, The call). Returns None when nothing ran (the
    /// trigger is off, or the event is one nothing raises yet), Some(true) when the tick's deadline
    /// refused the call so it must be put back, and Some(false) when a script ran (even if it
    /// failed). A refused call is not counted, since the deadline only defers it, unless it began
    /// with the whole tick to itself (`whole`).
    pub(crate) fn script_call(&mut self, ev: &crate::triggers::Event, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)], deadline: Deadline, whole: bool) -> Option<bool> {
        // an event nothing calls yet (a use, a prop's state change) has no call: None
        let event = self.script_event(ev, players)?;
        let call = Call { trigger: ev.trigger, seq: ev.seq, depth: ev.depth, func: None, event };
        self.script_call_with(call, players, deadline, whole)
    }

    /// Calls `call`'s function of its trigger's instance (scripting.md, The call). The return is as
    /// `script_call`'s: None when nothing ran, Some(true) when the deadline put the call back, and
    /// Some(false) when a script ran (even if it failed).
    pub(super) fn script_call_with(&mut self, call: Call, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)], deadline: Deadline, whole: bool) -> Option<bool> {
        let id = call.trigger;
        if packs::is_binding(id) {
            return self.pack_call(call, players, deadline, whole);
        }
        let t = self.script_mirror.get(&id).filter(|t| t.enabled).cloned()?;
        // an Account trigger runs only while its owner is still an editor (scripting.md, Authority).
        // One that may not run yet is skipped, not failed: nothing ran, so its event is dropped
        if t.owner.is_some_and(|owner| !self.owners.runs(owner, Instant::now())) {
            return None;
        }
        let key = format!("e{}", id.0);
        if self.scripts.script(&t.script).is_none() {
            // a restore can drop a script a trigger still names: the trigger can never run again, so
            // it is switched off at once (scripting.md, Failure and switch-off), and its instance goes
            self.script_insts.remove(&id);
            self.script_count(id, &key, "no such script");
            self.script_switch_off(id, "its script is missing".to_owned());
            return Some(false);
        }
        if !self.script_insts.get(&id).is_some_and(|(hash, _)| *hash == t.script) {
            self.script_insts.remove(&id);
            if let Err(f) = self.script_load(id, &t, deadline) {
                // a script that does not load (a compile error, or an error in its top level) is
                // switched off at once: it would fail the same way on every call
                if let crate::scripting::FailureKind::Error(msg) = &f.kind {
                    let msg = msg.clone();
                    self.script_count(id, &key, &msg);
                    self.script_switch_off(id, switch_reason("would not compile", Some(&msg)));
                    return Some(false);
                }
                // a load is the first use of a script: if it ran out of the tick it is put back
                // like a call, unless it began the tick (then it is a failure)
                return Some(self.script_failed(id, &key, f, whole));
            }
        }
        let stored = self.scripts.state(&key).map_or_else(|| "{}".to_owned(), |s| s.data.clone());
        // whose rights judge the actions: the trigger's owner's, or the World's when nobody has changed it
        let auth = t.owner.map_or(vox_core::trigger::Authority::World, vox_core::trigger::Authority::Account);
        let view = self.script_view(&auth, players, box_of(&t));
        let input = script_host::Input {
            func: call.func.as_deref().unwrap_or(&t.func),
            name: &t.name,
            key: &key,
            params: &t.params,
            state: &stored,
            event: &call.event,
            sim_seed: self.sim_seed,
            sequence: call.seq,
            auth: &auth,
            queued: script_host::Queued {
                trigger: self.script_after.iter().filter(|a| a.trigger == id).count(),
                world: self.script_after.len(),
            },
        };
        let (_, inst) = self.script_insts.get(&id)?;
        match script_host::call(inst, &self.script_vm, &view, &input, crate::scripting::CALL_POINTS, deadline) {
            Ok((done, _)) => {
                // a law's hook's answer (`laws.rs`): kept for the caller, who is waiting for it
                self.hook_verdict = done.verdict.clone();
                if !done.settles.is_empty() {
                    self.laws_settle(&done.settles);
                }
                // the call judged and spent its batch; the world's own checks are made again here, on
                // the world as it is now, so a refusal applies nothing and fails the call (scripting.md, Apply).
                // The rate the judge spent is not given back on a refusal: that is the conservative side.
                if let Err(msg) = self.script_check_apply(&done.actions) {
                    return Some(self.script_failed(id, &key, script_failure(&msg), whole));
                }
                if done.state != stored {
                    self.script_save(&key, Some(&done.state), None);
                }
                let inside: Vec<u32> = box_of(&t).map_or_else(Vec::new, |(min, max)| {
                    players.iter().filter(|(_, at)| at.is_some_and(|at| cell_in_box(at, min, max))).map(|(p, _)| p.id).collect()
                });
                self.script_apply(id, &t.name, call.depth, &auth, &done.actions, &inside);
                self.script_queue_after(id, &key, call.depth, done.after);
                Some(false)
            }
            Err(f) => Some(self.script_failed(id, &key, f, whole)),
        }
    }

    /// Queues the `vox.after` calls a call asked for, each due after its delay in ticks (scripting.md,
    /// The tick). Such a call is one event deeper than the call that asked. A call already at the
    /// deepest depth may not ask: its requests are dropped and count as a failure of the trigger.
    pub(crate) fn script_queue_after(&mut self, id: EntityId, key: &str, depth: u8, asked: Vec<script_host::After>) {
        if asked.is_empty() {
            return;
        }
        if depth >= crate::triggers::MAX_DEPTH {
            self.script_count(id, key, "an event chain went too deep");
            self.script_window(id, "an event chain went too deep");
            return;
        }
        for a in asked {
            // 0.1 s is one tick (`TICKS_PER_SECOND`); a request is at least one tick away
            let ticks = (a.seconds * crate::triggers::TICKS_PER_SECOND as f64).ceil().max(1.0) as u64;
            let seq = self.script_after_next;
            self.script_after_next += 1;
            self.script_after.push(ScriptAfter { trigger: id, due: self.script_tick + ticks, seq, depth: depth + 1, func: a.func, arg: a.arg });
        }
    }

    /// The index in `script_after` of the due call that is called first: the earliest due, then the
    /// lowest sequence number.
    pub(crate) fn script_after_due(&self, now: u64) -> Option<usize> {
        self.script_after.iter().enumerate().filter(|(_, a)| a.due <= now).min_by_key(|(_, a)| (a.due, a.seq)).map(|(i, _)| i)
    }

    /// Records a failed call (scripting.md, Failure and switch-off): counted per trigger, its
    /// message kept as the trigger's last error, and checked against the failure window and the
    /// memory rule. Returns true when the call is put back (the deadline refused it, and it did not
    /// begin the tick).
    pub(crate) fn script_failed(&mut self, id: EntityId, key: &str, f: crate::scripting::Failure, whole: bool) -> bool {
        if matches!(f.kind, crate::scripting::FailureKind::Deadline) && !whole {
            return true;
        }
        let msg = f.to_string();
        self.script_count(id, key, &msg);
        // a memory failure switches off the instance it blames, which may not be the one that ran
        // (scripting.md, Memory); the running call still counts toward its own window
        if let crate::scripting::FailureKind::Memory { blamed } = f.kind {
            let target = if packs::is_pack_trigger(id) {
                self.pack_instance_trigger(id, blamed)
            } else {
                self.script_instance_trigger(blamed)
            }
            .unwrap_or(id);
            self.script_switch_off(target, "out of memory".to_owned());
        }
        self.script_window(id, &msg);
        false
    }

    /// Counts one failure of trigger `id` and keeps `msg` as its last error. Counted and logged a
    /// minute (script_step), so a failing script cannot flood the log.
    pub(crate) fn script_count(&mut self, id: EntityId, key: &str, msg: &str) {
        let id = self.owner(id);
        let n = self.script_failures.entry(id).or_insert(0);
        *n = n.saturating_add(1);
        self.script_failed_calls = self.script_failed_calls.saturating_add(1);
        self.script_save(key, None, Some(msg));
    }

    /// Adds a failure of trigger `id` to its window (`triggers::Index::record_failure`). The fifth in
    /// the window switches it off with its last error as the reason.
    pub(crate) fn script_window(&mut self, id: EntityId, msg: &str) {
        let id = self.owner(id);
        if self.script_index.record_failure(self.script_tick, id) {
            self.script_switch_off(id, switch_reason("too many errors", Some(msg)));
        }
    }

    /// The trigger whose instance has VM id `blamed` (a memory failure's blame), if it still has one.
    pub(crate) fn script_instance_trigger(&self, blamed: u64) -> Option<EntityId> {
        self.script_insts.iter().find(|(_, (_, inst))| inst.id() == blamed).map(|(id, _)| *id)
    }

    /// The pack trigger of the same pack as pack trigger `id` whose instance has VM id `blamed`.
    /// Each pack has its own VM, so another pack's instance can carry the same id; only this
    /// pack's are searched (scripting.md, Memory).
    pub(crate) fn pack_instance_trigger(&self, id: EntityId, blamed: u64) -> Option<EntityId> {
        let a = self.packs.as_ref()?;
        let pack = a.runtime.triggers.iter().find(|p| p.id == id)?.pack();
        let mine = |t: &EntityId| a.runtime.triggers.iter().any(|p| p.id == *t && p.pack() == pack);
        a.runtime.insts.iter().find(|(t, inst)| inst.id() == blamed && mine(t)).map(|(t, _)| *t)
    }

    /// Switches trigger `id` off with `reason` (scripting.md, Failure and switch-off). It is put
    /// with `enabled: false` and `off` set, as the player "script", so it is stored, versioned,
    /// snapshotted and broadcast like any change. Its instance goes, and its index entry (`script_sync`).
    /// Its owner's players are told, and one line is logged. A trigger that is not enabled (or not a
    /// trigger) is left alone.
    pub(crate) fn script_switch_off(&mut self, id: EntityId, reason: String) {
        let id = self.owner(id);
        // a switched-off trigger starts with no strikes (`script_too_slow`)
        self.script_slow.remove(&id);
        if packs::is_pack_trigger(id) {
            self.pack_switch_off(id, reason);
            return;
        }
        let (was, owner, name, script) = match self.entities.map.get(&id) {
            Some((_, Component::Trigger(t))) if t.enabled => (t.clone(), t.owner, t.name.clone(), t.script),
            _ => return,
        };
        // the reason is cut to MAX_OFF by `switch_reason`; this keeps the Put valid whatever it was given
        let reason: String = reason.chars().take(vox_core::trigger::MAX_OFF).collect();
        let old = Component::Trigger(was.clone());
        let component = Component::Trigger(vox_core::trigger::Trigger { enabled: false, off: Some(reason.clone()), ..was });
        let seq = self.seq + 1;
        let Some(entity) = self.entities.put(seq, now_unix(), "script".to_owned(), None, Some(id), component.clone()) else { return };
        self.seq = seq;
        self.script_sync(entity);
        self.script_insts.remove(&entity);
        self.snap_changed.extend([entities::zone_key(&old), entities::zone_key(&component)]);
        self.broadcast_entities(vec![EntityChange { seq, entity, component: Some(component) }]);
        if let Some(owner) = owner {
            let text = format!("Trigger '{name}' was switched off: {reason}");
            for p in self.players.values().filter(|p| p.account == Some(owner)) {
                let _ = Self::send_to(&p.tx, &ToClient::Notice { text: text.clone() });
            }
        }
        let hash: String = script.iter().map(|b| format!("{b:02x}")).collect();
        tracing::info!("{}: trigger '{name}' (script {hash}) was switched off: {reason}", self.cfg.name);
    }

    /// The directory's answer on whether `account`, an owner of Account triggers, is still an
    /// editor (`Event::Owner`). No answer changes nothing. A no switches their enabled triggers off
    /// (scripting.md, Authority); a yes is what lets their triggers run.
    pub(crate) fn owner_answer(&mut self, account: u64, editor: Option<bool>) {
        self.owner_answer_at(account, editor, Instant::now());
    }

    /// `owner_answer` with the clock given, so a test can run ten minutes at once.
    pub(crate) fn owner_answer_at(&mut self, account: u64, editor: Option<bool>, now: Instant) {
        let Some(editor) = editor else { return };
        if !self.owners.answer(account, editor, now) || editor {
            return;
        }
        let off: Vec<EntityId> = self.script_mirror.iter().filter(|(_, t)| t.enabled && t.owner == Some(account)).map(|(id, _)| *id).collect();
        for id in off {
            self.script_switch_off(id, "owner is no longer an editor".to_owned());
        }
    }

    /// One owner recheck step (B11b), once per `Event::Tick`. When a minute is up, the owners of the
    /// enabled Account triggers go to the owner task, which asks the directory off this thread (a
    /// full queue drops the batch, and the next minute asks again). An owner with no answer for ten
    /// minutes is logged once as paused. `now` is passed in so a test can run the clock on.
    pub(crate) fn owner_step(&mut self, now: Instant) {
        if let Some(asks) = self.owner_asks.as_ref() {
            let owners = self.script_mirror.values().filter(|t| t.enabled).filter_map(|t| t.owner);
            if let Some(batch) = self.owners.due(now, owners) {
                let _ = asks.try_send(batch);
            }
        }
        for account in self.owners.newly_paused(now) {
            tracing::warn!("{}: no answer on whether account {account} is an editor for ten minutes; its triggers wait until one comes", self.cfg.name);
        }
    }

    /// One script step, once per `Event::Tick` (scripting.md, How events are found). The players'
    /// positions are scanned for boxes, then the events are called in order within the tick's 2 ms.
    /// While no trigger is enabled nothing runs, the script tick stands still, and the players are
    /// not even read.
    pub(crate) fn script_step(&mut self) {
        if self.script_mirror.values().any(|t| t.enabled) || self.packs.as_ref().is_some_and(|a| !a.runtime.bindings.is_empty()) {
            let players = self.script_players();
            self.script_run(&players);
            self.script_remember(&players);
        }
        if self.script_log_at.elapsed() >= SCRIPT_LOG_EVERY {
            self.script_log_at = Instant::now();
            let dropped = self.script_index.take_dropped();
            if dropped > 0 {
                tracing::warn!("{dropped} script event(s) refused by a cap in the last minute");
            }
            let failed = std::mem::take(&mut self.script_failed_calls);
            if failed > 0 {
                tracing::warn!("{failed} script call(s) failed in the last minute (each is kept as its trigger's last error)");
            }
            let unsaved = std::mem::take(&mut self.script_unsaved);
            if unsaved > 0 {
                tracing::info!("{unsaved} trigger state(s) not saved in the last minute: the state store refused them");
            }
            let refused = std::mem::take(&mut self.pack_binds_refused);
            if refused > 0 {
                tracing::warn!("{refused} pack trigger binding(s) refused in the last minute: a prop is not bound to its trigger (the cap is reached)");
            }
        }
    }

    /// The id of the block called `name` in this world (`air` is 0), from the map built at open.
    pub(crate) fn block_of(&self, name: &str) -> Option<u16> {
        if name == "air" {
            return Some(0);
        }
        self.block_ids.get(name).copied()
    }

    /// Checks a call's block and prop changes against the world as it is now, before any is applied
    /// (scripting.md, Apply): the palette and bounds (`block_known`), a solid block where a prop
    /// stands (`block_clear`), a prop that exists, a state in range. The batch's earlier block changes
    /// are followed, so a cell is checked as the apply will find it; a cell that already holds its
    /// block is not refused. Moves, doorways and objectives are left to their own bead (B10b5), so
    /// they pass here.
    pub(crate) fn script_check_apply(&self, actions: &[vox_core::trigger::Action]) -> Result<(), String> {
        use vox_core::trigger::Action;
        // the cells the batch has changed so far, as the apply will find them
        let mut now: HashMap<[i32; 3], u16> = HashMap::new();
        for a in actions {
            match a {
                Action::SetBlock { cell, name } => self.check_block_change(*cell, name, &mut now)?,
                Action::Fill { min, max, name } => {
                    for (cell, set) in script_fill_cells(*min, *max)? {
                        if set {
                            self.check_block_change(cell, name, &mut now)?;
                        }
                    }
                }
                Action::SetPropState { prop, state } => {
                    if !matches!(self.entities.map.get(prop), Some((_, Component::Prop(_)))) {
                        return Err(format!("prop {} is not in the world", prop.0));
                    }
                    prop_code(*state).ok_or_else(|| format!("prop state {state} is out of range"))?;
                }
                Action::ChannelSend { state, .. } => {
                    prop_code(*state).ok_or_else(|| format!("channel state {state} is out of range"))?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// One block change a script asks for, checked as `script_check_apply` says. `now` holds the
    /// batch's earlier changes; a cell that already holds the block (after them) is no change.
    pub(crate) fn check_block_change(&self, cell: [i32; 3], name: &str, now: &mut HashMap<[i32; 3], u16>) -> Result<(), String> {
        let block = self.block_of(name).ok_or_else(|| format!("{name} is not a block of this world"))?;
        let held = match now.get(&cell) {
            Some(b) => Some(*b),
            None if self.world.bounds.contains(cell) => Some(self.world.get(cell)),
            None => None,
        };
        if held == Some(block) {
            return Ok(());
        }
        self.block_known(cell, block).map_err(|why| format!("the block at {cell:?} is refused: {why:?}"))?;
        self.block_clear(cell, block).map_err(|why| format!("the block at {cell:?} is refused: {why:?}"))?;
        now.insert(cell, block);
        Ok(())
    }

    /// Applies a judged, spent and checked batch in its order (scripting.md, Apply; B10b4). Blocks go
    /// through `apply_block_edit` as the trigger's script (`script:<name>`, the owner's account, and
    /// never `net.count`, which is the player's Authority accounting). Prop states and channel sends
    /// go through the same path a prop's change takes and raise their events one deeper than the
    /// call. Notices go to their players. Moves and doorways are `script_move` and `script_through`,
    /// objectives are `reach`, as a player's own are.
    pub(crate) fn script_apply(&mut self, id: EntityId, trigger: &str, depth: u8, auth: &vox_core::trigger::Authority, actions: &[vox_core::trigger::Action], inside: &[u32]) {
        use vox_core::trigger::{Action, Authority};
        let account = match auth {
            Authority::Account(a) => Some(*a),
            Authority::World | Authority::Pack { .. } => None,
        };
        let by = format!("script:{trigger}");
        let cause = crate::triggers::Cause::Call { raiser: id, depth };
        for a in actions {
            match a {
                Action::SetBlock { cell, name } => self.script_set_block(*cell, name, &by, account),
                Action::Fill { min, max, name } => {
                    // checked by `script_check_apply`, so the box is valid
                    if let Ok(cells) = script_fill_cells(*min, *max) {
                        for (cell, set) in cells {
                            if set {
                                self.script_set_block(cell, name, &by, account);
                            }
                        }
                    }
                }
                Action::SetPropState { prop, state } => {
                    if let Some(code) = prop_code(*state) {
                        self.script_set_prop(*prop, code, &by, account, cause);
                    }
                }
                Action::ChannelSend { channel, state } => {
                    if let Some(code) = prop_code(*state) {
                        self.script_channel(*channel, code, *state, &by, account, cause);
                    }
                }
                Action::Notice { text, player } => {
                    // control characters are stripped, as the judge reads the text
                    let text: String = text.chars().filter(|c| !c.is_control()).collect();
                    // with no player, the crowd inside the box (`inside`, empty for a trigger with no box)
                    let to: &[u32] = match player {
                        Some(p) => std::slice::from_ref(p),
                        None => inside,
                    };
                    for &p in to {
                        if let Some(tx) = self.players.values().find(|q| q.id == p).map(|q| q.tx.clone()) {
                            let _ = Self::send_to(&tx, &ToClient::Notice { text: text.clone() });
                        }
                    }
                }
                Action::Move { player, at } => self.script_move(*player, *at),
                Action::Through { player, portal } => self.script_through(*player, portal),
                // once until reset: a second complete is no change (and no second report)
                Action::ObjectiveComplete { name } => {
                    if !self.reached {
                        // control characters are stripped, as a notice's are: the name goes to everyone here
                        // a name of nothing but control characters is no name: the entity's is used
                        let name: Option<String> = name.as_ref().map(|n| n.chars().filter(|c| !c.is_control()).collect::<String>()).filter(|n| !n.is_empty());
                        self.reach(name.as_deref());
                    }
                }
                Action::ObjectiveReset => self.reached = false,
                // `hurt` and `heal` do nothing in a world with damage off, or for a witness (health.md e).
                // A player who left since the judge is skipped.
                Action::Damage { player, half_hearts } => {
                    if let Some(conn) = self.players.iter().find(|(_, q)| q.id == *player).map(|(c, _)| *c) {
                        self.hurt(conn, *half_hearts);
                    }
                }
                Action::Heal { player, half_hearts } => {
                    if let Some(conn) = self.players.iter().find(|(_, q)| q.id == *player).map(|(c, _)| *c) {
                        self.heal(conn, *half_hearts);
                    }
                }
            }
        }
    }

    /// A script's move (`vox.players.move`): the player is put at `at` as `Respawn` puts them at the
    /// spawn in a world with no Limbo, and their moves check starts from there. A player who left
    /// since the judge is skipped.
    pub(crate) fn script_move(&mut self, player: u32, at: [f32; 3]) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.values_mut().find(|q| q.id == player) else { return };
        p.moves.start(at, now);
        p.at = Some(at);
        let _ = Self::send_to(&p.tx, &ToClient::Correct { at });
        // a teleport is not a fall (health.md d)
        p.fall.reset();
        p.dead = false;
    }

    /// A script's trip (`vox.players.send_through`): the player goes through the named doorway from
    /// where they stand, on the side they are on, as a walk through it does. A player with no
    /// position yet, a name that is no trip, or a player not in the doorway is skipped. The doorway
    /// check holds even when positions are taken on trust: the arrival point is carried from where
    /// the player stands, so a player far off would arrive far off.
    pub(crate) fn script_through(&mut self, player: u32, portal: &str) {
        let Some((conn, at, velocity)) = self.players.iter().find(|(_, q)| q.id == player).map(|(c, q)| (*c, q.at, q.velocity)) else { return };
        let Some(at) = at else { return };
        let Some(door) = self.trip_door(portal) else { return };
        if !(door.within(at) && door.side_of(at).abs() <= self.blocks(THROUGH_SLACK_M)) {
            return;
        }
        let side = if door.side_of(at) < 0.0 { -1.0 } else { 1.0 };
        // the server keeps no facing for a player, so yaw is 0; their speed carries over, held to
        // what a player can do, as a walk's motion is
        let motion = Motion { velocity, yaw: 0.0 }.sane(self.cfg.block_size);
        self.go_through(conn, &door, at, side, motion);
    }

    /// One block a script changes. A cell that already holds the block is left alone. The change is
    /// `apply_block_edit` without the player's counting, followed by what a broken block leaves
    /// (`drop_unsupported`) and a fire block placed (`ignite_around`), as a player's edit is.
    pub(crate) fn script_set_block(&mut self, cell: [i32; 3], name: &str, by: &str, account: Option<u64>) {
        let Some(block) = self.block_of(name) else { return };
        if self.world.bounds.contains(cell) && self.world.get(cell) == block {
            return;
        }
        let editor = Editor { name: by.to_owned(), account, player: SCRIPT_PLAYER, request: 0 };
        match self.apply_block_edit(cell, block, editor) {
            Ok(fx) => {
                if let Some((by, account, cell)) = fx.broke {
                    self.drop_unsupported(&by, account, vec![cell]);
                }
                if let Some((cell, account)) = fx.lit_by {
                    self.ignite_around(cell, account);
                }
            }
            // `check_block_change` passed it, so this does not happen; the cell is left as it is
            Err(why) => tracing::warn!("{}: a script's block at {cell:?} was refused after it was checked: {why:?}", self.cfg.name),
        }
    }

    /// A prop's state, changed by a script. It is stored, versioned and broadcast as a `Put` of the
    /// prop is (`commit_edit`), and the change raises `state` for the triggers watching the prop. No
    /// change is no edit and no event.
    pub(crate) fn script_set_prop(&mut self, prop: EntityId, state: u8, by: &str, account: Option<u64>, cause: crate::triggers::Cause) {
        let old = match self.entities.map.get(&prop) {
            Some((_, c @ Component::Prop(_))) => c.clone(),
            _ => return,
        };
        let Component::Prop(p) = &old else { return };
        let from = p.state;
        if from == state {
            return;
        }
        let component = Component::Prop(Prop { state, ..p.clone() });
        let seq = self.seq + 1;
        let Some(id) = self.entities.put(seq, now_unix(), by.to_owned(), account, Some(prop), component.clone()) else { return };
        self.seq = seq;
        self.props.index_change(id, Some(&old), Some(&component));
        self.script_sync(id);
        self.snap_changed.extend([entities::zone_key(&old), entities::zone_key(&component)]);
        self.broadcast_entities(vec![EntityChange { seq, entity: id, component: Some(component) }]);
        self.script_index.prop_state(self.script_tick, prop, from, state, cause);
    }

    /// `vox.channel.send`: every prop on `channel` takes `state` (the switch rule, props.md), then the
    /// channel's `signal` events are raised, one deeper than the call.
    pub(crate) fn script_channel(&mut self, channel: u16, code: u8, state: i64, by: &str, account: Option<u64>, cause: crate::triggers::Cause) {
        let props: Vec<EntityId> = self
            .entities
            .map
            .iter()
            .filter_map(|(id, (_, c))| match c {
                Component::Prop(p) if p.channel == Some(channel) => Some(*id),
                _ => None,
            })
            .collect();
        for id in props {
            self.script_set_prop(id, code, by, account, cause);
        }
        self.script_index.signal(self.script_tick, channel, state, cause);
    }

    /// Keeps the players a `leave` can still be named by (`script_event`): everyone present now,
    /// and each departed player a queued or carried event is about. A leave can wait behind the
    /// call cap for several ticks, so its player's name waits with it.
    pub(crate) fn script_remember(&mut self, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)]) {
        let mut named = self.script_index.queued_players();
        named.extend(self.script_carry.iter().filter_map(|e| e.player));
        let mut seen: std::collections::BTreeMap<u32, script_host::PlayerInfo> = players.iter().map(|(p, _)| (p.id, p.clone())).collect();
        for id in named {
            if let Some(p) = self.script_seen.get(&id) {
                seen.entry(id).or_insert_with(|| p.clone());
            }
        }
        self.script_seen = seen;
    }

    /// The pack trigger a call's id answers for: a binding's pack trigger, else the id itself.
    /// Failures, the failure window, the instance and a switch-off are per trigger, not per prop
    /// (content-packs.md, l).
    pub(crate) fn owner(&self, id: EntityId) -> EntityId {
        self.packs.as_ref().and_then(|a| a.runtime.bindings.pair(id)).map_or(id, |(t, _)| t)
    }

    /// A pack trigger by its id.
    pub(crate) fn pack_trig(&self, id: EntityId) -> Option<packs::PackTrig> {
        self.packs.as_ref()?.runtime.triggers.iter().find(|p| p.id == id).cloned()
    }

    /// The `trigger_state` key a trigger's last error is kept under: `p<pack>/<name>` for a pack's
    /// trigger, `e<id>` for an entity's.
    pub(crate) fn state_key(&self, id: EntityId) -> String {
        match self.pack_trig(id).filter(|_| packs::is_pack_trigger(id)) {
            Some(p) => p.key(),
            None => format!("e{}", id.0),
        }
    }

    /// Checks each pack trigger at start (content-packs.md, l): one whose script did not compile is
    /// off with its reason, as is one whose prop is not only its pack's. Each is switched off once
    /// (`pack_switch_off` keeps the first reason).
    pub(crate) fn pack_load_check(&mut self) {
        let Some(all) = self.packs.as_ref().map(|a| a.runtime.triggers.clone()) else { return };
        for pt in all {
            let t = pt.trigger();
            let reason = match pt.scripts.off.get(&t.name) {
                Some(why) => why.clone(),
                None if self.props.pack_only(&t.prop) != Some(pt.pack()) => "its prop is not only this pack's".to_owned(),
                None => continue,
            };
            self.pack_switch_off(pt.id, reason);
        }
    }

    /// Keeps the pack triggers' bindings to prop `prop` in step with the entity it is now: bound to
    /// each trigger whose `watch.prop` is its hash, that is not off at load, and that only its pack
    /// defines; unbound from the rest. A binding that stays keeps its queued events.
    pub(crate) fn pack_sync_prop(&mut self, prop: EntityId) {
        let Some(a) = self.packs.as_ref() else { return };
        let hash = match self.entities.map.get(&prop) {
            Some((_, Component::Prop(p))) => Some(p.prop),
            _ => None,
        };
        let mut want: Vec<(EntityId, Vec<vox_core::trigger::On>)> = Vec::new();
        if let Some(hash) = hash {
            let only = self.props.pack_only(&hash);
            for pt in &a.runtime.triggers {
                let t = pt.trigger();
                if t.prop == hash && !pt.scripts.off.contains_key(&t.name) && only == Some(pt.pack()) {
                    want.push((pt.id, t.on.clone()));
                }
            }
        }
        let have = a.runtime.bindings.triggers_of(prop);
        // a binding that goes takes its prop's state row with it, so a prop that is gone leaves none
        // (scripting.md, Persistence)
        let dropped: Vec<String> = have.iter().filter(|t| !want.iter().any(|(w, _)| w == *t)).filter_map(|t| self.pack_trig(*t)).map(|p| p.prop_key(prop)).collect();
        for key in dropped {
            self.scripts.remove_state(&key);
        }
        let Some(rt) = self.packs.as_mut().map(|a| &mut a.runtime) else { return };
        for t in have.iter().filter(|t| !want.iter().any(|(w, _)| w == *t)) {
            if let Some(vid) = rt.bindings.unbind(*t, prop) {
                self.script_index.set_prop_watch(vid, None);
                self.script_after.retain(|c| c.trigger != vid);
                self.script_carry.retain(|e| e.trigger != vid);
            }
        }
        for (t, on) in want.into_iter().filter(|(t, _)| !have.contains(t)) {
            match rt.bindings.bind(t, prop) {
                Ok(vid) => self.script_index.set_prop_watch(vid, Some((prop, on))),
                // counted, not logged per sync: a builder placing props past the cap would log every sync
                Err(_) => self.pack_binds_refused = self.pack_binds_refused.saturating_add(1),
            }
        }
    }

    /// Switches pack trigger `pt` off for every prop it is bound to (content-packs.md, l). The reason
    /// is kept in `trigger_state` under `p<pack>/<name>` (its off state, not an entity's), and its
    /// instance goes. A trigger already off keeps its first reason and is not logged again.
    pub(crate) fn pack_switch_off(&mut self, pt: EntityId, reason: String) {
        let Some(p) = self.pack_trig(pt) else { return };
        let key = p.key();
        if self.scripts.state(&key).is_some_and(|s| s.off.is_some()) || self.packs.as_ref().is_some_and(|a| a.runtime.off.contains(&pt)) {
            return;
        }
        let reason: String = reason.chars().filter(|c| !c.is_control()).take(vox_core::trigger::MAX_OFF).collect();
        let (data, error) = self.scripts.state(&key).map_or_else(|| ("{}".to_owned(), None), |s| (s.data.clone(), s.last_error.clone()));
        // the trigger stops in this run even when its state cannot be saved (the store is full);
        // the next start then retries the save, and the failure is counted
        let saved = self.scripts.set_state(&key, &data, error.as_deref(), Some(&reason)).is_ok();
        if !saved {
            self.script_unsaved = self.script_unsaved.saturating_add(1);
        }
        if let Some(rt) = self.packs.as_mut().map(|a| &mut a.runtime) {
            rt.insts.remove(&pt);
            rt.off.insert(pt);
        }
        if saved {
            tracing::info!("{}: pack trigger '{key}' was switched off: {reason}", self.cfg.name);
        } else {
            tracing::warn!("{}: pack trigger '{key}' was switched off for this run, but its state could not be saved: {reason}", self.cfg.name);
        }
    }

    /// Calls the pack trigger bound by call `call.trigger` (content-packs.md, l; scripting.md, The
    /// call): in the pack's own VM, under the Pack authority, with the bound prop as the anchor. Its
    /// state is kept per prop; its failures and switch-off are per (pack, trigger). The return is as
    /// `script_call_with`'s.
    pub(super) fn pack_call(&mut self, call: Call, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)], deadline: Deadline, whole: bool) -> Option<bool> {
        let vid = call.trigger;
        let (pt_id, prop) = self.packs.as_ref()?.runtime.bindings.pair(vid)?;
        let pt = self.pack_trig(pt_id)?;
        let t = pt.trigger().clone();
        let pack_key = pt.key();
        // a switched-off trigger is skipped for every prop it is bound to
        let off_here = self.packs.as_ref().is_some_and(|a| a.runtime.off.contains(&pt_id));
        if off_here || self.scripts.state(&pack_key).is_some_and(|s| s.off.is_some()) {
            return None;
        }
        // the 16 m rule is measured from the bound prop (`ActionCtx::anchor`)
        let per = f64::from(vox_core::entity::PROP_UNITS_PER_BLOCK);
        let anchor = match self.entities.map.get(&prop) {
            Some((_, Component::Prop(p))) => p.at.map(|c| (f64::from(c) / per) as f32),
            _ => return None,
        };
        let key = pt.prop_key(prop);
        let Some(source) = pt.scripts.sources.get(&t.script) else {
            self.script_count(pt_id, &pack_key, "no such script");
            self.pack_switch_off(pt_id, "its script is missing".to_owned());
            return Some(false);
        };
        // one instance per trigger, made at its first call
        if !self.packs.as_ref()?.runtime.insts.contains_key(&pt_id) {
            let hash = vox_format::script::hash(source.as_bytes()).hex();
            match crate::scripting::Instance::load(&pt.scripts.vm, &hash, source, crate::scripting::CALL_POINTS, deadline) {
                Ok((inst, _)) => {
                    self.packs.as_mut()?.runtime.insts.insert(pt_id, inst);
                }
                Err(f) => {
                    if let crate::scripting::FailureKind::Error(msg) = &f.kind {
                        let msg = msg.clone();
                        self.script_count(pt_id, &pack_key, &msg);
                        self.pack_switch_off(pt_id, switch_reason("would not compile", Some(&msg)));
                        return Some(false);
                    }
                    return Some(self.script_failed(pt_id, &pack_key, f, whole));
                }
            }
        }
        let stored = self.scripts.state(&key).map_or_else(|| "{}".to_owned(), |s| s.data.clone());
        let auth = vox_core::trigger::Authority::Pack { pack: pt.pack().to_owned() };
        let mut view = self.script_view(&auth, players, None);
        view.anchor = Some(anchor);
        let input = script_host::Input {
            func: call.func.as_deref().unwrap_or(&t.func),
            name: &t.name,
            key: &key,
            params: &t.params,
            state: &stored,
            event: &call.event,
            sim_seed: self.sim_seed,
            sequence: call.seq,
            auth: &auth,
            queued: script_host::Queued {
                trigger: self.script_after.iter().filter(|a| a.trigger == vid).count(),
                world: self.script_after.len(),
            },
        };
        let inst = self.packs.as_ref()?.runtime.insts.get(&pt_id)?;
        match script_host::call(inst, &pt.scripts.vm, &view, &input, crate::scripting::CALL_POINTS, deadline) {
            Ok((done, _)) => {
                if let Err(msg) = self.script_check_apply(&done.actions) {
                    return Some(self.script_failed(pt_id, &pack_key, script_failure(&msg), whole));
                }
                if done.state != stored {
                    self.script_save(&key, Some(&done.state), None);
                }
                self.script_apply(vid, &t.name, call.depth, &auth, &done.actions, &[]);
                self.script_queue_after(vid, &pack_key, call.depth, done.after);
                Some(false)
            }
            Err(f) => Some(self.script_failed(pt_id, &pack_key, f, whole)),
        }
    }

    /// Switches trigger `id` off as too slow when the call that just ran ended `past` its tick's
    /// deadline (CPU time) by more than ten budgets, whether or not it began the tick. Returns true
    /// when it did, so the call is not put back. `id` may be a pack binding: the strikes are its
    /// owner's (`owner`), so the bindings of one pack trigger add up. Only called for a call that
    /// reached a script (`done` is Some): a call that did nothing cannot be the slow one.
    pub(crate) fn script_too_slow(&mut self, id: EntityId, past: std::time::Duration) -> bool {
        match overran(past, self.script_budget) {
            Overran::No => false,
            // so far over that no stall of the host or the machine explains it: off at once
            Overran::Far => {
                self.script_switch_off(id, "too slow".to_owned());
                true
            }
            // badly over: the call is dropped (not put back), and the owner takes a strike; the third
            // strike within the decay switches the trigger off (`triggers::Strikes`)
            Overran::Badly => {
                let owner = self.owner(id);
                let now = self.script_tick;
                if self.script_slow.len() >= SLOW_MAP_CAP && !self.script_slow.contains_key(&owner) {
                    // bounded: the owners whose strikes have all decayed go first, then the one
                    // struck longest ago
                    self.script_slow.retain(|_, s| s.settled(now).count > 0);
                    if self.script_slow.len() >= SLOW_MAP_CAP {
                        let oldest = self.script_slow.iter().min_by_key(|(_, s)| s.at).map(|(k, _)| *k);
                        if let Some(k) = oldest {
                            self.script_slow.remove(&k);
                        }
                    }
                }
                let strikes = self.script_slow.entry(owner).or_default().strike(now);
                if strikes >= crate::triggers::SLOW_STRIKES {
                    self.script_slow.remove(&owner);
                    self.script_switch_off(owner, "too slow".to_owned());
                }
                true
            }
        }
    }

    /// The timers, the boxes and the calls of one script tick (`script_step`).
    pub(crate) fn script_run(&mut self, players: &[(script_host::PlayerInfo, Option<[f32; 3]>)]) {
        self.script_tick += 1;
        let now = self.script_tick;
        self.script_vm.new_tick();
        // each pack's VM has its own full GC once a tick (scripting.md, Memory)
        if let Some(a) = self.packs.as_ref() {
            for s in &a.scripts {
                s.vm.new_tick();
            }
        }
        let deadline = Deadline::after(self.script_budget);
        let at: Vec<(u32, Option<[f32; 3]>)> = players.iter().map(|(p, at)| (p.id, *at)).collect();
        self.script_index.advance(now);
        self.script_index.scan_boxes(now, &at);
        // the due `vox.after` calls go first (scripting.md, The tick, item 1). They share the call cap
        // and the deadline with the index's events; one put back waits for the next tick, as they do
        let mut calls = 0usize;
        let mut stopped = false;
        // the time each trigger's calls took this tick: the one that used the most in a streak of
        // ticks that ran out of budget is switched off (`triggers::Index::hogged`)
        let mut spent: Vec<(EntityId, std::time::Duration)> = Vec::new();
        while let Some(i) = self.script_after_due(now) {
            let a = self.script_after.remove(i);
            if stopped || calls >= crate::triggers::MAX_CALLS_PER_TICK || deadline.passed() {
                self.script_after.insert(i, a);
                stopped = true;
                break;
            }
            let whole = calls == 0;
            let event = script_host::Event { kind: script_host::Kind::After, tick: now, player: None, prop: None, state: None, channel: None, arg: a.arg.clone() };
            let call = Call { trigger: a.trigger, seq: a.seq, depth: a.depth, func: Some(a.func.clone()), event };
            let started = cpu_now();
            let done = self.script_call_with(call, players, deadline, whole);
            spent.push((self.owner(a.trigger), cpu_now().saturating_sub(started)));
            // a switched-off trigger's call is not put back, whatever the call returned
            if done.is_some() && self.script_too_slow(a.trigger, deadline.past()) {
                continue;
            }
            match done {
                None => {}
                Some(true) => {
                    self.script_after.insert(i, a);
                    stopped = true;
                    break;
                }
                Some(false) => calls += 1,
            }
        }
        // what the last tick put back is called first, then what the index holds; the index hands
        // out no more than the call cap, so the carried list stays short
        let mut queue = std::mem::take(&mut self.script_carry);
        if queue.len() < crate::triggers::MAX_CALLS_PER_TICK {
            queue.extend(self.script_index.drain(now));
        }
        let mut carry = Vec::new();
        for ev in queue {
            if stopped || calls >= crate::triggers::MAX_CALLS_PER_TICK || deadline.passed() {
                stopped = true;
                carry.push(ev);
                continue;
            }
            // only a call that reaches a script counts against the cap and the budget: one that
            // does not costs nothing, so the first call that does still began the tick whole
            let whole = calls == 0;
            let started = cpu_now();
            let done = self.script_call(&ev, players, deadline, whole);
            spent.push((self.owner(ev.trigger), cpu_now().saturating_sub(started)));
            if done.is_some() && self.script_too_slow(ev.trigger, deadline.past()) {
                continue;
            }
            match done {
                None => {}
                Some(true) => {
                    stopped = true;
                    carry.push(ev);
                }
                Some(false) => calls += 1,
            }
        }
        self.script_carry = carry;
        for (raiser, n) in self.script_index.take_failures() {
            let id = self.owner(raiser);
            let total = self.script_failures.entry(id).or_insert(0);
            *total = total.saturating_add(n);
            let key = self.state_key(id);
            self.script_save(&key, None, Some("an event chain went too deep"));
            // each one is in the window; the fifth switches the trigger off, and the rest then do nothing
            for _ in 0..n.min(crate::triggers::MAX_FAILURES as u32) {
                self.script_window(id, "an event chain went too deep");
            }
        }
        // the budget ran out when the tick ended at or past its deadline (`triggers::Index::hogged`)
        let out_of_time = deadline.passed();
        if let Some(id) = self.script_index.hogged(out_of_time, &spent) {
            self.script_switch_off(id, "too slow".to_owned());
        }
    }
}
