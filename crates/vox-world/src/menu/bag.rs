//! The Bag screen: what you wear and carry, one row each, with a button for what you can do to it
//! (take off, put on, use, drop), then your coins and how full the bag is. The rows are plain data
//! (`rows`), so they are tested without Bevy; the server checks every action and answers with a
//! fresh bag, which redraws the screen. Text only: the item models are not in the signed pack yet.

use std::collections::BTreeMap;

use bevy::prelude::*;
use vox_core::gear::{Gearbook, Kind, Slot};
use vox_core::inventory::{BAG_STACKS, Inventory};
use vox_core::item::Items;

use super::{Choice, INK, button_node, choice, text, theme};
use crate::input::hints::HintStyle;
use crate::items::{InventoryView, ItemKey};

/// One line of the Bag screen: a label in its item group's colour, and the buttons after it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BagRow {
    pub label: String,
    pub colour: Color,
    pub buttons: Vec<(Choice, String)>,
}

/// The colour a group's items are written in. Small on purpose: a group not listed is plain ink.
pub(super) fn group_colour(group: &str) -> Color {
    match group {
        "weapon" => Color::srgb(1.0, 0.55, 0.45),
        "ammo" => Color::srgb(0.85, 0.72, 0.50),
        "consumable" => Color::srgb(0.55, 0.90, 0.60),
        "food" | "fruit" | "crop" | "seed" => Color::srgb(0.75, 0.88, 0.45),
        "valuable" => Color::srgb(1.0, 0.82, 0.35),
        "tool" | "household" => Color::srgb(0.60, 0.78, 1.0),
        "animal" => Color::srgb(0.80, 0.65, 0.50),
        _ => INK,
    }
}

/// The line over the list: what to do here, or why it is empty.
pub(super) fn line(view: Option<&InventoryView>) -> &'static str {
    match view {
        None => "Your bag has not arrived yet.",
        Some(v) if v.bag.is_empty() && v.equipped.is_empty() => "Your bag is empty.",
        Some(_) => "Put on, use or drop what you carry.",
    }
}

/// An item's name for display: the catalogue's, as its file writes it, or its id spelt out for one
/// it lacks.
fn name_of(items: &Items, id: &str) -> String {
    items.get(id).map_or_else(|| crate::hud::pretty(id), |i| i.name.clone())
}

/// What an equipment slot code is called (`vox_core::gear::Slot` declaration order).
fn slot_name(code: u8) -> String {
    match code {
        0 => "Weapon".to_string(),
        1 => "Ammo".to_string(),
        n => format!("Slot {n}"),
    }
}

/// The Bag's rows: what you wear first (with Unequip), then one per stack, then your coins and how
/// full the bag is.
pub(super) fn rows(view: &InventoryView, items: &Items, gear: &Gearbook) -> Vec<BagRow> {
    let group_of = |id: &str| items.get(id).map_or("", |i| i.group.as_str());
    let mut out = Vec::new();
    for (slot, id) in &view.equipped {
        out.push(BagRow {
            label: format!("{}: {}", slot_name(*slot), name_of(items, id)),
            colour: group_colour(group_of(id)),
            buttons: vec![(Choice::Unequip(*slot), "Unequip".to_string())],
        });
    }
    let mut held: BTreeMap<String, u32> = BTreeMap::new();
    for s in &view.bag {
        let n = held.entry(s.id.clone()).or_insert(0);
        *n = n.saturating_add(s.count);
    }
    for (id, count) in &held {
        // (a well formed id always makes a key; one that does not gets no buttons)
        let mut buttons = Vec::new();
        if let Some(key) = ItemKey::new(id) {
            let g = gear.get(id);
            // a weapon worn has left the bag, but worn ammo only stays named, so it is not offered again
            let worn_ammo = g.is_some_and(|g| g.slot == Some(Slot::Ammo)) && view.equipped.iter().any(|(_, e)| e == id);
            if g.is_some_and(|g| g.slot.is_some()) && !worn_ammo {
                buttons.push((Choice::Equip(key), "Equip".to_string()));
            }
            if g.is_some_and(|g| g.kind == Kind::Consumable && g.heal.is_some()) {
                buttons.push((Choice::Use(key), "Use".to_string()));
            }
            buttons.push((Choice::Drop(key), "Drop".to_string()));
        }
        out.push(BagRow { label: format!("{} x{count}", name_of(items, id)), colour: group_colour(group_of(id)), buttons });
    }
    out.push(BagRow { label: format!("Coins: {}", view.coins), colour: group_colour("valuable"), buttons: Vec::new() });
    // the same count the server's bag rules make (a stack holds at most its item's stack size)
    let used = Inventory { bag: held, ..Inventory::default() }.stacks_used(items);
    out.push(BagRow { label: format!("{used}/{BAG_STACKS} stacks"), colour: theme::QUIET, buttons: Vec::new() });
    out
}

/// Draws the rows into `parent`, telling `note` each button's entity and choice (for the focus).
pub(super) fn draw(parent: &mut ChildSpawnerCommands, rows: Vec<BagRow>, style: &HintStyle, note: &mut impl FnMut(Entity, Choice)) {
    for row in rows {
        parent.spawn(Node { flex_direction: FlexDirection::Row, justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, width: Val::Px(560.0), ..default() }).with_children(|r| {
            r.spawn(text(row.label, style, 15.0, row.colour));
            r.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(8.0), align_items: AlignItems::Center, ..default() }).with_children(|right| {
                for (c, l) in row.buttons {
                    let e = right
                        .spawn(choice(c, Node { min_width: Val::Px(56.0), ..button_node() }))
                        .with_children(|b| {
                            b.spawn(theme::line(l, style, theme::Face::Body, 15.0, INK));
                        })
                        .id();
                    note(e, c);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::wire::ItemStack;

    const ITEMS: &str = r#"{"version":1,"items":[
        {"id":"coin_copper","name":"Copper coin","group":"valuable","stack":99,"value":1},
        {"id":"iron_sword","name":"Iron sword","group":"weapon","stack":1,"value":60},
        {"id":"arrow","name":"Arrow","group":"ammo","stack":99,"value":1},
        {"id":"healing_potion","name":"Healing potion","group":"consumable","stack":20,"value":25},
        {"id":"apple","name":"Apple","group":"fruit","stack":64,"value":3}]}"#;
    const GEAR: &str = r#"{"version":1,"gear":[
        {"item":"iron_sword","kind":"weapon","slot":"weapon","class":"warrior","damage":[3,5],"ability":"cleave"},
        {"item":"arrow","kind":"ammo","slot":"ammo"},
        {"item":"healing_potion","kind":"consumable","heal":10}]}"#;

    fn books() -> (Items, Gearbook) {
        let items = Items::from_json(ITEMS).unwrap();
        let gear = Gearbook::from_json(GEAR, &items).unwrap();
        (items, gear)
    }

    fn stack(id: &str, count: u32) -> ItemStack {
        ItemStack { id: id.into(), count }
    }

    fn view() -> InventoryView {
        InventoryView { coins: 120, bag: vec![stack("healing_potion", 3), stack("apple", 5), stack("iron_sword", 1)], equipped: vec![(0, "iron_sword".into())] }
    }

    fn labels(b: &[(Choice, String)]) -> Vec<&str> {
        b.iter().map(|(_, l)| l.as_str()).collect()
    }

    #[test]
    fn bag_rows_put_what_you_wear_first() {
        let (items, gear) = books();
        let r = rows(&view(), &items, &gear);
        assert_eq!(r[0].label, "Weapon: Iron sword");
        assert_eq!(r[0].buttons, vec![(Choice::Unequip(0), "Unequip".to_string())]);
        assert_eq!(r[0].colour, group_colour("weapon"));
    }

    #[test]
    fn bag_rows_offer_only_what_each_stack_can_do() {
        let (items, gear) = books();
        let r = rows(&view(), &items, &gear);
        // stacks come after the equipment, in id order: apple, healing_potion, iron_sword
        assert_eq!(r[1].label, "Apple x5");
        assert_eq!(labels(&r[1].buttons), ["Drop"], "an apple is neither gear nor a heal");
        assert_eq!(r[2].label, "Healing potion x3");
        assert_eq!(labels(&r[2].buttons), ["Use", "Drop"]);
        assert_eq!(r[3].label, "Iron sword x1");
        assert_eq!(labels(&r[3].buttons), ["Equip", "Drop"]);
        let key = ItemKey::new("iron_sword").unwrap();
        assert_eq!(r[3].buttons[0].0, Choice::Equip(key));
        assert_eq!(r[3].buttons[1].0, Choice::Drop(key));
    }

    #[test]
    fn bag_rows_end_with_the_coins_and_the_stacks_used() {
        let (items, gear) = books();
        let r = rows(&view(), &items, &gear);
        let n = r.len();
        assert_eq!(r[n - 2].label, "Coins: 120");
        assert!(r[n - 2].buttons.is_empty());
        // one stack each of potions, apples and the sword
        assert_eq!(r[n - 1].label, "3/24 stacks");
        let many = InventoryView { coins: 0, bag: vec![stack("apple", 65)], equipped: vec![] };
        assert_eq!(rows(&many, &items, &gear).last().unwrap().label, "2/24 stacks", "65 apples fill two stacks of 64");
    }

    #[test]
    fn bag_worn_ammo_is_not_offered_again_and_an_unknown_item_can_only_be_dropped() {
        let (items, gear) = books();
        let v = InventoryView { coins: 0, bag: vec![stack("arrow", 20), stack("mystery_thing", 2)], equipped: vec![(1, "arrow".into())] };
        let r = rows(&v, &items, &gear);
        assert_eq!(r[0].label, "Ammo: Arrow");
        let arrows = r.iter().find(|x| x.label == "Arrow x20").unwrap();
        assert_eq!(labels(&arrows.buttons), ["Drop"], "the slot already names the arrow");
        let odd = r.iter().find(|x| x.label == "Mystery thing x2").unwrap();
        assert_eq!(labels(&odd.buttons), ["Drop"]);
        assert_eq!(odd.colour, INK);
    }

    #[test]
    fn bag_an_empty_bag_has_only_its_two_lines() {
        let (items, gear) = books();
        let v = InventoryView::default();
        let r = rows(&v, &items, &gear);
        assert_eq!(r.iter().map(|x| x.label.as_str()).collect::<Vec<_>>(), ["Coins: 0", "0/24 stacks"]);
        assert_eq!(line(None), "Your bag has not arrived yet.");
        assert_eq!(line(Some(&v)), "Your bag is empty.");
        assert!(line(Some(&view())).starts_with("Put on"));
    }

    #[test]
    fn bag_rows_read_the_real_data_files() {
        let r = rows(
            &InventoryView { coins: 1, bag: vec![stack("healing_potion", 1)], equipped: vec![] },
            crate::items::items(),
            crate::items::gearbook(),
        );
        assert_eq!(r[0].label, "Healing potion x1");
        assert_eq!(labels(&r[0].buttons), ["Use", "Drop"]);
    }
}
