//! What opening a world reads: its chunks, a planet tile's ground, the tile's and level's keys, places (moved verbatim from world.rs, G2).

use super::*;

/// The sim ticks due after `behind`, the wall clock since the sim's clock was last brought up to
/// date: whole ticks, at most [`SIM_CATCH_UP`]. Returns the count and the time they account for,
/// so the caller moves the clock by that much and no more.
pub(super) fn sim_ticks_due(behind: Duration) -> (u32, Duration) {
    let tick = Duration::from_millis(sim::TICK_MS);
    let whole = u32::try_from(behind.as_millis() / tick.as_millis()).unwrap_or(u32::MAX);
    let due = whole.min(SIM_CATCH_UP);
    (due, tick * due)
}

/// Puts the stored chunks (the `chunks` table) into `world`, each in place of what it had there.
pub(super) fn load_chunks(db: &Connection, world: &mut World) -> Result<(), String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut q = db.prepare("SELECT x, y, z, version, data FROM chunks").map_err(e)?;
    let rows = q
        .query_map([], |r| Ok((ChunkKey([r.get(0)?, r.get(1)?, r.get(2)?]), r.get::<_, u32>(3)?, r.get::<_, Vec<u8>>(4)?)))
        .map_err(e)?;
    for row in rows {
        let (k, version, data) = row.map_err(e)?;
        world.put_chunk(k, Chunk::decode(&data, version)?);
    }
    Ok(())
}

/// A planet's tile's ground as it is made on every open: the generated ground, with the places on
/// the tile laid over it. A restore makes it the same way before it puts a snapshot's chunks over it.
pub(crate) fn planet_ground(cfg: &Config, world: &mut World) -> Result<(), String> {
    let Some(t) = cfg.tile.as_ref().filter(|t| t.planet.is_some()) else { return Ok(()) };
    vox_core::terrain::fill(world, t, &cfg.palette);
    // every place that reaches the tile, not only those it holds: a place may be wider than a tile
    // (Lanternford, on home, is four tiles across), and each tile lays its own part of it
    for (shape, level, at) in places_here(cfg) {
        level.overlay(world, &cfg.palette, at).map_err(|err| format!("place {}: {err}", shape.name))?;
    }
    Ok(())
}

/// The origin of a place in the frame of the planet tile at `here`: its own origin, moved by the
/// whole tiles between its tile and `here` (x taken the short way round the wrap east to west).
/// None when it does not fit an i32 there (a place far across the map, which reaches nothing).
pub(crate) fn place_origin(size: [i32; 2], here: [i32; 2], shape: &vox_core::planet::PlaceShape) -> Option<[i32; 3]> {
    use vox_core::terrain::TILE;
    let span = i64::from(size[0]);
    let dx = (i64::from(shape.tile[0]) - i64::from(here[0])).rem_euclid(span);
    let dx = if dx > span / 2 { dx - span } else { dx };
    let dz = i64::from(shape.tile[1]) - i64::from(here[1]);
    let x = i64::from(shape.at[0]) + dx * i64::from(TILE);
    let z = i64::from(shape.at[2]) + dz * i64::from(TILE);
    Some([i32::try_from(x).ok()?, shape.at[1], i32::try_from(z).ok()?])
}

/// Whether a place whose origin is `at` (in some tile's frame) covers any column of the box from
/// `lo` to `hi` (x and z, `hi` exclusive) in that frame: its footprint, the blocks it lays. The
/// blend margin round it is ground, which the planet's generator shapes on its own.
pub(crate) fn place_reaches(shape: &vox_core::planet::PlaceShape, at: [i32; 3], lo: [i32; 2], hi: [i32; 2]) -> bool {
    let (x0, x1) = (i64::from(at[0]) + i64::from(shape.lo[0]), i64::from(at[0]) + i64::from(shape.hi[0]));
    let (z0, z1) = (i64::from(at[2]) + i64::from(shape.lo[1]), i64::from(at[2]) + i64::from(shape.hi[1]));
    x0 < i64::from(hi[0]) && x1 > i64::from(lo[0]) && z0 < i64::from(hi[1]) && z1 > i64::from(lo[1])
}

/// The places that reach a planet tile's own bounds, each with its origin in the tile's frame. None
/// off a planet.
pub(crate) fn places_here(cfg: &Config) -> Vec<(&vox_core::planet::PlaceShape, &std::sync::Arc<vox_format::level::Level>, [i32; 3])> {
    let Some(t) = cfg.tile.as_ref().filter(|t| t.planet.is_some()) else { return Vec::new() };
    let Some(planet) = t.planet.as_ref() else { return Vec::new() };
    let (lo, hi) = ([cfg.bounds.lo[0], cfg.bounds.lo[2]], [cfg.bounds.hi[0], cfg.bounds.hi[2]]);
    cfg.places
        .iter()
        .filter_map(|(s, l)| place_origin(planet.size, t.at, s).filter(|at| place_reaches(s, *at, lo, hi)).map(|at| (s, l, at)))
        .collect()
}

/// What the places that reach a planet's tile are, as a line of text kept in its database (`meta`
/// `places`): their names, tiles, origins, footprints and floors. When it changes, the tile lays its
/// places afresh (`open`). Their blocks are not in it, so a place whose build changes keeps the edits
/// made on it. Empty for a tile no place reaches.
pub(crate) fn places_mark(cfg: &Config) -> String {
    places_here(cfg)
        .iter()
        .map(|(s, _, _)| format!("{}@{},{}:{},{},{}:{},{}..{},{}:{}", s.name, s.tile[0], s.tile[1], s.at[0], s.at[1], s.at[2], s.lo[0], s.lo[1], s.hi[0], s.hi[1], s.floor))
        .collect::<Vec<_>>()
        .join(";")
}

/// Deletes a planet tile's stored chunks under the places that reach it (in chunk columns), with their
/// block states: the edits made there before its places changed, which would lie over the new build.
/// Returns how many chunks went.
pub(crate) fn forget_chunks_under_places(cfg: &Config, db: &Connection) -> Result<usize, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let c = i64::from(vox_core::world::CHUNK);
    let mut n = 0;
    for (s, _, at) in places_here(cfg) {
        let x0 = (i64::from(at[0]) + i64::from(s.lo[0])).div_euclid(c);
        let x1 = (i64::from(at[0]) + i64::from(s.hi[0]) - 1).div_euclid(c);
        let z0 = (i64::from(at[2]) + i64::from(s.lo[1])).div_euclid(c);
        let z1 = (i64::from(at[2]) + i64::from(s.hi[1]) - 1).div_euclid(c);
        n += db.execute("DELETE FROM chunks WHERE x BETWEEN ?1 AND ?2 AND z BETWEEN ?3 AND ?4", params![x0, x1, z0, z1]).map_err(e)?;
        db.execute("DELETE FROM chunk_state WHERE x BETWEEN ?1 AND ?2 AND z BETWEEN ?3 AND ?4", params![x0, x1, z0, z1]).map_err(e)?;
    }
    Ok(n)
}

/// The Settings JSON with a planet tile's own `planet` and `atlas` keys put in; every other key
/// stays as the owner set it. None when both are already there, so nothing is written.
pub(super) fn with_tile_keys(json: &str, tile: &vox_core::terrain::Tile) -> Option<String> {
    let mut s: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|_| serde_json::json!({}));
    if !s.is_object() {
        s = serde_json::json!({});
    }
    let want = tile.settings();
    let obj = s.as_object_mut()?;
    let mut changed = false;
    for key in ["planet", "atlas"] {
        if let Some(v) = want.get(key)
            && obj.get(key) != Some(v)
        {
            obj.insert(key.to_string(), v.clone());
            changed = true;
        }
    }
    changed.then(|| s.to_string())
}

/// The planet's `water` setting for a tile saved before the planet's changed. `took` is the one the
/// tile last took from its planet (`look_water` in meta; none before that was kept, when no planet
/// set one). A tile whose own `water` is still that takes the planet's, or loses it where the planet
/// has none now; a tile whose owner set another keeps it. Returns the new Settings JSON, if it
/// changes, and what to keep as taken, if that does.
pub(super) fn with_planet_water(json: &str, planet: &vox_core::planet::Planet, took: Option<&str>) -> (Option<String>, Option<String>) {
    use serde_json::Value;
    let took: Value = took.and_then(|t| serde_json::from_str(t).ok()).unwrap_or(Value::Null);
    let want = planet.look().get("water").cloned().unwrap_or(Value::Null);
    if took == want {
        return (None, None);
    }
    let mark = Some(want.to_string());
    let mut s: Value = serde_json::from_str(json).unwrap_or_else(|_| serde_json::json!({}));
    let Some(obj) = s.as_object_mut() else { return (None, mark) };
    let held = obj.get("water").unwrap_or(&Value::Null);
    if *held != took || *held == want {
        return (None, mark);
    }
    if want.is_null() {
        obj.remove("water");
    } else {
        obj.insert("water".into(), want);
    }
    (Some(s.to_string()), mark)
}

/// A level folder's hash: FNV-1a 64 over its settings JSON, then the wire bytes of each of its
/// components, as 16 hex digits. It covers the settings and the components only: not the blocks,
/// the bounds or the script files. An open stores it (`level_hash` in meta), so a change to the
/// settings or the components is seen at the next open of a world seeded from it.
pub(super) fn level_hash_of(folder: &vox_format::level::Level) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    feed(folder.settings_json().as_bytes());
    for c in folder.components() {
        feed(&wire::encode(&c));
    }
    format!("{h:016x}")
}

/// The stored Settings JSON with each top-level key of the level put in (the level's value wins;
/// other stored keys stay), and the keys that changed. None when none changed, so nothing is
/// written.
pub(super) fn with_level_keys(json: &str, level: &serde_json::Map<String, serde_json::Value>) -> Option<(String, Vec<String>)> {
    let mut s: serde_json::Value = serde_json::from_str(json).unwrap_or_else(|_| serde_json::json!({}));
    if !s.is_object() {
        s = serde_json::json!({});
    }
    let obj = s.as_object_mut()?;
    let mut taken = Vec::new();
    for (k, v) in level {
        if obj.get(k) != Some(v) {
            obj.insert(k.clone(), v.clone());
            taken.push(k.clone());
        }
    }
    (!taken.is_empty()).then(|| (s.to_string(), taken))
}

/// The entities of a planet's place, as they stand on its tile: moved by the place's origin
/// `shape.at`. Its Settings and Spawn stay out: the tile's own settings stand, and its spawn is the
/// place's floor (see `open`). Portals, objectives, props, waypoints and triggers move, and so do placed agents (their
/// home; the agent files and the once-only mark are in `agents::places`). A node or a biome paint
/// is left out with a note: a node names its parent by entity id, and a paint is on the 4 m cell
/// grid, so neither moves by a whole number here yet.
///
/// `at` is the place's origin in this tile's frame (`places_here`), and only what stands inside
/// `bounds` (this tile's own blocks, x and z) is taken: a place wider than a tile shares its entities
/// out among the tiles it covers, each on the tile it stands on, so none is held twice. A trigger
/// watching a box moves with the place and goes to the tile of its low corner; a trigger with no place
/// (a timer, a channel) goes to every tile the place reaches.
pub(super) fn place_components(shape: &vox_core::planet::PlaceShape, level: &vox_format::level::Level, at: [i32; 3], bounds: &Bounds) -> Vec<Component> {
    let inside = |p: [f32; 3]| (bounds.lo[0] as f32..bounds.hi[0] as f32).contains(&p[0]) && (bounds.lo[2] as f32..bounds.hi[2] as f32).contains(&p[2]);
    let mut out = Vec::new();
    for c in level.components() {
        let moved = match c {
            Component::Portal(mut p) => {
                p.at = moved_by(p.at, at);
                if !inside(p.at) {
                    continue;
                }
                Component::Portal(p)
            }
            Component::Objective(mut o) => {
                o.at = moved_by(o.at, at);
                if !inside(o.at) {
                    continue;
                }
                Component::Objective(o)
            }
            Component::Prop(mut p) => {
                // a prop's position is in 5 cm units, so the origin is scaled to them
                let units = vox_core::entity::PROP_UNITS_PER_BLOCK;
                p.at = std::array::from_fn(|i| p.at[i].saturating_add(at[i].saturating_mul(units)));
                if !inside(p.at.map(|v| v as f32 / units as f32)) {
                    continue;
                }
                Component::Prop(p)
            }
            Component::Agent(mut a) => {
                a.home = moved_by(a.home, at);
                if !inside(a.home) {
                    continue;
                }
                Component::Agent(a)
            }
            Component::Waypoint(mut w) => {
                w.at = moved_by(w.at, at);
                if !inside(w.at) {
                    continue;
                }
                Component::Waypoint(w)
            }
            Component::Trigger(mut t) => {
                if let vox_core::trigger::Watch::Box { min, max } = &mut t.watch {
                    *min = std::array::from_fn(|i| min[i].saturating_add(at[i]));
                    *max = std::array::from_fn(|i| max[i].saturating_add(at[i]));
                    if !inside(min.map(|v| v as f32)) {
                        continue;
                    }
                }
                Component::Trigger(t)
            }
            Component::Settings(_) | Component::Spawn(_) => continue,
            other => {
                tracing::warn!("place {}: a {} is left out (not moved onto a tile)", shape.name, other.name());
                continue;
            }
        };
        out.push(moved);
    }
    out
}
