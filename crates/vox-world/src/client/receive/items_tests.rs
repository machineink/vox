use super::super::WorldClient;
use vox_core::wire::{self, ToServer};

#[test]
fn items_actions_queue_their_messages() {
    let mut w = WorldClient::new(None, "me".into());
    w.session.greet();
    w.equip("iron_sword");
    w.unequip(1);
    w.use_item("healing_potion");
    w.drop_item("apple", 2);
    w.pickup(7);
    // refused before sending: a zero count and a bad id
    w.drop_item("apple", 0);
    w.equip("Bad Id");
    let sent: Vec<ToServer> = w.sent.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(|b| wire::decode(b).ok()).collect();
    assert_eq!(
        sent,
        vec![
            ToServer::EquipItem { item: "iron_sword".into() },
            ToServer::UnequipItem { slot: 1 },
            ToServer::UseItem { item: "healing_potion".into() },
            ToServer::DropItem { item: "apple".into(), count: 2 },
            ToServer::Pickup { drop: 7 },
        ]
    );
}

#[test]
fn items_a_welcome_clears_the_bag_and_the_drops() {
    let mut w = WorldClient::new(None, "me".into());
    w.names = vec!["grass".into()];
    w.inventory_said(5, vec![], vec![]);
    w.drops_said(vec![wire::DropChange::Appear { drop: 1, item: "apple".into(), count: 1, at: [0.0; 3] }]);
    assert!(w.items.inventory.is_some() && !w.items.drops.is_empty());
    let pal = crate::blocks::Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json");
    w.welcome(7, "b".into(), vec!["grass".into()], vox_core::BLOCK_M, vox_core::Bounds::default(), [0.5, 8.0, 0.5], &pal, None);
    assert!(w.items.inventory.is_none() && w.items.drops.is_empty(), "the last world's bag and drops are not this one's");
}
