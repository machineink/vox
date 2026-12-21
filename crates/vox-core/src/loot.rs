//! What a dead agent or a chest drops, read from `data/loot.json`: tables of weighted entries
//! with a count range each, rolled a set number of times, plus items that always drop. Which
//! table an agent definition uses, and which a dungeon marker tag uses, are two maps in the same
//! file. Rolling takes the caller's [`Rng`], so the same seed gives the same drops on every
//! target. The file is data a person or a pack may write, so it is read as untrusted: capped,
//! every field checked, every item and table named must exist, ids unique.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use vox_art::Rng;

use crate::item::Items;

/// Most tables a file may list.
pub const MAX_TABLES: usize = 64;
/// Most entries one table may list, and most `always` items.
pub const MAX_ENTRIES: usize = 64;
/// Most rolls one table may make.
pub const MAX_ROLLS: u8 = 16;
/// Largest weight one entry may have; keeps the sum of a table far from overflow.
pub const MAX_WEIGHT: u32 = 10_000;
/// Most agent or chest links a file may list.
pub const MAX_LINKS: usize = 256;
/// Largest `loot.json`, in bytes.
pub const MAX_JSON: usize = 1 << 18;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    tables: Vec<RawTable>,
    #[serde(default)]
    agents: Links,
    #[serde(default)]
    chests: Links,
}

/// A name-to-table map that refuses a repeated key. serde_json would let the later one replace
/// the earlier, so a file that maps one agent twice would be taken silently.
#[derive(Default)]
struct Links(BTreeMap<String, String>);

impl<'de> Deserialize<'de> for Links {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Links;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a map of names to table ids")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<Links, A::Error> {
                let mut out = BTreeMap::new();
                while let Some((k, v)) = m.next_entry::<String, String>()? {
                    if out.contains_key(&k) {
                        return Err(serde::de::Error::custom(format!("{k:?} is listed twice")));
                    }
                    out.insert(k, v);
                }
                Ok(Links(out))
            }
        }
        d.deserialize_map(V)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTable {
    id: String,
    rolls: [u8; 2],
    #[serde(default)]
    entries: Vec<RawEntry>,
    #[serde(default)]
    always: Vec<RawAlways>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    item: String,
    weight: u32,
    count: [u16; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAlways {
    item: String,
    count: [u16; 2],
}

/// One thing a roll may pick.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    item: String,
    weight: u32,
    count: (u16, u16),
}

/// One loot table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub id: String,
    rolls: (u8, u8),
    entries: Vec<Entry>,
    total_weight: u32,
    always: Vec<(String, (u16, u16))>,
}

/// Every loot table, and the links from agent definitions and marker tags to them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loot {
    tables: BTreeMap<String, Table>,
    agents: BTreeMap<String, String>,
    chests: BTreeMap<String, String>,
}

fn good_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// Checks a count range against the item's stack; the first problem is the error.
fn check_count(table: &str, item: &str, count: [u16; 2], items: &Items) -> Result<(u16, u16), String> {
    let Some(def) = items.get(item) else {
        return Err(format!("table {table}: item {item:?} is not in items.json"));
    };
    let [lo, hi] = count;
    if lo == 0 || lo > hi || hi > def.stack {
        return Err(format!("table {table}: item {item} count [{lo}, {hi}] must be 1 or more, lo <= hi <= the stack ({})", def.stack));
    }
    Ok((lo, hi))
}

impl Loot {
    /// Reads and checks a loot file against the items; the first problem is the error.
    pub fn from_json(text: &str, items: &Items) -> Result<Loot, String> {
        if text.len() > MAX_JSON {
            return Err(format!("loot.json is over {MAX_JSON} bytes"));
        }
        let file: File = serde_json::from_str(text).map_err(|e| format!("loot.json: {e}"))?;
        if file.version != 1 {
            return Err(format!("loot.json: version {} is not known", file.version));
        }
        if file.tables.len() > MAX_TABLES {
            return Err(format!("loot.json: more than {MAX_TABLES} tables"));
        }
        if file.agents.0.len() > MAX_LINKS || file.chests.0.len() > MAX_LINKS {
            return Err(format!("loot.json: more than {MAX_LINKS} agents or chests"));
        }
        let mut tables = BTreeMap::new();
        for raw in file.tables {
            let id = raw.id;
            if !good_id(&id) {
                return Err(format!("table {id:?}: an id is 1 to 32 of a-z, 0-9 and _"));
            }
            if raw.entries.len() > MAX_ENTRIES || raw.always.len() > MAX_ENTRIES {
                return Err(format!("table {id}: more than {MAX_ENTRIES} entries"));
            }
            let [rmin, rmax] = raw.rolls;
            if rmin > rmax || rmax > MAX_ROLLS {
                return Err(format!("table {id}: rolls [{rmin}, {rmax}] must be min <= max <= {MAX_ROLLS}"));
            }
            if rmax > 0 && raw.entries.is_empty() {
                return Err(format!("table {id}: it rolls but has no entries"));
            }
            let mut entries = Vec::with_capacity(raw.entries.len());
            let mut seen = BTreeSet::new();
            let mut total_weight = 0u32;
            for e in raw.entries {
                if e.weight == 0 || e.weight > MAX_WEIGHT {
                    return Err(format!("table {id}: item {} weight {} is not 1 to {MAX_WEIGHT}", e.item, e.weight));
                }
                if !seen.insert(e.item.clone()) {
                    return Err(format!("table {id}: item {} is listed twice in its entries", e.item));
                }
                let count = check_count(&id, &e.item, e.count, items)?;
                total_weight += e.weight;
                entries.push(Entry { item: e.item, weight: e.weight, count });
            }
            let mut always = Vec::with_capacity(raw.always.len());
            let mut seen = BTreeSet::new();
            for a in raw.always {
                if !seen.insert(a.item.clone()) {
                    return Err(format!("table {id}: item {} is listed twice in its always", a.item));
                }
                let count = check_count(&id, &a.item, a.count, items)?;
                always.push((a.item, count));
            }
            let table = Table { id: id.clone(), rolls: (rmin, rmax), entries, total_weight, always };
            if tables.insert(id.clone(), table).is_some() {
                return Err(format!("table {id} is listed twice"));
            }
        }
        for (what, map) in [("agent", &file.agents.0), ("chest", &file.chests.0)] {
            for (key, target) in map {
                // agent keys follow the agent def rule (`pack:` prefix, `-`, up to 64), chest tags ours
                let ok = if what == "agent" { crate::agent::is_id(key) } else { good_id(key) };
                if !ok {
                    return Err(format!("{what} {key:?} is not a valid name"));
                }
                if !tables.contains_key(target) {
                    return Err(format!("{what} {key}: table {target:?} does not exist"));
                }
            }
        }
        Ok(Loot { tables, agents: file.agents.0, chests: file.chests.0 })
    }

    pub fn table(&self, id: &str) -> Option<&Table> {
        self.tables.get(id)
    }

    /// The table an agent definition drops from, if it has one.
    pub fn for_agent(&self, def: &str) -> Option<&Table> {
        self.tables.get(self.agents.get(def)?)
    }

    /// The table a dungeon marker tag (such as `crypt_room`) fills a chest from, if it has one.
    pub fn for_chest(&self, tag: &str) -> Option<&Table> {
        self.tables.get(self.chests.get(tag)?)
    }

    pub fn len(&self) -> usize {
        self.tables.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// Every table, by id.
    pub fn iter(&self) -> impl Iterator<Item = &Table> {
        self.tables.values()
    }

    /// Rolls a table by id; none for a table that is not listed. See [`Table::roll`].
    pub fn roll(&self, table: &str, rng: &mut Rng) -> Option<Vec<(String, u16)>> {
        Some(self.tables.get(table)?.roll(rng))
    }
}

impl Table {
    /// What one kill or one chest drops: the `always` items, then the table's weighted rolls, with
    /// equal items merged into one count (first seen first). The draws come from `rng` in a fixed
    /// order, so the same generator state gives the same drops. A merged count may exceed one
    /// stack ([`crate::item::Item::stack`]): the caller splits it into stacks.
    pub fn roll(&self, rng: &mut Rng) -> Vec<(String, u16)> {
        let mut out: Vec<(String, u16)> = Vec::new();
        let mut add = |item: &str, n: u16| {
            if let Some(slot) = out.iter_mut().find(|(i, _)| i == item) {
                slot.1 = slot.1.saturating_add(n);
            } else {
                out.push((item.to_string(), n));
            }
        };
        for (item, (lo, hi)) in &self.always {
            add(item, lo + span(rng, *lo, *hi));
        }
        let (rmin, rmax) = self.rolls;
        let rolls = u32::from(rmin) + rng.below(u32::from(rmax - rmin) + 1);
        for _ in 0..rolls {
            // The weights sum to at most 64 * MAX_WEIGHT, so this fits a u32.
            let mut pick = rng.below(self.total_weight);
            for e in &self.entries {
                if pick < e.weight {
                    add(&e.item, e.count.0 + span(rng, e.count.0, e.count.1));
                    break;
                }
                pick -= e.weight;
            }
        }
        out
    }
}

/// A number in `0..=hi - lo`, so `lo + span` is in `lo..=hi`; the draw is always made, even for a
/// fixed count, to keep the sequence the same shape whatever the counts.
fn span(rng: &mut Rng, lo: u16, hi: u16) -> u16 {
    rng.below(u32::from(hi - lo) + 1) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: &str = r#"{"version":1,"items":[
        {"id":"coin_copper","name":"Copper coin","group":"valuable","stack":99,"value":1},
        {"id":"arrow","name":"Arrow","group":"ammo","stack":99,"value":1},
        {"id":"iron_sword","name":"Iron sword","group":"weapon","stack":1,"value":60}]}"#;

    const ONE: &str = r#"{"version":1,
        "tables":[{"id":"t","rolls":[1,1],"entries":[{"item":"coin_copper","weight":1,"count":[1,3]}],"always":[]}],
        "agents":{"imp":"t"},"chests":{"vault_room":"t"}}"#;

    fn items() -> Items {
        Items::from_json(ITEMS).unwrap()
    }

    fn shipped() -> (Items, Loot) {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/");
        let items = Items::from_json(&std::fs::read_to_string(format!("{dir}items.json")).expect("data/items.json")).unwrap();
        let loot = Loot::from_json(&std::fs::read_to_string(format!("{dir}loot.json")).expect("data/loot.json"), &items).expect("the shipped file checks");
        (items, loot)
    }

    #[test]
    fn loot_a_good_file_reads_and_links_resolve() {
        let loot = Loot::from_json(ONE, &items()).unwrap();
        assert_eq!(loot.len(), 1);
        assert_eq!(loot.for_agent("imp").unwrap().id, "t");
        assert_eq!(loot.for_chest("vault_room").unwrap().id, "t");
        assert!(loot.for_agent("nobody").is_none());
        assert!(loot.roll("missing", &mut Rng::new(1)).is_none());
    }

    #[test]
    fn loot_the_same_seed_gives_the_same_drops() {
        let (_, loot) = shipped();
        for table in loot.iter() {
            for seed in 0..50u64 {
                let a = table.roll(&mut Rng::new(seed));
                let b = table.roll(&mut Rng::new(seed));
                assert_eq!(a, b, "table {} seed {seed}", table.id);
            }
        }
        // And different seeds do differ somewhere.
        let chest = loot.table("crypt_chest").unwrap();
        let first = chest.roll(&mut Rng::new(0));
        assert!((1..50u64).any(|s| chest.roll(&mut Rng::new(s)) != first));
    }

    #[test]
    fn loot_weights_are_roughly_respected() {
        let text = r#"{"version":1,"tables":[{"id":"t","rolls":[1,1],"entries":[
            {"item":"coin_copper","weight":9,"count":[1,1]},
            {"item":"arrow","weight":1,"count":[1,1]}]}]}"#;
        let loot = Loot::from_json(text, &items()).unwrap();
        let mut rng = Rng::new(99);
        let (mut coins, mut arrows) = (0u32, 0u32);
        for _ in 0..10_000 {
            for (item, n) in loot.roll("t", &mut rng).unwrap() {
                match item.as_str() {
                    "coin_copper" => coins += u32::from(n),
                    "arrow" => arrows += u32::from(n),
                    other => panic!("unexpected {other}"),
                }
            }
        }
        assert_eq!(coins + arrows, 10_000);
        assert!((800..1200).contains(&arrows), "arrows {arrows} of 10000 for a weight of 10%");
    }

    #[test]
    fn loot_counts_stay_in_range_and_always_items_always_drop() {
        let (items, loot) = shipped();
        let boss = loot.for_agent("crypt_lord").unwrap();
        for seed in 0..500u64 {
            let drops = boss.roll(&mut Rng::new(seed));
            let coins = drops.iter().find(|(i, _)| i == "coin_copper").expect("the boss always drops coins").1;
            assert!((40..=60).contains(&coins), "coins {coins}");
            assert!(drops.len() >= 2, "one roll of gear besides the coins");
            let mut names: Vec<_> = drops.iter().map(|(i, _)| i.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), drops.len(), "equal items are merged");
            for (item, n) in &drops {
                assert!(*n >= 1 && items.get(item).is_some(), "{item} {n}");
            }
        }
    }

    #[test]
    fn loot_the_shipped_file_loads_against_the_shipped_items() {
        let (_, loot) = shipped();
        for id in ["crypt_mob", "crypt_chest", "crypt_boss"] {
            assert!(loot.table(id).is_some(), "{id}");
        }
        assert_eq!(loot.for_agent("crypt_skeleton").unwrap().id, "crypt_mob");
        assert_eq!(loot.for_agent("crypt_archer").unwrap().id, "crypt_mob");
        assert_eq!(loot.for_agent("crypt_lord").unwrap().id, "crypt_boss");
        assert_eq!(loot.for_chest("crypt_room").unwrap().id, "crypt_chest");
    }

    #[test]
    fn loot_hostile_files_are_refused() {
        let items = items();
        let bad = |from: &str, to: &str| Loot::from_json(&ONE.replace(from, to), &items).unwrap_err();
        assert!(bad("\"version\":1", "\"version\":2").contains("version"));
        assert!(bad("coin_copper", "ghost").contains("items.json"));
        assert!(bad("\"weight\":1", "\"weight\":0").contains("weight"));
        assert!(bad("\"weight\":1", "\"weight\":10001").contains("weight"));
        assert!(bad("[1,3]", "[3,1]").contains("count"));
        assert!(bad("[1,3]", "[0,3]").contains("count"));
        assert!(bad("[1,3]", "[1,100]").contains("count"));
        assert!(bad("\"rolls\":[1,1]", "\"rolls\":[2,1]").contains("rolls"));
        assert!(bad("\"rolls\":[1,1]", "\"rolls\":[1,17]").contains("rolls"));
        assert!(bad("\"id\":\"t\"", "\"id\":\"T\"").contains("id"));
        assert!(bad("\"imp\":\"t\"", "\"imp\":\"nope\"").contains("agent imp"));
        assert!(bad("\"vault_room\":\"t\"", "\"vault_room\":\"nope\"").contains("chest vault_room"));
        assert!(bad("\"entries\":[", "\"surprise\":1,\"entries\":[").contains("surprise"));
        assert!(bad("\"entries\":[{\"item\":\"coin_copper\",\"weight\":1,\"count\":[1,3]}]", "\"entries\":[]").contains("no entries"));
        let twice = ONE.replace("\"always\":[]", "\"always\":[{\"item\":\"arrow\",\"count\":[1,2]},{\"item\":\"arrow\",\"count\":[1,2]}]");
        assert!(Loot::from_json(&twice, &items).unwrap_err().contains("twice"));
        let dup = ONE.replace("\"always\":[]}]", "\"always\":[]},{\"id\":\"t\",\"rolls\":[0,0]}]");
        assert!(Loot::from_json(&dup, &items).unwrap_err().contains("twice"));
        assert!(Loot::from_json("[]", &items).is_err());
        assert!(Loot::from_json(&format!("{ONE}{}", " ".repeat(MAX_JSON)), &items).unwrap_err().contains("over"));
    }

    #[test]
    fn loot_too_many_tables_or_entries_are_refused() {
        let items = items();
        let table = |i: usize| format!(r#"{{"id":"t{i}","rolls":[0,0]}}"#);
        let many: Vec<String> = (0..=MAX_TABLES).map(table).collect();
        let text = format!(r#"{{"version":1,"tables":[{}]}}"#, many.join(","));
        assert!(Loot::from_json(&text, &items).unwrap_err().contains("tables"));
        let entry = r#"{"item":"arrow","weight":1,"count":[1,1]}"#;
        let entries = vec![entry; MAX_ENTRIES + 1].join(",");
        let text = format!(r#"{{"version":1,"tables":[{{"id":"t","rolls":[1,1],"entries":[{entries}]}}]}}"#);
        assert!(Loot::from_json(&text, &items).unwrap_err().contains("entries"));
    }

    #[test]
    fn loot_a_repeated_agent_or_chest_key_is_refused() {
        let items = items();
        let agents = ONE.replace("\"agents\":{\"imp\":\"t\"}", "\"agents\":{\"imp\":\"t\",\"imp\":\"t\"}");
        assert_ne!(agents, ONE);
        assert!(Loot::from_json(&agents, &items).unwrap_err().contains("twice"));
        let chests = ONE.replace("\"chests\":{\"vault_room\":\"t\"}", "\"chests\":{\"vault_room\":\"t\",\"vault_room\":\"t\"}");
        assert_ne!(chests, ONE);
        assert!(Loot::from_json(&chests, &items).unwrap_err().contains("twice"));
    }
}
