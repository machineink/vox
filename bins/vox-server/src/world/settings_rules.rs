//! Rules read from a world's settings: building allowed, Limbo and respawn, the objective, the seed (moved verbatim from world.rs, G2), the subsystem switches (`"sim"`) and the tick budget (`"tick_budget_ms"`).

use super::*;

/// May players build here? Only a Settings `"build": false` says no (Limbo, a place to wait and
/// not to build, ADR 0008 decision 13). Any other value, or none, leaves building on.
pub(super) fn building_allowed(applied: &serde_json::Value) -> bool {
    !matches!(applied.get("build"), Some(serde_json::Value::Bool(false)))
}

/// What a Limbo sends players on to: its Settings' `respawn` (ADR 0008 decisions 14 to 16).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Respawn {
    /// the world to go on to (`:7784`); None: no respawn is possible
    pub(super) url: Option<String>,
    /// where they arrive, in the arriving world's blocks
    pub(super) arrive: [f32; 3],
    /// which way they face on arrival, radians (`Motion::still` takes radians)
    pub(super) yaw: f32,
    /// seconds after joining before a `Respawn` is taken
    pub(super) wait_s: f64,
    /// seconds after joining before the respawn is automatic
    pub(super) auto_s: f64,
}

/// Whether the applied settings make this world a Limbo (`"limbo": true`).
pub(super) fn is_limbo(applied: &serde_json::Value) -> bool {
    matches!(applied.get("limbo"), Some(serde_json::Value::Bool(true)))
}

/// A Limbo's respawn settings, with safe defaults: wait 5 s, automatic after 60 s, arrive at the
/// origin, facing 0. A wait or an automatic time that is negative or not a number counts as
/// missing. An angle may be any finite number (it is turned into a facing as it is).
pub(super) fn respawn_of(applied: &serde_json::Value) -> Respawn {
    let r = applied.get("respawn");
    let num = |k: &str| r.and_then(|r| r.get(k)).and_then(|v| v.as_f64()).filter(|v| v.is_finite());
    let time = |k: &str, default: f64| num(k).filter(|v| *v >= 0.0).unwrap_or(default);
    let arrive = r
        .and_then(|r| r.get("arrive"))
        .and_then(|v| v.as_array())
        .and_then(|a| {
            // finite as f32 too: 1e300 is a finite f64 but an infinite f32
            let v: Vec<f64> = a.iter().filter_map(|x| x.as_f64()).filter(|x| (*x as f32).is_finite()).collect();
            (a.len() == 3 && v.len() == 3).then(|| [v[0] as f32, v[1] as f32, v[2] as f32])
        })
        .unwrap_or([0.0; 3]);
    let url = r
        .and_then(|r| r.get("url"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    Respawn { url, arrive, yaw: num("yaw").unwrap_or(0.0).to_radians() as f32, wait_s: time("wait_s", 5.0), auto_s: time("auto_s", 60.0) }
}

/// The world's objective, from its Objective entity (the first, if there are two).
pub(super) fn objective_of(ents: &Entities) -> Option<Objective> {
    ents.map.values().find_map(|(_, c)| match c {
        Component::Objective(o) => Some(Objective { name: o.name.clone(), at: o.at, radius: o.radius.min(vox_core::in_blocks(32.0)) }),
        _ => None,
    })
}

/// The entities a world from before entities takes from its stored settings. A stored value
/// that doesn't seed (a malformed objective, say) is logged and left out, and the rest is
/// seeded, so the world still opens: first all of it, then without the objective, then without
/// the portals too, and at last with no settings entity (the world then reads its defaults).
pub(super) fn seed_from_settings(settings: &str) -> Vec<Component> {
    let mut world: serde_json::Map<String, serde_json::Value> = serde_json::from_str(settings).unwrap_or_default();
    for drop in [None, Some("objective"), Some("portals")] {
        if let Some(key) = drop {
            world.remove(key);
        }
        match vox_core::level::entities(&serde_json::json!({ "world": world }).to_string()) {
            Ok(list) => return list,
            Err(why) => tracing::info!("stored settings don't seed entities (without {drop:?}): {why}"),
        }
    }
    Vec::new()
}

pub(super) fn finite(p: [f32; 3]) -> bool {
    p.iter().all(|v| v.is_finite())
}

/// The optional subsystems a world's settings can turn off: `"sim": {"weather": false, "light":
/// false, "water": false, "fire": false}`. Off here, or off in the server's flags (`Config`), means
/// off. Lightning needs both `fire` and `weather` (it reads the weather's clock); snow and wetness
/// follow `weather`, as they read it. `fire` off also stops anyone lighting a fire and puts out
/// those that burn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Switches {
    pub(super) weather: bool,
    pub(super) light: bool,
    pub(super) water: bool,
    pub(super) fire: bool,
}

/// The switches in a world's applied settings. Only an explicit `false` turns one off.
pub(super) fn sim_switches(applied: &serde_json::Value) -> Switches {
    let on = |k: &str| !matches!(applied.get("sim").and_then(|s| s.get(k)), Some(serde_json::Value::Bool(false)));
    Switches { weather: on("weather"), light: on("light"), water: on("water"), fire: on("fire") }
}

/// A world's tick budget in milliseconds: its settings' `tick_budget_ms`, clamped to 10..=90; 60
/// when there is none or it is not a finite number.
pub(super) fn tick_budget_ms(applied: &serde_json::Value) -> f32 {
    let ms = applied.get("tick_budget_ms").and_then(|v| v.as_f64()).map_or(governor::DEFAULT_BUDGET_MS, |v| v as f32);
    if ms.is_finite() { ms.clamp(governor::MIN_BUDGET_MS, governor::MAX_BUDGET_MS) } else { governor::DEFAULT_BUDGET_MS }
}
