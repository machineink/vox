//! Players buying from and selling to agents (docs/design/items.md). A dialogue choice with the `shop`
//! effect turns the talk into the agent's shop: the same talk panel (`ToClient::Dialogue`), with a
//! line that says how many coins the player has and a choice for each thing they may buy or sell, one
//! item at a time. No new wire message: the panel is made here, as the orders panel is (`taming.rs`).
//!
//! A player's bag is kept by `inventory.rs` (one bag a host's worlds all reach), with their coins as the
//! item `coin_copper`. A guest has no account and so no bag: the shop tells them to sign in. A new
//! account starts with [`STARTER_COINS`](crate::inventory::STARTER_COINS). Every trade changes the bag in one
//! transaction and the agent's own bag (its blackboard, `trade.rs`) in the same step, so coins and items
//! only move.
//!
//! A shopkeeper (role `shopkeeper`) sells what it carries at a quarter above an item's value and buys
//! from players at 80 per cent of it, from its own purse. Any other agent (a farmer) sells what it
//! carries at 70 per cent and buys nothing: a player may buy wheat from the farm and sell it at the
//! shop for a small profit, until the farm's stock runs out.

use vox_core::entity::EntityId;
use vox_core::wire::ToClient;

use super::memory::Who;
use super::taming::END;
use super::trade::{self, COINS, SHOP_ROLE};
use crate::WorldState;
use crate::inventory::Store;

/// The talk node the shop shows under; `talk_choose` hands its choices to [`WorldState::shop_choose`].
pub(crate) const SHOP_NODE: &str = "@shop";
/// How many things to buy, and to sell, the panel lists at once (the panel's own room is short).
const LISTED: usize = 3;
/// A choice code of a thing to sell is its item's index in the catalogue plus this; a thing to buy is
/// the index itself.
const SELL: u8 = 100;
/// The player's coins in their bag.
const COIN_ITEM: &str = "coin_copper";

impl WorldState {
    /// How many coins and of which items the account carries (for the panel and the tests).
    pub(crate) fn bag_of(&self, account: u64) -> Option<(u32, Vec<(String, u32)>)> {
        let inv = Store::open(&self.cfg, &self.db)?.load(account)?;
        Some((inv.coins, inv.bag.into_iter().collect()))
    }

    /// Moves one item for coins in the player's bag (see [`Store::exchange`]).
    /// On success the player is sent their new bag, so the client's view is not stale.
    fn bag_exchange(&self, conn: u64, account: u64, give: Option<&str>, take: Option<&str>, price: u32, pay: bool) -> bool {
        let Some(store) = Store::open(&self.cfg, &self.db) else { return false };
        if !store.exchange(account, give, take, price, pay) {
            return false;
        }
        if let (Some(p), Some(msg)) = (self.players.get(&conn), store.snapshot_message(account)) {
            let _ = Self::send_to(&p.tx, &msg);
        }
        true
    }

    /// Shows the agent's shop to the player, with `said` above the coins when a trade just happened.
    pub(crate) fn shop_show(&mut self, conn: u64, pid: u32, agent: EntityId, said: Option<&str>) {
        let account = self.players.get(&conn).and_then(|p| p.account);
        let Some(account) = account else {
            self.shop_panel(conn, pid, agent, "Sign in to buy and sell.".into(), Vec::new(), vec!["Goodbye".into()]);
            return;
        };
        let Some((purse, mine)) = self.bag_of(account) else { return };
        let shopkeeper = self.agents.agents.has_role(agent, SHOP_ROLE);
        let (mut offered, mut choices) = (Vec::new(), Vec::new());
        for (i, item) in trade::items().iter().enumerate().filter(|(_, it)| it.id != COIN_ITEM) {
            if offered.len() >= LISTED {
                break;
            }
            if self.agents.agents.bag_count(agent, &format!("item_{}", item.id)) > 0 {
                let price = if shopkeeper { trade::shop_price(item.value) } else { trade::farm_price(item.value) };
                offered.push(i as u8);
                choices.push(format!("Buy {} ({price} coins)", item.name));
            }
        }
        if shopkeeper {
            let mut sells = 0;
            for (i, item) in trade::items().iter().enumerate().filter(|(_, it)| it.id != COIN_ITEM) {
                if sells >= LISTED {
                    break;
                }
                if mine.iter().any(|(id, n)| *id == item.id && *n > 0) {
                    offered.push(SELL + i as u8);
                    choices.push(format!("Sell {} ({} coins)", item.name, trade::pay_price(item.value)));
                    sells += 1;
                }
            }
        }
        offered.push(END);
        choices.push("Goodbye".into());
        let line = match said {
            Some(s) => format!("{s} You have {purse} coins."),
            None => format!("You have {purse} coins."),
        };
        self.shop_panel(conn, pid, agent, line, offered, choices);
    }

    fn shop_panel(&mut self, conn: u64, pid: u32, agent: EntityId, line: String, mut offered: Vec<u8>, choices: Vec<String>) {
        if offered.is_empty() {
            offered.push(END);
        }
        self.agents.talks.insert(pid, super::talk::Talk { agent, node: SHOP_NODE.to_string(), offered });
        if let Some(p) = self.players.get(&conn) {
            let _ = Self::send_to(&p.tx, &ToClient::Dialogue { agent: agent.0, line, choices });
        }
    }

    /// A choice on the shop panel: a purchase, a sale or the end. Everything is checked again here
    /// (the agent's stock, the purse, the price), since the panel may be a moment old.
    pub(crate) fn shop_choose(&mut self, conn: u64, pid: u32, who: Who, agent: EntityId, code: u8) {
        if code == END {
            self.agents.talks.remove(&pid);
            let _ = self.players.get(&conn).map(|p| Self::send_to(&p.tx, &ToClient::DialogueEnd { agent: agent.0 }));
            return;
        }
        let Who::Account(account) = who else { return };
        let (selling, index) = if code >= SELL { (true, usize::from(code - SELL)) } else { (false, usize::from(code)) };
        let Some(item) = trade::items().iter().nth(index).filter(|it| it.id != COIN_ITEM) else { return };
        let key = format!("item_{}", item.id);
        let shopkeeper = self.agents.agents.has_role(agent, SHOP_ROLE);
        let said = if selling {
            let price = trade::pay_price(item.value);
            if !shopkeeper || self.agents.agents.bag_count(agent, COINS) < price {
                "The shop cannot pay for that."
            } else if self.bag_exchange(conn, account, Some(&item.id), None, price, false) {
                let (stock, purse) = (self.agents.agents.bag_count(agent, &key), self.agents.agents.bag_count(agent, COINS));
                self.agents.agents.bag_put(agent, &key, stock + 1);
                self.agents.agents.bag_put(agent, COINS, purse - price);
                "Sold."
            } else {
                "You have none to sell, or your purse is full."
            }
        } else {
            let price = if shopkeeper { trade::shop_price(item.value) } else { trade::farm_price(item.value) };
            let stock = self.agents.agents.bag_count(agent, &key);
            if stock == 0 {
                "That is sold out."
            } else if self.bag_exchange(conn, account, None, Some(&item.id), price, true) {
                let purse = self.agents.agents.bag_count(agent, COINS);
                self.agents.agents.bag_put(agent, &key, stock - 1);
                self.agents.agents.bag_put(agent, COINS, purse + price);
                "Bought."
            } else {
                "You cannot afford that, or your bag is full."
            }
        };
        self.shop_show(conn, pid, agent, Some(said));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buying_and_selling_back_never_makes_coins() {
        for it in trade::items().iter().filter(|i| i.id != COIN_ITEM) {
            assert!(trade::shop_price(it.value) > trade::pay_price(it.value), "{}: the shop loses on a round trip", it.id);
            // a farm's price never beats what the shop pays by more than a coin of rounding, so the loop is bounded by the farm's stock
            assert!(trade::farm_price(it.value) <= trade::pay_price(it.value), "{}", it.id);
        }
    }
}
