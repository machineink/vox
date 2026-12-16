//! The stock people of a generated village or town (`docs/design/world-generators.md`, step 8
//! follow-up): a guard, a shopkeeper and a mayor, whose files are built in because a generated
//! place has no world folder to hold them. The guard reads the law's `hostile` key (`laws`), so
//! when someone in the world is wanted the guard follows them and says so; otherwise it patrols
//! near its post. Their roles and factions are placed with them (`{"roles": ["guard"], ...}`).
//! A planet tile that has a hand-made place with agent files of its own keeps those, not these.

use std::collections::BTreeMap;

use vox_core::agent::Agent;
use vox_format::level::AgentFiles;

const DEFS: &str = r#"{"version":1,"agents":[
 {"id":"town_guard","name":"Guard","look":{"character":"cat_knight"},"profile":"town_walker","brain":"town_guard","speed":1.6},
 {"id":"shopkeeper","name":"Shopkeeper","look":{"character":"cat_chef"},"profile":"town_walker","brain":"shopkeeper","speed":1.2},
 {"id":"mayor","name":"Mayor","look":{"character":"cat_royal"},"profile":"town_walker","brain":"mayor","speed":1.2}]}"#;

const GUARD: &str = r#"{"brain":"town_guard","version":1,"root":{"selector":[
 {"guard":{"blackboard":["hostile","==",true]},"do":{"sequence":[{"face":"nearest_player"},{"succeed":{"cooldown":10,"do":{"say":"halt"}}},{"strike":2.5},{"follow":"nearest_player","distance":2}]}},
 {"guard":{"player_near":4},"do":{"sequence":[{"face":"nearest_player"},{"succeed":{"cooldown":30,"do":{"say":"guard_greet"}}},{"wait":1}]}},
 {"sequence":[{"wander":6},{"wait":5}]}]}}"#;

const SHOPKEEPER: &str = r#"{"brain":"shopkeeper","version":1,"root":{"selector":[
 {"guard":{"player_near":4},"do":{"sequence":[{"face":"nearest_player"},{"succeed":{"cooldown":30,"do":{"say":"shop_greet"}}},{"wait":1}]}},
 {"sequence":[{"wander":2},{"wait":8}]}]}}"#;

const MAYOR: &str = r#"{"brain":"mayor","version":1,"root":{"selector":[
 {"guard":{"player_near":4},"do":{"sequence":[{"face":"nearest_player"},{"succeed":{"cooldown":30,"do":{"say":"mayor_greet"}}},{"wait":1}]}},
 {"sequence":[{"wander":8},{"wait":6}]}]}}"#;

const WALKER: &str = r#"{"profile":"town_walker","version":1,"half_width_m":0.3,"height_m":1.8,"step_m":0.525,"drop_m":3.0,
 "swims":false,"opens_doors":true,"flags":{"flame":"never","liquid":"never","burning":"never","slow":2.0},"tags":{"burnable":1.2},
 "blocks":{"cobblestone":0.6,"gravel":0.7,"mud":4.0},"search":{"radius_m":64,"max_nodes":8192,"heuristic_weight":1.2},"smooth":true}"#;

const LINES: &str = r#"{"version":1,"lines":{
 "halt":"Stop right there. The watch has a word for you.",
 "guard_greet":"Keep to the roads and we'll get along.",
 "shop_greet":"Welcome! Look around, the market is open.",
 "mayor_greet":"Welcome to our town. Make yourself at home."}}"#;

/// The files of a village's people. Built once per tile open; they parse, or the tile has none.
pub(crate) fn village_files() -> AgentFiles {
    let sources: BTreeMap<String, String> = [
        ("agents/defs.json", DEFS),
        ("agents/lines.json", LINES),
        ("agents/brains/town_guard.json", GUARD),
        ("agents/brains/shopkeeper.json", SHOPKEEPER),
        ("agents/brains/mayor.json", MAYOR),
        ("agents/profiles/town_walker.json", WALKER),
    ]
    .into_iter()
    .map(|(p, t)| (p.to_string(), t.to_string()))
    .collect();
    AgentFiles::from_sources(sources).unwrap_or_else(|e| {
        tracing::warn!("the stock village agent files don't check ({e}): a village has no people");
        AgentFiles::default()
    })
}

/// The agents of one place: a mayor, a shopkeeper, and guards (two in a town, one in a village),
/// standing round `centre` (tile-local x and z) at `y`, each tied to `leash_m` metres of it.
/// `town` is the role's name, put in each one's faction so the laws can tell its people apart.
pub(crate) fn village_agents(
    town: &str,
    centre: [f32; 2],
    y: f32,
    guards: usize,
    leash_m: f32,
) -> Vec<Agent> {
    let spots = [[0.0, 0.0], [3.0, 2.0], [-3.0, 2.0], [3.0, -2.0]];
    let mut out = Vec::new();
    let mut put = |i: usize, def: &str, role: &str| {
        let s = spots[i % spots.len()];
        out.push(Agent {
            def: def.into(),
            home: [centre[0] + s[0], y, centre[1] + s[1]],
            leash_m,
            params: serde_json::json!({"roles": [role], "factions": [town]}).to_string(),
        });
    };
    put(0, "mayor", "mayor");
    put(1, "shopkeeper", "shopkeeper");
    for g in 0..guards {
        put(2 + g, "town_guard", "guard");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brain_grammar_takes_a_strike_reach_and_refuses_one_out_of_range() {
        let tree = |reach: &str| {
            let t = format!(r#"{{"brain":"x","version":1,"root":{{"strike":{reach}}}}}"#);
            vox_core::brain::Tree::parse(&t)
        };
        assert!(tree("2.5").is_ok());
        assert!(tree("40").is_err());
        assert!(tree("0").is_err());
    }

    #[test]
    fn the_stock_files_check_and_name_every_def() {
        let f = village_files();
        for id in ["town_guard", "shopkeeper", "mayor"] {
            assert!(f.defs.defs.contains_key(id), "{id}");
        }
        assert!(!f.sources.is_empty(), "the files parsed");
    }

    #[test]
    fn a_town_has_a_mayor_a_shopkeeper_and_its_guards() {
        let a = village_agents("town", [0.0, 0.0], 10.0, 2, 24.0);
        assert_eq!(a.iter().filter(|x| x.def == "town_guard").count(), 2);
        assert_eq!(a.len(), 4);
        assert!(a.iter().all(|x| x.params.contains("town")));
    }
}
