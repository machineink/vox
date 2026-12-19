//! Players buying from and selling to agents (docs/design/items.md). A dialogue choice with the `shop`
//! effect turns the talk into the agent's shop: the same talk panel (`ToClient::Dialogue`), with a
//! line that says how many coins the player has and a choice for each thing they may buy or sell, one
//! item at a time. No new wire message: the panel is made here, as the orders panel is (`taming.rs`).
//!
//! A player's bag is a table, `player_bag(account, item, count)`, with their coins as the item
//! `coin_copper`. It is kept in the planet's database when the world is a planet tile (every tile sees
//! one bag) and in the world's own otherwise. A guest has no account and so no bag: the shop tells them
//! to sign in. A new account starts with [`STARTER_COINS`]. Every trade changes the bag in one
//! transaction and the agent's own bag (its blackboard, `trade.rs`) in the same step, so coins and items
//! only move.
//!
//! A shopkeeper (role `shopkeeper`) sells what it carries at a quarter above an item's value and buys
//! from players at 80 per cent of it, from its own purse. Any other agent (a farmer) sells what it
//! carries at 70 per cent and buys nothing: a player may buy wheat from the farm and sell it at the
//! shop for a small profit, until the farm's stock runs out.

use rusqlite::{Connection, params};
use vox_core::entity::EntityId;
use vox_core::wire::ToClient;

use super::memory::Who;
use super::taming::END;
use super::trade::{self, COINS, SHOP_ROLE};
use crate::WorldState;
use crate::world::waypoints::open_planet;

/// The talk node the shop shows under; `talk_choose` hands its choices to [`WorldState::shop_choose`].
pub(crate) const SHOP_NODE: &str = "@shop";
/// What a new account starts with, in copper coins.
const STARTER_COINS: u32 = 100;
/// The most coins a bag holds.
const MAX_COINS: u32 = 1_000_000;
/// The most of one item a bag holds.
const MAX_HELD: u32 = 9999;
/// How many things to buy, and to sell, the panel lists at once (the panel's own room is short).
const LISTED: usize = 3;
/// A choice code of a thing to sell is its item's index in the catalogue plus this; a thing to buy is
/// the index itself.
const SELL: u8 = 100;
/// The player's coins in their bag.
const COIN_ITEM: &str = "coin_copper";

fn create(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS player_bag(account INTEGER NOT NULL, item TEXT NOT NULL, count INTEGER NOT NULL, PRIMARY KEY(account, item));")
}

fn count(db: &Connection, account: i64, item: &str) -> u32 {
    db.query_row("SELECT count FROM player_bag WHERE account = ?1 AND item = ?2", params![account, item], |r| r.get::<_, i64>(0))
        .map_or(0, |n| u32::try_from(n.max(0)).unwrap_or(0))
}

/// The coins of `account`, giving a new account its starter purse first.
fn coins(db: &Connection, account: i64) -> u32 {
    let _ = db.execute("INSERT OR IGNORE INTO player_bag(account, item, count) VALUES (?1, ?2, ?3)", params![account, COIN_ITEM, STARTER_COINS]);
    count(db, account, COIN_ITEM)
}

/// Moves one item for coins in one transaction: `give` is the item the player loses (if any), `take`
/// the item they gain, and `coins` the coins they gain (`pay` false) or lose (`pay` true).
fn exchange(db: &Connection, account: i64, give: Option<&str>, take: Option<&str>, price: u32, pay: bool) -> bool {
    let run = || -> rusqlite::Result<bool> {
        let tx = db.unchecked_transaction()?;
        let purse = i64::from(coins(&tx, account));
        let price = i64::from(price);
        if pay && purse < price {
            return Ok(false);
        }
        if let Some(item) = give {
            if count(&tx, account, item) == 0 {
                return Ok(false);
            }
            tx.execute("UPDATE player_bag SET count = count - 1 WHERE account = ?1 AND item = ?2", params![account, item])?;
        }
        if let Some(item) = take {
            if count(&tx, account, item) >= MAX_HELD {
                return Ok(false);
            }
            tx.execute("INSERT INTO player_bag(account, item, count) VALUES (?1, ?2, 1) ON CONFLICT(account, item) DO UPDATE SET count = count + 1", params![account, item])?;
        }
        let after = if pay { purse - price } else { (purse + price).min(i64::from(MAX_COINS)) };
        tx.execute("UPDATE player_bag SET count = ?3 WHERE account = ?1 AND item = ?2", params![account, COIN_ITEM, after])?;
        tx.commit()?;
        Ok(true)
    };
    run().unwrap_or_else(|e| {
        tracing::warn!("a player's bag could not change: {e}");
        false
    })
}

impl WorldState {
    /// Runs `f` on the database that keeps bags, with its table made.
    fn with_bag<R>(&self, f: impl FnOnce(&Connection) -> R) -> Option<R> {
        match open_planet(&self.cfg) {
            Some(db) => create(&db).ok().map(|()| f(&db)),
            None => create(&self.db).ok().map(|()| f(&self.db)),
        }
    }

    /// How many coins and of which items the account carries (for the panel and the tests).
    pub(crate) fn bag_of(&self, account: u64) -> Option<(u32, Vec<(String, u32)>)> {
        let a = i64::try_from(account).ok()?;
        self.with_bag(|db| {
            let held = coins(db, a);
            let mut items = Vec::new();
            if let Ok(mut q) = db.prepare("SELECT item, count FROM player_bag WHERE account = ?1 AND item != ?2 AND count > 0 ORDER BY item") {
                if let Ok(rows) = q.query_map(params![a, COIN_ITEM], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
                    items = rows.filter_map(Result::ok).map(|(i, n)| (i, u32::try_from(n).unwrap_or(0))).collect();
                }
            }
            (held, items)
        })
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
        let Ok(a) = i64::try_from(account) else { return };
        let (selling, index) = if code >= SELL { (true, usize::from(code - SELL)) } else { (false, usize::from(code)) };
        let Some(item) = trade::items().iter().nth(index).filter(|it| it.id != COIN_ITEM) else { return };
        let key = format!("item_{}", item.id);
        let shopkeeper = self.agents.agents.has_role(agent, SHOP_ROLE);
        let said = if selling {
            let price = trade::pay_price(item.value);
            if !shopkeeper || self.agents.agents.bag_count(agent, COINS) < price {
                "The shop cannot pay for that."
            } else if self.with_bag(|db| exchange(db, a, Some(&item.id), None, price, false)) == Some(true) {
                let (stock, purse) = (self.agents.agents.bag_count(agent, &key), self.agents.agents.bag_count(agent, COINS));
                self.agents.agents.bag_put(agent, &key, stock + 1);
                self.agents.agents.bag_put(agent, COINS, purse - price);
                "Sold."
            } else {
                "You have none to sell."
            }
        } else {
            let price = if shopkeeper { trade::shop_price(item.value) } else { trade::farm_price(item.value) };
            let stock = self.agents.agents.bag_count(agent, &key);
            if stock == 0 {
                "That is sold out."
            } else if self.with_bag(|db| exchange(db, a, None, Some(&item.id), price, true)) == Some(true) {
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

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        create(&db).unwrap();
        db
    }

    #[test]
    fn a_new_account_starts_with_coins_and_trades_in_whole_coins() {
        let db = db();
        assert_eq!(coins(&db, 5), STARTER_COINS);
        // buy: the item arrives and the price leaves
        assert!(exchange(&db, 5, None, Some("wheat"), 3, true));
        assert_eq!((coins(&db, 5), count(&db, 5, "wheat")), (STARTER_COINS - 3, 1));
        // sell it back for less
        assert!(exchange(&db, 5, Some("wheat"), None, 2, false));
        assert_eq!((coins(&db, 5), count(&db, 5, "wheat")), (STARTER_COINS - 1, 0));
        // nothing left to sell, and a second account is separate
        assert!(!exchange(&db, 5, Some("wheat"), None, 2, false));
        assert_eq!(coins(&db, 6), STARTER_COINS);
    }

    #[test]
    fn a_player_cannot_spend_what_they_do_not_have() {
        let db = db();
        assert!(!exchange(&db, 1, None, Some("gold_ingot"), STARTER_COINS + 1, true));
        assert_eq!((coins(&db, 1), count(&db, 1, "gold_ingot")), (STARTER_COINS, 0), "a refused trade changes nothing");
        assert!(exchange(&db, 1, None, Some("gold_ingot"), STARTER_COINS, true));
        assert_eq!(coins(&db, 1), 0, "an emptied purse is kept at 0, not given again");
    }

    #[test]
    fn buying_and_selling_back_never_makes_coins() {
        for it in trade::items().iter().filter(|i| i.id != COIN_ITEM) {
            assert!(trade::shop_price(it.value) > trade::pay_price(it.value), "{}: the shop loses on a round trip", it.id);
            // a farm's price never beats what the shop pays by more than a coin of rounding, so the loop is bounded by the farm's stock
            assert!(trade::farm_price(it.value) <= trade::pay_price(it.value), "{}", it.id);
        }
    }
}
