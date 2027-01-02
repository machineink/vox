//! Opening a world: its database, level, planet tile, packs and scripts (moved verbatim from world.rs, G2).

use super::*;

impl WorldState {
    pub(crate) fn open(mut cfg: Config) -> Result<WorldState, String> {
        let e = |e: rusqlite::Error| e.to_string();
        // with a directory, Account triggers wait for its answers (B11b); read before `cfg` moves
        let directory = cfg.directory.is_some();
        let db = Connection::open(&cfg.db).map_err(e)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS chunks(x INTEGER, y INTEGER, z INTEGER, version INTEGER NOT NULL,
                 data BLOB NOT NULL, PRIMARY KEY(x, y, z));
             CREATE TABLE IF NOT EXISTS chunk_state(x INTEGER, y INTEGER, z INTEGER, data BLOB NOT NULL, PRIMARY KEY(x, y, z));
             CREATE TABLE IF NOT EXISTS edits(seq INTEGER PRIMARY KEY, at INTEGER NOT NULL, player TEXT NOT NULL,
                 account INTEGER, x INTEGER NOT NULL, y INTEGER NOT NULL, z INTEGER NOT NULL, old INTEGER NOT NULL, new INTEGER NOT NULL);",
        )
        .map_err(e)?;
        waypoints::create_table(&db)?;
        // a level may give its world's size (Limbo is far bigger than the rest), from its world
        // folder's world.ron or its JSON; read at every start, so a change to the seed's bounds
        // reaches a world already made
        // a world folder may give the world half-metre blocks (docs/design/world-block-size.md);
        // read at every start, and checked against what the world was saved with below
        let scale = match &cfg.seed_world {
            Some(folder) => folder.file.scale()?,
            None => vox_core::Scale::of(cfg.block_size).unwrap_or_default(),
        };
        cfg.block_size = scale.block_m();
        let level_bounds = match &cfg.seed_world {
            Some(folder) => folder.bounds(),
            None => cfg.seed.as_deref().and_then(vox_core::level::bounds),
        };
        if cfg.tile.is_none()
            && let Some(b) = level_bounds
        {
            cfg.bounds = b;
        }
        // a planet's tile runs from 128 m (-512 blocks of 0.25 m) below the sea to 2 km (8192
        // blocks) above it, the tall sky the fall from orbit lands in (ADR 0008 decision 18); the
        // planet's ground stays inside
        if cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
            cfg.bounds = vox_core::Bounds { lo: [-512, -512, -512], hi: [512, 8192, 512] };
        }
        // a log from before accounts were recorded gets the column (the table is kept as it is)
        crate::entities::ensure_account_column(&db, "edits")?;
        crate::entities::create_tables(&db)?;
        crate::agents::persist::create_table(&db)?;
        crate::agents::memory::create_table(&db)?;
        // a world saved at half-metre blocks is converted once, before anything reads it
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let converted = crate::rescale::migrate(&db, now, scale)?;
        if let Some(what) = &converted {
            tracing::info!("{}: {what}", cfg.name);
        }
        let meta = |k: &str| -> Option<String> {
            db.query_row("SELECT value FROM meta WHERE key = ?1", [k], |r| r.get(0)).ok()
        };
        // the world keeps the palette it was made with (ids are stored in its chunks); new
        // blocks are added at the end
        let fresh = meta("palette").is_none();
        // the palette this code makes, before a saved one (below) takes its place: packs merge with
        // it, so a saved palette that is not its prefix is refused (`active.merged.names` check)
        let code_palette = cfg.palette.clone();
        if let Some(stored) = meta("palette") {
            let mut names: Vec<String> = serde_json::from_str(&stored).map_err(|e| e.to_string())?;
            for n in &cfg.palette {
                if !names.contains(n) {
                    names.push(n.clone());
                }
            }
            cfg.palette = names;
            // the far field's classes are indexed by id, so they follow the palette the world keeps,
            // not the one the code lists now (main and host built them from the latter). Without a
            // blocks file (tests) the classes the caller set stay.
            if let Some(text) = cfg.blocks_json.as_deref()
                && let Ok(classes) = vox_core::octree::Classes::from_palette(&cfg.palette, text)
            {
                cfg.far_classes = classes;
            }
        }
        let mut seq: u64 = meta("seq").and_then(|s| s.parse().ok()).unwrap_or(0);
        let sim_tick: u64 = meta("sim_tick").and_then(|s| s.parse().ok()).unwrap_or(0);
        let script_tick: u64 = meta("script_tick").and_then(|s| s.parse().ok()).unwrap_or(0);
        let settings = match meta("settings") {
            Some(s) if !fresh => s,
            _ => match &cfg.tile {
                Some(t) => t.settings().to_string(),
                None => match (&cfg.seed_world, &cfg.seed) {
                    (Some(folder), _) => folder.settings_json(),
                    (None, seed) => seed.as_deref().map(vox_core::level::settings).unwrap_or_else(|| "{}".into()),
                },
            },
        };
        // a planet's tile takes its own `planet` and `atlas` keys on every open, so a change to the
        // planet (its places, say) reaches a world saved before it; the owner's other keys stay
        let settings = match cfg.tile.as_ref().filter(|t| t.planet.is_some()) {
            Some(t) => with_tile_keys(&settings, t).unwrap_or(settings),
            None => settings,
        };
        // entities are read before the blocks: the Settings entity says which content packs the
        // world requires, and the packs decide how many block ids the world has
        let mut ents = Entities::load(&db)?;
        // scripts and trigger states load with the entities; their orphans are pruned once the
        // entities are final (below), and the pruning is written by the start's flush
        let mut scripts = entities::ScriptStore::load(&db)?;
        // a world not yet seeded with entities takes them from `settings` (see below), so its
        // required list is read from there
        let saved_packs = meta("packs");
        let required = if meta("entities_seeded").is_some() {
            packs::required(&settings_of(&ents).to_string())
        } else {
            packs::required(&settings)
        }
        .and_then(|r| packs::resolve(cfg.blocks_json.as_deref(), &code_palette, saved_packs.as_deref(), &r, cfg.packs.as_deref()))
        .map_err(|why| format!("{}: can't start: {why}", cfg.name))?;
        if let Some(active) = &required {
            // a signed pack's block saved by an earlier open is `<pack>:<name>` and is not in the
            // content merge (the saved palette holds the base and signed names only): this world
            // already used both kinds, so it gets the same refusal as a fresh open below, not the
            // palette mismatch that follows
            let merged: HashSet<&str> = active.merged.names.iter().map(String::as_str).collect();
            if cfg.palette.iter().any(|n| n.contains(':') && !merged.contains(n.as_str())) {
                return Err(format!("{}: can't start: a world can't use content packs and signed packs that add blocks together", cfg.name));
            }
            // pack ids sit after the base's, so the world's saved base names must be the base the
            // merge was made from (a stale name would take a pack's id)
            if !active.merged.names.starts_with(&cfg.palette) {
                return Err(format!("{}: can't start: the saved palette does not match blocks.json, so packs can't be merged", cfg.name));
            }
            // the far tiles' light classes cover pack blocks too (a placeholder is inert)
            // by name: a shape variant takes its base's class, and the names are the merged palette's
            // (the classes read the base file plus the packs' own entries: in the merged JSON a
            // variant's slot is a copy named for the variant, which would count as a base of its own)
            let classes_json = far_classes_json(cfg.blocks_json.as_deref(), &active.merged.blocks_json);
            cfg.far_classes = vox_core::octree::Classes::from_palette(&active.merged.names, &classes_json).unwrap_or_else(|why| {
                tracing::warn!("{}: the far field's block classes do not read ({why}): every block is solid there", cfg.name);
                vox_core::octree::Classes::default()
            });
        }
        // the names by id: the merged palette (holes are "") when the world has packs, else the base.
        // `cfg.palette` stays the base: it is what Welcome sends and the `palette` row keeps.
        let names: &[String] = required.as_ref().map_or(&cfg.palette, |a| &a.merged.names);
        // `kinds` is the highest reserved id, so a removed pack's saved ids still load; edits are
        // held to the defined ids (`WorldState::block_defined`)
        let mut world = World::new(cfg.bounds, names.len() as u16);
        let mut dirty = HashSet::new();
        let mut generated: Vec<Component> = Vec::new();
        // a planet's tile: its ground is made on every open and never stored, so it is not in
        // `dirty`. The stored chunks (only the ones changed) go over the ground and its places.
        // a planet tile whose places changed since it was last open (Lanternford took the yard's
        // place) lays them afresh: the edits stored under them go, and its places' entities are
        // taken again (below). A tile no place reaches has an empty mark and never changes.
        let mark = places_mark(&cfg);
        let places_changed = !fresh && cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) && meta("places").unwrap_or_default() != mark;
        if places_changed {
            let gone = forget_chunks_under_places(&cfg, &db)?;
            tracing::info!("{}: its places changed ({mark}): {gone} edited chunk(s) under them are laid afresh", cfg.name);
        }
        if meta("places").unwrap_or_default() != mark {
            db.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('places', ?1)", [&mark]).map_err(|e| e.to_string())?;
        }
        if cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
            planet_ground(&cfg, &mut world)?;
            if !fresh {
                load_chunks(&db, &mut world)?;
            }
        } else if fresh && let Some(t) = &cfg.tile {
            vox_core::terrain::fill(&mut world, t, names);
            dirty.extend(world.keys());
        } else if fresh {
            if let Some(folder) = &cfg.seed_world {
                folder.fill(&mut world, names).map_err(|e| e.to_string())?;
                generated = folder.generate(&mut world, names, &cfg.pools, cfg.instance.then_some(cfg.name.as_str())).map_err(|e| format!("{}: {e}", cfg.name))?;
                dirty.extend(world.keys());
            } else if let Some(level) = &cfg.seed {
                vox_core::level::fill(&mut world, level, names)?;
                dirty.extend(world.keys());
            }
        } else {
            load_chunks(&db, &mut world)?;
        }
        // what may be done here (`vox_core::rules`): the world file's rules, the generator's
        // preset and places; read at every start, since only the blocks are saved
        let mut laws = match &cfg.seed_world {
            Some(folder) => folder.world_rules(&cfg.pools, cfg.instance.then_some(cfg.name.as_str())).map_err(|e| format!("{}: {e}", cfg.name))?,
            None => vox_core::rules::Rules::default(),
        };
        // a planet tile's villages and towns are rules zones (generator 5), planned by the same
        // function as the ground, so a zone is where the houses are
        if let Some((planet, at)) = cfg.tile.as_ref().and_then(|t| t.planet.as_ref().map(|p| (p, t.at))) {
            laws = laws.with_zones(planet.village_zones(at));
            laws.validate().map_err(|e| format!("{}: {e}", cfg.name))?;
        }
        // states after the chunks: a chunk put clears its states. A row that doesn't read is
        // logged and left out (it stays in the table), and the open goes on.
        {
            let mut q = db.prepare("SELECT x, y, z, data FROM chunk_state").map_err(e)?;
            let rows = q
                .query_map([], |r| Ok((ChunkKey([r.get(0)?, r.get(1)?, r.get(2)?]), r.get::<_, Vec<u8>>(3)?)))
                .map_err(e)?;
            for row in rows {
                let (k, data) = row.map_err(e)?;
                // states sit on blocks: a row for a chunk with no blocks has nothing to sit on
                // (its row stays; a later change to that chunk rewrites it)
                if world.chunk(k).is_none() {
                    tracing::warn!("{}: chunk {:?} has states but no blocks: left out", cfg.name, k.0);
                    continue;
                }
                match ChunkStates::decode(&data) {
                    Ok(s) => world.put_states(k, s),
                    Err(err) => tracing::warn!("{}: chunk {:?} has a bad state blob ({err}): left out", cfg.name, k.0),
                }
            }
        }
        // a planet's tile starts on its first place, standing on the place's floor; any other world
        // starts on the ground under (0, 0)
        let on_place = cfg.tile.as_ref().filter(|t| t.planet.is_some()).and_then(|t| cfg.places.iter().find(|(s, _)| s.tile == t.at));
        let mut spawn = match on_place {
            Some((s, _)) => [s.at[0] as f32 + 0.5, s.at[1].saturating_add(s.floor).saturating_add(1) as f32, s.at[2] as f32 + 0.5],
            None => match world.ground(0, 0, cfg.bounds.hi[1] - 1) {
                Some(y) => [0.5, y as f32, 0.5],
                None => [0.5, 0.0, 0.5],
            },
        };
        let set: serde_json::Value = serde_json::from_str(&settings).unwrap_or_default();
        let ground = ground_of(&set, cfg.block_size);
        // entities: a new world takes its seed level (or an atlas tile's settings); a world
        // from before entities existed takes its stored settings once; then the spawn. The
        // mark, not the map, says whether a world was seeded: an emptied world stays empty.
        let mut reseeded = false;
        if meta("entities_seeded").is_none() {
            reseeded = true;
            let mut seed = if !fresh {
                seed_from_settings(&settings)
            } else if let Some(t) = &cfg.tile {
                vec![Component::Settings(Settings { json: t.settings().to_string() })]
            } else if let Some(folder) = &cfg.seed_world {
                let mut c = folder.components();
                // a generated party instance starts its players where its generator put the spawn (a
                // dungeon's entrance room); its layout is the instance's own, so no fixed point would do
                if cfg.instance && let Some(Component::Spawn(s)) = generated.iter().find(|c| matches!(c, Component::Spawn(_))) {
                    spawn = s.at;
                }
                c.append(&mut generated);
                c
            } else if let Some(level) = &cfg.seed {
                vox_core::level::entities(level)?
            } else {
                Vec::new()
            };
            // a planet's tile also takes the entities of the places on it, moved to where they are
            // (every place that reaches the tile, each entity on the tile it stands on; a place's
            // triggers bring its scripts)
            for (shape, level, at) in places_here(&cfg) {
                let got = place_components(shape, level, at, &cfg.bounds);
                if got.iter().any(|c| matches!(c, Component::Trigger(_))) {
                    for source in level.scripts.values() {
                        scripts.add_script(source.as_bytes()).map_err(|e| format!("{}: place {}'s script: {e}", cfg.name, shape.name))?;
                    }
                }
                seed.extend(got);
            }
            // a generator that put a spawn (a dungeon's entrance) has its own
            if !seed.iter().any(|c| matches!(c, Component::Spawn(_))) {
                seed.push(Component::Spawn(Spawn { at: spawn, yaw: 0.0 }));
            }
            ents.seed(seed);
            // a fresh world seeded from a folder takes the folder's scripts with its triggers (the
            // same choice as the entities above: a tile takes its own settings, not a folder)
            if fresh && cfg.tile.is_none() && let Some(folder) = &cfg.seed_world {
                for source in folder.scripts.values() {
                    scripts.add_script(source.as_bytes()).map_err(|e| format!("{}: a level's script: {e}", cfg.name))?;
                }
            }
        } else if places_changed {
            // its places changed: what they made goes, and they make it again (their people too, so
            // the once-only marks below are set, not put twice); what editors and builders placed stays
            reseeded = true;
            let gone = ents.drop_authored();
            let mut seed = Vec::new();
            for (shape, level, at) in places_here(&cfg) {
                let got = place_components(shape, level, at, &cfg.bounds);
                if got.iter().any(|c| matches!(c, Component::Trigger(_))) {
                    for source in level.scripts.values() {
                        scripts.add_script(source.as_bytes()).map_err(|e| format!("{}: place {}'s script: {e}", cfg.name, shape.name))?;
                    }
                }
                seed.extend(got);
            }
            seed.push(Component::Spawn(Spawn { at: spawn, yaw: 0.0 }));
            tracing::info!("{}: {gone} entities of its old places replaced by {} of its new ones", cfg.name, seed.len());
            ents.seed(seed);
        }
        // a planet's tile takes each place's agents once, marked by `agents::places::mark`. A tile seeded
        // just now has them in its seed (above); a tile seeded before the place had agents gets them
        // put here. A place with no agents gets no mark, so agents added to its folder later still
        // reach the tile. The puts and the marks are written together (`write_place_marks`, below).
        let mut place_marks: Vec<String> = Vec::new();
        {
            for (shape, level, at) in places_here(&cfg) {
                let mark = crate::agents::places::mark(&shape.name);
                if meta(mark.as_str()).is_some() || !level.components().iter().any(|c| matches!(c, Component::Agent(_))) {
                    continue;
                }
                if !reseeded {
                    for c in place_components(shape, level, at, &cfg.bounds).into_iter().filter(|c| matches!(c, Component::Agent(_))) {
                        let next = seq + 1;
                        match ents.put(next, now, "place".into(), None, None, c) {
                            Some(_) => seq = next,
                            None => {
                                // no id is left. The place is marked all the same: the agents put so
                                // far are kept, and putting the whole place again at the next open
                                // would double them. A missing agent is better than two of one.
                                tracing::warn!("{}: no entity id is left for place {}'s agents: the rest are not put", cfg.name, shape.name);
                                break;
                            }
                        }
                    }
                }
                place_marks.push(mark);
            }
        }
        // a planet's tile puts a mayor, a shopkeeper and guards in each village and town on it, once
        // (generator 5): the mark is the village's corner, so a person an editor removes stays removed
        if let Some((planet, at)) = cfg.tile.as_ref().and_then(|t| t.planet.as_ref().map(|p| (p, t.at))) {
            let frame = [at[0] * vox_core::terrain::TILE, at[1] * vox_core::terrain::TILE];
            let hand_made = places_here(&cfg).iter().any(|(_, l, _)| !l.agents.sources.is_empty());
            for v in planet.villages_on(at).into_iter().filter(|_| !hand_made) {
                let mark = format!("village_agents:{}:{}", v.min[0], v.min[1]);
                if meta(mark.as_str()).is_some() {
                    continue;
                }
                let centre = [(v.centre[0] - frame[0]) as f32 + 0.5, (v.centre[1] - frame[1]) as f32 + 0.5];
                for agent in crate::agents::stock::village_agents(&v.role, centre, v.level as f32 + 1.0, usize::from(v.guards), 12.0) {
                    let next = seq + 1;
                    match ents.put(next, now, "village".into(), None, None, Component::Agent(agent)) {
                        Some(_) => seq = next,
                        None => {
                            tracing::warn!("{}: no entity id is left for the people of {}: the rest are not put", cfg.name, v.role);
                            break;
                        }
                    }
                }
                place_marks.push(mark);
            }
        }
        // and a farmer to tend a field east of each, once (its own mark, so villages made before the farmer
        // existed get one too)
        if let Some((planet, at)) = cfg.tile.as_ref().and_then(|t| t.planet.as_ref().map(|p| (p, t.at))) {
            let frame = [at[0] * vox_core::terrain::TILE, at[1] * vox_core::terrain::TILE];
            let hand_made = places_here(&cfg).iter().any(|(_, l, _)| !l.agents.sources.is_empty());
            for v in planet.villages_on(at).into_iter().filter(|_| !hand_made) {
                let mark = format!("village_farmer:{}:{}", v.min[0], v.min[1]);
                if meta(mark.as_str()).is_some() {
                    continue;
                }
                let (x, z) = ((v.max[0] - frame[0]) as f32, ((v.min[1] + v.max[1]) / 2 - frame[1]) as f32);
                let farmer = crate::agents::stock::village_farmer(&v.role, x, z, v.level as f32 + 1.0, [(v.centre[0] - frame[0]) as f32, (v.centre[1] - frame[1]) as f32]);
                let next = seq + 1;
                match ents.put(next, now, "village".into(), None, None, Component::Agent(farmer)) {
                    Some(_) => seq = next,
                    None => tracing::warn!("{}: no entity id is left for the farmer of {}", cfg.name, v.role),
                }
                place_marks.push(mark);
            }
        }
        // a planet's tile puts the doorways to dungeons set on it (`planet.ron` `entrances`), once each:
        // the mark is the doorway's name, so one an editor removes stays removed
        if let Some((planet, at)) = cfg.tile.as_ref().and_then(|t| t.planet.as_ref().map(|p| (p, t.at))) {
            for portal in planet.entrances_on(at) {
                let mark = format!("entrance:{}", portal.name);
                if meta(mark.as_str()).is_some() {
                    continue;
                }
                let next = seq + 1;
                match ents.put(next, now, "entrance".into(), None, None, Component::Portal(portal)) {
                    Some(_) => seq = next,
                    None => {
                        tracing::warn!("{}: no entity id is left for a doorway to a dungeon: the rest are not put", cfg.name);
                        break;
                    }
                }
                place_marks.push(mark);
            }
        }
        // a planet's tile takes the waypoints of the places on it by name at every open, so a place
        // given one later reaches a tile made before (docs/design/waypoints.md, "On the planet")
        if cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
            let want = places_here(&cfg).into_iter().flat_map(|(s, l, at)| place_components(s, l, at, &cfg.bounds));
            let taken = waypoints::take(&mut ents, &mut seq, now, want.collect::<Vec<_>>());
            if !taken.is_empty() {
                tracing::info!("{}: the places' waypoints {taken:?} put", cfg.name);
            }
        }
        // a world seeded from a level folder takes the folder's later changes to its settings and
        // portals at this open (the orbit's `down` and the yard's `home` portal reached worlds made
        // before them). The folder's hash is kept in meta: the same level changes nothing, so an
        // owner's later edit stands. Settings keys are set (other stored keys stay); a portal goes over
        // the stored one of its name, or is added. Nothing is removed, so a portal the owner deleted
        // comes back when the level changes. The first open after this change takes the level's keys
        // once, since no world has a hash yet. A world seeded just now is not synced (its hash is
        // written by the flush at the end of the start).
        // content-pack `required` (above) is computed before this sync, so a level that newly requires
        // packs takes effect one open later.
        let mut level_hash: Option<String> = None;
        let mut pending_level_hash: Option<String> = None;
        if cfg.tile.is_none()
            && let Some(folder) = &cfg.seed_world
        {
            let hash = level_hash_of(folder);
            if fresh {
                // a world seeded just now has this level already, so nothing is taken. Its hash is
                // written by the flush at the end of the start, with its entities and scripts.
                pending_level_hash = Some(hash);
            } else if meta("level_hash").as_deref() != Some(hash.as_str()) {
                let level_set: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&folder.settings_json()).unwrap_or_default();
                let held = ents.map.iter().find_map(|(id, (_, c))| match c {
                    Component::Settings(s) => Some((*id, s.json.clone())),
                    _ => None,
                });
                let (id, json) = match held {
                    Some((id, json)) => (Some(id), json),
                    None => (None, "{}".to_string()),
                };
                let mut taken_keys: Vec<String> = Vec::new();
                if let Some((json, keys)) = with_level_keys(&json, &level_set) {
                    // checked as a stored entity is at load: a merged value that is too big is not
                    // taken, or the next open would skip the whole Settings entity
                    let merged = Component::Settings(Settings { json });
                    if let Err(why) = merged.validate() {
                        tracing::warn!("{}: the level's settings can't be taken ({why}): they are not taken", cfg.name);
                    } else {
                        let next = seq + 1;
                        if ents.put(next, now, "level".into(), None, id, merged).is_some() {
                            seq = next;
                            taken_keys = keys;
                        } else {
                            tracing::warn!("{}: no entity id is left for the level's settings: they are not taken", cfg.name);
                        }
                    }
                }
                let mut taken_portals: Vec<String> = Vec::new();
                let mut claimed: HashSet<EntityId> = HashSet::new();
                for c in folder.components() {
                    let Component::Portal(p) = &c else { continue };
                    // the stored portal of this name; a second one of the same name takes a second stored one
                    let held = ents.map.iter().find_map(|(id, (_, s))| match s {
                        Component::Portal(q) if q.name == p.name && !claimed.contains(id) => Some(*id),
                        _ => None,
                    });
                    if let Some(id) = held {
                        claimed.insert(id);
                    }
                    let stored = held.and_then(|id| ents.map.get(&id)).map(|(_, s)| s.clone());
                    // the directory's key on a portal it gave one stays
                    let mut want = p.clone();
                    if let Some(Component::Portal(q)) = &stored {
                        want.key = q.key;
                    }
                    let want = Component::Portal(want);
                    if stored.as_ref() == Some(&want) {
                        continue;
                    }
                    if let Err(why) = want.validate() {
                        tracing::warn!("{}: the level's portal {} can't be taken ({why}): it is not taken", cfg.name, p.name);
                        continue;
                    }
                    let next = seq + 1;
                    if ents.put(next, now, "level".into(), None, held, want).is_some() {
                        seq = next;
                        taken_portals.push(p.name.clone());
                    } else {
                        tracing::warn!("{}: no entity id is left for the level's portal {}: it is not taken", cfg.name, p.name);
                    }
                }
                // the level's waypoints, by name as the portals are (docs/design/waypoints.md)
                taken_portals.extend(waypoints::take(&mut ents, &mut seq, now, folder.components()));
                if !taken_keys.is_empty() || !taken_portals.is_empty() {
                    tracing::info!("{}: the level changed: settings keys {taken_keys:?} and portals and waypoints {taken_portals:?} taken", cfg.name);
                }
                level_hash = Some(hash);
            }
        }
        let mut look_water: Option<String> = None;
        // a planet's tile puts its `planet` and `atlas` keys into its Settings entity on every open
        // (a stored one may be from an older planet). The change is an edit like any other: it takes
        // the next edit number and is logged, so the next flush writes it.
        if let Some(t) = cfg.tile.as_ref().filter(|t| t.planet.is_some()) {
            let held = ents.map.iter().find_map(|(id, (_, c))| match c {
                Component::Settings(s) => Some((*id, s.json.clone())),
                _ => None,
            });
            let (id, json) = match held {
                Some((id, json)) => (Some(id), json),
                None => (None, "{}".to_string()),
            };
            // and the planet's water, where the owner has not set their own
            let took = meta("look_water");
            let (watered, mark) = t.planet.as_ref().map_or((None, None), |p| with_planet_water(&json, p, took.as_deref()));
            look_water = mark;
            let keyed = with_tile_keys(watered.as_deref().unwrap_or(&json), t);
            if let Some(json) = keyed.or(watered) {
                let next = seq + 1;
                if ents.put(next, now, "settings".into(), None, id, Component::Settings(Settings { json })).is_some() {
                    seq = next;
                }
            }
        }
        // the packs the settings name are opened here, before the world runs: a fetch may take
        // seconds, and a pack that cannot be loaded stops the world (signed-packs.md section 6)
        let opened_settings = settings_of(&ents);
        let packs = crate::signed_packs::open_world(
            cfg.signed_packs.as_deref(),
            cfg.official_key.as_ref(),
            cfg.directory_url.as_deref(),
            &opened_settings.to_string(),
            &cfg.name,
            &crate::signed_packs::HttpsFetcher { allow_loopback: cfg.signed_packs_allow_loopback },
        )?;
        // a pack's blocks join the palette at its end, after every id the world has, so no older id
        // moves (signed-packs.md section 7; block-catalogue P4.9). The world's block count follows,
        // and the far field's classes, which are indexed by id, are read again for the longer palette.
        let added = crate::signed_packs::add_block_names(&mut cfg.palette, &packs)?;
        // content packs take their ids above the base (vox_core::pack); signed packs' blocks take the
        // ids after the palette. One world can't have both yet: they would claim the same ids.
        if added > 0 && required.is_some() {
            return Err(format!("{}: can't start: a world can't use content packs and signed packs that add blocks together", cfg.name));
        }
        if added > 0 {
            world.kinds = cfg.palette.len() as u16;
        }
        if added > 0
            && let Some(text) = cfg.blocks_json.as_deref()
            && let Ok(classes) = vox_core::octree::Classes::from_palette(&cfg.palette, text)
        {
            cfg.far_classes = classes;
        }
        scripts.prune(&ents, &required.as_ref().map_or_else(Vec::new, |a| a.required_ids()));
        let mut props = props::PropLibrary::load(&cfg.props);
        // a required pack's props are accepted too, under the pack's name; a pack not required has none
        for (id, dir) in required.iter().flat_map(|a| &a.prop_folders) {
            props.add_pack(id, dir);
        }
        props.index_all(ents.map.iter().map(|(id, (_, c))| (*id, c)));
        let climate = match meta("climate").and_then(|c| serde_json::from_str::<Climate>(&c).ok()) {
            Some(c) if !fresh => c.sane(),
            _ => Climate::from_settings(set.get("weather"), ground),
        };
        let mut weather = weather_from(climate, &set, name_seed(&cfg.name), cfg.tile.as_ref(), cfg.sky.as_ref());
        catch_up_planet(&mut weather, cfg.tile.as_ref(), meta("saved_at").and_then(|s| s.parse::<u64>().ok()), now);
        // a Build names blocks of the world's palette; only defined blocks go in (no placeholder
        // reaches vox-art), and only blocks a Build can lay: the base blocks and the signed packs'
        // (not the shape variants: the palette has hundreds of them, and vox-art takes at most 255)
        let build_palette = match &required {
            Some(a) => vox_graph::entity::build_palette(&build_blocks(packs::defined_blocks(&a.merged), cfg.blocks_json.as_deref())),
            None => {
                let named: Vec<(String, u16)> = cfg.palette.iter().enumerate().filter_map(|(i, n)| Some((n.clone(), u16::try_from(i + 1).ok()?))).collect();
                vox_graph::entity::build_palette(&build_blocks(named, cfg.blocks_json.as_deref()))
            }
        };
        if build_palette.is_none() {
            tracing::warn!("{}: Build is refused: vox-art does not take this world's block names (at most 255 blocks)", cfg.name);
        }
        // the names by id (the merged palette, holes "", for a world with content packs) and their rules
        let names: &[String] = required.as_ref().map_or(&cfg.palette, |a| &a.merged.names);
        let block_ids = block_ids_of(names);
        let rules_json = required.as_ref().map_or(cfg.blocks_json.as_deref(), |a| Some(a.merged.blocks_json.as_str()));
        let pack_defs: Vec<serde_json::Value> = packs.iter().flat_map(|p| p.blocks.iter().cloned()).collect();
        // the light's rules come from the same merged palette and pack blocks as the simulation's, so
        // a lamp a content pack adds lights its room (built here, where the merge is known)
        let light_rules = light::RulesIn {
            clear: cfg.far_classes.clone(),
            palette: names.to_vec(),
            blocks_json: rules_json.map(str::to_string),
            packs: pack_defs.clone(),
        };
        let mut rules = sim::Rules::from_palette_with(names, rules_json, &pack_defs);
        let walk_blocks = walk_blocks::WalkBlocks::new(names, rules_json, &pack_defs, &rules);
        // the packs' circuit parts and reaction rows join the base files in pack order; a pack row
        // that does not check refuses the open, while a bad base file only logs (signed-packs.md section 7)
        let circuit_base = cfg.circuits_json.as_deref().unwrap_or(NO_CIRCUITS);
        let merged_circuits = crate::signed_packs::merged_circuits(circuit_base, &packs)?;
        let (circuit_rules, circuit_scan) = circuit_rules_for(&cfg, merged_circuits.as_deref())?;
        let merged_reactions = crate::signed_packs::merged_reactions(cfg.reactions_json.as_deref(), &packs)?;
        let reaction_table = reaction_table_for(&cfg, merged_reactions.as_deref(), &rules)?;
        // fire's wet thresholds come from the table's fire rows (`sim::WET_OUT_ROW`), else the constants
        rules.take_wet_thresholds(&reaction_table);
        let mut reactions = reactions::Reactions::default();
        let presses = works::Presses::from_palette(&cfg.palette);
        // the agents' cost tables read the same names and rules the sim does
        // a planet's tile takes the merged agent files of the places on it (`agents::places`); a folder
        // world takes its seed's; any other world has none
        let agent_files = match (&cfg.seed_world, cfg.tile.as_ref().filter(|t| t.planet.is_some())) {
            (Some(l), _) => l.agents.clone(),
            (None, Some(t)) => {
                // (every place that reaches the tile, so a city wider than a tile has its people's files
                // on each tile it covers)
                let named: Vec<(&str, [i32; 2], &vox_format::level::AgentFiles)> =
                    places_here(&cfg).into_iter().map(|(s, l, _)| (s.name.as_str(), t.at, &l.agents)).collect();
                let files = crate::agents::places::tile_files(&named, t.at, &cfg.name);
                // a tile with villages and no hand-made agent files gets the stock people's
                match t.planet.as_ref() {
                    Some(p) if files.sources.is_empty() && !p.villages_on(t.at).is_empty() => crate::agents::stock::village_files(),
                    _ => files,
                }
            }
            (None, None) => Default::default(),
        };
        let mut agents = crate::agents::tick::AgentWorld::new(agent_files, names, rules_json, &cfg.palette, &cfg.name);
        // the agents' clock and rows, kept by the last flush; rows no agent uses go at the next one
        agents.load_saved(&db)?;
        let sim_seed = name_seed(&cfg.name);
        // a fire that was burning when the world closed goes on: its states are woken here (the
        // end ticks are compared with the saved sim tick, so they still read right). A woken fire
        // has no igniter (the account that lit it is not kept), so `may_burn` keeps it out of every
        // plot's cells: the conservative choice. With fire off nothing burns: the saved fires are
        // put out here, and the chunks are saved with the next flush.
        let mut burning = Vec::new();
        let mut charged = Vec::new();
        for k in world.state_chunks() {
            let Some(states) = world.states(k) else { continue };
            for (idx, kind, value) in states.iter() {
                if kind == Kind::Burning && value != 0 {
                    burning.push(cell_at(k, idx));
                } else if kind == Kind::Charged && value != 0 {
                    charged.push(cell_at(k, idx));
                }
            }
        }
        let mut flora = flora::Flora::new();
        build_flora(&mut flora, &ents, &cfg.name);
        let mut fire = sim::Fire::new();
        let mut state_dirty = HashSet::new();
        {
            // (a block scope: the closure borrows `rules`, which moves into the state below)
            let skips = rules.root_skips();
            for cell in burning {
                // a woken fire's neighbours may now react (snow under it melts, ice beside it melts)
                reactions.wake(cell);
                // a block that burns wakes as a block; a Burning state on a plant's anchor (the ground
                // under its root, which has no burn rule) wakes as a plant. Anything else is stale.
                if cfg.fire && rules.burn(world.get(cell)).is_some() {
                    fire.wake(cell, None);
                } else if cfg.fire && flora.plant_at_anchor(cell, &world, &cfg.palette, &skips).is_some() {
                    fire.wake_plant(cell, None);
                } else if world.set_state(cell, Kind::Burning, 0).is_ok() {
                    state_dirty.insert(ChunkKey::of(cell));
                }
            }
            // `Charged` is derived: a stored charge is cleared here, and the first circuit tick solves
            // from the sources again (block-catalogue.md, section 8, "Persistence"). The clear is
            // saved by the flush in `open`, so a charge does not come back on the next open either.
            for cell in charged {
                if world.set_state(cell, Kind::Charged, 0).is_ok() {
                    state_dirty.insert(ChunkKey::of(cell));
                }
            }
        }
        // the far-tile cache's identity of this config: the palette and the classes are final here, after
        // the packs have joined them, and nothing later changes them (`far::identity`)
        let far_id = cfg
            .tile
            .as_ref()
            .and_then(|t| t.planet.as_deref())
            .map_or(0, |p| far::identity(p, cfg.bounds, &cfg.places, &cfg.palette, &cfg.far_classes));
        // only the open that seeds a party's copy fills its rooms: a restart must not put the mobs twice
        let encounters = if reseeded { encounters::Encounter::open(&cfg) } else { None };
        let mut s = WorldState {
            agents,
            cfg,
            db,
            world,
            seq,
            players: HashMap::new(),
            watchers: HashMap::new(),
            watcher_interest: HashMap::new(),
            watcher_far: HashMap::new(),
            far: far::FarField::default(),
            far_events: None,
            far_id,
            borrowed: HashMap::new(),
            light: Default::default(),
            light_versions: HashMap::new(),
            light_cols: light::Columns::default(),
            relights: light::Relights::default(),
            light_rules: light_rules.clone(),
            laws,
            standing: HashMap::new(),
            law_notices: HashMap::new(),
            hook_verdict: None,
            light_sends: std::collections::VecDeque::new(),
            neighbour_chunks: HashMap::new(),
            border_dirty: HashSet::new(),
            asked: HashMap::new(),
            asked_at: Instant::now(),
            want_from: HashMap::new(),
            air: crate::air::Air::default(),
            // a placeholder: `Server::start` puts in the one it shares with the link task
            links: Arc::new(neighbours::Links::new(String::new(), None)),
            ghosts: ghosts::Book::default(),
            exporter: ghosts::Exporter::default(),
            offline_at: None,
            offline_logged: HashSet::new(),
            encoded: std::cell::RefCell::new(HashMap::new()),
            streamed_at: Instant::now(),
            dirty,
            state_dirty,
            pending_states: BTreeSet::new(),
            clear_state_table: false,
            log: Vec::new(),
            spawn,
            settings,
            started: Instant::now(),
            agent_history: HashMap::new(),
            last_flush: Instant::now(),
            weather,
            weather_at: Instant::now(),
            keyframe_at: Instant::now(),
            plots: Vec::new(),
            party_of: HashMap::new(),
            snaps: None,
            snap_prev: None,
            snap_changed: HashSet::new(),
            snap_full: true,
            last_snapshot: Instant::now(),
            trips: None,
            objective: None,
            reached: false,
            goals: None,
            entities: ents,
            scripts,
            props,
            editors: None,
            editor_cache: HashMap::new(),
            owner_asks: None,
            owners: OwnerChecks::new(directory),
            portals: None,
            portal_routes: HashMap::new(),
            held: Vec::new(),
            doors_at: Instant::now(),
            resumes: ResumeBook::default(),
            kept_vitals: HashMap::new(),
            resume_at: Instant::now(),
            limbo_at: Instant::now(),
            health_at: Instant::now(),
            refunds_due: Vec::new(),
            last_keyed_commit: None,
            rules_now: None,
            door_urls: None,
            remote: None,
            applied: set,
            settings_unsaved: false,
            build_palette,
            packs: required,
            builds: VecDeque::new(),
            last_build: None,
            kept_away: HashMap::new(),
            kept_away_order: VecDeque::new(),
            net: Net::default(),
            plan: None,
            plan_at: Instant::now(),
            fire,
            rules,
            walk_blocks,
            flora,
            sim_tick,
            script_tick,
            sim_at: Instant::now(),
            governor: governor::Governor::default(),
            repl: replicate::Flush::new(),
            sim_seed,
            sim_expose: HashMap::new(),
            sim_env_override: None,
            sim_logged_at: 0,
            snow: snow::SnowSweep::new(),
            drops: Default::default(),
            encounters,
            snow_logged_at: 0,
            wet: wet::WetSweep::new(),
            wet_logged_at: 0,
            wet_refused: 0,
            decay: decay::DecaySweep::new(),
            water: water::Water::default(),
            water_rain_from: None,
            circuit_rules,
            circuit_scan,
            reaction_table,
            reactions,
            circuit_timers: circuit::Timers::default(),
            circuit_refused: 0,
            circuit_noted: false,
            presses,
            button_timers: std::collections::BTreeMap::new(),
            signed_packs: packs,
            opened_settings,
            script_tick_saved: script_tick,
            script_vm: crate::scripting::Vm::new(crate::scripting::WORLD_MEMORY).map_err(|e| format!("the world's script VM: {e}"))?,
            script_index: crate::triggers::Index::default(),
            script_mirror: std::collections::BTreeMap::new(),
            script_insts: std::collections::BTreeMap::new(),
            script_carry: Vec::new(),
            script_seen: std::collections::BTreeMap::new(),
            script_failures: std::collections::BTreeMap::new(),
            script_log_at: Instant::now(),
            script_unsaved: 0,
            script_buckets: Default::default(),
            script_after: Vec::new(),
            script_after_next: 0,
            script_failed_calls: 0,
            script_slow: std::collections::HashMap::new(),
            script_budget: SCRIPT_TICK_BUDGET,
            pack_binds_refused: 0,
            block_ids,
            pending_level_hash,
        };
        // the entities are the source of truth: where the stored settings differ from them, the
        // world takes the entities' (a change made while it was closed)
        s.refresh_from_entities();
        if !place_marks.is_empty() || level_hash.is_some() || look_water.is_some() {
            s.write_place_marks(&place_marks, level_hash.as_deref(), look_water.as_deref())?;
        }
        if fresh || s.settings_unsaved || !s.state_dirty.is_empty() || s.scripts.changed() {
            s.flush()?;
        }
        // a start that changed the packs row (a pack added, removed, upgraded or required again)
        // saves it now, so a world that is closed before its first flush still keeps it
        if let Some(a) = &s.packs {
            let row = a.row()?;
            if s.db.query_row("SELECT value FROM meta WHERE key = 'packs'", [], |r| r.get::<_, String>(0)).ok().as_deref() != Some(row.as_str()) {
                s.db.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('packs', ?1)", [row]).map_err(e)?;
            }
        }
        if let Some(dir) = s.cfg.snapshots.clone() {
            let snaps = vox_format::Snapshots::new(SnapStore::open(&dir, s.cfg.snapshot_oxen.as_deref())?);
            let latest = snaps.latest().map_err(|e| format!("snapshots: {e}"))?;
            // the last snapshot is a base only if nothing happened after it, and only if it holds
            // entities (one from before them doesn't, so the next snapshot is whole); entities
            // seeded now are not in any snapshot yet. A world just converted to quarter-metre
            // blocks has the same edit number as its last snapshot but none of its zones: the
            // next snapshot is whole, or untouched zones would keep half-metre blocks in it
            let predates = latest.as_ref().is_some_and(|m| !m.entities);
            s.snap_full = latest.as_ref().is_none_or(|m| m.seq != s.seq) || fresh || predates || reseeded || converted.is_some();
            s.snap_prev = latest;
            s.snaps = Some(snaps);
        }
        s.rebuild_reactions()?;
        Ok(s)
    }
}
