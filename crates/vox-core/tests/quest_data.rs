//! Checks the M1 chain's data against itself: `data/quests.json`, the yard's agent defs and its
//! dialogue files. Every name a quest or a dialogue uses must be something that exists, and the
//! limits the readers enforce must hold. The files are read through `QuestSet::from_json` and
//! `Dialogue::parse`, the same readers the server uses, so a file the grammar refuses fails here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::Value as Json;
use vox_core::dialogue::{Condition, Dialogue, Effect, MAX_START};
use vox_core::quest::{Goal, Marker, QuestSet};

/// Longest line a node shows, in characters (the wire's cap).
const MAX_LINE_CHARS: usize = vox_core::wire::MAX_LINE;
/// Longest choice text, in characters.
const MAX_CHOICE_CHARS: usize = vox_core::dialogue::MAX_CHOICE_TEXT;

fn data(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data").join(rel)
}

fn read_json(rel: &str) -> Json {
    let text = std::fs::read_to_string(data(rel)).unwrap_or_else(|e| panic!("data/{rel}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("data/{rel}: {e}"))
}

/// The item ids in `data/items.json`.
fn item_ids() -> BTreeSet<String> {
    read_json("items.json")["items"]
        .as_array()
        .expect("data/items.json: items")
        .iter()
        .map(|i| i["id"].as_str().expect("an item id").to_string())
        .collect()
}

/// The yard's agent defs: def id to its dialogue name, if it has one.
fn defs() -> BTreeMap<String, Option<String>> {
    read_json("worlds/yard/agents/defs.json")["agents"]
        .as_array()
        .expect("yard defs: agents")
        .iter()
        .map(|d| (d["id"].as_str().expect("a def id").to_string(), d["dialogue"].as_str().map(str::to_string)))
        .collect()
}

fn quests() -> QuestSet {
    let text = std::fs::read_to_string(data("quests.json")).expect("data/quests.json");
    QuestSet::from_json(&text).unwrap_or_else(|e| panic!("data/quests.json: {e}"))
}

/// The yard's dialogues by name, each read by `Dialogue::parse`.
fn dialogues() -> BTreeMap<String, Dialogue> {
    let dir = data("worlds/yard/agents/dialogue");
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("a dialogue entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let name = path.file_stem().and_then(|s| s.to_str()).expect("a dialogue name").to_string();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let dialogue = Dialogue::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(dialogue.id, name, "{} names itself {:?}", path.display(), dialogue.id);
        out.insert(name, dialogue);
    }
    out
}

#[test]
fn quest_data_quests_name_real_agents_and_reward_items() {
    let set = quests();
    let defs = defs();
    let items = item_ids();
    let dialogues = dialogues();
    assert!(!set.quests.is_empty(), "data/quests.json has no quests");
    for q in &set.quests {
        // the giver, and any agent a step talks or delivers to, is a def with a dialogue
        let mut who = vec![q.giver.as_str()];
        for step in &q.steps {
            if let Goal::Talk { to } | Goal::Deliver { to, .. } = &step.goal {
                who.push(to.as_str());
            }
        }
        for name in who {
            let dialogue = defs.get(name).unwrap_or_else(|| panic!("quest {}: no agent def {name:?}", q.id));
            let dialogue = dialogue.as_ref().unwrap_or_else(|| panic!("quest {}: agent {name:?} has no dialogue", q.id));
            assert!(dialogues.contains_key(dialogue), "quest {}: agent {name:?} names no dialogue file {dialogue:?}", q.id);
        }
        for (item, _) in &q.rewards.items {
            assert!(items.contains(item), "quest {}: reward item {item:?} is not in data/items.json", q.id);
        }
    }
}

#[test]
fn quest_data_boss_step_names_crypt_lord_and_marks_the_objective() {
    let set = quests();
    let q = set.get("crypt_heart").expect("the crypt_heart quest");
    let boss = q
        .steps
        .iter()
        .find(|s| matches!(&s.goal, Goal::Kill { def, .. } if def.as_str() == "crypt_lord"))
        .expect("a kill step for crypt_lord");
    assert_eq!(boss.id, "boss");
    // D6 resolves this marker to the dungeon's Objective entity, so the goal room can be found
    // before the boss has spawned
    assert_eq!(boss.marker, Some(Marker::Objective));
}

#[test]
fn quest_data_dialogue_references_resolve_and_limits_hold() {
    let set = quests();
    let items = item_ids();
    let dialogues = dialogues();
    // a def's dialogue must be one of the files
    for (def, dialogue) in defs() {
        if let Some(name) = dialogue {
            assert!(dialogues.contains_key(&name), "def {def:?} names no dialogue file {name:?}");
        }
    }
    assert!(dialogues.contains_key("warden"), "data/worlds/yard/agents/dialogue/warden.json");
    for (name, d) in &dialogues {
        assert!(!d.start.is_empty() && d.start.len() <= MAX_START, "{name}: start has {} nodes", d.start.len());
        for (node_name, node) in &d.nodes {
            let here = format!("{name}.{node_name}");
            assert!(node.line.chars().count() <= MAX_LINE_CHARS, "{here}: line is over {MAX_LINE_CHARS} characters");
            check_condition(&set, &items, &node.when, &here);
            check_effects(&set, &items, &node.effects, &here);
            for (i, choice) in node.choices.iter().enumerate() {
                let at = format!("{here}.choices[{i}]");
                assert!(choice.text.chars().count() <= MAX_CHOICE_CHARS, "{at}: choice is over {MAX_CHOICE_CHARS} characters");
                check_condition(&set, &items, &choice.when, &at);
                check_effects(&set, &items, &choice.effects, &at);
            }
        }
    }
}

/// A quest step named by a condition or an effect must exist.
fn check_step(set: &QuestSet, quest: &str, step: &str, at: &str) {
    let q = set.get(quest).unwrap_or_else(|| panic!("{at}: no quest {quest:?}"));
    assert!(q.steps.iter().any(|s| s.id == step), "{at}: quest {quest:?} has no step {step:?}");
}

fn check_condition(set: &QuestSet, items: &BTreeSet<String>, c: &Condition, at: &str) {
    if let Some((quest, step)) = &c.quest_step {
        check_step(set, quest, step, at);
    }
    if let Some(quest) = &c.quest_done {
        assert!(set.get(quest).is_some(), "{at}: quest_done names no quest {quest:?}");
    }
    if let Some((item, _)) = &c.has_item {
        assert!(items.contains(item), "{at}: has_item names no item {item:?}");
    }
}

fn check_effects(set: &QuestSet, items: &BTreeSet<String>, effects: &[Effect], at: &str) {
    for effect in effects {
        match effect {
            Effect::StartQuest(quest) | Effect::QuestAdvance(quest) => {
                assert!(set.get(quest).is_some(), "{at}: effect names no quest {quest:?}");
            }
            Effect::GiveItem(item, _) | Effect::TakeItem(item, _) => {
                assert!(items.contains(item), "{at}: effect names no item {item:?}");
            }
            _ => {}
        }
    }
}
