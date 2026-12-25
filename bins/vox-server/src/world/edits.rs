//! Block edits: judging a player's edit against the rules, applying it, using blocks, and sending edits out (moved verbatim from world.rs, G2).

use super::*;

impl WorldState {
    /// Edits to everyone who sees them: everything to those who don't stream by view, and to
    /// those who do, the edits in chunks within their view (not in one still queued, which will
    /// carry them).
    /// The palette name of the block at `c`: `None` for air, or for an id the palette does not have.
    pub(super) fn block_name(&self, c: [i32; 3]) -> Option<&str> {
        let b = self.world.get(c);
        if b == 0 {
            return None;
        }
        self.cfg.palette.get(usize::from(b) - 1).map(String::as_str)
    }

    /// A `UseBlock` (protocol 17). Reach comes first, as an edit's (`Why::TooFar`). A block that is not
    /// usable (`works.rs`) does nothing and says nothing. A lever needs the build rights an edit
    /// needs; doors, gates and trapdoors do not (the lead's decision, P7.2). A door panel opens or
    /// shuts its whole grid of panels, each set to the used panel's new state. The changes are
    /// applied here as edits under `CIRCUIT_PLAYER` and returned for the broadcast.
    pub(super) fn use_block(&mut self, account: Option<u64>, at: Option<[f32; 3]>, cell: [i32; 3]) -> Result<Vec<Applied>, Why> {
        if !self.cfg.bounds.contains(cell) {
            return Err(Why::Outside);
        }
        if !within_reach(at, cell, self.cfg.scale()) {
            return Err(Why::TooFar);
        }
        // A plate is never toggled by hand (the tick presses it). A button is pressed by a `Use`
        // only while circuits run, since only the circuit tick lets it up again; and a pressed one
        // is left to come up, so a second `Use` does not cancel another player's press.
        let block = self.world.get(cell);
        let button = self.presses.button(block);
        if self.presses.plate(block).is_some() || button.is_some_and(|(pressed, _)| pressed || !self.cfg.circuits) {
            return Ok(Vec::new());
        }
        let Some(name) = self.block_name(cell).map(str::to_string) else {
            return Ok(Vec::new());
        };
        let Some(target) = self.cfg.works.toggle_of(&name) else {
            return Ok(Vec::new());
        };
        if !self.cfg.works.usable_without_rights(&name) {
            let claimed = self.plots.iter().any(|pl| pl.holds(cell) && !account.is_some_and(|a| pl.builders.contains(&a)));
            if claimed {
                return Err(Why::Claimed);
            }
        }
        // a palette name's id: 1-based, 0 is air
        let id_of = |n: &str| self.cfg.palette.iter().position(|p| p == n).and_then(|i| u16::try_from(i + 1).ok());
        let changes: Vec<([i32; 3], u16)> = match works::panel_open(&target) {
            Some(open) => works::door_grid(cell, |c| self.block_name(c))
                .into_iter()
                .filter_map(|c| {
                    let to = works::set_open(self.block_name(c)?, open)?;
                    let id = id_of(&to)?;
                    (id != self.world.get(c)).then_some((c, id))
                })
                .collect(),
            None => id_of(&target).map(|id| vec![(cell, id)]).unwrap_or_default(),
        };
        let mut applied = Vec::new();
        for (c, block) in changes {
            let Ok(old) = self.world.edit(c, block) else {
                continue;
            };
            self.flora.invalidate_column(c[0], c[2]);
            self.seq += 1;
            self.log.push((self.seq, now_unix(), "circuit".into(), None, c, old, block));
            self.reactions.wake(c);
            self.water_wake(c);
            self.dirty.insert(ChunkKey::of(c));
            self.light_queue_edit(c);
            let now_secs = self.started.elapsed().as_secs_f64();
            self.far.edit(c, |k| self.world.get(k), &self.cfg.far_classes, now_secs);
            self.snap_changed.insert(vox_format::zone_of(ChunkKey::of(c)));
            applied.push(Applied { seq: self.seq, player: wire::CIRCUIT_PLAYER, id: 0, cell: c, block });
            // a pressed button goes up again by itself (`circuit_one` releases it when this is due)
            if self.presses.button_up(block).is_some() {
                self.button_timers.insert(c, self.sim_tick + works::BUTTON_TICKS);
            }
        }
        Ok(applied)
    }

    pub(super) fn broadcast_edits(&mut self, applied: Vec<Applied>) {
        let everyone = self.players.values().all(|p| p.interest.is_none()) && self.watcher_interest.is_empty();
        if everyone {
            return self.broadcast(&ToClient::Edits(applied), None);
        }
        let mut gone = Vec::new();
        let for_view = |i: &mut Interest, me: u32| -> Vec<Applied> { i.edits_for(&applied, me) };
        for (conn, p) in self.players.iter_mut() {
            let mine = match p.interest.as_mut() {
                None => applied.clone(),
                Some(i) => for_view(i, p.id),
            };
            if !mine.is_empty() && !Self::send_to(&p.tx, &ToClient::Edits(mine)) {
                gone.push(*conn);
            }
        }
        for (conn, tx) in &self.watchers {
            let mine = match self.watcher_interest.get_mut(conn) {
                None => applied.clone(),
                Some(i) => for_view(i, u32::MAX),
            };
            if !mine.is_empty() && !Self::send_to(tx, &ToClient::Edits(mine)) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// The streamed view of `conn`, if it has sent one (`ToServer::View`). Entity edits are
    /// judged by it: a body that stands still (the editor's camera) reaches what it streams.
    pub(super) fn view_of(&self, conn: u64) -> Option<&Interest> {
        self.players.get(&conn).and_then(|p| p.interest.as_ref())
    }

    /// The rules for an edit, in order: staleness, then `vox_core::edit`'s checks (rights,
    /// destinations, place, caps), then the world's own: the old place is in reach too (so a
    /// far entity cannot be dragged), and at most one Objective and one Settings. Reach is the
    /// player's streamed view when they have one, else 8 m from their eyes.
    pub(crate) fn judge(&self, edit: &Edit, role: Role, account: Option<u64>, at: Option<[f32; 3]>, view: Option<&Interest>) -> Result<(), EntityWhy> {
        let plots: Vec<PlotArea> = self.plots.iter().map(Plot::area).collect();
        let ground = |c: [i32; 3]| self.world.get(c) != 0;
        let spawns = self.entities.map.values().filter(|(_, c)| matches!(c, Component::Spawn(_))).count();
        // in reach: a chunk of the player's view when they stream one (as a fill is checked), else
        // 8 m from their eyes
        let eight_m = edit::reach_from(at, self.cfg.scale());
        let reach = |c: [i32; 3]| match view {
            Some(i) => i.in_view(ChunkKey::of(c)),
            None => eight_m(c),
        };
        match edit {
            Edit::Put { entity, expect, component } => {
                // the values first: the zone and plot helpers below read the component's position
                component.validate()?;
                // the packs are fixed until the world's next open (signed-packs.md section 6): a
                // Settings Put that names other packs is refused, whoever sends it. Refused as the
                // level's own settings are ("that's not yours"): packs are changed in the level file.
                if let Component::Settings(s) = component {
                    let new: serde_json::Value = serde_json::from_str(&s.json).unwrap_or_default();
                    if crate::signed_packs::packs_changed(&self.opened_settings, &new) {
                        return Err(EntityWhy::NotYours);
                    }
                }
                let old = match entity {
                    None => None,
                    Some(id) => Some(self.held(*id, *expect)?),
                };
                let zone = entities::zone_key(component);
                let (known_prop, footprint_free, prop_cells, prop_supported) = self.prop_rules(*entity);
                let props_in_plot = match component {
                    Component::Prop(p) => props_in_plot(&plots, &self.props, &self.entities, prop_cell(p.at)),
                    _ => 0,
                };
                let ctx = Ctx {
                    role,
                    account,
                    at,
                    scale: self.cfg.scale(),
                    bounds: self.cfg.bounds,
                    plots: &plots,
                    props_in_plot,
                    prop_footprint_free: &footprint_free,
                    prop_cells: &prop_cells,
                    known_prop: &known_prop,
                    prop_supported: &prop_supported,
                    zone_entities: self.entities.zone_count(zone),
                    moves_zone: old.is_some_and(|o| entities::zone_key(o) != zone),
                    plot_portals: plot_portals_at(&plots, component, &self.entities),
                    spawns,
                    ground: &ground,
                    reach: &reach,
                };
                edit::check_put(&ctx, old, component)?;
                // the script and the caps come after the place and the rights, so a refusal names the first thing wrong
                if let Component::Trigger(t) = component {
                    self.check_trigger(*entity, old, component, t)?;
                }
                // the placed agents' caps (ai-navigation.md section 8); the agent itself, moved or
                // changed, is not counted against them
                if matches!(component, Component::Agent(_)) {
                    let others = || self.entities.map.iter().filter(|(id, (_, c))| Some(**id) != *entity && matches!(c, Component::Agent(_)));
                    if others().count() >= crate::agents::MAX_PLACED
                        || others().filter(|(_, (_, c))| entities::zone_key(c) == zone).count() >= crate::agents::MAX_PLACED_ZONE
                    {
                        return Err(EntityWhy::TooMany);
                    }
                }
                // a tile's Settings may close its edges (see over_edge), but may name only the
                // ways this tile has; bad JSON is already refused by `validate` above
                if let Component::Settings(s) = component
                    && let Some(tile) = &self.cfg.tile
                    && let Ok(v) = serde_json::from_str::<serde_json::Value>(&s.json)
                    && let Some(field) = v.get("atlas").and_then(|a| a.get("edges"))
                {
                    // anything but a list would read as "says nothing" in over_edge, so every
                    // edge would quietly open: refuse it instead
                    let Some(edges) = field.as_array() else { return Err(EntityWhy::Invalid) };
                    let allowed: Vec<&str> = tile.edges();
                    let mut seen: Vec<&str> = Vec::new();
                    for e in edges {
                        match e.as_str() {
                            Some(n) if allowed.contains(&n) && !seen.contains(&n) => seen.push(n),
                            _ => return Err(EntityWhy::Invalid),
                        }
                    }
                }
                if let Some(from) = old.and_then(entities::position)
                    && !reach(cell_of(from))
                {
                    return Err(EntityWhy::TooFar);
                }
                if is_objective_or_settings(component) {
                    let kind = std::mem::discriminant(component);
                    if self.entities.map.iter().any(|(&other, (_, c))| Some(other) != *entity && std::mem::discriminant(c) == kind) {
                        return Err(EntityWhy::TooMany);
                    }
                }
                Ok(())
            }
            Edit::Build { node } => {
                // a build (a node, a painted biome's regrow) changes blocks: never where building
                // is off (Limbo)
                if !building_allowed(&self.applied) {
                    return Err(EntityWhy::Unavailable);
                }
                // advanced rights only, as every advanced edit; the node must be in reach (as a
                // Put of it would be), and a world starts one build per BUILD_EVERY
                if role != Role::Editor {
                    return Err(EntityWhy::NotYours);
                }
                match self.entities.map.get(node) {
                    None => return Err(EntityWhy::Changed),
                    Some((_, Component::Node(n))) if reach(n.at) => {}
                    Some((_, Component::Node(_))) => return Err(EntityWhy::TooFar),
                    // building a painted biome regrows the natural ground under it
                    // (`terrain::regrow`); its middle is measured at the editor's height, as
                    // placing it was (`edit::paint_cell`)
                    Some((_, Component::BiomePaint(b))) => {
                        let m = b.middle();
                        let y = at.map_or(0, |a| a[1].floor() as i32);
                        if !reach([m[0].floor() as i32, y, m[1].floor() as i32]) {
                            return Err(EntityWhy::TooFar);
                        }
                    }
                    Some(_) => return Err(EntityWhy::Invalid),
                }
                if self.last_build.is_some_and(|t| t.elapsed() < BUILD_EVERY) {
                    return Err(EntityWhy::TooFast);
                }
                Ok(())
            }
            // a script is the world's own code, so only an editor keeps one (scripting.md, How a
            // script gets there). Checked here, so a source that does not check is never compiled.
            Edit::Script { source } => {
                if role != Role::Editor {
                    return Err(EntityWhy::NotYours);
                }
                vox_format::script::check(source.as_bytes()).map_err(|_| EntityWhy::Invalid)?;
                let name = vox_format::script::hash(source.as_bytes()).0;
                if self.scripts.script(&name).is_none() && self.scripts.held().len() >= entities::MAX_SCRIPTS {
                    return Err(EntityWhy::TooMany);
                }
                Ok(())
            }
            Edit::Remove { entity, expect } => {
                let old = self.held(*entity, *expect)?;
                let (known_prop, footprint_free, prop_cells, prop_supported) = self.prop_rules(Some(*entity));
                let ctx = Ctx {
                    role,
                    account,
                    at,
                    scale: self.cfg.scale(),
                    bounds: self.cfg.bounds,
                    plots: &plots,
                    props_in_plot: 0,
                    prop_footprint_free: &footprint_free,
                    prop_cells: &prop_cells,
                    known_prop: &known_prop,
                    prop_supported: &prop_supported,
                    zone_entities: 0,
                    moves_zone: false,
                    plot_portals: 0,
                    spawns,
                    ground: &ground,
                    reach: &reach,
                };
                edit::check_remove(&ctx, old)
            }
        }
    }

    /// The world's own checks on a block: it is in the palette the required packs define, and the
    /// edit fits the world (bounds, and it is not already that block). Scripts use these too.
    pub(crate) fn block_known(&self, cell: [i32; 3], block: u16) -> Result<(), Why> {
        // a pack's block that no required pack defines is refused as an unknown block
        let defined = block == 0 || self.packs.as_ref().is_none_or(|k| k.merged.is_defined(block));
        let known = if defined { self.world.check(cell, block) } else { Err(Why::NoSuchBlock) };
        known.map(|_| ())
    }

    /// A solid block may not go where a colliding prop stands (breaking one is not refused here: a
    /// prop that loses its support is removed after it, see `drop_unsupported`).
    pub(crate) fn block_clear(&self, cell: [i32; 3], block: u16) -> Result<(), Why> {
        let in_prop = block != 0
            && self.props.covers_cell(cell, |id| match self.entities.map.get(&id) {
                Some((_, Component::Prop(q))) => Some(q),
                _ => None,
            });
        if in_prop { Err(Why::Blocked) } else { Ok(()) }
    }

    /// The block step of an edit, once it is allowed: makes the change, then the flora, the log, the
    /// chunks to save and send, the far field, and the broadcast. The player's own counting stays
    /// with the caller: scripts must not count.
    pub(crate) fn apply_block_edit(&mut self, cell: [i32; 3], block: u16, by: Editor) -> Result<BlockEffects, Why> {
        let old = self.world.edit(cell, block)?;
        self.flora.invalidate_column(cell[0], cell[2]);
        self.seq += 1;
        let a = Applied { seq: self.seq, player: by.player, id: by.request, cell, block };
        self.log.push((self.seq, now_unix(), by.name.clone(), by.account, cell, old, block));
        // the cell and its neighbours may react now (a player's or a script's edit alike)
        self.reactions.wake(cell);
        self.water_wake(cell);
        // `mark_dirty`, inlined: a method would borrow all of self while the player is held
        let k = ChunkKey::of(cell);
        self.dirty.insert(k);
        self.light_queue_edit(cell);
        if self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) && (!margin_dirs(k).is_empty() || self.want_from.values().any(|r| in_want(*r, k))) {
            self.border_dirty.insert(k);
        }
        let now_secs = self.started.elapsed().as_secs_f64();
        self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
        self.snap_changed.insert(vox_format::zone_of(ChunkKey::of(cell)));
        let lit_by = (block != 0 && block == self.rules.fire_block && self.cfg.fire && sim_switches(&self.applied).fire).then_some((cell, by.account));
        let broke = (old != 0).then_some((by.name, by.account, cell));
        self.broadcast_edits(vec![a]);
        Ok(BlockEffects { old, broke, lit_by })
    }
}
