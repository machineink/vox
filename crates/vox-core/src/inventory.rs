//! A player's things, as rules with no engine: a purse of copper coins, a bag of stacks and the
//! equipped slots, shared by the server (which keeps it) and the client (which shows it).
//!
//! Coins are the item `coin_copper`, but they are a purse, not stacks: they never use a bag
//! stack and are capped at [`MAX_COINS`]. Every other item is in the bag, at most [`MAX_HELD`] of
//! one item and [`BAG_STACKS`] stacks in all. A weapon equipped leaves the bag for its slot; the
//! ammo slot only names an item, the ammo itself stays in the bag. Counts that can come from the
//! network are added with checked or saturating arithmetic, as `usize` is 32 bits on wasm.

use std::collections::BTreeMap;

use crate::gear::{Gearbook, Kind, Slot};
use crate::item::Items;

/// The item whose count is the purse.
pub const COIN_ITEM: &str = "coin_copper";
/// The most coins a purse holds.
pub const MAX_COINS: u32 = 1_000_000;
/// The most of one item a bag holds.
pub const MAX_HELD: u32 = 9999;
/// How many stacks the bag has room for.
pub const BAG_STACKS: u32 = 24;

/// Why an item could not be equipped or unequipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipError {
    /// The item has no slot: it is not in the gear file, or it is a consumable.
    NotEquippable,
    /// There is none in the bag to equip.
    NotInBag,
    /// The item that would come back to the bag has no room.
    BagFull,
}

/// Coins, bag and equipped slots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    pub coins: u32,
    pub bag: BTreeMap<String, u32>,
    pub equipped: BTreeMap<Slot, String>,
}

/// Stacks that `count` of an item take when `stack` fit in one.
fn stacks_for(count: u32, stack: u16) -> u32 {
    count.div_ceil(u32::from(stack.max(1)))
}

impl Inventory {
    /// How many of `id` are held: the purse for coins, the bag for anything else.
    pub fn count(&self, id: &str) -> u32 {
        if id == COIN_ITEM { self.coins } else { self.bag.get(id).copied().unwrap_or(0) }
    }

    /// Stacks the bag uses. Coins are not counted. An item the catalogue lacks counts as stacks
    /// of one, so it is never undercounted.
    pub fn stacks_used(&self, items: &Items) -> u32 {
        self.bag.iter().fold(0u32, |used, (id, &n)| used.saturating_add(stacks_for(n, items.get(id).map_or(1, |i| i.stack))))
    }

    /// Puts up to `n` of `id` in and returns how many fitted: under [`MAX_COINS`] for coins, and
    /// under [`MAX_HELD`], the stack size and the free stacks for anything else. An item the
    /// catalogue lacks fits none.
    pub fn add(&mut self, items: &Items, id: &str, n: u32) -> u32 {
        if id == COIN_ITEM {
            let fitted = n.min(MAX_COINS.saturating_sub(self.coins));
            self.coins += fitted;
            return fitted;
        }
        let Some(item) = items.get(id) else { return 0 };
        let held = self.count(id);
        let free = BAG_STACKS.saturating_sub(self.stacks_used(items));
        // room in the stacks it already fills, plus the empty stacks it may take
        let room = u64::from(stacks_for(held, item.stack).saturating_add(free)) * u64::from(item.stack) - u64::from(held);
        let fitted = u64::from(n).min(room).min(u64::from(MAX_HELD.saturating_sub(held))) as u32;
        if fitted > 0 {
            *self.bag.entry(id.to_string()).or_insert(0) += fitted;
        }
        fitted
    }

    /// Takes up to `n` of `id` out and returns how many came out. If the bag's last of the
    /// equipped ammo goes, the ammo slot is cleared, as it would name nothing.
    pub fn remove(&mut self, id: &str, n: u32) -> u32 {
        if id == COIN_ITEM {
            let taken = n.min(self.coins);
            self.coins -= taken;
            return taken;
        }
        let Some(held) = self.bag.get_mut(id) else { return 0 };
        let taken = n.min(*held);
        *held -= taken;
        if *held == 0 {
            self.bag.remove(id);
            if self.equipped.get(&Slot::Ammo).is_some_and(|a| a == id) {
                self.equipped.remove(&Slot::Ammo);
            }
        }
        taken
    }

    /// Equips `id` from the bag. A weapon moves one into its slot and the one it displaces goes
    /// back to the bag, returned; if that would overflow the bag, nothing changes. Ammo moves
    /// nothing: the slot names it, and it needs at least one in the bag; the answer is `None`.
    pub fn equip(&mut self, items: &Items, gear: &Gearbook, id: &str) -> Result<Option<String>, EquipError> {
        let slot = gear.get(id).and_then(|g| g.slot).ok_or(EquipError::NotEquippable)?;
        if self.count(id) == 0 {
            return Err(EquipError::NotInBag);
        }
        if slot == Slot::Ammo {
            self.equipped.insert(slot, id.to_string());
            return Ok(None);
        }
        // work on a copy so a full bag leaves the original as it was
        let mut next = self.clone();
        next.remove(id, 1);
        let displaced = next.equipped.insert(slot, id.to_string());
        if let Some(old) = &displaced
            && next.add(items, old, 1) != 1
        {
            return Err(EquipError::BagFull);
        }
        *self = next;
        Ok(displaced)
    }

    /// Empties `slot`. A weapon goes back to the bag (or [`EquipError::BagFull`] and stays); ammo
    /// just stops being named. Returns what was in the slot, `None` if it was empty.
    pub fn unequip(&mut self, items: &Items, slot: Slot) -> Result<Option<String>, EquipError> {
        let Some(id) = self.equipped.get(&slot).cloned() else { return Ok(None) };
        if slot != Slot::Ammo && self.add(items, &id, 1) != 1 {
            return Err(EquipError::BagFull);
        }
        self.equipped.remove(&slot);
        Ok(Some(id))
    }

    /// Can one `id` be used now: it is a consumable with a heal, and there is one to use.
    pub fn can_use(&self, gear: &Gearbook, id: &str) -> bool {
        gear.get(id).is_some_and(|g| g.kind == Kind::Consumable && g.heal.is_some()) && self.count(id) > 0
    }

    /// The class of the equipped weapon: in M1 a character's class comes from it.
    pub fn class_of<'a>(&self, gear: &'a Gearbook) -> Option<&'a str> {
        gear.get(self.equipped.get(&Slot::Weapon)?)?.class.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: &str = r#"{"version":1,"items":[
        {"id":"coin_copper","name":"Copper coin","group":"valuable","stack":99,"value":1},
        {"id":"iron_sword","name":"Iron sword","group":"weapon","stack":1,"value":60},
        {"id":"hunting_bow","name":"Hunting bow","group":"weapon","stack":1,"value":50},
        {"id":"arrow","name":"Arrow","group":"ammo","stack":99,"value":1},
        {"id":"healing_potion","name":"Healing potion","group":"consumable","stack":20,"value":25},
        {"id":"apple","name":"Apple","group":"fruit","stack":64,"value":3}]}"#;

    const GEAR: &str = r#"{"version":1,"gear":[
        {"item":"iron_sword","kind":"weapon","slot":"weapon","class":"warrior","damage":[3,5],"ability":"cleave"},
        {"item":"hunting_bow","kind":"weapon","slot":"weapon","class":"ranger","damage":[2,4],"range_m":18.0,"ammo":"arrow","ability":"shoot"},
        {"item":"arrow","kind":"ammo","slot":"ammo"},
        {"item":"healing_potion","kind":"consumable","heal":10}]}"#;

    fn setup() -> (Items, Gearbook) {
        let items = Items::from_json(ITEMS).unwrap();
        let gear = Gearbook::from_json(GEAR, &items).unwrap();
        (items, gear)
    }

    #[test]
    fn inventory_stack_maths() {
        let (items, _) = setup();
        let mut inv = Inventory::default();
        assert_eq!(inv.add(&items, "apple", 64), 64);
        assert_eq!(inv.stacks_used(&items), 1);
        assert_eq!(inv.add(&items, "apple", 1), 1);
        assert_eq!(inv.stacks_used(&items), 2);
        assert_eq!(inv.add(&items, "iron_sword", 2), 2);
        assert_eq!(inv.stacks_used(&items), 4);
        assert_eq!(inv.remove("apple", 2), 2);
        assert_eq!(inv.count("apple"), 63);
        assert_eq!(inv.stacks_used(&items), 3);
        assert_eq!(inv.remove("apple", 100), 63);
        assert!(!inv.bag.contains_key("apple"));
        assert_eq!(inv.remove("apple", 1), 0);
        assert_eq!(inv.add(&items, "no_such_item", 1), 0);
    }

    #[test]
    fn inventory_refuses_what_does_not_fit() {
        let (items, _) = setup();
        let mut inv = Inventory::default();
        // 24 swords fill 24 stacks of one
        assert_eq!(inv.add(&items, "iron_sword", 30), 24);
        assert_eq!(inv.stacks_used(&items), BAG_STACKS);
        assert_eq!(inv.add(&items, "apple", 1), 0);
        assert_eq!(inv.add(&items, "iron_sword", 1), 0);
        // a huge ask fits only the 24 stacks of 99, and a count near u32::MAX does not wrap
        let mut inv = Inventory::default();
        assert_eq!(inv.add(&items, "arrow", u32::MAX), 2376);
        assert_eq!(inv.add(&items, "arrow", u32::MAX), 0);
        assert_eq!(inv.remove("arrow", u32::MAX), 2376);
        assert!(inv.bag.is_empty());
    }

    #[test]
    fn inventory_coins_are_a_purse_not_stacks() {
        let (items, _) = setup();
        let mut inv = Inventory::default();
        assert_eq!(inv.add(&items, COIN_ITEM, 500), 500);
        assert_eq!(inv.coins, 500);
        assert_eq!(inv.stacks_used(&items), 0);
        assert!(inv.bag.is_empty());
        assert_eq!(inv.remove(COIN_ITEM, 200), 200);
        assert_eq!(inv.remove(COIN_ITEM, 1000), 300);
        assert_eq!(inv.coins, 0);
    }

    #[test]
    fn inventory_a_full_purse_and_a_full_bag_both_fit() {
        let (items, _) = setup();
        let mut inv = Inventory::default();
        assert_eq!(inv.add(&items, COIN_ITEM, MAX_COINS), MAX_COINS);
        assert_eq!(inv.add(&items, "arrow", 2376), 2376);
        assert_eq!(inv.coins, MAX_COINS);
        assert_eq!(inv.stacks_used(&items), BAG_STACKS);
        assert_eq!(inv.add(&items, "arrow", 1), 0, "the bag is full");
    }

    #[test]
    fn inventory_coins_past_the_cap_are_refused() {
        let (items, _) = setup();
        let mut inv = Inventory::default();
        assert_eq!(inv.add(&items, COIN_ITEM, MAX_COINS - 10), MAX_COINS - 10);
        assert_eq!(inv.add(&items, COIN_ITEM, 25), 10);
        assert_eq!(inv.add(&items, COIN_ITEM, 1), 0);
        assert_eq!(inv.add(&items, COIN_ITEM, u32::MAX), 0);
        assert_eq!(inv.coins, MAX_COINS);
    }

    #[test]
    fn inventory_equip_swaps_a_weapon_and_returns_the_old_one() {
        let (items, gear) = setup();
        let mut inv = Inventory::default();
        inv.add(&items, "iron_sword", 1);
        inv.add(&items, "hunting_bow", 1);
        assert_eq!(inv.equip(&items, &gear, "iron_sword"), Ok(None));
        assert_eq!(inv.equipped.get(&Slot::Weapon).map(String::as_str), Some("iron_sword"));
        assert_eq!(inv.count("iron_sword"), 0);
        assert_eq!(inv.class_of(&gear), Some("warrior"));
        assert_eq!(inv.equip(&items, &gear, "hunting_bow"), Ok(Some("iron_sword".to_string())));
        assert_eq!(inv.count("iron_sword"), 1, "the displaced sword is back in the bag");
        assert_eq!(inv.count("hunting_bow"), 0);
        assert_eq!(inv.class_of(&gear), Some("ranger"));
        assert_eq!(inv.unequip(&items, Slot::Weapon), Ok(Some("hunting_bow".to_string())));
        assert_eq!(inv.count("hunting_bow"), 1);
        assert_eq!(inv.class_of(&gear), None);
        assert_eq!(inv.unequip(&items, Slot::Weapon), Ok(None));
    }

    #[test]
    fn inventory_equip_refuses_what_it_cannot_do() {
        let (items, gear) = setup();
        let mut inv = Inventory::default();
        assert_eq!(inv.equip(&items, &gear, "iron_sword"), Err(EquipError::NotInBag));
        inv.add(&items, "healing_potion", 1);
        inv.add(&items, "apple", 1);
        assert_eq!(inv.equip(&items, &gear, "healing_potion"), Err(EquipError::NotEquippable));
        assert_eq!(inv.equip(&items, &gear, "apple"), Err(EquipError::NotEquippable));
        assert_eq!(inv.equip(&items, &gear, COIN_ITEM), Err(EquipError::NotEquippable));
    }

    #[test]
    fn inventory_equip_that_would_overflow_the_bag_changes_nothing() {
        let (items, gear) = setup();
        let mut inv = Inventory::default();
        inv.add(&items, "iron_sword", 1);
        inv.equip(&items, &gear, "iron_sword").unwrap();
        // fill every stack with bows; the one in hand cannot go back to a full bag
        assert_eq!(inv.add(&items, "hunting_bow", 30), 24);
        // unequip has nowhere to put the sword
        let same = inv.clone();
        assert_eq!(inv.unequip(&items, Slot::Weapon), Err(EquipError::BagFull));
        assert_eq!(inv, same);
        // equipping a bow frees its stack, so the sword fits back
        assert_eq!(inv.equip(&items, &gear, "hunting_bow"), Ok(Some("iron_sword".to_string())));
        assert_eq!(inv.stacks_used(&items), BAG_STACKS);
        // a bag full of other things still takes the swap: equipping the bow frees its stack
        let mut inv = Inventory::default();
        inv.add(&items, "hunting_bow", 1);
        inv.equipped.insert(Slot::Weapon, "iron_sword".to_string());
        inv.add(&items, "apple", 64 * 23);
        assert_eq!(inv.stacks_used(&items), BAG_STACKS);
        // the bow's own stack is freed by equipping it, so this one fits too
        assert_eq!(inv.equip(&items, &gear, "hunting_bow"), Ok(Some("iron_sword".to_string())));
    }

    #[test]
    fn inventory_ammo_slot_names_the_arrow_and_the_arrows_stay() {
        let (items, gear) = setup();
        let mut inv = Inventory::default();
        assert_eq!(inv.equip(&items, &gear, "arrow"), Err(EquipError::NotInBag));
        inv.add(&items, "arrow", 40);
        assert_eq!(inv.equip(&items, &gear, "arrow"), Ok(None));
        assert_eq!(inv.equipped.get(&Slot::Ammo).map(String::as_str), Some("arrow"));
        assert_eq!(inv.count("arrow"), 40, "nothing moved");
        assert_eq!(inv.remove("arrow", 1), 1);
        assert_eq!(inv.count("arrow"), 39);
        assert_eq!(inv.equipped.get(&Slot::Ammo).map(String::as_str), Some("arrow"));
        // the last arrow gone, the slot names nothing
        assert_eq!(inv.remove("arrow", 39), 39);
        assert!(!inv.equipped.contains_key(&Slot::Ammo));
        // unequip names it back without touching the bag
        inv.add(&items, "arrow", 5);
        inv.equip(&items, &gear, "arrow").unwrap();
        assert_eq!(inv.unequip(&items, Slot::Ammo), Ok(Some("arrow".to_string())));
        assert_eq!(inv.count("arrow"), 5);
    }

    #[test]
    fn inventory_can_use_needs_a_consumable_in_hand() {
        let (items, gear) = setup();
        let mut inv = Inventory::default();
        assert!(!inv.can_use(&gear, "healing_potion"));
        inv.add(&items, "healing_potion", 1);
        inv.add(&items, "apple", 1);
        assert!(inv.can_use(&gear, "healing_potion"));
        assert!(!inv.can_use(&gear, "apple"));
        inv.remove("healing_potion", 1);
        assert!(!inv.can_use(&gear, "healing_potion"));
    }
}
