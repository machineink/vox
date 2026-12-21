//! The client's side of the bag (docs/design/combat.md, items): what the server last said you
//! carry (`ToClient::Inventory`) and the drops lying near you (`ToClient::Drops`), the item and gear
//! catalogues read from the same two data files the server embeds, and the messages that act on
//! them (equip, unequip, use, drop, pick up). The server decides every one; the client shows
//! what it says back.

use std::sync::OnceLock;

use vox_core::gear::{Gearbook, Kind};
use vox_core::item::Items;
use vox_core::wire::{self, DropChange, ItemStack, MAX_DROP_CHANGES, ToServer};

use crate::client::WorldClient;

/// The most drops kept near you: a list longer than the server's per-message cap is not trusted
/// to stay small, since a missed `Gone` is never sent again.
const MAX_DROPS_KEPT: usize = MAX_DROP_CHANGES * 4;

/// The items every client knows, from the repository's `data/items.json`.
pub fn items() -> &'static Items {
    static ITEMS: OnceLock<Items> = OnceLock::new();
    ITEMS.get_or_init(|| Items::from_json(include_str!("../../../data/items.json")).expect("data/items.json checks"))
}

/// What each item does, from the repository's `data/gear.json`.
pub fn gearbook() -> &'static Gearbook {
    static GEAR: OnceLock<Gearbook> = OnceLock::new();
    GEAR.get_or_init(|| Gearbook::from_json(include_str!("../../../data/gear.json"), items()).expect("data/gear.json checks"))
}

/// An item's name for display: the catalogue's, as its file writes it, or its id spelt out for one
/// it lacks. The Bag, the strip and the drops' labels all use this one rule.
pub fn name_of(items: &Items, id: &str) -> String {
    items.get(id).map_or_else(|| crate::hud::pretty(id), |i| i.name.clone())
}

/// Whether the item heals when used: the one rule behind the Bag's Use button and the quick-use
/// key.
pub fn heals(gear: &Gearbook, id: &str) -> bool {
    gear.get(id).is_some_and(|g| g.kind == Kind::Consumable && g.heal.is_some())
}

/// The item groups the client draws apart, shared by the Bag's text colours and the drops' cubes
/// (each picks its own colour for a group). A group not listed is [`Group::Other`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Weapon,
    Ammo,
    Consumable,
    Food,
    Valuable,
    Tool,
    Animal,
    Other,
}

impl Group {
    /// The group a catalogue group name falls in; an empty name (an item the catalogue lacks) is
    /// [`Group::Other`].
    pub fn of(name: &str) -> Group {
        match name {
            "weapon" => Group::Weapon,
            "ammo" => Group::Ammo,
            "consumable" => Group::Consumable,
            "food" | "fruit" | "crop" | "seed" => Group::Food,
            "valuable" => Group::Valuable,
            "tool" | "household" => Group::Tool,
            "animal" => Group::Animal,
            _ => Group::Other,
        }
    }
}

/// An item id that is `Copy`, so a menu button can carry it (`menu::Choice` is `Copy`). It holds
/// only ids that pass [`wire::sane_item_id`], so what a button sends is always well formed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemKey {
    len: u8,
    bytes: [u8; wire::MAX_ITEM_ID],
}

impl ItemKey {
    /// The key for `id`, or None if it is not a well formed item id.
    pub fn new(id: &str) -> Option<ItemKey> {
        if !wire::sane_item_id(id) {
            return None;
        }
        let mut bytes = [0u8; wire::MAX_ITEM_ID];
        bytes[..id.len()].copy_from_slice(id.as_bytes());
        Some(ItemKey { len: id.len() as u8, bytes })
    }

    pub fn as_str(&self) -> &str {
        // (only ASCII goes in, so this does not fail)
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }
}

/// What you carry, as the server last said it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InventoryView {
    /// the purse, in copper coins
    pub coins: u32,
    /// one entry per bag stack's item, with how many are held
    pub bag: Vec<ItemStack>,
    /// equipment slot code (a fixed wire code, `vox_core::gear::Slot::code`) and the item in it
    pub equipped: Vec<(u8, String)>,
}

/// A drop lying near you.
#[derive(Clone, Debug, PartialEq)]
pub struct DropView {
    pub id: u32,
    pub item: String,
    pub count: u16,
    /// where it lies, in blocks
    pub at: [f32; 3],
}

/// The bag and the drops: what [`WorldClient::items`] holds.
#[derive(Clone, Debug, Default)]
pub struct ItemsState {
    /// None until the server says, and again after a new connection or world
    pub inventory: Option<InventoryView>,
    pub drops: Vec<DropView>,
}

impl WorldClient {
    /// A `ToClient::Inventory`: kept whole if it checks, else the last one stays.
    pub(crate) fn inventory_said(&mut self, coins: u32, bag: Vec<ItemStack>, equipped: Vec<(u8, String)>) {
        if wire::sane_inventory(&bag, &equipped) {
            self.items.inventory = Some(InventoryView { coins, bag, equipped });
        }
    }

    /// A `ToClient::Drops`: appearing drops are kept (a repeated id replaces its drop), gone ones
    /// forgotten. A list that fails its check is refused whole.
    pub(crate) fn drops_said(&mut self, changes: Vec<DropChange>) {
        if !wire::sane_drops(&changes) {
            return;
        }
        let drops = &mut self.items.drops;
        for c in changes {
            match c {
                DropChange::Appear { drop, item, count, at } => {
                    let view = DropView { id: drop, item, count, at };
                    if let Some(old) = drops.iter_mut().find(|d| d.id == drop) {
                        *old = view;
                    } else if drops.len() < MAX_DROPS_KEPT {
                        drops.push(view);
                    }
                }
                DropChange::Gone { drop } => drops.retain(|d| d.id != drop),
            }
        }
    }

    /// Put the bag's item `item` on. The server answers with a fresh inventory.
    pub fn equip(&self, item: &str) {
        if wire::sane_item_id(item) {
            self.send(&ToServer::EquipItem { item: item.to_string() });
        }
    }

    /// Take off what is in equipment slot `slot`: a fixed wire code (`vox_core::gear::Slot::code`).
    pub fn unequip(&self, slot: u8) {
        self.send(&ToServer::UnequipItem { slot });
    }

    /// Use one of the bag's items (eat, drink).
    pub fn use_item(&self, item: &str) {
        if wire::sane_item_id(item) {
            self.send(&ToServer::UseItem { item: item.to_string() });
        }
    }

    /// Drop `count` of the bag's items in front of you; nothing for a count of zero.
    pub fn drop_item(&self, item: &str, count: u16) {
        if count > 0 && wire::sane_item_id(item) {
            self.send(&ToServer::DropItem { item: item.to_string(), count });
        }
    }

    /// Pick up the drop `drop`; the server checks you are near enough.
    pub fn pickup(&self, drop: u32) {
        self.send(&ToServer::Pickup { drop });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> WorldClient {
        WorldClient::new(None, "me".into())
    }

    fn appear(drop: u32, item: &str, count: u16) -> DropChange {
        DropChange::Appear { drop, item: item.into(), count, at: [1.0, 2.0, 3.0] }
    }

    #[test]
    fn items_the_data_files_load() {
        assert!(items().get("iron_sword").is_some());
        assert!(gearbook().get("iron_sword").is_some());
    }

    #[test]
    fn items_name_of_uses_the_catalogue_or_spells_the_id_out() {
        assert_eq!(name_of(items(), "healing_potion"), "Healing potion");
        assert_eq!(name_of(items(), "mystery_thing"), "Mystery thing");
    }

    #[test]
    fn items_heals_only_for_consumables_that_heal() {
        assert!(heals(gearbook(), "healing_potion"));
        assert!(!heals(gearbook(), "iron_sword"));
        assert!(!heals(gearbook(), "mystery_thing"));
    }

    #[test]
    fn items_groups_fold_the_food_names_and_leave_the_rest_other() {
        for n in ["food", "fruit", "crop", "seed"] {
            assert_eq!(Group::of(n), Group::Food);
        }
        assert_eq!(Group::of("household"), Group::Tool);
        assert_eq!(Group::of("weapon"), Group::Weapon);
        assert_eq!(Group::of(""), Group::Other);
        assert_eq!(Group::of("nonsense"), Group::Other);
    }

    #[test]
    fn items_key_round_trips_and_refuses_bad_ids() {
        assert_eq!(ItemKey::new("healing_potion").unwrap().as_str(), "healing_potion");
        let longest = "a".repeat(wire::MAX_ITEM_ID);
        assert_eq!(ItemKey::new(&longest).unwrap().as_str(), longest);
        assert!(ItemKey::new("").is_none());
        assert!(ItemKey::new("Bad Id").is_none());
        assert!(ItemKey::new(&"a".repeat(wire::MAX_ITEM_ID + 1)).is_none());
    }

    #[test]
    fn items_inventory_is_kept_and_a_bad_one_is_refused() {
        let mut w = client();
        assert_eq!(w.items.inventory, None);
        w.inventory_said(12, vec![ItemStack { id: "apple".into(), count: 3 }], vec![(0, "iron_sword".into())]);
        let kept = w.items.inventory.clone().unwrap();
        assert_eq!((kept.coins, kept.bag.len(), kept.equipped.len()), (12, 1, 1));
        // a zero count fails the check, so the last inventory stays
        w.inventory_said(99, vec![ItemStack { id: "apple".into(), count: 0 }], vec![]);
        assert_eq!(w.items.inventory, Some(kept));
    }

    #[test]
    fn items_drops_appear_replace_and_go() {
        let mut w = client();
        w.drops_said(vec![appear(1, "apple", 2), appear(2, "arrow", 5)]);
        assert_eq!(w.items.drops.len(), 2);
        w.drops_said(vec![appear(1, "apple", 4), DropChange::Gone { drop: 2 }]);
        assert_eq!(w.items.drops, vec![DropView { id: 1, item: "apple".into(), count: 4, at: [1.0, 2.0, 3.0] }]);
        // one bad change refuses the whole list
        w.drops_said(vec![DropChange::Gone { drop: 1 }, appear(3, "Bad Id", 1)]);
        assert_eq!(w.items.drops.len(), 1);
        w.drops_said(vec![DropChange::Appear { drop: 4, item: "apple".into(), count: 1, at: [f32::NAN, 0.0, 0.0] }]);
        assert_eq!(w.items.drops.len(), 1, "a drop at a non-finite place is refused");
    }

    #[test]
    fn items_drops_kept_are_capped() {
        let mut w = client();
        for i in 0..(MAX_DROPS_KEPT as u32 + 10) {
            w.drops_said(vec![appear(i, "apple", 1)]);
        }
        assert_eq!(w.items.drops.len(), MAX_DROPS_KEPT);
    }
}
