//! Agents carrying and selling. An agent's bag is its blackboard: `item_<id>` holds how many of an item
//! it carries, and `item_coin_copper` its coins, so a bag is saved with the mind and a brain tests it with
//! its ordinary `blackboard` guard. A brain's `add` node fills it; a `sell` node offers items, and the
//! sale is settled here, on the server, between two agents at once: the buyer is the nearest agent
//! whose roles include `shopkeeper` within [`REACH`] blocks, it pays [`PAY_PERCENT`] of an item's value
//! in copper coins from its own, and it never pays what it does not have. Items come from
//! `data/items.json` (`vox_core::item`), embedded so every server prices the same.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use vox_core::brain::{MAX_BAG, Value};
use vox_core::entity::EntityId;
use vox_core::item::Items;

use super::Live;

/// How far a seller may stand from the buyer, in blocks (3 m).
const REACH: f32 = 12.0;
/// What a buyer pays of an item's value, in percent: the shop's margin.
const PAY_PERCENT: u32 = 80;
/// The blackboard key of a coin purse.
pub(crate) const COINS: &str = "item_coin_copper";
/// The role that buys.
const BUYER_ROLE: &str = "shopkeeper";

/// The items every server knows, from the repository's `data/items.json`.
pub(crate) fn items() -> &'static Items {
    static ITEMS: OnceLock<Items> = OnceLock::new();
    ITEMS.get_or_init(|| Items::from_json(include_str!("../../../../data/items.json")).expect("data/items.json checks"))
}

pub(super) fn held(l: &Live, key: &str) -> u32 {
    match l.mind.blackboard.get(key) {
        Some(Value::Num(n)) if *n >= 1.0 => (*n as u32).min(u32::from(MAX_BAG)),
        _ => 0,
    }
}

pub(super) fn put(l: &mut Live, key: &str, n: u32) {
    l.mind.blackboard.insert(key.to_string(), Value::Num(f64::from(n.min(u32::from(MAX_BAG)))));
}

/// Settles the sales the agents asked for this tick: `(seller, item, count)`. A sale of an item the
/// catalogue lacks, of coins, or with no buyer in reach, does nothing. Returns what was sold, as
/// `(seller, buyer, item, count)`, for tests and for the log.
pub(super) fn settle(live: &mut BTreeMap<EntityId, Live>, sales: Vec<(EntityId, String, u16)>) -> Vec<(EntityId, EntityId, String, u32)> {
    let mut done = Vec::new();
    for (seller, item, asked) in sales {
        let Some(info) = items().get(&item).filter(|i| i.id != "coin_copper") else { continue };
        let Some(at) = live.get(&seller).map(|l| l.mover.at()) else { continue };
        let key = format!("item_{item}");
        let buyer = live
            .values()
            .filter(|b| b.id != seller && b.actor.roles.iter().any(|r| r == BUYER_ROLE))
            .map(|b| (super::dist2(b.mover.at(), at), b.id))
            .filter(|(d2, _)| *d2 <= REACH * REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, id)| id);
        let Some(buyer) = buyer else { continue };
        let price = (info.value * PAY_PERCENT / 100).max(1);
        let n = {
            let (s, b) = (&live[&seller], &live[&buyer]);
            u32::from(asked).min(held(s, &key)).min(held(b, COINS) / price)
        };
        if n == 0 {
            continue;
        }
        if let Some(s) = live.get_mut(&seller) {
            let (left, coins) = (held(s, &key) - n, held(s, COINS) + n * price);
            put(s, &key, left);
            put(s, COINS, coins);
        }
        if let Some(b) = live.get_mut(&buyer) {
            let (stock, coins) = (held(b, &key) + n, held(b, COINS) - n * price);
            put(b, &key, stock);
            put(b, COINS, coins);
        }
        done.push((seller, buyer, item, n));
    }
    done
}

impl super::Agents {
    /// How many of `key` (`item_<id>`) the live agent carries; 0 when it is not live.
    pub(crate) fn bag_count(&self, id: EntityId, key: &str) -> u32 {
        self.live.get(&id).map_or(0, |l| held(l, key))
    }

    /// Sets how many of `key` the live agent carries.
    pub(crate) fn bag_put(&mut self, id: EntityId, key: &str, n: u32) {
        if let Some(l) = self.live.get_mut(&id) {
            put(l, key, n);
        }
    }

    /// Whether the live agent's roles include `role`.
    pub(crate) fn has_role(&self, id: EntityId, role: &str) -> bool {
        self.live.get(&id).is_some_and(|l| l.actor.roles.iter().any(|r| r == role))
    }
}

/// What a shopkeeper asks for an item, in copper coins: the value and a quarter, rounded up.
pub(crate) fn shop_price(value: u32) -> u32 {
    (value * 125).div_ceil(100).max(1)
}

/// What a producer (a farmer) asks for an item it carries: 70 per cent of its value, at least one coin.
pub(crate) fn farm_price(value: u32) -> u32 {
    (value * 70 / 100).max(1)
}

/// What a shopkeeper pays a player for an item: the same as it pays an agent.
pub(crate) fn pay_price(value: u32) -> u32 {
    (value * PAY_PERCENT / 100).max(1)
}

/// The role that buys from players.
pub(crate) const SHOP_ROLE: &str = BUYER_ROLE;
