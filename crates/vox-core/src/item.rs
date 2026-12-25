//! The items: things a player or a villager can hold that are not blocks (a carrot, an axe, a
//! coin), read from `data/items.json`. Each has an id (the name of its model in `data/items`), a
//! group, how many fit in a slot and what it is worth in copper coins, which is all trade needs.
//! The file is data a person or a pack may write, so it is read as untrusted: capped, every field
//! checked, ids unique.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Most items a file may list.
pub const MAX_ITEMS: usize = 1024;
/// Largest `items.json`, in bytes.
pub const MAX_JSON: usize = 1 << 20;
/// Most that fit in one slot, whatever the file says.
pub const MAX_STACK: u16 = 99;
/// The groups an item may be in.
pub const GROUPS: [&str; 12] = ["crop", "fruit", "food", "seed", "animal", "tool", "material", "valuable", "household", "weapon", "ammo", "consumable"];

/// Longest item or ability id, in bytes.
pub const MAX_ID: usize = 32;

/// Whether an item or ability id is well formed: 1 to [`MAX_ID`] bytes of `[a-z0-9_]`. The item
/// file, gear, abilities and the wire's item and combat checks all call it.
pub fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// One kind of item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// lowercase letters, digits and `_`; also the model's name in `data/items`
    pub id: String,
    pub name: String,
    pub group: String,
    /// how many fit in one slot, 1 to [`MAX_STACK`]
    pub stack: u16,
    /// what one is worth in copper coins, at least 1
    pub value: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    items: Vec<Item>,
}

/// Every item, by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Items {
    by_id: BTreeMap<String, Item>,
}

impl Items {
    /// Reads and checks an item file; the first problem is the error.
    pub fn from_json(text: &str) -> Result<Items, String> {
        if text.len() > MAX_JSON {
            return Err(format!("items.json is over {MAX_JSON} bytes"));
        }
        let file: File = serde_json::from_str(text).map_err(|e| format!("items.json: {e}"))?;
        if file.version != 1 {
            return Err(format!("items.json: version {} is not known", file.version));
        }
        if file.items.len() > MAX_ITEMS {
            return Err(format!("items.json: more than {MAX_ITEMS} items"));
        }
        let mut by_id = BTreeMap::new();
        for item in file.items {
            let id = item.id.clone();
            if !id_ok(&id) {
                return Err(format!("item {id:?}: an id is 1 to {MAX_ID} of a-z, 0-9 and _"));
            }
            if item.name.is_empty() || item.name.len() > 40 || item.name.chars().any(char::is_control) {
                return Err(format!("item {id}: a name is 1 to 40 characters, none a control"));
            }
            if !GROUPS.contains(&item.group.as_str()) {
                return Err(format!("item {id}: group {:?} is not one of {GROUPS:?}", item.group));
            }
            if item.stack == 0 || item.stack > MAX_STACK {
                return Err(format!("item {id}: a stack is 1 to {MAX_STACK}"));
            }
            if item.value == 0 {
                return Err(format!("item {id}: a value is at least 1"));
            }
            if by_id.insert(id.clone(), item).is_some() {
                return Err(format!("item {id} is listed twice"));
            }
        }
        Ok(Items { by_id })
    }

    pub fn get(&self, id: &str) -> Option<&Item> {
        self.by_id.get(id)
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// Every item, by id.
    pub fn iter(&self) -> impl Iterator<Item = &Item> {
        self.by_id.values()
    }

    /// What `count` of `id` are worth in copper coins; none for an item that is not listed.
    pub fn worth(&self, id: &str, count: u32) -> Option<u64> {
        Some(u64::from(self.by_id.get(id)?.value) * u64::from(count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = r#"{"version":1,"items":[{"id":"apple","name":"Apple","group":"fruit","stack":64,"value":3}]}"#;

    #[test]
    fn a_good_file_reads_and_prices_a_stack() {
        let items = Items::from_json(ONE).unwrap();
        assert_eq!(items.get("apple").unwrap().stack, 64);
        assert_eq!(items.worth("apple", 10), Some(30));
        assert_eq!(items.worth("pear", 1), None);
    }

    #[test]
    fn bad_files_are_refused_with_the_item_named() {
        let bad = |from: &str, to: &str| Items::from_json(&ONE.replace(from, to)).unwrap_err();
        assert!(bad("\"apple\"", "\"Apple\"").contains("id"));
        assert!(bad("fruit", "quest").contains("group"));
        assert!(bad("\"stack\":64", "\"stack\":100").contains("stack"));
        assert!(bad("\"value\":3", "\"value\":0").contains("value"));
        assert!(bad("\"version\":1", "\"version\":2").contains("version"));
        assert!(Items::from_json(&ONE.replace("]}", ",{\"id\":\"apple\",\"name\":\"B\",\"group\":\"fruit\",\"stack\":1,\"value\":1}]}")).unwrap_err().contains("twice"));
    }

    #[test]
    fn item_weapon_ammo_and_consumable_groups_parse() {
        let text = r#"{"version":1,"items":[
            {"id":"iron_sword","name":"Iron sword","group":"weapon","stack":1,"value":60},
            {"id":"arrow","name":"Arrow","group":"ammo","stack":99,"value":1},
            {"id":"healing_potion","name":"Healing potion","group":"consumable","stack":20,"value":25}]}"#;
        let items = Items::from_json(text).unwrap();
        assert_eq!(items.get("iron_sword").unwrap().group, "weapon");
        assert_eq!(items.get("arrow").unwrap().group, "ammo");
        assert_eq!(items.get("healing_potion").unwrap().group, "consumable");
    }

    #[test]
    fn the_shipped_catalogue_has_its_checked_items() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/items.json")).expect("data/items.json");
        let items = Items::from_json(&text).expect("the shipped file checks");
        assert_eq!(items.len(), 84);
        assert_eq!(items.get("coin_copper").unwrap().value, 1, "the copper coin is the unit");
    }
}
