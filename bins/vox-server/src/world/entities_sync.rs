//! Keeping the world's entities, portals and settings in step and sending them (moved verbatim from world.rs, G2).

use super::*;

impl WorldState {
    /// Makes the directory's portals the keyed portal entities: a changed one is replaced, a new
    /// one added, one the directory dropped removed. Each change takes a new edit number and is
    /// logged like an edit; the changes come back for everyone to be told.
    pub(crate) fn reconcile_portals(&mut self, portals: &[serde_json::Value]) -> Vec<EntityChange> {
        let mut wanted: std::collections::BTreeMap<i64, Component> = std::collections::BTreeMap::new();
        let mut routes = HashMap::new();
        for v in portals {
            // a portal without a valid key (or doorway) is left out
            if let Some((key, c, route)) = entities::from_directory(v)
                && !wanted.contains_key(&key)
            {
                wanted.insert(key, c);
                routes.insert(key, route);
            }
        }
        // where each keyed portal leads (for travel and for a destination change), as the list says
        self.portal_routes = routes;
        let (have, stale) = self.entities.keyed_portals(&wanted);
        let at = now_unix();
        let mut changes = Vec::new();
        for id in stale {
            // the edit number is taken only once the change is made, so none is skipped
            let seq = self.seq + 1;
            let left = self.entities.map.get(&id).map(|(_, old)| entities::zone_key(old));
            if let Some(old) = self.entities.remove(seq, at, "directory".into(), None, id) {
                self.props.index_change(id, Some(&old), None);
                self.script_sync(id);
                self.seq = seq;
                // the zone it leaves is changed for the next snapshot
                self.snap_changed.extend(left);
                changes.push(EntityChange { seq, entity: id, component: None });
            }
        }
        for (key, c) in wanted {
            let held = have.get(&key).copied();
            if held.and_then(|id| self.entities.map.get(&id)).is_some_and(|(_, old)| *old == c) {
                continue;
            }
            let seq = self.seq + 1;
            // the zones it leaves and enters are changed for the next snapshot
            let left = held.and_then(|id| self.entities.map.get(&id)).map(|(_, old)| entities::zone_key(old));
            let was = held.and_then(|id| self.entities.map.get(&id)).map(|(_, old)| old.clone());
            // None only when the id counter is spent: this portal is then not placed
            if let Some(id) = self.entities.put(seq, at, "directory".into(), None, held, c.clone()) {
                self.props.index_change(id, was.as_ref(), Some(&c));
                self.script_sync(id);
                self.seq = seq;
                self.snap_changed.extend(left);
                self.snap_changed.insert(entities::zone_key(&c));
                changes.push(EntityChange { seq, entity: id, component: Some(c) });
            }
        }
        // the entities changed: an Objective or Settings is taken up here too (the editor's Put
        // and Remove, when they land, call this the same way)
        self.refresh_from_entities();
        changes
    }

    /// Takes the entities' word for the objective and for what the Settings entity sets (the
    /// ground, the climate, the sun), so that a change made while the world was closed, or by a
    /// restore, is what the world runs. Only a setting that changed is rebuilt: a weather change
    /// restarts the weather, a floor change moves the ground, and nothing else touches the
    /// running simulation.
    pub(crate) fn refresh_from_entities(&mut self) {
        // the triggers follow the entities too: a restore replaces them all at once
        self.script_sync_all();
        // the plants follow the settings and the paints; snapshot restore comes here too, after the
        // blocks it replaced, which clears the plant cache with them
        build_flora(&mut self.flora, &self.entities, &self.cfg.name);
        let objective = objective_of(&self.entities);
        if objective != self.objective {
            // a new place to reach is reached afresh
            self.reached = false;
            self.objective = objective;
        }
        let set = settings_of(&self.entities);
        let weather_changed = set.get("weather") != self.applied.get("weather");
        let floor_changed = set.get("floor") != self.applied.get("floor");
        let sun_changed =
            set.get("sky") != self.applied.get("sky") || set.get("time") != self.applied.get("time");
        let ground = ground_of(&set, self.cfg.block_size);
        if weather_changed {
            let climate = Climate::from_settings(set.get("weather"), ground);
            self.weather = weather_from(climate, &set, name_seed(&self.cfg.name), self.cfg.tile.as_ref(), self.cfg.sky.as_ref());
        } else if floor_changed && let Some(w) = &mut self.weather {
            w.climate.ground = ground;
        }
        if sun_changed && let Some(w) = &mut self.weather {
            w.sun = sun_for(&set);
        }
        // a world with no air (weather "none") has no climate: a floor change touches nothing
        if weather_changed || (floor_changed && self.weather.is_some()) {
            // open reads the stored climate back, so it must follow the settings too (players'
            // changes to it are stored the same way, see `ToServer::Climate`). Going to no air
            // leaves no climate to keep, so the stored one goes.
            match self.weather.as_ref().and_then(|w| serde_json::to_string(&w.climate).ok()) {
                Some(j) => {
                    let _ = self.db.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('climate', ?1)", [j]);
                }
                None => {
                    let _ = self.db.execute("DELETE FROM meta WHERE key = 'climate'", []);
                }
            }
            self.send_weather();
        }
        // the stored settings now say what was applied, so the next opening doesn't take a
        // change that is already in the entities as news (and overwrite a player's climate)
        let settings = set.to_string();
        if settings != self.settings {
            self.settings = settings;
            self.settings_unsaved = true;
        }
        self.applied = set;
    }

    /// Sends entity changes to everyone here (players and watchers), in `Entities` messages.
    pub(crate) fn broadcast_entities(&mut self, changes: Vec<EntityChange>) {
        for batch in entities::batches(changes) {
            self.broadcast(&ToClient::Entities(batch), None);
        }
    }
}
