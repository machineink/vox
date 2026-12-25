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
    for (shape, level) in cfg.places.iter().filter(|(s, _)| s.tile == t.at) {
        level.overlay(world, &cfg.palette, shape.at).map_err(|err| format!("place {}: {err}", shape.name))?;
    }
    Ok(())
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
/// place's floor (see `open`). Portals, objectives, props and waypoints move, and so do placed agents (their
/// home; the agent files and the once-only mark are in `agents::places`). A node or a biome paint
/// is left out with a note: a node names its parent by entity id, and a paint is on the 4 m cell
/// grid, so neither moves by a whole number here yet.
pub(super) fn place_components(shape: &vox_core::planet::PlaceShape, level: &vox_format::level::Level) -> Vec<Component> {
    let at = shape.at;
    let mut out = Vec::new();
    for c in level.components() {
        let moved = match c {
            Component::Portal(mut p) => {
                p.at = moved_by(p.at, at);
                Component::Portal(p)
            }
            Component::Objective(mut o) => {
                o.at = moved_by(o.at, at);
                Component::Objective(o)
            }
            Component::Prop(mut p) => {
                // a prop's position is in 5 cm units, so the origin is scaled to them
                let units = vox_core::entity::PROP_UNITS_PER_BLOCK;
                p.at = std::array::from_fn(|i| p.at[i].saturating_add(at[i].saturating_mul(units)));
                Component::Prop(p)
            }
            Component::Agent(mut a) => {
                a.home = moved_by(a.home, at);
                Component::Agent(a)
            }
            Component::Waypoint(mut w) => {
                w.at = moved_by(w.at, at);
                Component::Waypoint(w)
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
