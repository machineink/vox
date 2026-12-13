//! World entities edited by players and editors: rights, the directory's say on portals, committing an edit (moved verbatim from world.rs, G2).

use super::*;

impl WorldState {
    /// A player's `Put` or `Remove`: refused at once when they're over their edit rate or
    /// already waiting on the directory, otherwise judged now, or, for advanced rights not yet
    /// known, held while the directory answers (`editor_answer`).
    pub(super) fn entity_edit(&mut self, conn: u64, id: u32, edit: Edit) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get_mut(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        if !p.edits.take(now) || p.pending.is_some() {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        // a prop's owner comes from the server, like a portal's key: a new prop is stamped with the
        // account judging it, an existing one keeps the owner it has, so whatever owner the client
        // sent is overwritten (a page holds ids as JavaScript numbers, which lose a large id)
        let kept = match &edit {
            Edit::Put { entity: Some(id), .. } => match self.entities.map.get(id) {
                Some((_, Component::Prop(o))) => Some(o.owner),
                _ => None,
            },
            _ => None,
        };
        let judged = account.or_else(|| self.cfg.editors_all.then(|| guest_account(conn)));
        let old_trigger = match &edit {
            Edit::Put { entity: Some(id), .. } => self.entities.map.get(id).map(|(_, c)| c),
            _ => None,
        };
        let edit = stamp_trigger_owner(stamp_prop_owner(edit, judged, kept), judged, old_trigger);
        // a guest is judged as a builder, which the rules refuse; on a local `--editors-all`
        // world (no directory) a guest is an editor, judged as its local account (`guest_account`)
        let Some(account) = account else {
            let role = if self.cfg.editors_all { Role::Editor } else { Role::Builder };
            return self.apply_entity_edit(conn, id, edit, role);
        };
        if let Some(role) = self.role_of(account) {
            return self.apply_entity_edit(conn, id, edit, role);
        }
        // advanced rights are asked of the directory; the edit waits for the answer
        let asked = self.editors.as_ref().is_some_and(|asks| asks.try_send(Asking { conn, account }).is_ok());
        if !asked {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        if let Some(p) = self.players.get_mut(&conn) {
            // the role is set when the answer comes (see `Pending`)
            p.pending = Some(Pending { id, edit, role: Role::Builder });
        }
    }

    /// What a signed-in account may do without asking: everyone (`--editors-all`), builders
    /// (no directory to ask), or the answer kept for `EDITOR_CACHE`. None: ask the directory.
    pub(super) fn role_of(&self, account: u64) -> Option<Role> {
        if self.cfg.editors_all {
            return Some(Role::Editor);
        }
        if self.editors.is_none() {
            return Some(Role::Builder);
        }
        self.editor_cache
            .get(&account)
            .filter(|(at, _)| at.elapsed() < EDITOR_CACHE)
            .map(|(_, editor)| if *editor { Role::Editor } else { Role::Builder })
    }

    /// The plots changed (the directory's rules). Each player is sent their rights again, but
    /// only those whose rights changed.
    pub(super) fn set_plots(&mut self, plots: Vec<Plot>) {
        self.plots = plots;
        // a witness has no rights to send (witness.md section 3)
        let conns: Vec<u64> = self.players.iter().filter(|(_, p)| !p.witness).map(|(c, _)| *c).collect();
        for conn in conns {
            self.send_rights(conn, true);
        }
    }

    /// What `conn` may do with plots, as the client judges its previews (`ToClient::Rights`):
    /// whether they may edit any box, and each plot, with whether they build there. No account
    /// number goes out. Judged as the edits are (`apply_entity_edit`): a guest is its local
    /// account on an `--editors-all` world.
    pub(super) fn rights_for(&self, account: Option<u64>, conn: u64) -> ToClient {
        // an answer no longer kept (EDITOR_CACHE) is not a change: what was last said stands, so a
        // rules poll after the cache expires does not tell an editor they are none
        let said = self.players.get(&conn).and_then(|p| match &p.last_rights {
            Some(ToClient::Rights { editor, .. }) => Some(*editor),
            _ => None,
        });
        let editor = self.cfg.editors_all
            || account.is_some_and(|a| match self.role_of(a) {
                Some(role) => role == Role::Editor,
                None => said.unwrap_or(false),
            });
        let judged = account.or_else(|| self.cfg.editors_all.then(|| guest_account(conn)));
        let plots = self
            .plots
            .iter()
            // a plot the client would refuse the whole list for (`wire::sane_rights`) is left out;
            // `holds` never matches it either
            .filter(|pl| pl.x0 <= pl.x1 && pl.z0 <= pl.z1)
            .take(wire::MAX_RIGHTS_PLOTS)
            .map(|pl| wire::PlotRect { x0: pl.x0, z0: pl.z0, x1: pl.x1, z1: pl.z1, mine: judged.is_some_and(|a| pl.builders.contains(&a)) })
            .collect();
        ToClient::Rights { editor, plots }
    }

    /// Sends `conn` its rights as they are now. With `only_changed`, only when they differ from
    /// what was last sent to them.
    pub(super) fn send_rights(&mut self, conn: u64, only_changed: bool) {
        let Some(p) = self.players.get(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        let rights = self.rights_for(account, conn);
        if only_changed && p.last_rights.as_ref() == Some(&rights) {
            return;
        }
        if !Self::send_to(&tx, &rights) {
            return self.leave(conn);
        }
        if let Some(p) = self.players.get_mut(&conn) {
            p.last_rights = Some(rights);
        }
    }

    /// The directory answered whether `account` may make advanced edits (`None`: it did not
    /// answer, which refuses the held edit). A held edit is then judged, as it would have been.
    pub(super) fn editor_answer(&mut self, conn: u64, account: u64, editor: Option<bool>) {
        if let Some(e) = editor {
            self.editor_cache.retain(|_, (at, _)| at.elapsed() < EDITOR_CACHE);
            self.editor_cache.insert(account, (Instant::now(), e));
        }
        // the answer may change their rights, whether or not an edit waits on it
        self.send_rights(conn, false);
        // a fill or copy held for this answer is judged now (with the answer kept), or refused without one
        if let Some(held) = self.players.get_mut(&conn).and_then(|p| p.pending_fill.take()) {
            if editor.is_some() {
                match held {
                    HeldFill::Fill(id, min, max, block, mode) => self.start_fill(conn, id, min, max, block, mode),
                    HeldFill::Copy { id, min, max } => self.start_copy(conn, id, min, max),
                    HeldFill::Paste { id, at, turn, mirror, air, clip, hand } => self.start_paste(conn, id, at, turn, mirror, air, Some(clip), hand),
                }
            } else if let Some(tx) = self.players.get(&conn).map(|p| p.tx.clone()) {
                self.refuse_entity(conn, &tx, held.id(), EntityWhy::Unavailable);
            }
        }
        let Some(p) = self.players.get_mut(&conn) else { return };
        let Some(pending) = p.pending.take() else { return };
        let tx = p.tx.clone();
        match editor {
            None => self.refuse_entity(conn, &tx, pending.id, EntityWhy::Unavailable),
            Some(true) => self.apply_entity_edit(conn, pending.id, pending.edit, Role::Editor),
            Some(false) => self.apply_entity_edit(conn, pending.id, pending.edit, Role::Builder),
        }
    }

    /// Tells the sender their edit was refused, and no one else.
    pub(super) fn refuse_entity(&mut self, conn: u64, tx: &mpsc::Sender<Message>, id: u32, why: EntityWhy) {
        if !Self::send_to(tx, &ToClient::EntityRefused { id, why }) {
            self.leave(conn);
        }
    }

    /// Keeps an uploaded script (`ToServer::PutScript`; scripting.md, How a script gets there). The
    /// source was checked by `judge`; it is compiled in the world's VM first, so a script that does
    /// not compile is not kept, and its error goes to the sender as a notice (the first line, with
    /// no paths in it). A kept script is answered with its name. Its cap is `entities::MAX_SCRIPTS`,
    /// the most `add_script` holds.
    pub(super) fn store_script(&mut self, conn: u64, id: u32, source: &str) -> bool {
        let Some(tx) = self.players.get(&conn).map(|p| p.tx.clone()) else { return false };
        let hex: String = vox_format::script::hash(source.as_bytes()).0.iter().map(|b| format!("{b:02x}")).collect();
        if let Err(why) = self.script_vm.compile(&hex, source) {
            let shown: String = why.split_whitespace().filter(|w| !w.contains(['/', '\\'])).collect::<Vec<_>>().join(" ");
            let text: String = format!("your script was not kept: {shown}").chars().take(120).collect();
            let _ = Self::send_to(&tx, &ToClient::Notice { text });
            self.refuse_entity(conn, &tx, id, EntityWhy::Invalid);
            return false;
        }
        match self.scripts.add_script(source.as_bytes()) {
            Ok(hash) => {
                if !Self::send_to(&tx, &ToClient::ScriptDone { id, hash }) {
                    self.leave(conn);
                }
                true
            }
            Err(_) => {
                self.refuse_entity(conn, &tx, id, EntityWhy::TooMany);
                false
            }
        }
    }

    /// Checks an edit against the rules, then makes it. A player portal the directory keeps
    /// (a new one, which costs Authority, or a keyed one, moved, re-linked or removed) is held
    /// while the directory answers (`hold_for_directory`, `portal_answer`); anything else is
    /// made at once (`commit_edit`).
    pub(super) fn apply_entity_edit(&mut self, conn: u64, id: u32, edit: Edit, role: Role) {
        let Some(p) = self.players.get(&conn) else { return };
        let (signed_in, at, tx) = (p.account, p.at, p.tx.clone());
        let judged = signed_in.or_else(|| self.cfg.editors_all.then(|| guest_account(conn)));
        if let Err(why) = self.judge(&edit, role, judged, at, self.view_of(conn)) {
            return self.refuse_entity(conn, &tx, id, why);
        }
        // only a signed-in player has a directory account to ask about portals
        if let Some(account) = signed_in {
            match self.directory_first(&edit, role, false) {
                Ok(None) => {}
                Ok(Some((call, body))) => return self.hold_for_directory(conn, Pending { id, edit, role }, account, call, body),
                Err(why) => return self.refuse_entity(conn, &tx, id, why),
            }
        }
        self.commit_edit(conn, id, edit);
    }

    /// The directory call a judged edit needs before the world may make it, if any: a new
    /// portal by a builder is charged (`Make`); a keyed portal is moved (`Update`, unless
    /// `moved` is already done), given another destination (`Link`), or removed (`Remove`).
    /// None: the world makes the edit alone. Errors refuse the edit: a destination the
    /// directory cannot hold for a keyed portal (see `keyed_call`).
    pub(super) fn directory_first(&self, edit: &Edit, role: Role, moved: bool) -> Result<Option<(PortalCall, serde_json::Value)>, EntityWhy> {
        match edit {
            Edit::Put { entity: None, component: Component::Portal(p), .. } if role == Role::Builder => {
                // the directory charges a builder's portal and keeps its key, so it is asked
                // before it is placed; an editor's is free, and unkeyed
                Ok(Some((PortalCall::Make, make_body(p))))
            }
            Edit::Put { entity: Some(id), component: Component::Portal(new), .. } => match self.entities.map.get(id) {
                Some((_, Component::Portal(old))) if old.key.is_some() => {
                    // a player's portal belongs to its owner: an editor's change is refused here,
                    // not asked of the directory, which would refuse it for the owner check
                    if role == Role::Editor {
                        return Err(EntityWhy::NotYours);
                    }
                    let current = old.key.and_then(|k| self.portal_routes.get(&k)).and_then(|r| r.to.as_deref());
                    keyed_call(old, new, moved, current)
                }
                _ => Ok(None),
            },
            Edit::Remove { entity, .. } => match self.entities.map.get(entity) {
                Some((_, Component::Portal(p))) => match p.key {
                    // as above: an editor may not remove a player's portal
                    Some(_) if role == Role::Editor => Err(EntityWhy::NotYours),
                    Some(key) => Ok(Some((PortalCall::Remove, serde_json::json!({ "key": key })))),
                    None => Ok(None),
                },
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }

    /// Holds a judged edit while the directory answers a portal call (one held edit per player),
    /// and asks it. Without a directory, or when the question can't be queued, the edit is
    /// refused as unavailable.
    ///
    /// A `Make` carries an idempotency key built from the world, the account, the edit's id and
    /// its body (not the connection). The directory keeps the answer to a key for a day and gives
    /// it again for a repeat, so a retry of the same edit is charged once, on whatever connection
    /// it comes. The editor keeps its ids unique across reconnects and page reloads (`editor`). A
    /// client that retries with a new edit id, or the same id for another place, makes a new
    /// request, which the directory may charge again.
    pub(super) fn hold_for_directory(&mut self, conn: u64, pending: Pending, account: u64, call: PortalCall, mut body: serde_json::Value) {
        let Some(tx) = self.players.get(&conn).map(|p| p.tx.clone()) else { return };
        let id = pending.id;
        if self.portals.is_none() {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        if call == PortalCall::Make {
            // one request id per purchase: a repeat of the same request is answered, not charged
            // again, and a different request under the same edit id is a new one
            let key = idem_key(&self.cfg.name, account, id, &body);
            body["idem"] = serde_json::json!(key);
        }
        let asked = self.portals.as_ref().is_some_and(|asks| {
            asks.try_send(PortalAsk { conn: Some(conn), account, id, call, body }).is_ok()
        });
        if !asked {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        if let Some(p) = self.players.get_mut(&conn) {
            p.pending = Some(pending);
        }
    }

    /// Asks the directory to refund a portal's charge, for a portal the world did not place.
    /// Nobody waits for the answer; a failed refund is logged by the office.
    pub(super) fn refund_portal(&mut self, account: u64, key: i64) {
        if !self.ask_refund(account, key) {
            // the queue is full: the tick tries once more (see `run`)
            self.refunds_due.push((account, key));
        }
    }

    pub(super) fn ask_refund(&self, account: u64, key: i64) -> bool {
        self.portals.as_ref().is_some_and(|asks| {
            asks.try_send(PortalAsk { conn: None, account, id: 0, call: PortalCall::Refund, body: serde_json::json!({ "key": key }) }).is_ok()
        })
    }

    /// Where walking through a doorway leads: its own url and arrival, or for a keyed portal to
    /// a world or a pair, the url and arrival its rules row gives (None: no travel).
    pub(super) fn travel_of(&self, p: &Portal) -> Option<(Option<String>, [f32; 3])> {
        match &p.to {
            Dest::World { .. } | Dest::Pair { .. } => {
                let route = self.portal_routes.get(&p.key?)?;
                Some((Some(route.url.clone()?), route.arrive))
            }
            _ => p.travel(),
        }
    }

    /// The directory answered a held portal call for `conn`'s edit. Refusals (no answer, a
    /// refused call) refuse the edit. A new portal the directory made is judged again as it
    /// stands now, and placed with its key (or refunded, when the rules no longer allow it). A
    /// moved keyed portal is then given its destination, if that changed, or is made here.
    pub(super) fn portal_answer(&mut self, conn: u64, account: u64, id: u32, call: PortalCall, status: Option<u16>, body: serde_json::Value) {
        let Some(p) = self.players.get_mut(&conn) else {
            // they left while the directory answered: a portal it made is given back, unless the
            // charge is in use. A portal already placed under its key is kept (the retry that
            // reached the directory first placed it), and so is one whose edit still waits for its
            // own answer on another connection of the account: that answer places it, or refunds it
            if let (PortalCall::Make, Some(200), Some(key)) = (call, status, body["key"].as_i64()) {
                let placed = self.entities.map.values().any(|(_, c)| matches!(c, Component::Portal(p) if p.key == Some(key)));
                let waiting = self.players.values().any(|p| p.account == Some(account) && p.pending.as_ref().is_some_and(|q| q.id == id));
                if !placed && !waiting {
                    self.refund_portal(account, key);
                }
            }
            return;
        };
        let (tx, at) = (p.tx.clone(), p.at);
        let Some(Pending { id, edit, role }) = p.pending.take() else { return };
        let Some(status) = status else {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        };
        if status != 200 {
            return self.refuse_entity(conn, &tx, id, portal_refusal(call, status));
        }
        match call {
            PortalCall::Make => {
                let Edit::Put { component: Component::Portal(mut made), .. } = edit else {
                    return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
                };
                // a reply with no key cannot be placed or refunded by key: the player is refused
                let Some(key) = body["key"].as_i64() else {
                    return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
                };
                // a rules fetch that came first has already placed this portal (its key is in
                // the list the directory keeps): it is placed, so nothing more is answered
                // (a retry after a reconnect gets the same key: the portal is not placed again,
                // but the sender is told the edit is done, or its page would wait for ever)
                let existing = self.entities.map.iter().find_map(|(e, (seq, c))| {
                    matches!(c, Component::Portal(p) if p.key == Some(key)).then_some((*e, *seq))
                });
                if let Some((entity, seq)) = existing {
                    if !Self::send_to(&tx, &ToClient::EntityDone { id, entity, seq }) {
                        self.leave(conn);
                    }
                    return;
                }
                // judged as the builder proposed it (with no key, as a new portal must be), now
                let proposed = Edit::Put { entity: None, expect: None, component: Component::Portal(made.clone()) };
                if let Err(why) = self.judge(&proposed, role, Some(account), at, self.view_of(conn)) {
                    self.refund_portal(account, key);
                    return self.refuse_entity(conn, &tx, id, why);
                }
                made.key = Some(key);
                if let Some(name) = body["name"].as_str() {
                    made.name = name.to_string();
                }
                if let Err(why) = Component::Portal(made.clone()).validate() {
                    self.refund_portal(account, key);
                    return self.refuse_entity(conn, &tx, id, why);
                }
                let placed = self.commit_edit(conn, id, Edit::Put { entity: None, expect: None, component: Component::Portal(made) });
                if !placed {
                    // no id was left for it: the charge is given back (the player was refused)
                    self.refund_portal(account, key);
                }
            }
            PortalCall::Update => match self.directory_first(&edit, role, true) {
                Ok(Some((next, next_body))) => self.hold_for_directory(conn, Pending { id, edit, role }, account, next, next_body),
                Ok(None) => self.commit_after_directory(conn, id, edit, role),
                Err(why) => self.refuse_entity(conn, &tx, id, why),
            },
            PortalCall::Link => self.commit_after_directory(conn, id, edit, role),
            PortalCall::Remove => {
                if body["removed"].as_bool() == Some(true) {
                    self.commit_after_directory(conn, id, edit, role);
                } else {
                    // the directory had no such portal: the list it keeps has already moved on
                    self.refuse_entity(conn, &tx, id, EntityWhy::Changed);
                }
            }
            PortalCall::Refund => {}
        }
    }

    /// Judges an edit again, now the directory has answered (the place, the rights and the
    /// caps may all have changed while it was held), then makes it.
    pub(super) fn commit_after_directory(&mut self, conn: u64, id: u32, edit: Edit, role: Role) {
        let Some(p) = self.players.get(&conn) else { return };
        let (account, at, tx) = (p.account, p.at, p.tx.clone());
        if let Err(why) = self.judge(&edit, role, account, at, self.view_of(conn)) {
            return self.refuse_entity(conn, &tx, id, why);
        }
        self.commit_edit(conn, id, edit);
    }

    /// Makes an edit the rules have passed: a new edit number (taken only once the change is
    /// made), the entity log, and the change to everyone. An Objective or Settings change is
    /// taken up by the running world. Returns whether it was made; when it was not (no id left
    /// for a new entity), the player has been refused.
    pub(super) fn commit_edit(&mut self, conn: u64, id: u32, edit: Edit) -> bool {
        let Some(p) = self.players.get(&conn) else { return false };
        let (name, tx, account) = (p.name.clone(), p.tx.clone(), p.account);
        let by = name.clone();
        let seq = self.seq + 1;
        let when = now_unix();
        let keyed: bool;
        // the cells a prop stood in before this edit took it away or moved it: what stood on it
        // (on a table) may have lost its support
        let mut vacated: Vec<[i32; 3]> = Vec::new();
        let (change, zones, touched) = match edit {
            Edit::Put { entity, component, .. } => {
                let old = entity.and_then(|e| self.entities.map.get(&e)).map(|(_, c)| c.clone());
                keyed = matches!(component, Component::Portal(ref p) if p.key.is_some())
                    || matches!(old, Some(Component::Portal(ref p)) if p.key.is_some());
                let Some(eid) = self.entities.put(seq, when, name, account, entity, component.clone()) else {
                    // no id left to give a new entity
                    self.refuse_entity(conn, &tx, id, EntityWhy::TooMany);
                    return false;
                };
                self.props.index_change(eid, old.as_ref(), Some(&component));
                self.script_sync(eid);
                if let Some(Component::Prop(q)) = &old {
                    vacated = self.props.cells(q);
                }
                let mut zones = vec![entities::zone_key(&component)];
                zones.extend(old.as_ref().map(entities::zone_key));
                let touched = is_objective_or_settings(&component)
                    || is_biome_paint(&component)
                    || old.as_ref().is_some_and(|c| is_objective_or_settings(c) || is_biome_paint(c));
                (EntityChange { seq, entity: eid, component: Some(component) }, zones, touched)
            }
            Edit::Build { node } => return self.start_build(conn, id, node),
            Edit::Script { source } => return self.store_script(conn, id, &source),
            Edit::Remove { entity, .. } => {
                let Some(old) = self.entities.remove(seq, when, name, account, entity) else {
                    self.refuse_entity(conn, &tx, id, EntityWhy::Changed);
                    return false;
                };
                self.props.index_change(entity, Some(&old), None);
                self.script_sync(entity);
                if let Component::Prop(q) = &old {
                    vacated = self.props.cells(q);
                }
                keyed = matches!(old, Component::Portal(ref p) if p.key.is_some());
                let touched = is_objective_or_settings(&old) || is_biome_paint(&old);
                (EntityChange { seq, entity, component: None }, vec![entities::zone_key(&old)], touched)
            }
        };
        self.seq = seq;
        if keyed {
            // the directory's list is about to change: its fetch is woken, and any list fetched
            // from now on (that began after this) is applied. The time is taken first, so a
            // fetch that begins after the wake is never older than it.
            self.last_keyed_commit = Some(Instant::now());
            if let Some(now) = &self.rules_now {
                now.notify_one();
            }
        }
        // the zones it was in and is in are changed for the next snapshot
        self.snap_changed.extend(zones);
        let done = ToClient::EntityDone { id, entity: change.entity, seq };
        self.broadcast_entities(vec![change]);
        // to the sender alone, after the change itself, so the page's `done` follows the
        // `entities` event that carries it
        if !Self::send_to(&tx, &done) {
            self.leave(conn);
        }
        if touched {
            self.refresh_from_entities();
        }
        // the same rule as for a broken block: what was held up by the prop that went (or moved
        // away) goes with it, as the player who did it
        if !vacated.is_empty() {
            self.drop_unsupported(&by, account, vacated);
        }
        true
    }

    /// The entity the edit is about, as the sender last saw it: it must exist, and `expect` must
    /// be the seq of its last change (`Changed` otherwise).
    pub(super) fn held(&self, id: EntityId, expect: Option<u64>) -> Result<&Component, EntityWhy> {
        let seq = self.entities.seq_of(id).ok_or(EntityWhy::Changed)?;
        if expect != Some(seq) {
            return Err(EntityWhy::Changed);
        }
        self.entities.map.get(&id).map(|(_, c)| c).ok_or(EntityWhy::Changed)
    }

    /// The prop rules for an edit of `editing` (None for a new entity): whether the world accepts
    /// a prop's hash, whether its footprint is free, the cells it covers and whether it has a
    /// surface to stand on. The footprint check
    /// leaves out the entity being changed, so a prop may be turned or moved onto its own old cells.
    #[allow(clippy::type_complexity)]
    pub(super) fn prop_rules(
        &self,
        editing: Option<EntityId>,
    ) -> (
        impl Fn(&[u8; 16]) -> bool + '_,
        impl Fn(&Prop) -> bool + '_,
        impl Fn(&Prop) -> Vec<[i32; 3]> + '_,
        impl Fn(&Prop) -> bool + '_,
    ) {
        let lib = &self.props;
        let known = move |hash: &[u8; 16]| lib.known(hash);
        let cells = move |p: &Prop| lib.cells(p);
        let free = move |p: &Prop| {
            // only the props near `p` (the index), not every prop in the world
            let others = lib
                .near(p)
                .into_iter()
                .filter(move |id| Some(*id) != editing)
                .filter_map(|id| match self.entities.map.get(&id) {
                    Some((_, Component::Prop(q))) => Some(q),
                    _ => None,
                });
            props::free(lib, p, others, |c| self.world.get(c) != 0)
        };
        let supported = move |p: &Prop| self.stands(p);
        (known, free, cells, supported)
    }
}
