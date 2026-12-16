//! What the server says: the welcome, chunks, edits, other players, poses, the weather.

use super::*;

impl WorldClient {
    /// Sends an editor's entity message (a Put, a Remove) through the same link as the rest.
    pub(crate) fn send_entity(&self, m: &ToServer) {
        self.send(m);
    }

    /// The link is up and the world has finished sending itself: an edit sent now can arrive.
    pub(crate) fn linked(&self) -> bool {
        self.ready && self.link.is_some()
    }

    /// The server's hearts (`ToClient::Health`): kept as `health`, with hp capped at max. A max of
    /// 0 or over [`vox_core::health::MAX_HP`] is network input we do not trust, so it is dropped.
    pub(crate) fn health_said(&mut self, hp: u8, max: u8) {
        if (1..=vox_core::health::MAX_HP).contains(&max) {
            self.health = Some((hp.min(max), max));
        }
    }

    /// A player's pose (`ToClient::Pose`), stored with the player's offset to this tile added
    /// (`Elsewhere`), so a player across the edge is placed where they stand on the planet.
    fn take_pose(&mut self, player: u32, p: Placed, now: f64) {
        if let Some(o) = self.others.get_mut(&player) {
            let tick = p.pose.tick;
            let at = Vec3::from(p.at) + o.offset;
            o.stream.push(p.pose, now);
            let i = o.places.partition_point(|q| q.0 < tick);
            o.places.insert(i, (tick, at, p.yaw));
            while o.places.len() > 120 {
                o.places.pop_front();
            }
        }
    }
}

impl WorldClient {
    /// Whether the world's blocks are not known yet, so nothing it sent after its `Packs` may be
    /// used: a load of its packs, or of the base set, is running.
    pub(crate) fn packs_wait(&self) -> bool {
        matches!(&self.pack_job, Some(PackJob { then: Then::Join(_) | Then::Base, .. }))
    }

    /// Forget a load and what was held back for it (the link it was for is gone).
    pub(super) fn pack_reset(&mut self) {
        if self.packs_wait() || self.travel_pending() {
            self.pack_job = None;
        }
        self.deferred.clear();
    }

    /// Starts getting `wants`. A list the loader will not take is the same as a pack that can't
    /// be had.
    pub(super) fn start_pack_job(&mut self, wants: Vec<crate::packs::Want>, then: Then) {
        let loader = if matches!(then, Then::Base) {
            None
        } else {
            match crate::packs::Loader::new(wants, crate::packs::directory(), self.now()) {
                // a portal's ticket runs out soon: its fetch gets less time than a join's
                Ok(l) if matches!(then, Then::Travel(_)) => Some(l.within(crate::packs::TRAVEL_S)),
                Ok(l) => Some(l),
                Err(why) => return self.pack_failed(then, why),
            }
        };
        self.pack_job = Some(PackJob { loader, then });
    }

    /// A load ended without the packs: say why, and either refuse the world (it is joined, and
    /// its blocks can't be drawn) or stay put (a portal's world, or only a prefetch).
    fn pack_failed(&mut self, then: Then, why: String) {
        match then {
            Then::Join(_) | Then::Base => self.refuse_world(why),
            Then::Travel(_) => {
                crate::note!("[world] the way is closed: {why}");
                self.notice(why);
            }
            Then::Warm => crate::note!("[world] packs for the next world not fetched: {why}"),
        }
    }

    /// The world's `Packs` came: refuse a list that is not sane, reuse the blocks built for the
    /// same list, or start the load. Returns whether the world was refused here and now, so the
    /// caller drops the rest of the batch: a chunk after it would be meshed against the wrong
    /// palette, and a `Ready` would undo the refusal.
    pub(super) fn packs_arrived(&mut self, required: Vec<PackRef>, local: &crate::blocks::Palette) -> bool {
        self.pack_stale = false;
        if !vox_core::wire::sane_packs(&required) {
            self.refuse_world("This world sent a list of packs this game can't read".into());
            return true;
        }
        if let Some(a) = self.pack_active.as_ref().filter(|a| a.refs == required) {
            // the same packs as the last world: the blocks are built already
            let names = a.names.clone();
            self.use_merged_names(names, local);
            return false;
        }
        let wants = required.iter().map(crate::packs::Want::from).collect();
        self.start_pack_job(wants, Then::Join(required));
        // a load that started is still there; one the loader would not take was refused
        self.pack_job.is_none()
    }

    /// Whether `m` waits for the packs: while they load, the link's data does, in order. Its
    /// statuses do not: a reconnect's "Connected" must say hello at once (`on_status`).
    pub(super) fn holds(&self, m: &Incoming) -> bool {
        // "Closed" waits too: it follows the far end's Bye, which may be among the held Data, and
        // must not overtake it (the Bye says whether to redial)
        let held_kind = match m {
            Incoming::Data(_) => true,
            Incoming::Status(s) => s == "Closed",
        };
        held_kind && self.packs_wait()
    }

    /// Hold back what the link said while the packs load, in order. Past [`HELD_MAX`] bytes the
    /// world is refused: a server must not make the client keep an unbounded queue.
    pub(super) fn hold(&mut self, held: impl Iterator<Item = Incoming>) {
        self.deferred.extend(held);
        let bytes: usize = self.deferred.iter().map(|m| match m {
            Incoming::Status(s) => s.len(),
            Incoming::Data(b) => b.len(),
        }).sum();
        if bytes > HELD_MAX {
            self.refuse_world("This world sent too much before its packs were here".into());
        }
    }

    /// Leave a world whose blocks can't be drawn, with `why` on screen. The link is dropped, so
    /// nothing more of the world is taken in. After a portal, the status turns the trip back
    /// (`travel_check`): `back` is where you came from, kept past the Welcome for this; otherwise
    /// the player stays here, told, until they join again.
    pub(super) fn refuse_world(&mut self, why: String) {
        crate::note!("[world] not joining {}: {why}", self.world);
        self.pack_job = None;
        self.deferred.clear();
        self.ready = false;
        self.link = None;
        self.session.link_dropped();
        // a crossing being timed ends here, not at a later Ready
        self.cross_times = None;
        if self.travel.is_none() {
            self.travel = self.back.take();
        }
        self.back = None;
        self.status = if self.travel.is_some() { format!("Can't reach the world: {why}") } else { why.clone() };
        self.notice(why);
    }

    /// Takes in what the loader has, each frame, and when it is done builds the blocks (before a
    /// chunk is meshed: `receive` holds the link's messages back until then) or acts on the
    /// failure. See [`crate::packs`].
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pack_step(
        &mut self,
        net: &mut dyn crate::packs::Fetcher,
        store: &mut dyn crate::packs::Store,
        blocks: &mut crate::blocks::Blocks,
        images: &mut Assets<Image>,
        mats: &mut Assets<StandardMaterial>,
        block_mats: &mut Assets<crate::blocks::BlockMaterial>,
        water_mats: &mut Assets<crate::blocks::WaterMaterial>,
    ) {
        use crate::packs::Poll;
        let now = self.now();
        let Some(job) = self.pack_job.as_mut() else { return };
        let loaded = match job.loader.as_mut().map(|l| l.poll(net, store, now)) {
            None => Ok(Vec::new()),
            Some(Poll::Pending) => return,
            Some(Poll::Done(l)) => Ok(l),
            Some(Poll::Failed(why)) => Err(why),
        };
        let Some(PackJob { then, .. }) = self.pack_job.take() else { return };
        let loaded = match (loaded, then) {
            (Err(why), then) => return self.pack_failed(then, why),
            (Ok(l), then) => (l, then),
        };
        match loaded {
            (l, Then::Join(refs)) => {
                if let Err(why) = self.pack_build(&refs, &l, blocks, images, mats, block_mats, water_mats) {
                    self.refuse_world(why);
                } else {
                    self.pack_active = Some(ActivePacks { refs, names: self.names.clone() });
                }
            }
            (_, Then::Base) => {
                if let Err(why) = self.pack_build(&[], &[], blocks, images, mats, block_mats, water_mats) {
                    self.refuse_world(why);
                } else {
                    self.pack_active = None;
                }
            }
            (_, Then::Travel(t)) => {
                let (url, ticket, a) = *t;
                self.ticket = ticket;
                self.travel(&url, a);
            }
            (_, Then::Warm) => crate::note!("[world] the next world's packs are here"),
        }
    }

    /// Builds the blocks for `refs` and their loaded packs (none: the base set), and gives the
    /// client the merged names.
    #[allow(clippy::too_many_arguments)]
    fn pack_build(
        &mut self,
        refs: &[PackRef],
        loaded: &[crate::packs::Loaded],
        blocks: &mut crate::blocks::Blocks,
        images: &mut Assets<Image>,
        mats: &mut Assets<StandardMaterial>,
        block_mats: &mut Assets<crate::blocks::BlockMaterial>,
        water_mats: &mut Assets<crate::blocks::WaterMaterial>,
    ) -> Result<(), String> {
        let base = crate::files::read_string(&crate::files::base().join("data/blocks.json")).ok_or("The game's own blocks can't be read")?;
        // the base is the expanded palette, as the server's is: the bases, then every shape variant
        let shapes = crate::files::read_string(&crate::files::base().join("data/shapes.json")).ok_or("The game's own shapes can't be read")?;
        let base_names = vox_core::palette_names_with(&base, &shapes).map_err(|e| format!("The game's own blocks can't be read: {e}"))?;
        let fail = |e: String| format!("This world's packs don't fit together: {e}");
        let (merged, sources) = crate::packs::merge_loaded(&base, &base_names, refs, loaded).map_err(fail)?;
        blocks.rebuild(&merged, sources, images, mats, block_mats, water_mats).map_err(|e| format!("This world's blocks can't be built: {e}"))?;
        let palette = blocks.palette.as_ref().ok_or("This world's blocks can't be built")?;
        // the server's ids are the Welcome's (base) names then its packs'; only this client's own
        // base list can stand in for them if it is the same list (else ids would draw as other
        // blocks). With no packs the Welcome's names stand, as for any world
        if refs.is_empty() {
            let names = self.names.clone();
            self.use_merged_names(names, palette);
        } else if merged.names.starts_with(&self.names) {
            self.use_merged_names(merged.names, palette);
        } else {
            return Err("This game's blocks are not the ones this world was built with".into());
        }
        Ok(())
    }
}

/// A planet tile's forcing for its weather, as the server attaches it (`vox-server`'s
/// `planet_forcing`): the planet's sky (the source's, made with the planet) over the grid, the
/// corner at the tile's origin plus the grid's origin (metres, as blocks), and the planet's time now
/// less the keyframe's weather time, so `t0 + time` is now.
fn planet_forcing(
    planet: &std::sync::Arc<vox_core::planet::Planet>,
    sky: &std::sync::Arc<dyn vox_core::planet::PlanetWeather>,
    origin: [i32; 2],
    grid_origin: [f32; 2],
    weather_time: f64,
) -> vox_core::weather::Forcing {
    let grid = |m: f32| (m / vox_core::BLOCK_M).round() as i32;
    let unix_s = crate::outdoors::wall_unix_s();
    vox_core::weather::Forcing {
        sky: sky.clone(),
        corner: [origin[0].saturating_add(grid(grid_origin[0])), origin[1].saturating_add(grid(grid_origin[1]))],
        t0: vox_core::planet::planet_time(&planet.params, unix_s) - weather_time,
        every: 10.0,
    }
}

/// Apply the server's state changes to the confirmed world. A change is kept only when its chunk is
/// held: a state for a chunk this client doesn't hold has nothing to sit on, and the chunk's own
/// states come with the chunk when it arrives. A cell past the world's bounds is kept too: on a
/// planet tile the ground there is the neighbouring tile's, streamed and drawn like the rest (the
/// server refuses edits there, not the states). Returns each kept change as (cell, kind, value
/// before, value after); a kind this build doesn't know is skipped.
fn apply_state_changes(view: &mut View, changes: &[vox_core::state::StateChange]) -> Vec<(vox_core::world::Cell, vox_core::state::Kind, u16, u16)> {
    let mut applied = Vec::new();
    for ch in changes {
        let Some(kind) = vox_core::state::Kind::from_u8(ch.kind) else { continue };
        if view.confirmed.chunk(ChunkKey::of(ch.cell)).is_none() {
            continue;
        }
        let old = view.confirmed.state(ch.cell, kind);
        view.confirmed.apply_state_change(ch);
        applied.push((ch.cell, kind, old, view.confirmed.state(ch.cell, kind)));
    }
    applied
}

impl WorldClient {
    /// What a Hello or a Promote carries: your name, what you look like, and the token: the
    /// crossing's ticket (good for the world it is for, once) if there is one, else the sign-in
    /// token, which only goes where you signed in (a portal can lead to any host).
    fn hello_fields(&mut self, av: &crate::LocalAvatar) -> (String, Vec<u8>, Option<String>) {
        let hello = proto::Hello {
            version: proto::VERSION,
            name: self.name.clone(),
            model: av.model.clone(),
            nodes: self.rig.as_ref().map_or(0, |r| r.1.hash),
        };
        let avatar = postcard::to_stdvec(&hello).unwrap_or_default();
        let here = self.url.as_deref().map(url_host);
        let token = match self.ticket.take() {
            Some(t) => Some(t),
            None if here == self.token_host => self.token.clone(),
            None => None,
        };
        (self.name.clone(), avatar, token)
    }

    /// The link is up for us (a socket said Connected, or a promoted one took over): the wait for
    /// the world's Ready starts, and what the last connection granted is forgotten.
    fn link_connected(&mut self) {
        // the wait for the world's Ready starts now (`no_ready_check`)
        let now = self.now();
        if let Some(c) = self.cross_times.as_mut()
            && c.open.is_none()
        {
            c.open = Some(now);
        }
        self.session.connected(now);
        self.granted_radius = None;
        self.granted_rings = None;
        // the rights are the last connection's until the server says them again
        self.rights = None;
        self.forget_view();
        // a new connection may be another world: its far tiles are not these (a
        // crossing's were prepared in its own frame, and stay)
        if !self.crossing_scene() {
            self.far.clear();
        }
    }

    /// A crossing that kept the prepared watcher's socket (`travelled`): it is up already, so
    /// there is no Connected to wait for and no Hello to send. Promote it with the ticket, then
    /// the view (the server takes the Promote first on a watcher's socket). A promoted socket that
    /// closes or says Bye before its Welcome ends the trip as any refused crossing does.
    pub(super) fn send_promote(&mut self, av: &crate::LocalAvatar) {
        self.link_connected();
        let (name, avatar, token) = self.hello_fields(av);
        self.status = "Connected".into();
        self.session.greet();
        self.send(&ToServer::Promote { protocol: PROTOCOL, name, avatar, token });
        let path = self.cross_times.as_ref().map(|c| c.path.clone()).unwrap_or_default();
        self.stat_event("promote", path);
        if let Some(v) = self.stream() {
            self.send(&ToServer::View(v));
        }
    }

    /// Take in what the watched far side sends (a second link, see [`WorldClient::prepare`]): its
    /// welcome, chunks, their states and far tiles are kept; everything else is ignored. The
    /// watcher is asked for a view when its link comes up (the world answers a watcher from the
    /// view it sends before its Watch, and may send nothing after). `far_cap` is the far field's
    /// byte budget, None when it is off. Dropped after [`PREPARED_FOR`] without a crossing.
    pub(crate) fn drain_prepared(&mut self, now: f64, far_cap: Option<usize>) {
        let view = self.prepared.as_ref().map(|p| prepared_view(self.body.pos, self.velocity, &p.frame, self.stream_radius, self.far_rings, self.far_budget_kbps));
        let at = self.body.pos;
        let Some(p) = self.prepared.as_mut() else { return };
        if prepared_expired(p.since, now) {
            crate::note!("[world] {} was not crossed to: dropped", p.url);
            self.prepared = None;
            return;
        }
        p.far.set_centre(vox_core::octree::tile_of(p.frame.point(at).map(|v| v.floor() as i32)));
        let mut bye = false;
        for m in p.link.drain() {
            bye |= take_prepared(p, m, view, far_cap);
        }
        if bye {
            self.prepared = None;
        }
    }

    /// The mesh and the lights follow the confirmed states that changed. A char or snow change
    /// remeshes the cell's chunk (the opaque mesh shows them); burning is the fire overlay's, and
    /// a burning cell is a light while it burns.
    /// Returns whether a burning cell changed (the fire on screen may have too).
    fn states_changed(&mut self, applied: &[(vox_core::world::Cell, vox_core::state::Kind, u16, u16)]) -> bool {
        for &(cell, kind, old, new) in applied {
            if state_marks(old, new, kind) {
                self.dirty.insert(ChunkKey::of(cell));
            }
            if kind == vox_core::state::Kind::Burning {
                let block = self.light_kind(self.view.confirmed.get(cell));
                set_burning_light(&mut self.lights, cell, new > 0, block);
            }
        }
        burns_in(applied)
    }

    /// A chunk's states came, after its chunk: its burning cells are fire lights, and any char or
    /// snow means the chunk's mesh must show them (it may have been meshed before they came).
    /// Returns whether it brought fire (the fire on screen may have changed).
    fn chunk_states_arrived(&mut self, key: ChunkKey) -> bool {
        let Some(s) = self.view.confirmed.states(key) else { return false };
        let (fire, remesh) = arrival_marks(s, key);
        let burns = !fire.is_empty();
        for cell in fire {
            self.lights.insert(cell, LightKind::Fire);
        }
        if remesh {
            self.dirty.insert(key);
        }
        burns
    }
}

/// A cell's light for its burning state: a fire light while it burns; put out, the light its block
/// is (`block_light`, none for a plain block), so a lamp stays one.
fn set_burning_light(lights: &mut HashMap<[i32; 3], LightKind>, cell: vox_core::world::Cell, burning: bool, block_light: Option<LightKind>) {
    lights.remove(&cell);
    if burning {
        lights.insert(cell, LightKind::Fire);
    } else if let Some(k) = block_light {
        lights.insert(cell, k);
    }
}

/// Whether any of these applied changes is a burning state.
fn burns_in(applied: &[(vox_core::world::Cell, vox_core::state::Kind, u16, u16)]) -> bool {
    applied.iter().any(|&(_, kind, _, _)| kind == vox_core::state::Kind::Burning)
}

/// What a chunk's arriving states mean: its burning cells (the fire lights) and whether its mesh
/// must show them (any char, snow, wet or charged).
fn arrival_marks(s: &vox_core::state::ChunkStates, key: ChunkKey) -> (Vec<vox_core::world::Cell>, bool) {
    let mut fire = Vec::new();
    let mut remesh = false;
    for (idx, kind, value) in s.iter() {
        match kind {
            vox_core::state::Kind::Burning if value > 0 => fire.push(crate::fire_draw::cell_of(key, idx)),
            vox_core::state::Kind::Char | vox_core::state::Kind::Snow | vox_core::state::Kind::Wet | vox_core::state::Kind::Charged if value > 0 => remesh = true,
            _ => {}
        }
    }
    (fire, remesh)
}

/// One thing a prepared world's watcher link brought in. Returns whether the far side said Bye.
/// "Connected" opens the view and the watch and marks the link up; any other status means the
/// socket is gone (vox-link redials, and the server makes a new watcher), so the link is not up and
/// not welcomed until the new watcher's Welcome, though the chunks held stay.
pub(super) fn take_prepared(p: &mut Prepared, m: Incoming, view: Option<wire::View>, far_cap: Option<usize>) -> bool {
    match m {
        Incoming::Status(s) if s == "Connected" => {
            p.up = true;
            if let Some(v) = view {
                p.link.send(wire::encode(&ToServer::View(v)));
            }
            p.link.send(wire::encode(&ToServer::Watch { protocol: PROTOCOL }));
        }
        Incoming::Status(_) => {
            p.up = false;
            p.welcomed = false;
        }
        Incoming::Data(b) => {
            let Ok(msg) = wire::decode::<ToClient>(&b) else { return false };
            match msg {
                ToClient::Welcome { palette, bounds, settings, .. } => {
                    p.world = vox_core::World::new(bounds, palette.len() as u16);
                    p.names = palette;
                    p.settings = serde_json::from_str(&settings).unwrap_or(serde_json::Value::Null);
                    p.welcomed = true;
                }
                ToClient::Chunk { key, version, data } if p.welcomed && (p.world.chunk_count() < PREPARED_CHUNKS_MOST || p.world.chunk(key).is_some()) => {
                    if let Ok(c) = Chunk::decode(&data, version) {
                        p.world.put_chunk(key, c);
                        p.chunks += 1;
                    }
                }
                // only for a chunk the prepared world holds: states for ground it does not have
                // would wait in the store for a chunk that never comes
                ToClient::ChunkState { key, data } if p.welcomed && p.world.chunk(key).is_some() => {
                    if let Ok(st) = vox_core::state::ChunkStates::decode(&data) {
                        p.world.put_states(key, st);
                    }
                }
                // edits and state changes keep the held chunks current: a promoted link's server
                // does not send them again. For a chunk not held there is nothing to change, and
                // the chunk comes with the edit in it when it arrives.
                ToClient::Edits(list) if p.welcomed => {
                    for a in list {
                        if p.world.chunk(ChunkKey::of(a.cell)).is_some() {
                            p.world.set(a.cell, a.block);
                        }
                    }
                }
                ToClient::State(changes) if p.welcomed && wire::sane_changes(&changes) => {
                    for ch in &changes {
                        if p.world.chunk(ChunkKey::of(ch.cell)).is_some() {
                            p.world.apply_state_change(ch);
                        }
                    }
                }
                ToClient::FarTile { key, depth, bytes } if p.welcomed => {
                    if let Some(cap) = far_cap {
                        let _ = p.far.ingest(key, depth, &bytes, p.names.len() as u16, cap);
                    }
                }
                ToClient::Bye { .. } => return true,
                _ => {}
            }
        }
    }
    false
}

/// What the link's status says. "Connected" opens the view and says hello (or watches). Anything
/// else means the socket is gone: nothing but a hello goes out until the next "Connected", and the
/// data held from that socket goes (the world sends its packs again on the new one). Kept out of
/// `receive` so a test can run it without the frame's systems.
pub(super) fn on_status(w: &mut WorldClient, av: &crate::LocalAvatar, s: String) {
    // the session record's events: the link's own statuses (the kinds are `perf::EventKind`'s)
    let kind = match s.as_str() {
        "Connected" => Some("connected"),
        "Reconnecting" => Some("reconnecting"),
        "Closed" => Some("closed"),
        _ => None,
    };
    if let Some(k) = kind {
        w.stat_event(k, s.clone());
    }
    // "Closed" is the end of a link after a goodbye: it is not a status to show, and the redial
    // (or the reason) it leads to is set by `link_closed`
    if s == "Closed" {
        w.link_closed();
        return;
    }
    if s == "Connected" {
        w.link_connected();
        // the one View that goes out ahead of Hello: raw, as `send` holds everything but
        // Hello back until Hello has gone (the server takes one View before its Hello)
        if let Some(v) = w.stream()
            && let Some(l) = &w.link
        {
            l.send(wire::encode(&ToServer::View(v)));
        }
    }
    if s == "Connected" && w.watch {
        w.send(&ToServer::Watch { protocol: PROTOCOL });
        w.session.greet();
    } else if s == "Connected" {
        // say hello with what you look like
        let (name, avatar, token) = w.hello_fields(av);
        w.send(&ToServer::Hello { protocol: PROTOCOL, name, avatar, token, resume: None });
        w.session.greet();
        w.stat_event("hello", "");
    } else {
        // the link is not up for us (connecting, dropped, reconnecting): nothing but
        // Hello goes out on it until it says Connected again
        w.session.link_dropped();
        // the data held while the packs loaded came from the socket that is gone; the new
        // socket's data comes after its Connected, and the world sends its packs again
        w.deferred.clear();
        // (a crossing walks on while its link connects: `travel_check` ends that)
        if !w.crossing_scene() {
            w.ready = false;
        }
    }
    w.status = s;
}

/// Connect, and take in what the server sends.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn receive(
    mut w: ResMut<WorldClient>,
    av: Res<crate::LocalAvatar>,
    mut blocks: ResMut<crate::blocks::Blocks>,
    assets: Res<AssetServer>,
    mut block_assets: crate::blocks::BlockAssets,
    mut entities: ResMut<crate::entities::WorldEntities>,
    mut editor: Option<ResMut<crate::editor::EditorOutbox>>,
    mut editing: Option<ResMut<crate::editor::EditorState>>,
    mut commands: Commands,
    detail: Option<Res<crate::detail::Detail>>,
    mut far_note_at: Local<f64>,
    mut state_note_at: Local<f64>,
    mut fire_dirty: ResMut<crate::fire_draw::FireDirty>,
    // optional: a client without the pack driver (vox_avatar) has no resource for it
    mut worlds: Option<ResMut<crate::signed_packs::WorldPacks>>,
    // optional, and one parameter (a system takes at most 16): the working blocks' sounds
    // (works_sound.rs) and the steam of a fire put out in water or of ice a reaction melts
    // (fire_draw.rs) are a client thing, not vox_avatar's; nothing on the wire
    // (and the agents in view, agents.rs: their queue is kept here, nothing on the wire)
    client_fx: (Option<ResMut<crate::works_sound::WorksSounds>>, Option<ResMut<crate::fire_draw::Steam>>, Option<ResMut<crate::agents::AgentViews>>),
    mut chunk_t: Query<&mut Transform, With<ChunkMesh>>,
) {
    let (mut works, mut steam, mut agents) = client_fx;
    // how far this device sees (its profile can change: the page picks one for a phone)
    let d = crate::detail::Detail::of(detail.as_deref());
    let radius = super::stream_radius(d.view_m);
    if w.stream_radius != radius {
        w.stream_radius = radius;
        w.forget_view();
    }
    // the far field: coarser rings and a quarter of the budget (the rest is for chunks); nothing
    // when it is off, and then what was kept goes too (vox-cti.13)
    let (rings, kbps) = if d.far { (d.lod_rings, d.far_kbps * 4) } else { (0, 0) };
    if w.far_rings != rings || w.far_budget_kbps != kbps {
        w.far_rings = rings;
        w.far_budget_kbps = kbps;
        w.forget_view();
    }
    if !d.far {
        w.far.clear();
    }
    if !w.active() {
        w.prepared = None;
        return;
    }
    // the far store keeps what is nearest the player when it runs out of room
    let here = vox_core::octree::tile_of(w.body.pos.map(|v| v.floor() as i32));
    w.far.set_centre(here);
    // a connected link whose world never said Ready is joined again (vox-hdn.5); before the packs
    // and the palette below, so a world that never got them is covered too
    let at = w.now();
    w.no_ready_check(at);
    // packs being fetched: take in what has come, and build the blocks when all are here
    if w.pack_job.is_some() {
        let a = &mut block_assets;
        w.pack_step(&mut crate::packs::Net, crate::packs::platform_store().as_mut(), &mut blocks, &mut a.images, &mut a.mats, &mut a.block_mats, &mut a.water_mats);
    }
    let Some(local) = blocks.palette.as_ref() else { return };
    // a link that is down: connect when a redial is due, or when nothing says why it is down (a
    // final Bye's reason stays on screen until Respawn)
    if w.link.is_none() {
        let d = w.session.dial_due(w.now(), w.status.is_empty());
        if d.due {
            crate::note!("[world] redialling {} (try {})", w.world, w.session.redials());
            w.status.clear();
        }
        if d.connect {
            w.connect();
        }
    }
    #[cfg(target_arch = "wasm32")]
    web_link::pump();
    let far_cap = d.far.then_some(d.far_mb as usize * 1024 * 1024);
    let at = w.now();
    w.drain_prepared(at, far_cap);
    // what a load of packs held back comes first
    let mut msgs: Vec<Incoming> = std::mem::take(&mut w.deferred);
    match &w.link {
        Some(l) => msgs.extend(l.drain()),
        None => {
            w.deferred = msgs;
            return;
        }
    }
    let now = w.now();
    // a burst of chunks (a join, a fast walk) is taken in over several frames, not in one: what the
    // frame's share (the device's meshing budget) has no time for waits, in order, for the next. As
    // with the packs (`holds`), only the link's data and its "Closed" wait; its other statuses are
    // taken at once (a reconnect's "Connected" must say hello, and a dropped link forgets the data)
    let taken_in = Instant::now();
    let share = std::time::Duration::from_millis(u64::from(d.mesh_budget_ms));
    let (mut handled, mut deferring) = (0usize, false);
    for m in msgs {
        // the world's blocks are not known until its packs are here: nothing it said after
        // `Packs` is used before then (content-packs.md, g). Its statuses are not held: a
        // reconnect's hello must go at once, or the world gives up on the socket (vox-hdn.3)
        if w.holds(&m) {
            w.hold(std::iter::once(m));
            // refused for holding too much: what is left came from the link that is gone
            if w.link.is_none() {
                break;
            }
            continue;
        }
        let waits = match &m {
            Incoming::Data(_) => true,
            Incoming::Status(s) => s == "Closed",
        };
        if waits && (deferring || (handled > 0 && taken_in.elapsed() >= share)) {
            deferring = true;
            w.deferred.push(m);
            continue;
        }
        handled += 1;
        match m {
            Incoming::Status(s) => on_status(&mut w, &av, s),
            Incoming::Data(b) => {
                let Ok(msg) = wire::decode::<ToClient>(&b) else { continue };
                // no `Packs` came after this Welcome, so the world has none: the base set goes back
                // before its first chunk
                if w.pack_stale
                    && matches!(msg, ToClient::Chunk { .. } | ToClient::ChunkState { .. } | ToClient::Ready | ToClient::FarTile { .. } | ToClient::Edits(_) | ToClient::State(_))
                {
                    w.pack_stale = false;
                    w.start_pack_job(Vec::new(), Then::Base);
                    // the rest of the batch goes on: its data is held by `holds`, its statuses are not
                    w.hold(std::iter::once(Incoming::Data(b)));
                    if w.link.is_none() {
                        break;
                    }
                    continue;
                }
                // (counted once, here: a batch held for the packs above was not taken in yet)
                w.stats.bytes_in += b.len() as u64;
                w.stats.total.bytes_in += b.len() as u64;
                match msg {
                    // the packs are held to the rules here, so a Welcome with a list the client
                    // would refuse is dropped like any bad message; then they go to WorldPacks
                    ToClient::Welcome { you, world, palette, block_size, bounds, spawn, settings, name, signed_packs } => {
                        if !wire::sane_signed_packs(&signed_packs) {
                            continue;
                        }
                        w.name = name;
                        // a new world (or the same one again): the last one's agents are not in it
                        if let Some(views) = agents.as_mut() {
                            views.clear(&mut commands);
                        }
                        // the signed packs this world names: the driver fetches them (signed_packs.rs, R4.5)
                        if let Some(wp) = worlds.as_mut() {
                            wp.0 = signed_packs;
                        }
                        // the editor (edit mode only) hears the world it is in, and its palette
                        // and what it told the page of the last world no longer holds. A rejoin of
                        // the same world keeps the author's build undo (the server restores it)
                        if let Some(st) = editing.as_mut() {
                            st.reset(&world);
                        }
                        if let Some(out) = editor.as_mut() {
                            out.0.push(crate::editor::bridge::Event::Ready { world: world.clone(), palette: palette.clone() });
                        }
                        // a crossing keeps its chunks and their meshes (moved through its frame
                        // when it came); anything else starts with none
                        w.stat_event("welcome", world.clone());
                        let now = w.now();
                        if let Some(c) = w.cross_times.as_mut()
                            && c.welcome.is_none()
                        {
                            c.welcome = Some(now);
                        }
                        let crossing = w.take_crossing();
                        if crossing.is_none() {
                            for (_, e) in w.meshes.drain() {
                                commands.entity(e).try_despawn();
                            }
                            // (the world left behind is not one to cross to)
                            w.prepared = None;
                        }
                        let others: Vec<_> = w.others.drain().filter_map(|(_, o)| o.entity).collect();
                        for e in others {
                            commands.entity(e).try_despawn();
                        }
                        // the camera a crossing carries is not the world's starting one
                        let carried = (w.yaw, w.cam_yaw, w.zoom, w.zoom_now, w.move_yaw);
                        w.welcome(you, world, palette, block_size, bounds, spawn, local, crossing);
                        w.pack_stale = w.pack_active.is_some();
                        w.settings = Some(serde_json::from_str(&settings).unwrap_or(serde_json::json!({})));
                        let set = w.settings.clone().unwrap_or_default();
                        w.biomes.source = vox_core::biome::Source::from_settings(&set);
                        // the endless floor, fixed cameras, the camera's starting angle and the block bar
                        w.apply_settings(&set, true);
                        if crossing == Some(true) {
                            (w.yaw, w.cam_yaw, w.zoom, w.zoom_now, w.move_yaw) = carried;
                        }
                        w.settings_seen = Some(settings_key(&set));
                        w.focus = None;
                        // the last world's entities are gone; this world's come in Entities
                        entities.clear();
                        // Welcome carries the settings itself, so the flag clear() just set
                        // does not need a second apply
                        entities.settings_changed = false;
                        // its portals (from the settings, until its entities say otherwise);
                        // and if you came through one, where you come out
                        w.portals = crate::portals::parse(&set);
                        // how far this world sends round you: drop chunks where it forgets them
                        w.grant(&set);
                        // the last world's far tiles hold its palette's ids, not this one's (a
                        // crossing's hold this one's: they were prepared from it)
                        if crossing.is_none() {
                            w.far.clear();
                        }
                        w.edges = set["atlas"]["edges"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|e| e.as_str()).take(4).map(String::from).collect())
                            .unwrap_or_default();
                        // a world whose settings name a way down (orbit's descent) asks at its bottom too
                        if set.get("down").is_some() {
                            w.edges.push("down".into());
                        }
                        w.portals_gen = w.portals_gen.wrapping_add(1);
                        // a Welcome that ends a trip (its travel was set by `travel`) is the arrival
                        if w.travel.is_some() {
                            let name = w.world.clone();
                            w.stat_event("travel-end", name);
                        }
                        w.back = w.travel.take();
                        // a join or rejoin has no arrival of its own: an old one's step must not run here
                        // (arrive() sets it again when there is one)
                        if crossing != Some(true) {
                            w.arrived_at = None;
                        }
                        if let Some(a) = w.arrival.take()
                            && crossing != Some(true)
                        {
                            w.arrive(a);
                        }
                        w.status = format!("Loading {}", w.world);
                    }
                    ToClient::Chunk { key, version, data } => match Chunk::decode(&data, version) {
                        Ok(c) => {
                            w.stats.chunks_in += 1;
                            w.stats.total.chunks_in += 1;
                            // the first chunk of a crossing: its time, once, for the crossing's line
                            let now = w.now();
                            let first = match w.cross_times.as_mut() {
                                Some(t) if t.first_chunk.is_none() => {
                                    t.first_chunk = Some(now);
                                    true
                                }
                                _ => false,
                            };
                            if first {
                                w.stat_event("first-chunk", String::new());
                            }
                            // note its lamps and fires
                            w.note_chunk_lights(key, &c);
                            w.view.chunk(key, c);
                            // the blocks are new, so the light this client held for them is not
                            // theirs: back to open until the server sends the light for this version
                            w.chunk_replaced(key);
                            w.dirty.insert(key);
                            // a neighbour's faces against this chunk may come or go. One whose mesh
                            // had none has no block on that side that faced the gap (it would have
                            // drawn a face there), so this chunk cannot change it: it is left
                            for d in super::chunks::SIDES {
                                let j = ChunkKey([0, 1, 2].map(|i| key.0[i].saturating_add(d[i])));
                                if w.faces_or_job(j) {
                                    w.dirty.insert(j);
                                }
                            }
                        }
                        Err(e) => crate::note!("[world] bad chunk {key:?}: {e}"),
                    },
                    ToClient::Ready => {
                        w.came_up();
                        w.stat_event("ready", "");
                        // every entity has arrived (they come before Ready): the editor's page gets them all as
                        // its first Entities event, and hears of nothing before it
                        if let Some(st) = editing.as_mut() {
                            st.ready();
                        }
                        // a new world has nothing selected yet: tell the page so its selection is cleared
                        if let Some(out) = editor.as_mut() {
                            out.0.push(crate::editor::bridge::Event::Selected { entity: None });
                        }
                        w.ready = true;
                        w.back = None;
                        w.status = format!("In {}", w.world);
                        crate::note!("[world] in {}: {} blocks", w.world, w.view.confirmed.count());
                        // a crossing's times, logged once (the record is dropped with it)
                        if let Some(t) = w.cross_times.take() {
                            let now = w.now();
                            crate::note!("{}", t.line(now));
                        }
                    }
                    ToClient::Edits(list) => {
                        let me = w.you.unwrap_or(u32::MAX);
                        for a in list {
                            // the confirmed block before this edit: a toggle is one variant to another
                            let before = w.view.confirmed.get(a.cell);
                            match w.light_kind(a.block) {
                                Some(k) => {
                                    w.lights.insert(a.cell, k);
                                }
                                None => {
                                    w.lights.remove(&a.cell);
                                }
                            }
                            if let Some(c) = w.view.applied(&a, me) {
                                w.mark(c);
                                // a top's sky bit reads the 24 blocks above it, so the tops up to 24
                                // blocks below this edit are in the chunks at its own y - 1 and y - 24
                                w.dirty.insert(ChunkKey::of([c[0], c[1] - 1, c[2]]));
                                w.dirty.insert(ChunkKey::of([c[0], c[1] - 24, c[2]]));
                                // a water top's depth reads 16 blocks down, so the tops up to 16 blocks
                                // above this edit are in the chunk at its own y + 16 (docs/design/water.md section 8).
                                // A depth corner also reads the column beside it, so on a chunk's edge the
                                // chunk beside that one at y + 16 is dirty too (`touched`)
                                w.dirty.extend(ChunkKey::touched([c[0], c[1] + 16, c[2]]));
                                fire_dirty.bump();
                                if let Some(s) = steam.as_mut() {
                                    let (was, is) = (crate::fire_draw::name_of(local, before), crate::fire_draw::name_of(local, a.block));
                                    if crate::fire_draw::melt_steam(a.player, was, is) {
                                        s.note(a.cell);
                                    }
                                }
                            }
                            if let Some(q) = works.as_mut() {
                                q.note(local, a.cell, before, a.block);
                            }
                        }
                    }
                    ToClient::Refused { id, why } => {
                        if let Some(c) = w.view.refused(id) {
                            w.mark(c);
                        }
                        w.refused += 1;
                        w.notice(why.to_string());
                    }
                    ToClient::Joined { player, name, avatar } => {
                        let model = postcard::from_bytes::<proto::Hello>(&avatar)
                            .ok()
                            .map(|h| h.model)
                            .filter(|m| m.ends_with(".glb") && !m.contains("..") && !m.starts_with('/'))
                            .unwrap_or_else(|| av.fallback.clone());
                        let e = commands
                            .spawn((
                                Remote::world_player(model.clone(), assets.load::<Gltf>(model)),
                                Transform::from_translation(Vec3::new(0.0, -1000.0, 0.0)),
                                Visibility::default(),
                                Name::new(format!("player {name}")),
                            ))
                            .id();
                        if let Some(old) = w.joined(player, name, e) {
                            commands.entity(old).try_despawn();
                        }
                    }
                    ToClient::Left { player } => {
                        if let Some(e) = w.left(player) {
                            commands.entity(e).try_despawn();
                        }
                    }
                    ToClient::Pose { player, blob } => {
                        let Ok(p) = postcard::from_bytes::<Placed>(&blob) else { continue };
                        if !p.at.iter().all(|v| v.is_finite()) || !p.yaw.is_finite() {
                            continue;
                        }
                        w.take_pose(player, p, now);
                    }
                    // protocol 18 (docs/design/planet-edges.md): a player on the tile across an edge; their
                    // poses are placed at this offset from now on
                    ToClient::Elsewhere { player, offset } => w.elsewhere(player, offset),
                    // protocol 18 (docs/design/ai-navigation.md section 6): the agents in view, kept
                    // in AgentViews and drawn 0.2 s behind (agents.rs). A list that is not sane is
                    // refused whole.
                    ToClient::Agents(v) => {
                        if wire::sane_agents(&v)
                            && let Some(views) = agents.as_mut()
                        {
                            crate::agents::apply(views, v, now, w.block_size, &mut commands, &assets, &av.fallback);
                        }
                    }
                    // what agents near this player say and do: bubbles and clips (agents.rs). A list that
                    // is not sane is refused whole.
                    ToClient::AgentActs(v) => {
                        if wire::sane_agent_acts(&v)
                            && let Some(views) = agents.as_mut()
                        {
                            crate::agents::act(views, v, now, &mut commands);
                        }
                    }
                    // talking to agents (docs/design/ai-navigation.md section 5): which may be talked
                    // to, and the panel's line and choices (talk.rs draws it)
                    ToClient::Talkable(v) => {
                        if wire::sane_talkable(&v)
                            && let Some(views) = agents.as_mut()
                        {
                            views.talkable.extend(v);
                        }
                    }
                    ToClient::Dialogue { agent, line, choices } => {
                        if wire::sane_dialogue(&line, &choices)
                            && let Some(views) = agents.as_mut()
                        {
                            views.dialogue = Some(crate::agents::Said { agent, line, choices });
                        }
                    }
                    ToClient::DialogueEnd { agent } => {
                        if let Some(views) = agents.as_mut()
                            && views.dialogue.as_ref().is_some_and(|d| d.agent == agent)
                        {
                            views.dialogue = None;
                        }
                    }
                    ToClient::Weather(k) => match Weather::from_keyframe(&k) {
                        Ok(mut wx) => {
                            // a planet's tile steps with the planet's forcing, as the server does. The
                            // field is set directly: `set_forcing` would put the air back to the
                            // planet's targets and lose the keyframe's state.
                            // A grid over the forcing's cap is kept without forcing: a keyframe from a bad
                            // server must not make this client work out a million columns.
                            if let Some(vox_core::biome::Source::Planet { planet, origin, sky }) = &w.biomes.source {
                                if wx.forcing_fits() {
                                    wx.forcing = Some(planet_forcing(planet, sky, *origin, k.origin, k.time));
                                } else {
                                    crate::note!(
                                        "[world] weather grid {}x{} is over {}x{} columns: not forced by the planet's air",
                                        wx.nx,
                                        wx.nz,
                                        vox_core::weather::MAX_FORCED_SIDE,
                                        vox_core::weather::MAX_FORCED_SIDE
                                    );
                                }
                            }
                            w.set_weather(Some(wx));
                        }
                        Err(e) => crate::note!("[world] bad weather: {e}"),
                    },
                    // refused on the far side of a portal: go back at once, not after a wait; else
                    // a final reason stays on screen and a retryable one redials (`on_bye`)
                    ToClient::Bye { why } => w.on_bye(why),
                    // the signed packs' list stays until the new world's Welcome replaces it: a
                    // trip that fails and goes back to the old world is Welcomed again with it
                    ToClient::Travel { url, ticket, arrive, motion, frame, packs } => {
                        for act in w.travelled(local, &av, &url, ticket, arrive, motion, frame, packs) {
                            match act {
                                MeshAct::Shift(e, by) => {
                                    if let Ok(mut t) = chunk_t.get_mut(e) {
                                        t.translation += by;
                                    }
                                }
                                MeshAct::Despawn(e) => commands.entity(e).try_despawn(),
                            }
                        }
                    }
                    // what a doorway shows about where it leads: kept by name for its look and for
                    // whether it lets you through (a name from the network: short, plain, and
                    // only so many)
                    ToClient::DoorState { portal, state } => w.door_state(portal, state),
                    // a crossing is near: watch the far side now, so it is here when you cross. A
                    // world with packs is not watched (its ids are not known until they load);
                    // its packs are fetched instead, so a crossing finds them here
                    ToClient::Prepare { url, frame, packs, .. } => {
                        if packs.is_empty() {
                            w.prepare(&url, frame);
                        } else if w.pack_job.is_none() && vox_core::wire::sane_sources(&packs) {
                            w.start_pack_job(packs.iter().map(crate::packs::Want::from).collect(), Then::Warm);
                        }
                    }
                    // the far field (vox-cti.13): kept for the coarser rings, which the renderer
                    // draws from the store. Off, they are heard and left.
                    ToClient::FarTile { key, depth, bytes } => {
                        let d = crate::detail::Detail::of(detail.as_deref());
                        if d.far {
                            let kinds = w.names.len() as u16;
                            let cap = d.far_mb as usize * 1024 * 1024;
                            if let Err(e) = w.far.ingest(key, depth, &bytes, kinds, cap) {
                                // one bad tile is the server's doing; say so now and then, not per tile
                                if now - *far_note_at >= 5.0 {
                                    *far_note_at = now;
                                    crate::note!("[world] far tile {key:?} refused: {e}");
                                }
                            }
                        }
                    }
                    // per-block state (protocol 13): the chunk's states come right after its chunk
                    // (which clears them); changes apply to the confirmed world. A blob that doesn't
                    // read is logged and left out, as a bad chunk is.
                    ToClient::ChunkState { key, data } => match vox_core::state::ChunkStates::decode(&data) {
                        Ok(s) => {
                            w.view.chunk_state(key, s);
                            if w.chunk_states_arrived(key) {
                                fire_dirty.bump();
                            }
                        }
                        // a bad blob from the server is the server's doing: said once in a while, as
                        // a bad far tile is (the same five seconds)
                        Err(e) => {
                            if now - *state_note_at >= 5.0 {
                                *state_note_at = now;
                                crate::note!("[world] bad chunk state {key:?}: {e}");
                            }
                        }
                    },
                    ToClient::State(changes) => {
                        if vox_core::wire::sane_changes(&changes) {
                            let applied = apply_state_changes(&mut w.view, &changes);
                            // read after the whole message, so a wet change in it counts
                            if let Some(s) = steam.as_mut() {
                                for cell in crate::fire_draw::burnt_out_wet(&applied, |p| w.view.confirmed.state(p, vox_core::state::Kind::Wet)) {
                                    s.note(cell);
                                }
                            }
                            if w.states_changed(&applied) {
                                fire_dirty.bump();
                            }
                        } else {
                            crate::note!("[world] {} state changes refused: over the cap", changes.len());
                        }
                    }
                    // world entities (protocol 9); the portals are drawn from them in portals.rs
                    ToClient::Entities(changes) => {
                        entities.apply(&changes);
                        // a Settings entity that changed while you are here applies live
                        if entities.settings_changed {
                            entities.settings_changed = false;
                            if let Some(s) = entities.settings_json() {
                                w.apply_live_settings(s);
                            }
                        }
                    }
                    // a refused Put, Remove or Build: a prop from your hand says why; otherwise
                    // the editor (edit mode only) hears it
                    ToClient::EntityRefused { id, why } => {
                        if w.pad_send.refused(id, &why, now) {
                            // a build-mode piece: tried again, or told when its shape is done
                        } else if !w.hand_refused(id, &why)
                            && let (Some(out), Some(st)) = (editor.as_mut(), editing.as_mut())
                        {
                            out.0.push(st.refused(id, why));
                        }
                    }
                    // an applied Put or Remove: the editor (edit mode only) tells the page
                    ToClient::EntityDone { id, entity, seq } => {
                        if let (Some(out), Some(st)) = (editor.as_mut(), editing.as_mut()) {
                            // the entity's state as the server now has it, before its echo: a new
                            // portal's key (the directory's) is learned for the undo steps
                            if let Some((_, now)) = entities.map.get(&entity) {
                                st.applied_as(id, now);
                            }
                            if let Some(ev) = st.done(id, entity, seq) {
                                out.0.push(ev);
                            }
                        }
                    }
                    ToClient::Notice { text } => {
                        // from the server, so plain text only, and short
                        let text: String = text.chars().filter(|c| !c.is_control()).take(120).collect();
                        if !text.trim().is_empty() {
                            w.notice(text);
                        }
                    }
                    ToClient::Correct { at } => {
                        // the server says we can't have got here: back to where it last saw us
                        w.corrected(at, now);
                    }
                    ToClient::Voice { player, packet } => w.push_voice(player, packet),
                    // a box fill's answer (protocol 14): the editor (edit mode only) keeps it as an
                    // undo step, or as the redo of its undo, and tells the page under the fill's ref
                    ToClient::FillDone { id, changed, left, .. } => {
                        if w.pad_send.answered(id, left) {
                            // a piece of a build-mode shape: told when the whole shape is done
                        } else if id >= HAND_REQUESTS {
                            super::drag::done(&mut w, left);
                        } else if let (Some(out), Some(st)) = (editor.as_mut(), editing.as_mut())
                            && let Some(ev) = st.fill_done(id, changed, left)
                        {
                            out.0.push(ev);
                        }
                    }
                    // the world kept a script the editor sent (protocol 17): the page hears its name
                    ToClient::ScriptDone { id, hash } => {
                        if let (Some(out), Some(st)) = (editor.as_mut(), editing.as_mut())
                            && let Some(ev) = st.script_done(id, hash)
                        {
                            out.0.push(ev);
                        }
                    }
                    // protocol 18: a witness is drawn as a ghost (ghost.rs); its notices are taken back (`ghost`)
                    ToClient::Ghost { player } => {
                        if let Some(e) = w.ghost(player) {
                            commands.entity(e).try_insert(crate::ghost::GhostLook);
                        }
                    }
                    // the player's rights (protocol 14): a list over the cap or with an inverted plot is
                    // refused whole. Otherwise the editor's previews judge with it from now on, and the
                    // page hears the answer (edit mode only): whether they may edit any box, and how many
                    // plots they build in (vox-6iq.4.10)
                    ToClient::Rights { editor: may_edit, plots } => {
                        if !vox_core::wire::sane_rights(&plots) {
                            crate::note!("[world] {} plots of rights refused: over the cap or inverted", plots.len());
                        } else {
                            let mine = plots.iter().filter(|p| p.mine).count() as u32;
                            w.rights = Some(Rights { editor: may_edit, plots });
                            if let Some(out) = editor.as_mut() {
                                out.0.push(crate::editor::bridge::Event::Rights { editor: may_edit, plots: mine });
                            }
                        }
                    }
                    // the world's required packs (protocol 15): fetch and check what is missing, build
                    // the blocks for the merged palette, and only then take in the chunks (they are
                    // held back above); a pack that can't be had refuses the world
                    ToClient::Packs { required } => {
                        // a refusal here ends the batch: what follows is not this client's to use
                        if w.packs_arrived(required, local) {
                            break;
                        }
                    }
                    // the player's hearts (protocol 18): the HUD shows them (H13)
                    ToClient::Health { hp, max } => w.health_said(hp, max),
                    // the waypoints found here, and a trip taken (protocol 18, docs/design/waypoints.md)
                    ToClient::Waypoints(list) => w.waypoints_said(list, &entities),
                    ToClient::Arrived { at, yaw } => w.arrived(at, yaw, &entities),
                    ToClient::FarWaypoints(list) => w.far_waypoints_said(list),
                    // a resume token for this world (protocol 20): nothing reads it yet, so it is ignored
                    ToClient::Resume { .. } => {}
                    // a copy's answer (protocol 18, docs/design/copy-paste.md): the box is the editor's
                    // clipboard, and the page hears its size under the copy's ref (edit mode only)
                    ToClient::CopyDone { id, size, solid } => {
                        if let (Some(out), Some(st)) = (editor.as_mut(), editing.as_mut())
                            && let Some(ev) = st.copy_done(id, size, solid)
                        {
                            out.0.push(ev);
                        }
                    }
                    // A chunk's light (protocol 18, docs/design/light.md 2.7). The blob is checked
                    // before anything is built; a bad one leaves the chunk as it was, as a bad state
                    // blob does, and is said once in a while rather than per message.
                    ToClient::ChunkLight { key, data } => match vox_core::light::ChunkLight::decode(&data) {
                        Ok(l) => {
                            w.stats.light_in += 1;
                            w.stats.total.light_in += 1;
                            w.chunk_light(key, l)
                        }
                        Err(e) => {
                            if now - *far_note_at >= 5.0 {
                                *far_note_at = now;
                                crate::note!("[world] light for {key:?} refused: {e}");
                            }
                        }
                    },
                    // light changes once a fill settles. The list is checked whole: a value past 15
                    // or a list past the cap is the server's doing, so none of it is applied.
                    ToClient::Light(changes) => {
                        if vox_core::wire::sane_light_changes(&changes) {
                            w.stats.light_in += 1;
                            w.stats.total.light_in += 1;
                            let dropped = w.light_changes(&changes);
                            if dropped > 0 && now - *far_note_at >= 5.0 {
                                *far_note_at = now;
                                crate::note!("[world] {dropped} light changes for chunks this client hasn't");
                            }
                        } else if now - *far_note_at >= 5.0 {
                            *far_note_at = now;
                            crate::note!("[world] a light list past its limits was refused");
                        }
                    }
                }
            }
        }
    }
    // in a new chunk: tell the world how far you see from here; what's well behind is dropped.
    // (Not while watching: a watcher may send nothing after its Watch.)
    if w.ready
        && !w.watch
        && w.session.greeted()
        && w.link.is_some()
        && let Some(v) = w.stream()
    {
        w.send(&ToServer::View(v));
    }
}

#[cfg(test)]
mod tests;

/// A world's packs, with a fake directory and no network (content-packs.md, steps 8 and 10).
#[cfg(test)]
mod pack_tests;

/// The hearts (`ToClient::Health`): what the arm leaves in `health`, and what a welcome clears.
#[cfg(test)]
mod health_tests;

/// A witness (`ToClient::Ghost`): the state the three arms leave behind, as the client keeps it.
#[cfg(test)]
mod ghost_tests;

/// A player across the edge (`ToClient::Elsewhere`): their poses are placed at their offset.
#[cfg(test)]
mod elsewhere_tests;
