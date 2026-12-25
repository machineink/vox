//! What each item does when equipped or used, read from `data/gear.json`: a weapon's class,
//! damage, reach and ability, the ammo a bow takes, and what a potion heals. The items themselves
//! (name, stack, worth) stay in `data/items.json`; this file only adds behaviour to ids that
//! exist there. Damage and heal are in half-hearts, as in [`crate::health`]; damage is advisory
//! here, the combat rules read it. The file is data a person or a pack may write, so it is read
//! as untrusted: capped, every field checked, every item named must exist, items unique.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::health::MAX_HP;
use crate::item::Items;

/// Most entries a file may list.
pub const MAX_GEAR: usize = 256;
/// Largest `gear.json`, in bytes.
pub const MAX_JSON: usize = 1 << 18;
/// The most a potion may heal at once, in half-hearts: a full bar.
pub const MAX_HEAL: u8 = MAX_HP;
/// The farthest a weapon may reach, in metres.
pub const MAX_RANGE_M: f32 = 256.0;

/// What an item is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Weapon,
    Ammo,
    Consumable,
}

impl Kind {
    /// The item group an entry of this kind must be in.
    fn group(self) -> &'static str {
        match self {
            Kind::Weapon => "weapon",
            Kind::Ammo => "ammo",
            Kind::Consumable => "consumable",
        }
    }
}

/// A place on a character where an item is equipped. An enum so armour can be appended later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    Weapon,
    Ammo,
}

impl Slot {
    /// The slot's number on the wire (`ToClient::Inventory`'s `equipped`, `ToServer::UnequipItem`).
    /// Fixed once shipped: a new slot takes the next number, whatever the enum's order.
    pub fn code(self) -> u8 {
        match self {
            Slot::Weapon => 0,
            Slot::Ammo => 1,
        }
    }

    /// The slot a wire number names; `None` for a number this build does not know, which a
    /// receiver of a hostile message must treat as nothing.
    pub fn from_code(code: u8) -> Option<Slot> {
        match code {
            0 => Some(Slot::Weapon),
            1 => Some(Slot::Ammo),
            _ => None,
        }
    }
}

/// What one item does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gear {
    /// an id in `items.json`
    pub item: String,
    pub kind: Kind,
    /// where it is equipped; a weapon and ammo have one, a consumable has none
    #[serde(default)]
    pub slot: Option<Slot>,
    /// a weapon's class, from which a player's class is taken in M1
    #[serde(default)]
    pub class: Option<String>,
    /// least and most half-hearts a hit does; advisory, the combat rules decide
    #[serde(default)]
    pub damage: Option<[u8; 2]>,
    /// how far a weapon reaches, in metres
    #[serde(default)]
    pub range_m: Option<f32>,
    /// the ammo item a weapon takes
    #[serde(default)]
    pub ammo: Option<String>,
    /// the name of what the weapon's special attack does
    #[serde(default)]
    pub ability: Option<String>,
    /// half-hearts a consumable heals, 1 to [`MAX_HEAL`]
    #[serde(default)]
    pub heal: Option<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    gear: Vec<Gear>,
}

/// Every entry, by item id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gearbook {
    by_item: BTreeMap<String, Gear>,
}

/// A short lowercase word: 1 to 32 of a-z, 0-9 and `_`.
fn word_ok(s: &str) -> bool {
    crate::item::id_ok(s)
}

impl Gearbook {
    /// Reads and checks a gear file against the items; the first problem is the error.
    pub fn from_json(text: &str, items: &Items) -> Result<Gearbook, String> {
        if text.len() > MAX_JSON {
            return Err(format!("gear.json is over {MAX_JSON} bytes"));
        }
        let file: File = serde_json::from_str(text).map_err(|e| format!("gear.json: {e}"))?;
        if file.version != 1 {
            return Err(format!("gear.json: version {} is not known", file.version));
        }
        if file.gear.len() > MAX_GEAR {
            return Err(format!("gear.json: more than {MAX_GEAR} entries"));
        }
        let mut by_item = BTreeMap::new();
        for gear in file.gear {
            check(&gear, items)?;
            let id = gear.item.clone();
            if by_item.insert(id.clone(), gear).is_some() {
                return Err(format!("gear {id} is listed twice"));
            }
        }
        Ok(Gearbook { by_item })
    }

    pub fn get(&self, item: &str) -> Option<&Gear> {
        self.by_item.get(item)
    }

    pub fn len(&self) -> usize {
        self.by_item.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_item.is_empty()
    }

    /// Every entry, by item id.
    pub fn iter(&self) -> impl Iterator<Item = &Gear> {
        self.by_item.values()
    }
}

/// Checks one entry on its own and against the items.
fn check(g: &Gear, items: &Items) -> Result<(), String> {
    let id = &g.item;
    let Some(item) = items.get(id) else {
        return Err(format!("gear {id:?}: not an item in items.json"));
    };
    if item.group != g.kind.group() {
        return Err(format!("gear {id}: kind {:?} needs group {:?}, the item is {:?}", g.kind, g.kind.group(), item.group));
    }
    let want_slot = match g.kind {
        Kind::Weapon => Some(Slot::Weapon),
        Kind::Ammo => Some(Slot::Ammo),
        Kind::Consumable => None,
    };
    if g.slot != want_slot {
        return Err(format!("gear {id}: a {:?} has slot {want_slot:?}", g.kind));
    }
    let weapon = g.kind == Kind::Weapon;
    if !weapon && (g.class.is_some() || g.damage.is_some() || g.range_m.is_some() || g.ammo.is_some() || g.ability.is_some()) {
        return Err(format!("gear {id}: class, damage, range_m, ammo and ability are for weapons"));
    }
    if let Some(class) = &g.class
        && !word_ok(class)
    {
        return Err(format!("gear {id}: a class is 1 to 32 of a-z, 0-9 and _"));
    }
    if let Some(ability) = &g.ability
        && !word_ok(ability)
    {
        return Err(format!("gear {id}: an ability is 1 to 32 of a-z, 0-9 and _"));
    }
    if let Some([lo, hi]) = g.damage
        && (lo == 0 || lo > hi || hi > MAX_HP)
    {
        return Err(format!("gear {id}: damage is [least, most] with 1 <= least <= most <= {MAX_HP}"));
    }
    if let Some(range) = g.range_m
        && !(range.is_finite() && range > 0.0 && range <= MAX_RANGE_M)
    {
        return Err(format!("gear {id}: range_m is above 0 and at most {MAX_RANGE_M}"));
    }
    if let Some(ammo) = &g.ammo {
        match items.get(ammo) {
            Some(a) if a.group == "ammo" => {}
            Some(_) => return Err(format!("gear {id}: ammo {ammo:?} is not in the ammo group")),
            None => return Err(format!("gear {id}: ammo {ammo:?} is not an item in items.json")),
        }
    }
    match (g.kind, g.heal) {
        (Kind::Consumable, Some(h)) if (1..=MAX_HEAL).contains(&h) => {}
        (Kind::Consumable, _) => return Err(format!("gear {id}: a consumable heals 1 to {MAX_HEAL} half-hearts")),
        (_, Some(_)) => return Err(format!("gear {id}: heal is for consumables")),
        (_, None) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_codes_round_trip_and_unknown_ones_are_nothing() {
        for slot in [Slot::Weapon, Slot::Ammo] {
            assert_eq!(Slot::from_code(slot.code()), Some(slot));
        }
        assert_eq!((Slot::Weapon.code(), Slot::Ammo.code()), (0, 1), "the numbers are on the wire");
        assert_eq!(Slot::from_code(2), None);
        assert_eq!(Slot::from_code(255), None);
    }

    const ITEMS: &str = r#"{"version":1,"items":[
        {"id":"iron_sword","name":"Iron sword","group":"weapon","stack":1,"value":60},
        {"id":"hunting_bow","name":"Hunting bow","group":"weapon","stack":1,"value":50},
        {"id":"arrow","name":"Arrow","group":"ammo","stack":99,"value":1},
        {"id":"healing_potion","name":"Healing potion","group":"consumable","stack":20,"value":25},
        {"id":"apple","name":"Apple","group":"fruit","stack":64,"value":3}]}"#;

    const GOOD: &str = r#"{"version":1,"gear":[
        {"item":"hunting_bow","kind":"weapon","slot":"weapon","class":"ranger","damage":[2,4],"range_m":18.0,"ammo":"arrow","ability":"shoot"},
        {"item":"arrow","kind":"ammo","slot":"ammo"},
        {"item":"healing_potion","kind":"consumable","heal":10}]}"#;

    fn items() -> Items {
        Items::from_json(ITEMS).unwrap()
    }

    #[test]
    fn gear_a_good_file_reads() {
        let book = Gearbook::from_json(GOOD, &items()).unwrap();
        assert_eq!(book.len(), 3);
        let bow = book.get("hunting_bow").unwrap();
        assert_eq!(bow.slot, Some(Slot::Weapon));
        assert_eq!(bow.damage, Some([2, 4]));
        assert_eq!(bow.ammo.as_deref(), Some("arrow"));
        assert_eq!(book.get("healing_potion").unwrap().heal, Some(10));
        assert!(book.get("apple").is_none());
    }

    #[test]
    fn gear_bad_files_are_refused_with_the_item_named() {
        let bad = |from: &str, to: &str| Gearbook::from_json(&GOOD.replace(from, to), &items()).unwrap_err();
        assert!(bad("\"hunting_bow\",\"kind\"", "\"crossbow\",\"kind\"").contains("crossbow"));
        assert!(bad("\"ammo\":\"arrow\"", "\"ammo\":\"bolt\"").contains("bolt"));
        assert!(bad("\"ammo\":\"arrow\"", "\"ammo\":\"apple\"").contains("ammo group"));
        assert!(bad("\"item\":\"arrow\",\"kind\":\"ammo\"", "\"item\":\"apple\",\"kind\":\"ammo\"").contains("group"));
        assert!(bad("\"kind\":\"ammo\",\"slot\":\"ammo\"", "\"kind\":\"ammo\",\"slot\":\"weapon\"").contains("slot"));
        assert!(bad("\"heal\":10", "\"heal\":0").contains("heals"));
        assert!(bad("\"heal\":10", "\"heal\":21").contains("heals"));
        assert!(bad("\"damage\":[2,4]", "\"damage\":[5,4]").contains("damage"));
        assert!(bad("\"damage\":[2,4]", "\"damage\":[2,21]").contains("damage"));
        assert!(bad("\"range_m\":18.0", "\"range_m\":0.0").contains("range_m"));
        assert!(bad("\"range_m\":18.0", "\"range_m\":1e30").contains("range_m"));
        assert!(bad("\"class\":\"ranger\"", "\"class\":\"Ranger\"").contains("class"));
        assert!(bad("\"version\":1", "\"version\":2").contains("version"));
        assert!(bad("\"kind\":\"ammo\",\"slot\":\"ammo\"", "\"kind\":\"ammo\",\"slot\":\"ammo\",\"heal\":3").contains("heal"));
        assert!(bad("\"kind\":\"ammo\",\"slot\":\"ammo\"", "\"kind\":\"ammo\",\"slot\":\"ammo\",\"class\":\"ranger\"").contains("weapons"));
        assert!(bad("\"item\":\"healing_potion\"", "\"item\":\"healing_potion\",\"colour\":1").contains("colour"));
    }

    #[test]
    fn gear_duplicates_and_a_missing_heal_are_refused() {
        assert!(Gearbook::from_json(&GOOD.replace("18.0", "null"), &items()).is_ok(), "a null range is no range");
        let twice = GOOD.replace("]}", ",{\"item\":\"arrow\",\"kind\":\"ammo\",\"slot\":\"ammo\"}]}");
        assert!(Gearbook::from_json(&twice, &items()).unwrap_err().contains("twice"));
        let consumable_without_heal = GOOD.replace(",\"heal\":10", "");
        assert!(Gearbook::from_json(&consumable_without_heal, &items()).is_err());
    }

    #[test]
    fn gear_the_shipped_file_loads_against_the_shipped_items() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/");
        let items = Items::from_json(&std::fs::read_to_string(format!("{dir}items.json")).expect("data/items.json")).unwrap();
        let book = Gearbook::from_json(&std::fs::read_to_string(format!("{dir}gear.json")).expect("data/gear.json"), &items).expect("the shipped file checks");
        assert_eq!(book.len(), 4);
        assert_eq!(book.get("iron_sword").unwrap().class.as_deref(), Some("warrior"));
        assert_eq!(book.get("hunting_bow").unwrap().range_m, Some(18.0));
        assert_eq!(book.get("arrow").unwrap().slot, Some(Slot::Ammo));
        assert_eq!(book.get("healing_potion").unwrap().heal, Some(10));
    }
}
