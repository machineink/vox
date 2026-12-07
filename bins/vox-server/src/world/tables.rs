//! A world's tables from its packs: far classes, blocks, reactions (moved verbatim from world.rs, G2).

use super::*;

/// The seed of a world's weather: a hash of its name, so the same world always starts alike.
pub(super) fn name_seed(name: &str) -> u32 {
    name.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619))
}

/// The Env of chunk `k`: the air at its centre, read the way the client reads the air at a
/// position (blocks times `block_size` give metres), and quantised by `Env::from_air`. A world
/// with no weather (orbit) is dry. `over` (tests) replaces the air.
pub(super) fn env_at(weather: Option<&Weather>, over: Option<sim::Env>, k: ChunkKey, block_size: f32) -> sim::Env {
    if let Some(e) = over {
        return e;
    }
    let Some(w) = weather else { return sim::Env::dry() };
    let o = k.origin();
    let mid = vox_core::world::CHUNK as f32 / 2.0;
    let at = [0usize, 1, 2].map(|i| (o[i] as f32 + mid) * block_size);
    let a = w.air(at);
    sim::Env::from_air(a.temperature, a.humidity, a.wind, a.rain)
}

/// The blocks JSON the far classes of a world with content packs read: the base file's blocks
/// (bases only, so a variant finds its base by name) and the merged list's pack blocks
/// (`<pack>:<name>`). Without a base file, the merged JSON as it is.
pub(super) fn far_classes_json(base: Option<&str>, merged: &str) -> String {
    let parse = |t: &str| serde_json::from_str::<serde_json::Value>(t).ok();
    let (Some(mut b), Some(m)) = (base.and_then(parse), parse(merged)) else { return merged.to_string() };
    let packs: Vec<serde_json::Value> = m
        .get("blocks")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter(|e| e.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.contains(':'))).cloned().collect())
        .unwrap_or_default();
    if let Some(list) = b.get_mut("blocks").and_then(|v| v.as_array_mut()) {
        list.extend(packs);
    }
    b.to_string()
}

/// The blocks a Build may lay, from `(name, id)` pairs: the base blocks of `blocks_json` (by name)
/// and pack blocks (`<pack>:<name>`). Shape variants are left out: a Build lays whole blocks, and
/// vox-art takes at most 255 names. Without a blocks file (tests) every name is kept.
pub(super) fn build_blocks(named: Vec<(String, u16)>, blocks_json: Option<&str>) -> Vec<(String, u16)> {
    let Some(bases) = blocks_json.and_then(|t| vox_core::palette_names(t).ok()) else { return named };
    named.into_iter().filter(|(n, _)| n.contains(':') || bases.iter().any(|b| b == n)).collect()
}

/// The reaction rows of a world, checked against the palette (with `air`) and the tags its blocks
/// have. `merged` is `data/reactions.json` with the signed packs' rows in (`signed_packs::merged_reactions`),
/// or None for `cfg.reactions_json` alone. A base file that does not check leaves the world with no
/// reactions, and the reason is noted once at open, as the circuits do. Pack rows that do not check
/// refuse the open.
pub(super) fn reaction_table_for(cfg: &Config, merged: Option<&str>, rules: &sim::Rules) -> Result<vox_core::reaction::Table, String> {
    let empty = vox_core::reaction::Table { rows: Vec::new() };
    let Some(text) = merged.or(cfg.reactions_json.as_deref()) else { return Ok(empty) };
    let mut names = cfg.palette.clone();
    names.push("air".to_string());
    let mut tags: Vec<String> = Vec::new();
    for i in 0..cfg.palette.len() {
        let Ok(id) = u16::try_from(i + 1) else { break };
        for t in rules.tags(id) {
            if !tags.contains(t) {
                tags.push(t.clone());
            }
        }
    }
    match vox_core::reaction::Table::parse(text, &names, &tags) {
        Ok(table) => Ok(table),
        Err(e) if merged.is_some() => Err(format!("{}: reactions: the packs' rows do not check: {e}", cfg.name)),
        Err(e) => {
            tracing::warn!("{}: reactions: {e}; the world runs with no reactions", cfg.name);
            Ok(empty)
        }
    }
}
