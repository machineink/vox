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
 {"id":"town_guard","name":"Guard","look":{"character":"cat_knight"},"profile":"town_walker","brain":"town_guard","dialogue":"guard_talk","speed":1.6},
 {"id":"shopkeeper","name":"Shopkeeper","look":{"character":"cat_chef"},"profile":"town_walker","brain":"shopkeeper","dialogue":"shop_talk","speed":1.2,"blackboard":{"item_coin_copper":400}},
 {"id":"mayor","name":"Mayor","look":{"character":"cat_royal"},"profile":"town_walker","brain":"mayor","dialogue":"mayor_talk","speed":1.2},
 {"id":"farmer","name":"Farmer","look":{"character":"cat_gardener"},"profile":"town_walker","brain":"farmhand","dialogue":"farm_talk","speed":1.0,"blackboard":{"crop":0,"item_wheat":0}}]}"#;

const GUARD: &str = r#"{"brain":"town_guard","version":1,"root":{"selector":[
 {"guard":{"blackboard":["hostile","==",true]},"do":{"sequence":[{"face":"nearest_player"},{"succeed":{"cooldown":10,"do":{"say":"halt"}}},{"strike":2.5},{"follow":"nearest_player","distance":2}]}},
 {"guard":{"player_near":4},"do":{"sequence":[{"face":"nearest_player"},{"succeed":{"cooldown":30,"do":{"say":"guard_greet"}}},{"wait":1}]}},
 {"sequence":[{"wander":6},{"wait":5}]}]}}"#;

const SHOPKEEPER: &str = r#"{"brain":"shopkeeper","version":1,"root":{"selector":[
 {"guard":{"player_near":4},"do":{"sequence":[{"face":"nearest_player"},{"succeed":{"cooldown":30,"do":{"say":"shop_greet"}}},{"wait":1}]}},
 {"guard":{"blackboard":["item_coin_copper","<",400]},"do":{"sequence":[{"add":["item_coin_copper",20]},{"wait":10}]}},
 {"sequence":[{"wander":2},{"wait":8}]}]}}"#;

/// The farmer's year on one bed (the yard's `farmer` brain, with its spots read from the blackboard: `stand`
/// is where it works from, `bed` the cell it sows). A stage changes `crop` only after its wait, since a
/// guard that turns false would cut the wait short. Blocks are the ones every world has.
const FARMHAND: &str = r#"{"brain":"farmhand","version":1,"root":{"selector":[
 {"guard":{"blackboard":["item_wheat",">=",8]},"do":{"cooldown":90,"do":{"sequence":[{"move_to":"@market"},{"sell":["wheat",8]},{"say":"sold"},{"wait":2}]}}},
 {"guard":{"blackboard":["crop","==",0]},"do":{"sequence":[{"move_to":"@stand"},{"place":["@bed","wheat_sprout"]},{"say":"sow"},{"wait":40},{"set":["crop",1]}]}},
 {"guard":{"blackboard":["crop","==",1]},"do":{"sequence":[{"move_to":"@stand"},{"place":["@bed","wheat_green"]},{"wait":60},{"set":["crop",2]}]}},
 {"guard":{"blackboard":["crop","==",2]},"do":{"sequence":[{"move_to":"@stand"},{"place":["@bed","wheat_ripe"]},{"say":"ripe"},{"wait":40},{"set":["crop",3]}]}},
 {"guard":{"blackboard":["crop","==",3]},"do":{"sequence":[{"move_to":"@stand"},{"place":["@bed","farmland"]},{"say":"harvest"},{"add":["item_wheat",4]},{"wait":20},{"set":["crop",0]}]}},
 {"wait":5}]}}"#;

const MAYOR: &str = r#"{"brain":"mayor","version":1,"root":{"selector":[
 {"guard":{"player_near":4},"do":{"sequence":[{"face":"nearest_player"},{"succeed":{"cooldown":30,"do":{"say":"mayor_greet"}}},{"wait":1}]}},
 {"sequence":[{"wander":8},{"wait":6}]}]}}"#;

// What a player hears when they talk to a stock person (`vox_core::dialogue`): authored text, with what
// the person remembers (`met`, `asked_law`) deciding where a talk begins.
const GUARD_TALK: &str = r#"{"dialogue":"guard_talk","version":1,"start":["night","again","hello"],"nodes":{
 "hello":{"line":"Evening, traveller. I keep the gate and the peace, in that order.","do":[{"remember":"met"}],
  "choices":[{"text":"What are the rules here?","next":"rules"},{"text":"Anything I should know?","next":"watch"},{"text":"Bye."}]},
 "again":{"if":{"flag":"met"},"line":"You again. Still keeping the peace?","choices":[{"text":"What are the rules here?","next":"rules"},{"text":"Just passing."}]},
 "night":{"if":{"hours":[21,5]},"line":"The market is shut and so is the gate's patience. Keep your voice down.","choices":[{"text":"Goodnight."}]},
 "rules":{"line":"Trade where the market is, build only where you may, and leave the lanterns lit. A warning comes first. After that the town keeps a record.","do":[{"remember":"asked_law"}],
  "choices":[{"text":"Fair enough.","next":"watch"},{"text":"Thanks."}]},
 "watch":{"line":"If someone is wanted, I will follow them until it is settled. Not you, I hope.","choices":[{"text":"Not me."}]}}}"#;

const SHOP_TALK: &str = r#"{"dialogue":"shop_talk","version":1,"start":["night","again","hello"],"nodes":{
 "hello":{"line":"Welcome! Everything on the stalls is honest, and so is the price.","do":[{"remember":"met"}],
  "choices":[{"text":"Where is the market?","next":"market"},{"text":"Who runs the town?","next":"mayor"},{"text":"Let's trade.","do":[{"shop":"open"}]},{"text":"Bye."}]},
 "again":{"if":{"flag":"met"},"line":"Back for more? The plaza is where the trading is done.","choices":[{"text":"Let's trade.","do":[{"shop":"open"}]},{"text":"Where is the market?","next":"market"},{"text":"Just looking."}]},
 "night":{"if":{"hours":[20,6]},"line":"Shut for the night. Come back with the sun.","choices":[{"text":"Goodnight."}]},
 "market":{"line":"On the plaza, in the middle of town. Trade is allowed there whatever the rest of the town says.","choices":[{"text":"Thanks."}]},
 "mayor":{"line":"The mayor, by the hall. Polite, and fond of visitors.","choices":[{"text":"Thanks."}]}}}"#;

const FARM_TALK: &str = r#"{"dialogue":"farm_talk","version":1,"start":["night","hello"],"nodes":{
 "hello":{"line":"Good soil, good weather. I bring my wheat to the shop when the sacks are full.","choices":[{"text":"Can I buy some?","do":[{"shop":"open"}]},{"text":"How does it grow?","next":"grow"},{"text":"Bye."}]},
 "night":{"if":{"hours":[20,6]},"line":"Shh. The wheat is asleep, and so should I be.","choices":[{"text":"Goodnight."}]},
 "grow":{"line":"Sprout, stalk, ripe. A few days, and then the sickle.","choices":[{"text":"Thanks."}]}}}"#;

const MAYOR_TALK: &str = r#"{"dialogue":"mayor_talk","version":1,"start":["night","again","hello"],"nodes":{
 "hello":{"line":"Welcome to our town. The streets are public, the houses are not.","do":[{"remember":"met"}],
  "choices":[{"text":"Tell me about the town.","next":"town"},{"text":"Can I build here?","next":"build"},{"text":"Bye."}]},
 "again":{"if":{"flag":"met"},"line":"Good to see you again. Is the town treating you well?","choices":[{"text":"Can I build here?","next":"build"},{"text":"Very."}]},
 "night":{"if":{"hours":[22,5]},"line":"The hall is closed, but a mayor is never quite off duty. What is it?","choices":[{"text":"It can wait."}]},
 "town":{"line":"A market on the plaza, a guard at the gate, and neighbours who wave. We like it that way.","choices":[{"text":"Can I build here?","next":"build"},{"text":"Lovely."}]},
 "build":{"line":"Not inside the town's lots; the rules say so and the guards enforce them. Out past the lanes the land is yours.","choices":[{"text":"Understood."}]}}}"#;

const WALKER: &str = r#"{"profile":"town_walker","version":1,"half_width_m":0.3,"height_m":1.8,"step_m":0.525,"drop_m":3.0,
 "swims":false,"opens_doors":true,"flags":{"flame":"never","liquid":"never","burning":"never","slow":2.0},"tags":{"burnable":1.2},
 "blocks":{"cobblestone":0.6,"gravel":0.7,"mud":4.0},"search":{"radius_m":64,"max_nodes":8192,"heuristic_weight":1.2},"smooth":true}"#;

const LINES: &str = r#"{"version":1,"lines":{
 "halt":"Stop right there. The watch has a word for you.",
 "guard_greet":"Keep to the roads and we'll get along.",
 "shop_greet":"Welcome! Look around, the market is open.",
 "mayor_greet":"Welcome to our town. Make yourself at home.",
 "sow":"Sowing time.","ripe":"Ripe already!","harvest":"Good crop this year.","sold":"Fresh wheat for the market!"}}"#;

/// The files of a village's people. Built once per tile open; they parse, or the tile has none.
pub(crate) fn village_files() -> AgentFiles {
    let sources: BTreeMap<String, String> = [
        ("agents/defs.json", DEFS),
        ("agents/lines.json", LINES),
        ("agents/brains/town_guard.json", GUARD),
        ("agents/brains/shopkeeper.json", SHOPKEEPER),
        ("agents/brains/mayor.json", MAYOR),
        ("agents/brains/farmhand.json", FARMHAND),
        ("agents/profiles/town_walker.json", WALKER),
        ("agents/dialogue/guard_talk.json", GUARD_TALK),
        ("agents/dialogue/shop_talk.json", SHOP_TALK),
        ("agents/dialogue/mayor_talk.json", MAYOR_TALK),
        ("agents/dialogue/farm_talk.json", FARM_TALK),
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

/// A village's farmer, with a field just east of the village's box: it stands two blocks outside and
/// sows the cell beside that. `max` is the box's far corner and `z` its middle row (map blocks, made
/// tile-local by the caller), `y` the pad's level plus one (feet). Its home is its stand, on a short
/// leash, so it keeps to its field.
pub(crate) fn village_farmer(town: &str, max_x: f32, z: f32, y: f32, market: [f32; 2]) -> Agent {
    let stand = [max_x + 2.0, y, z];
    let bed = [stand[0] + 1.0, y, z];
    let cell = |p: [f32; 3]| format!("cell:{},{},{}", p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32);
    Agent {
        def: "farmer".into(),
        home: [stand[0] + 0.5, y, z + 0.5],
        leash_m: 4.0,
        params: serde_json::json!({"roles": ["farmer"], "factions": [town], "blackboard": {"stand": cell(stand), "bed": cell(bed), "market": cell([market[0], y, market[1]])}}).to_string(),
    }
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
    fn every_stock_person_has_a_dialogue_that_opens_somewhere() {
        let f = village_files();
        for (def, talk) in [
            ("town_guard", "guard_talk"),
            ("shopkeeper", "shop_talk"),
            ("mayor", "mayor_talk"),
        ] {
            assert_eq!(f.defs.defs[def].dialogue.as_deref(), Some(talk), "{def}");
            assert!(f.dialogues.contains_key(talk), "{talk} is read");
        }
    }

    #[test]
    fn a_village_farmer_has_its_spots_and_a_brain_that_reads_them() {
        let f = village_files();
        assert!(f.defs.defs.contains_key("farmer"));
        assert!(f.dialogues.contains_key("farm_talk"), "a farmer sells its wheat");
        let a = village_farmer("town", 100.0, 40.0, 11.0, [50.0, 40.0]);
        let bb = super::super::laws::params_blackboard(&a.params);
        assert_eq!(bb.get("stand"), Some(&vox_core::brain::Value::Str("cell:102,11,40".into())));
        assert_eq!(bb.get("bed"), Some(&vox_core::brain::Value::Str("cell:103,11,40".into())));
        assert!(a.params.contains("town"));
    }

    #[test]
    fn a_town_has_a_mayor_a_shopkeeper_and_its_guards() {
        let a = village_agents("town", [0.0, 0.0], 10.0, 2, 24.0);
        assert_eq!(a.iter().filter(|x| x.def == "town_guard").count(), 2);
        assert_eq!(a.len(), 4);
        assert!(a.iter().all(|x| x.params.contains("town")));
    }
}
