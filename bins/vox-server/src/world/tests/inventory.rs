//! Equip, unequip and use item messages (docs/design/items.md): judged for a signed-in player at
//! the edit rate, kept in the shared bag file, and answered with a fresh `Inventory` for the
//! sender only. No socket: messages go through `message_at`, as the other world tests do.

use crate::inventory::Store;
use crate::world::*;
use vox_core::gear::Slot;
use vox_core::wire::ItemStack;

/// Where the test player stands, and the account that owns the bag.
const AT: [f32; 3] = [0.5, 3.0, 0.5];
const ACCOUNT: u64 = 7;

/// A world whose bags are kept in a file of its own; `damage` turns on `"damage": true`; `rate`
/// is the edit rate (a burst of that many messages).
fn open(name: &str, damage: bool, rate: f32) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-inventory-world-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join(format!("{name}.db"));
    let bags = dir.join(format!("{name}-bags.db"));
    for p in [&db, &bags] {
        let _ = std::fs::remove_file(p);
    }
    let mut c = Config::new(db.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "unit".into();
    c.bag_db = Some(bags);
    c.edit_rate = rate;
    let mut s = WorldState::open(c).unwrap();
    if damage {
        let seq = s.seq + 1;
        let settings = Component::Settings(Settings { json: r#"{"damage": true}"#.into() });
        s.entities.put(seq, 0, "unit".into(), None, None, settings).expect("a settings entity");
        s.seq = seq;
        s.refresh_from_entities();
    }
    s
}

/// `account` (None: a guest) joins on connection 1. The receiver must live as long as the test.
fn join(s: &mut WorldState, account: Option<u64>) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(1, tx, PROTOCOL, "Ann".into(), vec![], account, Some(AT), None);
    rx
}

fn received(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

/// What an `Inventory` message says: coins, bag, equipped.
type Said = (u32, Vec<ItemStack>, Vec<(u8, String)>);

/// The last `Inventory` in `got`.
fn last_inventory(got: &[ToClient]) -> Option<Said> {
    got.iter().rev().find_map(|m| match m {
        ToClient::Inventory { coins, bag, equipped } => Some((*coins, bag.clone(), equipped.clone())),
        _ => None,
    })
}

fn stack(id: &str, count: u32) -> ItemStack {
    ItemStack { id: id.into(), count }
}

/// Puts `n` of `id` in the account's bag, straight in the file.
fn give(s: &WorldState, account: u64, id: &str, n: u32) {
    let store = Store::open(&s.cfg, &s.db).expect("the bag file opens");
    assert_eq!(store.add_item(account, id, n), Some(n));
}

/// What the account has in the file now.
fn bag_of(s: &WorldState, account: u64) -> vox_core::inventory::Inventory {
    Store::open(&s.cfg, &s.db).and_then(|st| st.load(account)).expect("the bag reads")
}

fn say(s: &mut WorldState, msg: ToServer) {
    s.message_at(1, msg, 100.0);
}

#[test]
fn equip_moves_one_item_from_the_bag_to_its_slot_and_persists() {
    let mut s = open("equip", false, 1000.0);
    give(&s, ACCOUNT, "iron_sword", 1);
    give(&s, ACCOUNT, "hunting_bow", 1);
    let mut rx = join(&mut s, Some(ACCOUNT));
    received(&mut rx);
    say(&mut s, ToServer::EquipItem { item: "iron_sword".into() });
    let (_, bag, equipped) = last_inventory(&received(&mut rx)).expect("the sender is sent their bag");
    assert_eq!(bag, vec![stack("hunting_bow", 1)]);
    assert_eq!(equipped, vec![(Slot::Weapon.code(), "iron_sword".to_string())]);
    // kept in the file, not only said
    let inv = bag_of(&s, ACCOUNT);
    assert_eq!(inv.equipped.get(&Slot::Weapon).map(String::as_str), Some("iron_sword"));
    assert_eq!(inv.count("iron_sword"), 0, "the weapon left the bag");
    // another weapon swaps: the first comes back, and nothing is made
    say(&mut s, ToServer::EquipItem { item: "hunting_bow".into() });
    let inv = bag_of(&s, ACCOUNT);
    assert_eq!((inv.count("iron_sword"), inv.count("hunting_bow")), (1, 0));
    assert_eq!(inv.equipped.get(&Slot::Weapon).map(String::as_str), Some("hunting_bow"));
    // taking it off puts it back
    received(&mut rx);
    say(&mut s, ToServer::UnequipItem { slot: Slot::Weapon.code() });
    let (_, bag, equipped) = last_inventory(&received(&mut rx)).expect("a bag");
    assert_eq!(bag, vec![stack("hunting_bow", 1), stack("iron_sword", 1)]);
    assert!(equipped.is_empty());
    assert!(bag_of(&s, ACCOUNT).equipped.is_empty());
}

#[test]
fn equip_takes_any_class_and_ammo_stays_in_the_bag() {
    let mut s = open("equip-ammo", false, 1000.0);
    give(&s, ACCOUNT, "hunting_bow", 1);
    give(&s, ACCOUNT, "arrow", 20);
    let mut rx = join(&mut s, Some(ACCOUNT));
    received(&mut rx);
    say(&mut s, ToServer::EquipItem { item: "hunting_bow".into() });
    say(&mut s, ToServer::EquipItem { item: "arrow".into() });
    let inv = bag_of(&s, ACCOUNT);
    assert_eq!(inv.equipped.get(&Slot::Weapon).map(String::as_str), Some("hunting_bow"), "no class gate");
    assert_eq!(inv.equipped.get(&Slot::Ammo).map(String::as_str), Some("arrow"));
    assert_eq!(inv.count("arrow"), 20, "ammo is named by its slot, not moved");
    // a slot number in range that names no slot, and one far out of range, take nothing off
    received(&mut rx);
    for slot in [2u8, 15, 16, 255] {
        say(&mut s, ToServer::UnequipItem { slot });
    }
    assert_eq!(bag_of(&s, ACCOUNT).equipped.len(), 2);
    assert_eq!(received(&mut rx).iter().filter(|m| matches!(m, ToClient::Inventory { .. })).count(), 4, "each is answered with the bag");
}

#[test]
fn equip_a_modified_client_with_items_it_does_not_own_changes_nothing() {
    let mut s = open("equip-hostile", false, 1000.0);
    // another account's sword is not this one's
    give(&s, 8, "iron_sword", 1);
    give(&s, ACCOUNT, "healing_potion", 1);
    give(&s, ACCOUNT, "apple", 2);
    let mut rx = join(&mut s, Some(ACCOUNT));
    received(&mut rx);
    let before = bag_of(&s, ACCOUNT);
    for item in ["iron_sword", "hunting_bow", "no_such_item", "healing_potion", "apple", "", "Bad Id!", &"a".repeat(500)] {
        say(&mut s, ToServer::EquipItem { item: item.into() });
    }
    assert_eq!(bag_of(&s, ACCOUNT), before, "nothing equipped, nothing made");
    assert!(bag_of(&s, 8).equipped.is_empty());
    assert_eq!(bag_of(&s, 8).count("iron_sword"), 1);
    // each one still gets the bag back, so the client corrects itself
    let (_, bag, equipped) = last_inventory(&received(&mut rx)).expect("the client is sent its bag anyway");
    assert_eq!(bag, vec![stack("apple", 2), stack("healing_potion", 1)]);
    assert!(equipped.is_empty());
}

#[test]
fn equip_and_use_by_a_guest_change_nothing_and_get_no_reply() {
    let mut s = open("equip-guest", true, 1000.0);
    give(&s, ACCOUNT, "iron_sword", 1);
    let mut rx = join(&mut s, None);
    received(&mut rx);
    say(&mut s, ToServer::EquipItem { item: "iron_sword".into() });
    say(&mut s, ToServer::UnequipItem { slot: 0 });
    say(&mut s, ToServer::UseItem { item: "healing_potion".into() });
    assert!(received(&mut rx).is_empty(), "a guest has no bag to be told of");
    let inv = bag_of(&s, ACCOUNT);
    assert_eq!((inv.count("iron_sword"), inv.equipped.len()), (1, 0));
}

#[test]
fn use_item_a_potion_heals_and_is_consumed() {
    let mut s = open("use-potion", true, 1000.0);
    give(&s, ACCOUNT, "healing_potion", 2);
    let mut rx = join(&mut s, Some(ACCOUNT));
    received(&mut rx);
    s.hurt(1, 14);
    s.health_flush();
    received(&mut rx);
    say(&mut s, ToServer::UseItem { item: "healing_potion".into() });
    let got = received(&mut rx);
    assert_eq!(last_inventory(&got).expect("a bag").1, vec![stack("healing_potion", 1)]);
    assert!(!got.iter().any(|m| matches!(m, ToClient::Health { .. })), "the health goes out with the tick");
    s.health_flush();
    assert!(received(&mut rx).contains(&ToClient::Health { hp: 16, max: 20 }), "6 left, and the potion's 10 half-hearts");
    assert_eq!(bag_of(&s, ACCOUNT).count("healing_potion"), 1, "one was used, and it is kept so");
}

#[test]
fn use_item_is_refused_at_full_health_and_where_damage_is_off_and_keeps_the_item() {
    for damage in [true, false] {
        let mut s = open(if damage { "use-full" } else { "use-nodamage" }, damage, 1000.0);
        give(&s, ACCOUNT, "healing_potion", 1);
        give(&s, ACCOUNT, "apple", 1);
        let mut rx = join(&mut s, Some(ACCOUNT));
        received(&mut rx);
        say(&mut s, ToServer::UseItem { item: "healing_potion".into() });
        say(&mut s, ToServer::UseItem { item: "apple".into() });
        say(&mut s, ToServer::UseItem { item: "iron_sword".into() });
        let inv = bag_of(&s, ACCOUNT);
        assert_eq!((inv.count("healing_potion"), inv.count("apple")), (1, 1), "damage {damage}: nothing used");
        let got = received(&mut rx);
        assert_eq!(got.iter().filter(|m| matches!(m, ToClient::Inventory { .. })).count(), 3, "each is answered with the bag");
        assert!(!got.iter().any(|m| matches!(m, ToClient::Health { .. })));
    }
}

#[test]
fn use_item_is_refused_by_a_hurt_player_in_a_world_without_damage() {
    // a world with no damage has no health to restore, even if a player's bag holds a potion
    let mut s = open("use-off-hurt", false, 1000.0);
    give(&s, ACCOUNT, "healing_potion", 1);
    let mut rx = join(&mut s, Some(ACCOUNT));
    received(&mut rx);
    s.hurt(1, 5);
    say(&mut s, ToServer::UseItem { item: "healing_potion".into() });
    assert_eq!(bag_of(&s, ACCOUNT).count("healing_potion"), 1);
}

#[test]
fn inventory_messages_over_the_edit_rate_are_dropped_without_a_reply() {
    let mut s = open("rate", false, 3.0);
    let mut rx = join(&mut s, Some(ACCOUNT));
    received(&mut rx);
    // all at one instant: the burst is the rate
    for _ in 0..20 {
        s.message_at(1, ToServer::UnequipItem { slot: 0 }, 100.0);
    }
    let answered = received(&mut rx).iter().filter(|m| matches!(m, ToClient::Inventory { .. })).count();
    assert!((1..=4).contains(&answered), "a burst of 20 was answered {answered} times");
    // a second later there is room again
    s.message_at(1, ToServer::UnequipItem { slot: 0 }, 101.0);
    assert_eq!(received(&mut rx).iter().filter(|m| matches!(m, ToClient::Inventory { .. })).count(), 1);
}

#[test]
fn equip_unequip_with_a_full_bag_keeps_the_weapon_on() {
    let mut s = open("equip-full", false, 1000.0);
    give(&s, ACCOUNT, "iron_sword", 1);
    let mut rx = join(&mut s, Some(ACCOUNT));
    received(&mut rx);
    say(&mut s, ToServer::EquipItem { item: "iron_sword".into() });
    // apples stack 64 to a stack: 24 stacks of them fill the bag
    give(&s, ACCOUNT, "apple", 64 * 24);
    received(&mut rx);
    say(&mut s, ToServer::UnequipItem { slot: Slot::Weapon.code() });
    let inv = bag_of(&s, ACCOUNT);
    assert_eq!(inv.equipped.get(&Slot::Weapon).map(String::as_str), Some("iron_sword"), "no room: it stays on");
    assert_eq!(inv.count("iron_sword"), 0);
    let (_, _, equipped) = last_inventory(&received(&mut rx)).expect("the bag is sent anyway");
    assert_eq!(equipped, vec![(Slot::Weapon.code(), "iron_sword".to_string())]);
}
