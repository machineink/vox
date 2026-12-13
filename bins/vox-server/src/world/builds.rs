//! Builds, unbuilds, fills, copy and paste, run a step a tick (moved verbatim from world.rs, G2).

use super::*;

impl WorldState {
    /// Is this block water? The palette names it, as the terrain does (`vox_core::terrain`).
    pub(super) fn is_water(&self, block: u16) -> bool {
        block != 0 && self.cfg.palette.get(usize::from(block) - 1).is_some_and(|n| n == "water")
    }

    /// The height below which the world is solid with no blocks (the Void's endless floor): the
    /// live Settings' `floor`, read as the client reads it, so both agree on what is ground.
    pub(crate) fn endless_floor(&self) -> Option<i32> {
        self.applied.get("floor").and_then(|v| v.as_i64()).map(|f| f as i32)
    }

    /// Does the prop stand on a surface it accepts, in the world as it is now? Blocks that hold a
    /// prop up are those that are neither air nor water, and the endless floor; a table is
    /// another prop.
    pub(super) fn stands(&self, p: &Prop) -> bool {
        let floor = self.endless_floor();
        let solid = |c: [i32; 3]| {
            if floor.is_some_and(|f| c[1] < f) {
                return true;
            }
            let b = self.world.get(c);
            b != 0 && !self.is_water(b)
        };
        let water = |c: [i32; 3]| self.is_water(self.world.get(c));
        self.props.stands(p, &solid, &water, |id| match self.entities.map.get(&id) {
            Some((_, Component::Prop(q))) => Some(q),
            _ => None,
        })
    }

    /// Removes the props that have lost what they stood on, after blocks changed at `broken` (a
    /// cell that held a block: broken, replaced, or turned to water). A prop that no longer has any
    /// of its surfaces and leaned on one of those cells is removed as the player `by` made it
    /// go: the same entity log, edit number and broadcast as an editor's removal. The removed
    /// prop's own cells then count as broken, so what stood on it (on a table) goes too. Only
    /// props in the chunk columns around each cell are looked at. A prop already floating before
    /// (placed before this rule) is left alone, and so is an orphan (its hash is not in the
    /// catalogue, so it has no surfaces to lose). Nothing goes back to an inventory yet: there
    /// is none.
    pub(crate) fn drop_unsupported(&mut self, by: &str, account: Option<u64>, broken: Vec<[i32; 3]>) {
        let mut changes = Vec::new();
        let mut broken = broken;
        while !broken.is_empty() {
            let cells: HashSet<[i32; 3]> = broken.drain(..).collect();
            // the props around any of the cells, once each
            let mut candidates: Vec<EntityId> = cells.iter().flat_map(|&c| self.props.around(c)).collect();
            candidates.sort_unstable();
            candidates.dedup();
            for id in candidates {
                let Some((_, Component::Prop(p))) = self.entities.map.get(&id) else { continue };
                if !self.props.leans_on(p, &cells) || self.stands(p) {
                    continue;
                }
                let p = p.clone();
                let seq = self.seq + 1;
                let Some(old) = self.entities.remove(seq, now_unix(), by.to_string(), account, id) else { continue };
                self.props.index_change(id, Some(&old), None);
                self.seq = seq;
                self.snap_changed.insert(entities::zone_key(&old));
                changes.push(EntityChange { seq, entity: id, component: None });
                broken.extend(self.props.cells(&p));
            }
        }
        if !changes.is_empty() {
            self.broadcast_entities(changes);
        }
    }

    /// Starts a build the rules have passed (`judge`): the node's recipe is expanded and checked
    /// (`expand_node`), and the build is queued for `build_step`. A refusal is answered to the
    /// builder alone. The build is made by the builder as ordinary edits are, so it is logged
    /// the same way. Returns whether it was started.
    pub(super) fn start_build(&mut self, conn: u64, id: u32, node: EntityId) -> bool {
        let Some(p) = self.players.get(&conn) else { return false };
        let (player, name, account, tx) = (p.id, p.name.clone(), p.account, p.tx.clone());
        // the slot is taken before the recipe is expanded, so a refused build costs it too
        self.last_build = Some(Instant::now());
        let blocks = match self.expand_node(node, account) {
            Ok(blocks) => blocks,
            Err(why) => {
                self.refuse_entity(conn, &tx, id, why);
                return false;
            }
        };
        self.builds.push_back(BuildJob {
            conn,
            id,
            node: Some(node),
            player,
            name,
            account,
            blocks: VecDeque::from(blocks),
            last_seq: self.seq,
            undo: None,
            changed: Vec::new(),
            left: 0,
            hand: false,
        });
        true
    }

    /// Keeps a finished build for its builder's undo (`ToServer::Unbuild`): on their connection,
    /// while they are here. Builds go on when their builder leaves, so one that finishes after that
    /// is kept for the account instead, and so is one whose builder has come back on another
    /// connection meanwhile (the account's builds are on that one by then).
    pub(super) fn keep_build(&mut self, conn: u64, account: Option<u64>, kept: KeptBuild) {
        let here = if self.players.contains_key(&conn) {
            Some(conn)
        } else {
            account.and_then(|a| self.players.iter().find(|(_, p)| p.account == Some(a)).map(|(c, _)| *c))
        };
        if let Some(p) = here.and_then(|c| self.players.get_mut(&c)) {
            Self::put_kept(&mut p.kept, kept);
        } else if let Some(a) = account {
            let mut list = self.take_away(a);
            Self::put_kept(&mut list, kept);
            self.keep_away(a, list);
        }
    }

    /// Adds a finished build to a player's kept list: once per build number, and at most
    /// `KEPT_BUILDS`, the oldest dropped first. Then the oldest go while the list holds more than
    /// `KEPT_CELLS_PER_PLAYER` cells, but never the newest build.
    pub(super) fn put_kept(list: &mut VecDeque<KeptBuild>, kept: KeptBuild) {
        list.retain(|k| k.build != kept.build);
        list.push_back(kept);
        while list.len() > KEPT_BUILDS {
            list.pop_front();
        }
        while list.len() > 1 && list.iter().map(|k| k.changed.len()).sum::<usize>() > KEPT_CELLS_PER_PLAYER {
            list.pop_front();
        }
    }

    /// Takes the builds kept for an account that left (none if it has none).
    pub(super) fn take_away(&mut self, account: u64) -> VecDeque<KeptBuild> {
        self.kept_away_order.retain(|&a| a != account);
        self.kept_away.remove(&account).unwrap_or_default()
    }

    /// Keeps an account's builds after it left. Two connections of one account can leave one after
    /// the other, so the builds are merged with those already kept (as a player's own list is, by
    /// `put_kept`: at most `KEPT_BUILDS`, the oldest dropped), not replaced. The accounts are
    /// bounded (`KEPT_ACCOUNTS`) and so are the cells they hold together (`KEPT_CELLS_AWAY`); the
    /// account that left longest ago goes first. The newest account is never the one dropped.
    pub(super) fn keep_away(&mut self, account: u64, list: VecDeque<KeptBuild>) {
        if list.is_empty() {
            return;
        }
        let mut all = self.take_away(account);
        for k in list {
            Self::put_kept(&mut all, k);
        }
        self.kept_away.insert(account, all);
        self.kept_away_order.push_back(account);
        while self.kept_away_order.len() > 1 && (self.kept_away_order.len() > KEPT_ACCOUNTS || self.kept_away_cells() > KEPT_CELLS_AWAY) {
            let Some(old) = self.kept_away_order.pop_front() else { break };
            self.kept_away.remove(&old);
        }
    }

    /// How many cells the builds kept for accounts that left hold, in all.
    pub(super) fn kept_away_cells(&self) -> usize {
        self.kept_away.values().flatten().map(|k| k.changed.len()).sum()
    }

    /// A build found these cells already holding the block it would put there, so it relies on
    /// them: they come out of every kept build (of every player, and of the accounts that left),
    /// so undoing the earlier build leaves them. A queued undo that has not reached them yet loses
    /// them as well, each counted as left, as a cell changed since is. A build with nothing left
    /// to undo is no longer kept.
    pub(super) fn rely_on(&mut self, cells: &HashSet<[i32; 3]>) {
        for p in self.players.values_mut() {
            Self::forget_cells(&mut p.kept, cells);
        }
        // an account left with no build to undo is forgotten, so it does not hold a place in the order
        self.kept_away.retain(|_, list| {
            Self::forget_cells(list, cells);
            !list.is_empty()
        });
        self.kept_away_order.retain(|a| self.kept_away.contains_key(a));
        for job in self.builds.iter_mut() {
            let Some(u) = job.undo.as_mut() else { continue };
            let mut blocks = VecDeque::with_capacity(job.blocks.len());
            let mut expect = VecDeque::with_capacity(u.expect.len());
            for ((cell, old), want) in job.blocks.drain(..).zip(u.expect.drain(..)) {
                if cells.contains(&cell) {
                    u.left += 1;
                } else {
                    blocks.push_back((cell, old));
                    expect.push_back(want);
                }
            }
            job.blocks = blocks;
            u.expect = expect;
        }
    }

    pub(super) fn forget_cells(list: &mut VecDeque<KeptBuild>, cells: &HashSet<[i32; 3]>) {
        for k in list.iter_mut() {
            k.changed.retain(|(c, _, _)| !cells.contains(c));
        }
        list.retain(|k| !k.changed.is_empty());
    }

    /// A player's `Unbuild`: queues the undo of one of their kept builds (`KeptBuild`), applied
    /// by `build_step` like a build. Refused as `TooFast` over their edit rate, as `Unavailable`
    /// while one of their builds or undos is still running, and as `Changed` when no such build
    /// is kept for them. The kept build is used up by its undo. A cell now in a plot the player
    /// has no part in is left as it is, as a build there would have been refused.
    pub(super) fn start_unbuild(&mut self, conn: u64, id: u32, build: u32) {
        let now = self.started.elapsed().as_secs_f64();
        // an editor the owner has since removed (as far as the cache already knows; the directory
        // is not asked, so a plain revert never waits on it) may not undo their build either
        let revoked = self.players.get(&conn).and_then(|p| p.account).and_then(|a| self.role_of(a)) == Some(Role::Builder);
        let Some(p) = self.players.get_mut(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        if !p.edits.take(now) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        if self.builds.iter().any(|j| j.conn == conn) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let Some(i) = p.kept.iter().position(|k| k.build == build) else {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Changed);
        };
        // a builder may take back what they placed by hand, as they could break it block by block
        if revoked && !p.kept[i].hand {
            return self.refuse_entity(conn, &tx, id, EntityWhy::NotYours);
        }
        let Some(kept) = p.kept.remove(i) else { return };
        let (player, name, fill) = (p.id, p.name.clone(), kept.fill);
        let mut blocks = VecDeque::with_capacity(kept.changed.len());
        let mut expect = VecDeque::with_capacity(kept.changed.len());
        let mut left = 0;
        for (cell, old, new) in kept.changed {
            if self.plots.iter().any(|pl| pl.holds(cell) && !account.is_some_and(|a| pl.builders.contains(&a))) {
                left += 1;
                continue;
            }
            blocks.push_back((cell, old));
            expect.push_back(new);
        }
        self.builds.push_back(BuildJob {
            conn,
            id,
            // an undo of a fill is answered as one (`FillDone`); an undo of a build has no node
            node: if fill { None } else { Some(EntityId(0)) },
            player,
            name,
            account,
            blocks,
            last_seq: self.seq,
            undo: Some(Undo { expect, restored: 0, left }),
            changed: Vec::new(),
            left: 0,
            hand: false,
        });
    }

    /// A box fill (`ToServer::Fill`, protocol 14), judged by `vox_core::edit::check_fill` and queued
    /// as a build with no node, so `build_step` applies it like a build and answers `FillDone`. The
    /// rules are docs/design/editor-camera-and-volumes.md, section 3. A fill of at most one batch is
    /// applied at once, so a click is not held behind other players' big jobs. A refusal goes to
    /// its sender alone.
    pub(super) fn start_fill(&mut self, conn: u64, id: u32, min: [i32; 3], max: [i32; 3], block: u16, mode: edit::FillMode) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get(&conn) else { return };
        let (player, name, account, tx) = (p.id, p.name.clone(), p.account, p.tx.clone());
        // a world that refuses building says so before anyone is asked for rights (see `building_allowed`)
        if !building_allowed(&self.applied) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        // a block no base or required pack defines (a hole, or a removed pack's) may not be placed
        let named = match mode {
            edit::FillMode::Replace { from } => [block, from],
            _ => [block, 0],
        };
        if named.iter().any(|b| !self.block_defined(*b)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Invalid);
        }
        // who is judged, and as what; a held fill waits for the directory (see `rights_or_hold`)
        let held = HeldFill::Fill(id, min, max, block, mode);
        let Some((role, judged)) = self.rights_or_hold(conn, id, held) else { return };
        let plots: Vec<PlotArea> = self.plots.iter().map(Plot::area).collect();
        // ids run to the highest reserved one; holes and removed packs' ids were refused above
        let palette_len = self.packs.as_ref().map_or(self.cfg.palette.len(), |p| p.merged.names.len());
        let feet = self.players.get(&conn).and_then(|p| p.at);
        let check = edit::FillCheck { role, account: judged, bounds: self.cfg.bounds, plots: &plots, palette_len, feet };
        let (min, max, count) = match edit::check_fill(&check, min, max, block, mode) {
            Ok(ok) => ok,
            Err(why) => return self.refuse_entity(conn, &tx, id, why),
        };
        // a builder outside their own plots is filling by hand (`edit::hand_fill`, a dragged row or
        // plane in play): judged as their one-block edits are, so flowing water stays the editors'
        // and cells a prop stands in are left out, as an edit there is refused
        let by_hand = role == Role::Builder && !judged.is_some_and(|a| edit::owns_box(&plots, a, min, max));
        if by_hand && !self.rules.hand_water(block) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Invalid);
        }
        if !self.box_in_view(conn, min, max) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFar);
        }
        // one job at a time, as `start_unbuild` allows: checked before the rate, so a refusal here
        // costs no tokens. Per account when signed in, so one account's many connections still
        // queue one fill (each connection has its own buckets)
        if self.builds.iter().any(|j| j.conn == conn || (account.is_some() && j.account == account)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let Some(p) = self.players.get_mut(&conn) else { return };
        if !p.edits.take(now) || !p.fill_cells.take_n(now, count as f32) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        // the cells the mode touches, each with the block it gets (Hollow clears its inside). A
        // Replace keeps only the cells holding `from`. Cells in a plot the account does not build
        // in are left out and counted, for an editor (a builder's were all checked above).
        // reserved up front: a full box is 262,144 cells, and growing by doubling would copy it
        let mut blocks: VecDeque<([i32; 3], u16)> = VecDeque::with_capacity(count as usize);
        let mut left = 0u32;
        for (cell, shell) in edit::fill_cells(min, max, mode) {
            if let edit::FillMode::Replace { from } = mode
                && self.world.get(cell) != from
            {
                continue;
            }
            if self.plots.iter().any(|pl| pl.holds(cell) && !judged.is_some_and(|a| pl.builders.contains(&a))) {
                left += 1;
                continue;
            }
            let put = if shell { block } else { 0 };
            if by_hand && self.block_clear(cell, put).is_err() {
                left += 1;
                continue;
            }
            blocks.push_back((cell, put));
        }
        if blocks.is_empty() {
            if !Self::send_to(&tx, &ToClient::FillDone { id, seq: self.seq, changed: 0, left }) {
                self.leave(conn);
            }
            return;
        }
        let small = blocks.len() <= FILL_AT_ONCE;
        let job = BuildJob { conn, id, node: None, player, name, account, blocks, last_seq: self.seq, undo: None, changed: Vec::new(), left, hand: by_hand };
        if small {
            self.builds.push_front(job);
            self.build_step();
        } else {
            self.builds.push_back(job);
        }
    }

    /// A copy (`ToServer::Copy`, protocol 18, docs/design/copy-paste.md, section 3): the box's blocks are
    /// read on the world thread into the sender's clipboard, which replaces the old one, and the sender
    /// is answered with `CopyDone`. Judged by `vox_core::edit::check_copy`. It writes nothing, so it
    /// needs no building right; it is paid for from the fill bucket as a fill is, so repeated full-box
    /// copies cannot starve the tick. It starts no job, but it waits while the account's job runs. A
    /// refusal goes to its sender alone.
    pub(super) fn start_copy(&mut self, conn: u64, id: u32, a: [i32; 3], b: [i32; 3]) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get(&conn) else { return };
        let (account, tx) = (p.account, p.tx.clone());
        // who is judged, and as what; a held copy waits for the directory (see `rights_or_hold`)
        let Some((role, judged)) = self.rights_or_hold(conn, id, HeldFill::Copy { id, min: a, max: b }) else { return };
        let plots: Vec<PlotArea> = self.plots.iter().map(Plot::area).collect();
        let palette_len = self.packs.as_ref().map_or(self.cfg.palette.len(), |p| p.merged.names.len());
        let check = edit::FillCheck { role, account: judged, bounds: self.cfg.bounds, plots: &plots, palette_len, feet: None };
        let (min, max, volume) = match edit::check_copy(&check, a, b) {
            Ok(ok) => ok,
            Err(why) => return self.refuse_entity(conn, &tx, id, why),
        };
        if !self.box_in_view(conn, min, max) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFar);
        }
        // one job at a time per account, as `start_fill` allows
        if self.builds.iter().any(|j| j.conn == conn || (account.is_some() && j.account == account)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let Some(p) = self.players.get_mut(&conn) else { return };
        if !p.edits.take(now) || !p.fill_cells.take_n(now, volume as f32) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        // a side is 1 to 64 (`fill_box`), so it fits a u8. The cells are read in `clip_index` order:
        // x outer, then z, then y, as the loops below walk them.
        let size: [u8; 3] = std::array::from_fn(|i| (i64::from(max[i]) - i64::from(min[i]) + 1) as u8);
        let mut cells: Vec<u16> = Vec::with_capacity(volume as usize);
        let mut solid = 0u32;
        for x in min[0]..=max[0] {
            for z in min[2]..=max[2] {
                for y in min[1]..=max[1] {
                    debug_assert_eq!(
                        edit::clip_index(size, [(x - min[0]) as u8, (y - min[1]) as u8, (z - min[2]) as u8]),
                        cells.len()
                    );
                    let block = self.world.get([x, y, z]);
                    solid += u32::from(block != 0);
                    cells.push(block);
                }
            }
        }
        if let Some(p) = self.players.get_mut(&conn) {
            p.clipboard = Some(Clipboard { size, cells });
        }
        if !Self::send_to(&tx, &ToClient::CopyDone { id, size, solid }) {
            self.leave(conn);
        }
    }

    /// A stamp (`ToServer::Stamp`, docs/design/build-prefabs-and-drag.md, section 2): the stock
    /// blueprint `name` expanded with the sender's blocks for its slots into a clipboard, pasted at
    /// `at` as a paste by hand is (`start_paste`): one job, one `FillDone`, one undo step. The
    /// client names the blueprint and its slots' blocks, never the cells. A slot's block must be a
    /// placeable one: defined and not air. `copies` side by side, for a blueprint that stretches.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn start_stamp(&mut self, conn: u64, id: u32, name: &str, at: [i32; 3], turn: u8, mirror: bool, slots: &[u16], copies: u8) {
        let Some(tx) = self.players.get(&conn).map(|p| p.tx.clone()) else { return };
        let cells = vox_core::blueprint::find(name)
            .filter(|_| slots.iter().all(|b| *b != 0 && self.block_defined(*b)))
            .and_then(|b| b.cells_repeated(slots, copies));
        let Some((size, cells)) = cells else {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Invalid);
        };
        self.start_paste(conn, id, at, turn, mirror, false, Some(Clipboard { size, cells }), true);
    }

    /// A paste (`ToServer::Paste`, protocol 18, docs/design/copy-paste.md, sections 3 to 5): the clipboard
    /// is written at `at`, turned and mirrored, as one job, and answered with `FillDone` as a fill is. `clip`
    /// is the clipboard a held paste carried (`HeldFill::Paste`); None reads the sender's own now. Judged by
    /// `check_paste` and `rights_or_hold`, as a fill is; paid from the fill bucket, the solid cells when
    /// `air` is false (clipboard air writes nothing) and the whole box when it is true.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn start_paste(&mut self, conn: u64, id: u32, at: [i32; 3], turn: u8, mirror: bool, air: bool, clip: Option<Clipboard>, hand: bool) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(p) = self.players.get(&conn) else { return };
        let (player, name, account, tx) = (p.id, p.name.clone(), p.account, p.tx.clone());
        // a world that refuses building says so before anyone is asked for rights (see `building_allowed`)
        if !building_allowed(&self.applied) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let Some(clip) = clip.or_else(|| p.clipboard.clone()) else {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Changed);
        };
        // who is judged, and as what; a held paste waits for the directory (see `rights_or_hold`)
        let held = HeldFill::Paste { id, at, turn, mirror, air, clip: clip.clone(), hand };
        let Some((role, judged)) = self.rights_or_hold(conn, id, held) else { return };
        // a pack may have changed since the copy: every block the clipboard holds must still be defined
        let ids: BTreeSet<u16> = clip.cells.iter().copied().collect();
        if ids.iter().any(|b| !self.block_defined(*b)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Invalid);
        }
        let plots: Vec<PlotArea> = self.plots.iter().map(Plot::area).collect();
        let palette_len = self.packs.as_ref().map_or(self.cfg.palette.len(), |p| p.merged.names.len());
        // a stamp (`hand`) is judged by the hand rule from where the player stands; a paste is not
        let feet = if hand { self.players.get(&conn).and_then(|p| p.at) } else { None };
        let check = edit::FillCheck { role, account: judged, bounds: self.cfg.bounds, plots: &plots, palette_len, feet };
        let (min, max, count) = match edit::check_paste(&check, at, clip.size, turn) {
            Ok(ok) => ok,
            Err(why) => return self.refuse_entity(conn, &tx, id, why),
        };
        let by_hand = hand && role == Role::Builder && !judged.is_some_and(|a| edit::owns_box(&plots, a, min, max));
        if by_hand && ids.iter().any(|b| !self.rules.hand_water(*b)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Invalid);
        }
        if !self.box_in_view(conn, min, max) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFar);
        }
        // one job at a time per account, as `start_fill` allows
        if self.builds.iter().any(|j| j.conn == conn || (account.is_some() && j.account == account)) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
        }
        let solid = clip.cells.iter().filter(|&&b| b != 0).count();
        let cost = if air { count as usize } else { solid };
        let Some(p) = self.players.get_mut(&conn) else { return };
        if !p.edits.take(now) || !p.fill_cells.take_n(now, cost as f32) {
            return self.refuse_entity(conn, &tx, id, EntityWhy::TooFast);
        }
        let (table, unturned) = self.turned_ids(&ids, turn, mirror);
        if unturned > 0 {
            tracing::info!("{}: a paste by {name} kept the id of {unturned} block(s) it could not turn", self.cfg.name);
        }
        // cells are walked in `clip_index` order (x, then z, then y), so each is read at its own index.
        // A cell in a plot the judged account does not build in is left out and counted, as `start_fill` does.
        let size = clip.size;
        let mut blocks: VecDeque<([i32; 3], u16)> = VecDeque::with_capacity(clip.cells.len());
        let mut left = 0u32;
        for x in 0..size[0] {
            for z in 0..size[2] {
                for y in 0..size[1] {
                    let local = [x, y, z];
                    let block = clip.cells[edit::clip_index(size, local)];
                    if block == 0 && !air {
                        continue;
                    }
                    let [dx, dy, dz] = edit::turn_cell(size, local, turn, mirror);
                    let cell = [at[0] + i32::from(dx), at[1] + i32::from(dy), at[2] + i32::from(dz)];
                    let put = table.get(&block).copied().unwrap_or(block);
                    let claimed = self.plots.iter().any(|pl| pl.holds(cell) && !judged.is_some_and(|a| pl.builders.contains(&a)));
                    if claimed || (by_hand && self.block_clear(cell, put).is_err()) {
                        left += 1;
                        continue;
                    }
                    blocks.push_back((cell, put));
                }
            }
        }
        if blocks.is_empty() {
            if !Self::send_to(&tx, &ToClient::FillDone { id, seq: self.seq, changed: 0, left }) {
                self.leave(conn);
            }
            return;
        }
        let small = blocks.len() <= FILL_AT_ONCE;
        let job = BuildJob { conn, id, node: None, player, name, account, blocks, last_seq: self.seq, undo: None, changed: Vec::new(), left, hand: by_hand };
        if small {
            self.builds.push_front(job);
            self.build_step();
        } else {
            self.builds.push_back(job);
        }
    }

    /// The id each block of a paste takes when it is turned and mirrored (docs/design/copy-paste.md,
    /// section 4): its variant's key turned by `turn_variant`, named again and looked up in this world's
    /// palette. A block that is not a variant keeps its id without a count. A variant whose turned form
    /// has no id here (a pack's names, or a turn the family has no key for) keeps its id and is counted,
    /// so the server's log says how many did not turn. The names are the merged palette's when packs are
    /// on, as `new` picks them, so the lookup agrees with `block_of`.
    pub(super) fn turned_ids(&self, ids: &BTreeSet<u16>, turn: u8, mirror: bool) -> (HashMap<u16, u16>, u32) {
        let mut table: HashMap<u16, u16> = ids.iter().map(|&b| (b, b)).collect();
        // nothing turns with no turn and no mirror, so nothing is looked up
        if turn.is_multiple_of(4) && !mirror {
            return (table, 0);
        }
        let names: &[String] = self.packs.as_ref().map_or(&self.cfg.palette, |p| &p.merged.names);
        let mut unturned = 0u32;
        for &id in ids {
            // id 0 is air and has no name; an id past the names is not a block of this world
            let Some(name) = usize::from(id).checked_sub(1).and_then(|i| names.get(i)) else { continue };
            let Some(v) = vox_core::shape::variant_of_any(name, names) else { continue };
            let Some(key) = vox_core::shape::turn_variant(v.family, &v.key, turn, mirror) else {
                unturned += 1;
                continue;
            };
            match self.block_of(&vox_core::shape::variant_name(v.base, v.family, &key)) {
                Some(to) => {
                    table.insert(id, to);
                }
                None => unturned += 1,
            }
        }
        (table, unturned)
    }

    /// Who a box edit is judged as, or whether it is held. `Some((role, judged))` when the rights are
    /// known now: a guest is an editor only on a local `--editors-all` world (judged as its local
    /// account, see `guest_account`). A signed-in account whose rights are not known (the kept answer
    /// lasts EDITOR_CACHE) is asked of the directory, and `held` waits for the answer, which
    /// `editor_answer` judges. One held edit at a time, checked before asking, so a flood of edits
    /// cannot become a flood of directory calls. `None` when the edit was refused or is held; the
    /// refusal is already sent to its sender.
    pub(super) fn rights_or_hold(&mut self, conn: u64, id: u32, held: HeldFill) -> Option<(Role, Option<u64>)> {
        let p = self.players.get(&conn)?;
        let (account, tx) = (p.account, p.tx.clone());
        let a = match account {
            None if self.cfg.editors_all => return Some((Role::Editor, Some(guest_account(conn)))),
            None => {
                self.refuse_entity(conn, &tx, id, EntityWhy::NotYours);
                return None;
            }
            Some(a) => a,
        };
        if let Some(role) = self.role_of(a) {
            return Some((role, Some(a)));
        }
        let free = self.players.get(&conn).is_some_and(|p| p.pending_fill.is_none());
        if !free {
            self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
            return None;
        }
        let asked = self.editors.as_ref().is_some_and(|asks| asks.try_send(Asking { conn, account: a }).is_ok());
        if !asked {
            self.refuse_entity(conn, &tx, id, EntityWhy::Unavailable);
            return None;
        }
        if let Some(p) = self.players.get_mut(&conn) {
            p.pending_fill = Some(held);
        }
        None
    }

    /// Whether a box is in view of a player: a chunk of the box that their interest holds. A box of
    /// at most 64 cells a side covers at most 3 chunks an axis, so every chunk it covers is checked
    /// (27 at most). With no view, the box's nearest cell must be in reach, as an edit's is.
    pub(super) fn box_in_view(&self, conn: u64, min: [i32; 3], max: [i32; 3]) -> bool {
        let Some(p) = self.players.get(&conn) else { return false };
        let at = p.at;
        let (lo, hi) = (ChunkKey::of(min).0, ChunkKey::of(max).0);
        let mut probes = Vec::new();
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    probes.push(ChunkKey([x, y, z]));
                }
            }
        }
        match p.interest.as_ref() {
            Some(i) => probes.iter().any(|k| i.in_view(*k)),
            None => {
                let nearest = at.map(|a| [0, 1, 2].map(|i| (a[i].floor() as i32).clamp(min[i], max[i])));
                nearest.is_some_and(|c| within_reach(at, c, self.cfg.scale()))
            }
        }
    }

    /// Whether a player may place block `block`: air, or an id the base or a required pack
    /// defines. A world without packs leaves that to `World::check`, as it always did.
    pub(super) fn block_defined(&self, block: u16) -> bool {
        block == 0 || self.packs.as_ref().is_none_or(|p| p.merged.is_defined(block))
    }

    /// The blocks a node's recipe builds, as (cell, block id), or why they can't be built: the
    /// node must be there, the world must have a palette vox-art takes, the recipe must expand
    /// (`Invalid`, or `TooBig` over the cap), and every cell must be inside the world and outside
    /// other people's plots.
    pub(super) fn expand_node(&self, node: EntityId, account: Option<u64>) -> Result<Vec<([i32; 3], u16)>, EntityWhy> {
        if let Some((_, Component::BiomePaint(b))) = self.entities.map.get(&node) {
            return self.expand_regrow(b, account);
        }
        let Some((_, Component::Node(n))) = self.entities.map.get(&node) else { return Err(EntityWhy::Changed) };
        let Some((palette, ids)) = &self.build_palette else { return Err(EntityWhy::Unavailable) };
        let graph = vox_graph::entity::from_entity(node.0, n).map_err(|_| EntityWhy::Invalid)?;
        let cells = vox_graph::expand(&graph, palette).map_err(|error| match error {
            vox_graph::ExpandError::TooBig { .. } => EntityWhy::TooBig,
            vox_graph::ExpandError::Invalid(_) => EntityWhy::Invalid,
        })?;
        let mut blocks = Vec::with_capacity(cells.len());
        for (at, name) in cells {
            let block = *ids.get(&name).ok_or(EntityWhy::Invalid)?;
            if !self.block_defined(block) {
                return Err(EntityWhy::Invalid);
            }
            if !self.cfg.bounds.contains(at) {
                return Err(EntityWhy::Outside);
            }
            if self.plots.iter().any(|pl| pl.holds(at) && !account.is_some_and(|a| pl.builders.contains(&a))) {
                return Err(EntityWhy::NotYours);
            }
            blocks.push((at, block));
        }
        Ok(blocks)
    }

    /// A painted biome's regrow, as a build's blocks (`terrain::regrow`): its natural ground's
    /// top blocks made the biome's own, an atlas tile picking them as its generation would.
    /// Refused as `Invalid` for a biome the table doesn't know, `TooBig` over
    /// `MAX_REGROW_COLUMNS`, `Unavailable` when the palette has none of its top blocks; columns in
    /// other people's plots are left as they are, as a plot's builders own its ground.
    pub(super) fn expand_regrow(&self, b: &vox_core::entity::BiomePaint, account: Option<u64>) -> Result<Vec<([i32; 3], u16)>, EntityWhy> {
        let biome = vox_core::biome::table().id(&b.biome).ok_or(EntityWhy::Invalid)?;
        let (seed, offset) = match &self.cfg.tile {
            Some(t) => (t.seed, [t.at[0].saturating_mul(vox_core::terrain::TILE), t.at[1].saturating_mul(vox_core::terrain::TILE)]),
            None => (0, [0, 0]),
        };
        let cells = vox_core::terrain::regrow(&self.world, b, biome, &self.cfg.palette, seed, offset).map_err(|why| match why {
            vox_core::terrain::RegrowWhy::TooBig => EntityWhy::TooBig,
            vox_core::terrain::RegrowWhy::NoBlocks => EntityWhy::Unavailable,
        })?;
        Ok(cells.into_iter().filter(|&(at, _)| !self.plots.iter().any(|pl| pl.holds(at) && !account.is_some_and(|a| pl.builders.contains(&a)))).collect())
    }

    /// Applies the next batch of the queued build at the front, once a tick: up to
    /// `BUILD_PER_TICK` blocks, each an ordinary edit made by the builder (a new edit number, a log
    /// row, a change to the chunk for the next save). Other players' edits made meanwhile are in the
    /// same order. A chunk this batch changes by more than `BULK_CHUNK` blocks is sent whole; the
    /// rest go out as `Applied`. When the last block is in, the builder is answered with
    /// `EntityDone` (a node's build or its undo), or `FillDone` (a box fill or its undo), if they
    /// are still here. A job with blocks left goes to the back of the queue, so jobs take turns:
    /// a big fill does not hold up a small one or another player's build. A batch is at most
    /// `BUILD_PER_TICK` cells looked at, changed or not.
    ///
    /// A build keeps going when its builder leaves; when the world closes
    /// mid-build, the blocks already applied are saved like any edit and the rest are lost, so
    /// the build is left part done.
    pub(crate) fn build_step(&mut self) {
        let Some(mut job) = self.builds.pop_front() else { return };
        let mut made: Vec<(u64, [i32; 3], u16)> = Vec::new();
        let mut per_chunk: HashMap<ChunkKey, usize> = HashMap::new();
        // cells that held a block and now hold another: props may have lost what they stood on
        let mut changed_cells: Vec<[i32; 3]> = Vec::new();
        // cells this build found already holding the block it would put there (see `rely_on`)
        let mut relied: HashSet<[i32; 3]> = HashSet::new();
        // cells looked at this tick, changed or skipped: a fill that changes nothing (clearing an
        // empty box) must not run all its cells in one tick either
        let mut examined = 0usize;
        while made.len() < BUILD_PER_TICK && examined < BUILD_PER_TICK {
            let Some((cell, block)) = job.blocks.pop_front() else { break };
            examined += 1;
            // an undo puts the old block back only where the cell still holds what the build put
            if let Some(u) = job.undo.as_mut()
                && u.expect.pop_front() != Some(self.world.get(cell))
            {
                u.left += 1;
                continue;
            }
            // nor does a build or its undo put a solid block where a prop has come to stand, as an
            // ordinary edit may not (Why::Blocked)
            if block != 0
                && self.props.covers_cell(cell, |id| match self.entities.map.get(&id) {
                    Some((_, Component::Prop(q))) => Some(q),
                    _ => None,
                })
            {
                match job.undo.as_mut() {
                    Some(u) => u.left += 1,
                    None => job.left += 1,
                }
                continue;
            }
            // a block already there is no change, as an ordinary edit refuses it
            let old = match self.world.edit(cell, block) {
                Ok(old) => old,
                Err(why) => {
                    if why == Why::NoChange && job.undo.is_none() {
                        relied.insert(cell);
                    }
                    continue;
                }
            };
            self.flora.invalidate_column(cell[0], cell[2]);
            match job.undo.as_mut() {
                Some(u) => u.restored += 1,
                None => job.changed.push((cell, old, block)),
            }
            if old != 0 {
                changed_cells.push(cell);
            }
            self.seq += 1;
            self.log.push((self.seq, now_unix(), job.name.clone(), job.account, cell, old, block));
            self.reactions.wake(cell);
            self.water_wake(cell);
            let key = ChunkKey::of(cell);
            self.mark_dirty(key);
            let now_secs = self.started.elapsed().as_secs_f64();
            self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
            self.snap_changed.insert(vox_format::zone_of(key));
            *per_chunk.entry(key).or_default() += 1;
            made.push((self.seq, cell, block));
        }
        // a fill or a build queues the chunks this batch changed, once each, never its cells (light.md 2.9)
        for k in per_chunk.keys().copied() {
            self.light_queue_chunk(k);
        }
        if !relied.is_empty() {
            self.rely_on(&relied);
        }
        if let Some(&(seq, _, _)) = made.last() {
            job.last_seq = seq;
        }
        let bulk: HashSet<ChunkKey> = per_chunk.iter().filter(|(_, n)| **n > BULK_CHUNK).map(|(k, _)| *k).collect();
        let applied: Vec<Applied> = made
            .iter()
            .filter(|(_, cell, _)| !bulk.contains(&ChunkKey::of(*cell)))
            // Id 0 is never a client's edit number (the client's `fresh_id` never returns 0), so a builder's
            // predicted edits, which the client drops by matching id, are not dropped by a build.
            .map(|&(seq, cell, block)| Applied { seq, player: job.player, id: 0, cell, block })
            .collect();
        if !applied.is_empty() {
            self.broadcast_edits(applied);
        }
        let mut whole: Vec<ChunkKey> = bulk.into_iter().collect();
        whole.sort();
        for key in whole {
            self.broadcast_chunk(key);
        }
        // after the blocks, so everyone sees the support go and then the prop
        if !changed_cells.is_empty() {
            self.drop_unsupported(&job.name, job.account, changed_cells);
        }
        if job.blocks.is_empty() {
            // counts are taken before `changed` may move into the kept build below
            let sat = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            let (changed, left) = match &job.undo {
                Some(u) => (sat(u.restored), sat(u.left)),
                None => (sat(job.changed.len()), job.left),
            };
            let fill = job.node.is_none();
            // a build that changed nothing has nothing to undo, and would take a kept slot
            if job.undo.is_none() && !job.changed.is_empty() {
                let kept = KeptBuild { build: job.id, changed: std::mem::take(&mut job.changed), fill, hand: job.hand };
                self.keep_build(job.conn, job.account, kept);
            }
            if let Some(tx) = self.players.get(&job.conn).map(|p| p.tx.clone()) {
                let sent = match job.node {
                    Some(entity) => {
                        let done = ToClient::EntityDone { id: job.id, entity, seq: job.last_seq };
                        let mut sent = Self::send_to(&tx, &done);
                        if let Some(u) = &job.undo {
                            let text = format!("Undid the build: {} blocks back; {} changed since were left", u.restored, u.left);
                            sent = sent && Self::send_to(&tx, &ToClient::Notice { text });
                        }
                        sent
                    }
                    None => {
                        let done = ToClient::FillDone { id: job.id, seq: job.last_seq, changed, left };
                        Self::send_to(&tx, &done)
                    }
                };
                if !sent {
                    self.leave(job.conn);
                }
            }
        } else {
            // to the back, not the front: each job takes one batch per turn, so a big fill does not
            // hold up the others (a one-block fill waits at most one batch per other running job)
            self.builds.push_back(job);
        }
    }
}
