//! A player's bag and equipment as the server keeps them (docs/design/items.md): the one place that
//! writes `player_bag` and `player_equip`, so the shop, the item messages and a joining player all
//! see the same things. The Character page's arrangement of that bag (`bag.rs`,
//! `player_bag_layout`) is kept in the same file and reached through the same [`Store`].
//!
//! The tables live in the first of these that is set: `Config::bag_db` (vox-host sets it to
//! `<data>/bags.db`, so every world of a host reaches one bag), else the planet's own database
//! (what a bare `vox-server` on a planet tile did before), else the world's database. An instance
//! keeps nothing on disk (`db` is `:memory:`), which is why a host must give it a `bag_db`.
//!
//! A bag used to be kept in the planet's database. The first time an account's bag is touched in a
//! shared database, its rows (and the page's arrangement of them) are copied in from the first
//! `Config::bag_import` file that has some,
//! and a marker (`bag_imported`) is written in the same `BEGIN IMMEDIATE` transaction, so two worlds
//! of one host touching a new account at once import it once. Starter coins are given only when
//! that found nothing. Every change is one transaction. A connection is opened for each use, as the
//! planet's database is: bags are touched rarely, and the host and other worlds write the file too.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params};
use vox_core::gear::{Gearbook, Slot};
use vox_core::inventory::{COIN_ITEM, Inventory, MAX_COINS};
use vox_core::wire::{ItemStack, MAX_BAG_STACKS, ToClient, sane_item_id};

use crate::Config;
use crate::agents::trade;
use crate::world::waypoints::planet_db_path;

/// What a new account starts with, in copper coins.
pub(crate) const STARTER_COINS: u32 = 100;

pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS player_bag(account INTEGER NOT NULL, item TEXT NOT NULL, count INTEGER NOT NULL, PRIMARY KEY(account, item));
CREATE TABLE IF NOT EXISTS player_equip(account INTEGER NOT NULL, slot TEXT NOT NULL, item TEXT NOT NULL, PRIMARY KEY(account, slot));
CREATE TABLE IF NOT EXISTS player_bag_layout(account INTEGER PRIMARY KEY, layout TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS bag_imported(account INTEGER PRIMARY KEY);";

/// What each item does, from the repository's `data/gear.json` (the client reads the same file).
pub(crate) fn gear() -> &'static Gearbook {
    static GEAR: OnceLock<Gearbook> = OnceLock::new();
    GEAR.get_or_init(|| Gearbook::from_json(include_str!("../../../data/gear.json"), trade::items()).expect("data/gear.json checks"))
}

/// The name a slot is stored under.
pub(crate) fn slot_name(slot: Slot) -> &'static str {
    match slot {
        Slot::Weapon => "weapon",
        Slot::Ammo => "ammo",
    }
}

/// The slot a stored name is for; a name this build does not know is skipped when reading.
fn slot_from(name: &str) -> Option<Slot> {
    [Slot::Weapon, Slot::Ammo].into_iter().find(|s| slot_name(*s) == name)
}

enum Held<'a> {
    Own(Connection),
    Shared(&'a Connection),
}

/// The database that keeps bags, open for a few calls. See the module doc for which one it is.
pub(crate) struct Store<'a> {
    db: Held<'a>,
    /// the file's path (or a word for the world's own database), for the log
    named: String,
    imports: Vec<PathBuf>,
}

impl<'a> Store<'a> {
    /// Opens the store for a world with `cfg`; `world_db` is the world's own connection, used when
    /// neither `bag_db` nor a planet gives a file. None if the file will not open.
    pub(crate) fn open(cfg: &Config, world_db: &'a Connection) -> Option<Store<'a>> {
        match cfg.bag_db.clone().or_else(|| planet_db_path(cfg)) {
            Some(path) => Store::file(&path, &cfg.bag_import, &cfg.name),
            None => Store::ready(Held::Shared(world_db), "the world's database".to_string(), cfg.bag_import.clone(), &cfg.name),
        }
    }

    /// Opens the bag database at `path`, which other worlds and the host may be writing too, with
    /// `imports` as the older files to copy from; `who` names the caller in the log.
    pub(crate) fn file(path: &Path, imports: &[PathBuf], who: &str) -> Option<Store<'a>> {
        let c = Connection::open(path).map_err(|e| tracing::warn!("{who}: the bag database {}: {e}", path.display())).ok()?;
        // another world of the host may be writing: wait a little rather than lose the change
        let _ = c.busy_timeout(Duration::from_secs(1));
        // as the world's databases are: a reader (a join on the world thread) then never waits on another world's writer
        let _ = c.execute_batch("PRAGMA journal_mode=WAL;");
        let imports = imports.iter().filter(|p| p.as_path() != path).cloned().collect();
        Store::ready(Held::Own(c), path.display().to_string(), imports, who)
    }

    fn ready(db: Held<'a>, named: String, imports: Vec<PathBuf>, who: &str) -> Option<Store<'a>> {
        let store = Store { db, named, imports };
        store.conn().execute_batch(SCHEMA).map_err(|e| tracing::warn!("{who}: the bag tables: {e}")).ok()?;
        Some(store)
    }

    pub(crate) fn conn(&self) -> &Connection {
        match &self.db {
            Held::Own(c) => c,
            Held::Shared(c) => c,
        }
    }

    /// Runs `f` on the account's inventory in one transaction and keeps what it changed. The
    /// account is imported or given its starter coins first. None if the database failed; then
    /// nothing changed.
    pub(crate) fn mutate<R>(&self, account: u64, f: impl FnOnce(&mut Inventory) -> R) -> Option<R> {
        let a = i64::try_from(account).ok()?;
        let run = || -> rusqlite::Result<R> {
            let tx = Transaction::new_unchecked(self.conn(), TransactionBehavior::Immediate)?;
            self.touch(&tx, a)?;
            let before = read(&tx, a)?;
            let mut after = before.clone();
            let out = f(&mut after);
            if after != before {
                write(&tx, a, &before, &after)?;
            }
            tx.commit()?;
            Ok(out)
        };
        run().map_err(|e| tracing::warn!("a player's bag could not change in {}: {e}", self.named)).ok()
    }

    /// What the account has. Takes the write lock only the first time, to import.
    pub(crate) fn load(&self, account: u64) -> Option<Inventory> {
        let a = i64::try_from(account).ok()?;
        let seen = self.conn().query_row("SELECT 1 FROM bag_imported WHERE account = ?1", [a], |_| Ok(())).optional();
        match seen {
            Ok(Some(())) => read(self.conn(), a).map_err(|e| tracing::warn!("a player's bag could not be read from {}: {e}", self.named)).ok(),
            _ => self.mutate(account, |inv| inv.clone()),
        }
    }

    /// Puts up to `n` of `id` in the account's bag and returns how many fitted (C2's rules: coins
    /// to the purse, the rest by stacks).
    pub(crate) fn add_item(&self, account: u64, id: &str, n: u32) -> Option<u32> {
        self.mutate(account, |inv| inv.add(trade::items(), id, n))
    }

    /// Takes up to `n` of `id` out and returns how many came out.
    pub(crate) fn remove_item(&self, account: u64, id: &str, n: u32) -> Option<u32> {
        self.mutate(account, |inv| inv.remove(id, n))
    }

    /// Puts the bag's `id` on, by `Inventory::equip`: the weapon it displaces goes back to the bag.
    /// True if it was equipped; false, with nothing changed, if it is not equippable, not in the
    /// bag, or the bag has no room for the weapon that would come back. The item's class is advice:
    /// any account may wield any weapon.
    pub(crate) fn equip_item(&self, account: u64, id: &str) -> bool {
        self.mutate(account, |inv| inv.equip(trade::items(), gear(), id).is_ok()).unwrap_or(false)
    }

    /// Takes off what is in `slot`, by `Inventory::unequip`. True if the slot is now empty; false,
    /// with nothing changed, if a weapon had no room to go back to the bag.
    pub(crate) fn unequip_item(&self, account: u64, slot: Slot) -> bool {
        self.mutate(account, |inv| inv.unequip(trade::items(), slot).is_ok()).unwrap_or(false)
    }

    /// Uses one `id` that heals, if `hurt` (the player has half-hearts to get back): takes it out
    /// of the bag and returns the half-hearts it heals. None, with nothing changed, if it is not a
    /// healing consumable, the bag has none, or `hurt` is false (a potion is not wasted at full health).
    pub(crate) fn use_heal(&self, account: u64, id: &str, hurt: bool) -> Option<u8> {
        self.mutate(account, |inv| {
            if !hurt || !inv.can_use(gear(), id) {
                return None;
            }
            let heal = gear().get(id)?.heal?;
            (inv.remove(id, 1) == 1).then_some(heal)
        })
        .flatten()
    }

    /// Names `item` as what is in `slot`, or empties the slot, with no checks: it does not take the
    /// item out of the bag or look at the gear book. The equip and unequip messages must not use it;
    /// they go through `mutate(account, |inv| inv.equip(items, gear, id))` (and `unequip`), which keep
    /// the rules, or an unequip would give back a weapon that never left the bag.
    #[cfg(test)] // only the tests set a slot raw; the messages go through mutate
    pub(crate) fn set_equip(&self, account: u64, slot: Slot, item: Option<&str>) -> bool {
        self.mutate(account, |inv| match item {
            Some(id) => inv.equipped.insert(slot, id.to_string()),
            None => inv.equipped.remove(&slot),
        })
        .is_some()
    }

    /// Moves one item for coins in one transaction: `give` is the item the player loses (if any),
    /// `take` the item they gain, and `price` the coins they gain (`pay` false) or lose (`pay`
    /// true). False, with nothing changed, if they cannot.
    pub(crate) fn exchange(&self, account: u64, give: Option<&str>, take: Option<&str>, price: u32, pay: bool) -> bool {
        self.mutate(account, |inv| {
            // worked out on a copy so a refusal half way leaves the bag as it was
            let mut next = inv.clone();
            if pay && next.coins < price {
                return false;
            }
            // a sale that would overflow the purse is refused: the shop would pay for coins that vanish
            if !pay && u64::from(next.coins) + u64::from(price) > u64::from(MAX_COINS) {
                return false;
            }
            if give.is_some_and(|item| next.remove(item, 1) == 0) || take.is_some_and(|item| next.add(trade::items(), item, 1) == 0) {
                return false;
            }
            if pay {
                next.remove(COIN_ITEM, price);
            } else {
                next.add(trade::items(), COIN_ITEM, price);
            }
            *inv = next;
            true
        })
        .unwrap_or(false)
    }

    /// The `ToClient::Inventory` for the account: what it has now. The message holds at most
    /// `MAX_BAG_STACKS` stacks of well formed ids, since the client refuses a longer or unclean one
    /// whole; an imported bag may hold more (the old shop had no stack cap). The rest stays in the
    /// database, so nothing is lost, only not listed.
    pub(crate) fn snapshot_message(&self, account: u64) -> Option<ToClient> {
        let inv = self.load(account)?;
        let (shown, hidden): (Vec<_>, Vec<_>) = inv.bag.into_iter().partition(|(id, count)| sane_item_id(id) && *count > 0);
        if !hidden.is_empty() || shown.len() > MAX_BAG_STACKS {
            tracing::warn!("account {account}'s bag has {} stacks the client cannot be sent (of {}); they stay in {}", hidden.len() + shown.len().saturating_sub(MAX_BAG_STACKS), hidden.len() + shown.len(), self.named);
        }
        Some(ToClient::Inventory {
            coins: inv.coins,
            bag: shown.into_iter().take(MAX_BAG_STACKS).map(|(id, count)| ItemStack { id, count }).collect(),
            equipped: inv.equipped.into_iter().map(|(slot, id)| (slot.code(), id)).collect(),
        })
    }

    /// The account's first touch: copies its old rows in, or gives the starter coins, and marks it.
    /// Run inside the caller's `BEGIN IMMEDIATE`, which is why the marker is looked at again here.
    fn touch(&self, tx: &Connection, a: i64) -> rusqlite::Result<()> {
        if tx.query_row("SELECT 1 FROM bag_imported WHERE account = ?1", [a], |_| Ok(())).optional()?.is_some() {
            return Ok(());
        }
        let mut found = false;
        for path in &self.imports {
            // a file that cannot be read stops the import: better no bag now than a second purse
            let Some(old) = old_bag(path, a).inspect_err(|e| tracing::warn!("the bag import file {} could not be read: {e}", path.display()))? else { continue };
            for (item, count) in old.rows {
                tx.execute("INSERT OR IGNORE INTO player_bag(account, item, count) VALUES (?1, ?2, ?3)", params![a, item, count])?;
            }
            if let Some(layout) = old.layout {
                tx.execute("INSERT OR IGNORE INTO player_bag_layout(account, layout) VALUES (?1, ?2)", params![a, layout])?;
            }
            found = true;
            break;
        }
        if !found {
            tx.execute("INSERT OR IGNORE INTO player_bag(account, item, count) VALUES (?1, ?2, ?3)", params![a, COIN_ITEM, STARTER_COINS])?;
        }
        tx.execute("INSERT OR IGNORE INTO bag_imported(account) VALUES (?1)", [a])?;
        Ok(())
    }
}

/// An account's bag as an older database kept it.
struct OldBag {
    rows: Vec<(String, i64)>,
    /// the Character page's arrangement, if one was stored beside the rows
    layout: Option<String>,
}

/// The account's rows in an older database's `player_bag`, with its arrangement; None if the file,
/// the table or the rows are not there. Opened read-only, so a missing file is not made.
fn old_bag(path: &Path, a: i64) -> rusqlite::Result<Option<OldBag>> {
    if !path.is_file() {
        return Ok(None);
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    let _ = db.busy_timeout(Duration::from_secs(1));
    let has = |table: &str| db.query_row("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |_| Ok(())).optional().map(|t| t.is_some());
    if !has("player_bag")? {
        return Ok(None);
    }
    let mut q = db.prepare("SELECT item, count FROM player_bag WHERE account = ?1")?;
    let rows = q.query_map([a], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
    if rows.is_empty() {
        return Ok(None);
    }
    let layout = if has("player_bag_layout")? { db.query_row("SELECT layout FROM player_bag_layout WHERE account = ?1", [a], |r| r.get(0)).optional()? } else { None };
    Ok(Some(OldBag { rows, layout }))
}

fn held(n: i64) -> u32 {
    u32::try_from(n.max(0)).unwrap_or(0)
}

fn read(db: &Connection, a: i64) -> rusqlite::Result<Inventory> {
    let mut inv = Inventory::default();
    let mut q = db.prepare("SELECT item, count FROM player_bag WHERE account = ?1")?;
    for row in q.query_map([a], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (item, n) = row?;
        if item == COIN_ITEM {
            inv.coins = held(n);
        } else if n > 0 {
            inv.bag.insert(item, held(n));
        }
    }
    let mut q = db.prepare("SELECT slot, item FROM player_equip WHERE account = ?1")?;
    for row in q.query_map([a], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (slot, item) = row?;
        if let Some(slot) = slot_from(&slot) {
            inv.equipped.insert(slot, item);
        }
    }
    Ok(inv)
}

/// Writes what differs between `before` and `after`. The purse row is kept even at 0, so an
/// emptied purse is not given the starter coins again.
fn write(db: &Connection, a: i64, before: &Inventory, after: &Inventory) -> rusqlite::Result<()> {
    let upsert = "INSERT INTO player_bag(account, item, count) VALUES (?1, ?2, ?3) ON CONFLICT(account, item) DO UPDATE SET count = excluded.count";
    if after.coins != before.coins {
        db.execute(upsert, params![a, COIN_ITEM, after.coins])?;
    }
    let ids: BTreeSet<&String> = before.bag.keys().chain(after.bag.keys()).collect();
    for id in ids {
        match (before.bag.get(id), after.bag.get(id)) {
            (b, Some(n)) if b != Some(n) => {
                db.execute(upsert, params![a, id, n])?;
            }
            (Some(_), None) => {
                db.execute("DELETE FROM player_bag WHERE account = ?1 AND item = ?2", params![a, id])?;
            }
            _ => {}
        }
    }
    for slot in [Slot::Weapon, Slot::Ammo] {
        if before.equipped.get(&slot) == after.equipped.get(&slot) {
            continue;
        }
        match after.equipped.get(&slot) {
            Some(item) => db.execute("INSERT OR REPLACE INTO player_equip(account, slot, item) VALUES (?1, ?2, ?3)", params![a, slot_name(slot), item])?,
            None => db.execute("DELETE FROM player_equip WHERE account = ?1 AND slot = ?2", params![a, slot_name(slot)])?,
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A file in the temp folder that goes when the test ends.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new(what: &str) -> Tmp {
            static N: AtomicU32 = AtomicU32::new(0);
            Tmp(std::env::temp_dir().join(format!("vox-inventory-{}-{}-{what}.db", std::process::id(), N.fetch_add(1, Ordering::Relaxed))))
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn cfg(bag_db: Option<&Path>, imports: &[&Path]) -> Config {
        let mut c = Config::new(":memory:", Vec::new());
        c.bag_db = bag_db.map(Path::to_path_buf);
        c.bag_import = imports.iter().map(|p| p.to_path_buf()).collect();
        c
    }

    /// A planet database as the shop used to leave it: `player_bag` rows and nothing else.
    fn old_planet(path: &Path, rows: &[(i64, &str, i64)]) {
        let db = Connection::open(path).unwrap();
        db.execute_batch("CREATE TABLE player_bag(account INTEGER NOT NULL, item TEXT NOT NULL, count INTEGER NOT NULL, PRIMARY KEY(account, item));").unwrap();
        for (a, item, n) in rows {
            db.execute("INSERT INTO player_bag VALUES (?1, ?2, ?3)", params![a, item, n]).unwrap();
        }
    }

    fn with<R>(c: &Config, f: impl FnOnce(&Store) -> R) -> R {
        let mem = Connection::open_in_memory().unwrap();
        f(&Store::open(c, &mem).expect("the store opens"))
    }

    #[test]
    fn inventory_a_bare_world_keeps_its_bag_in_its_own_database() {
        let mem = Connection::open_in_memory().unwrap();
        let c = cfg(None, &[]);
        let store = Store::open(&c, &mem).unwrap();
        assert_eq!(store.load(5).unwrap().coins, STARTER_COINS);
        assert_eq!(store.add_item(5, "wheat", 3), Some(3));
        let held: i64 = mem.query_row("SELECT count FROM player_bag WHERE account = 5 AND item = 'wheat'", [], |r| r.get(0)).unwrap();
        assert_eq!(held, 3, "a world with no bag file uses its own connection");
    }

    #[test]
    fn inventory_adds_removes_and_stops_at_capacity() {
        let f = Tmp::new("cap");
        let c = cfg(Some(&f.0), &[]);
        with(&c, |s| {
            assert_eq!(s.add_item(1, "wheat", 100), Some(100));
            assert_eq!(s.load(1).unwrap().bag.get("wheat"), Some(&100));
            assert_eq!(s.remove_item(1, "wheat", 30), Some(30));
            assert_eq!(s.remove_item(1, "wheat", 1000), Some(70));
            assert!(s.load(1).unwrap().bag.is_empty(), "an emptied stack leaves no row");
            // 24 swords fill the 24 stacks of one; nothing else fits after
            assert_eq!(s.add_item(1, "iron_sword", 30), Some(24));
            assert_eq!(s.add_item(1, "apple", 1), Some(0));
            assert_eq!(s.add_item(1, "no_such_item", 1), Some(0));
            // another account is separate
            assert_eq!(s.add_item(2, "apple", 1), Some(1));
        });
    }

    #[test]
    fn inventory_coins_go_to_the_purse_and_use_no_stack() {
        let f = Tmp::new("purse");
        let c = cfg(Some(&f.0), &[]);
        with(&c, |s| {
            assert_eq!(s.load(1).unwrap().coins, STARTER_COINS);
            assert_eq!(s.add_item(1, COIN_ITEM, 50), Some(50));
            let inv = s.load(1).unwrap();
            assert_eq!(inv.coins, STARTER_COINS + 50);
            assert!(inv.bag.is_empty(), "coins are not in the bag's stacks");
            assert_eq!(s.remove_item(1, COIN_ITEM, 1000), Some(STARTER_COINS + 50));
            assert_eq!(s.load(1).unwrap().coins, 0, "an emptied purse is not given the starter coins again");
        });
    }

    #[test]
    fn inventory_the_shop_exchange_keeps_its_rules() {
        let f = Tmp::new("exchange");
        let c = cfg(Some(&f.0), &[]);
        with(&c, |s| {
            assert!(s.exchange(5, None, Some("wheat"), 3, true));
            let inv = s.load(5).unwrap();
            assert_eq!((inv.coins, inv.count("wheat")), (STARTER_COINS - 3, 1));
            assert!(s.exchange(5, Some("wheat"), None, 2, false));
            assert_eq!(s.load(5).unwrap().coins, STARTER_COINS - 1);
            assert!(!s.exchange(5, Some("wheat"), None, 2, false), "nothing left to sell");
            assert!(!s.exchange(1, None, Some("ingot_iron"), STARTER_COINS + 1, true));
            let inv = s.load(1).unwrap();
            assert_eq!((inv.coins, inv.count("ingot_iron")), (STARTER_COINS, 0), "a refused trade changes nothing");
        });
    }

    #[test]
    fn inventory_a_sale_into_a_full_purse_is_refused_and_keeps_the_wheat() {
        let f = Tmp::new("purse-cap");
        let c = cfg(Some(&f.0), &[]);
        with(&c, |s| {
            assert_eq!(s.add_item(1, COIN_ITEM, MAX_COINS), Some(MAX_COINS - STARTER_COINS));
            assert_eq!(s.add_item(1, "wheat", 1), Some(1));
            assert!(!s.exchange(1, Some("wheat"), None, 2, false), "the price would not fit");
            let inv = s.load(1).unwrap();
            assert_eq!((inv.coins, inv.count("wheat")), (MAX_COINS, 1));
            s.remove_item(1, COIN_ITEM, 2);
            assert!(s.exchange(1, Some("wheat"), None, 2, false), "it fits exactly");
            assert_eq!(s.load(1).unwrap().coins, MAX_COINS);
        });
    }

    #[test]
    fn inventory_an_imported_bag_over_the_stack_cap_is_still_sent_in_part() {
        let planet = Tmp::new("big-planet");
        let bags = Tmp::new("big-bags");
        let names: Vec<String> = trade::items().iter().map(|i| i.id.clone()).filter(|id| id != COIN_ITEM).take(40).collect();
        assert_eq!(names.len(), 40, "the item list has enough kinds");
        let rows: Vec<(i64, &str, i64)> = names.iter().map(|n| (3, n.as_str(), 1)).chain([(3, "Bad Id", 1)]).collect();
        old_planet(&planet.0, &rows);
        let c = cfg(Some(&bags.0), &[&planet.0]);
        with(&c, |s| {
            let Some(ToClient::Inventory { bag, equipped, .. }) = s.snapshot_message(3) else { panic!("a snapshot") };
            assert_eq!(bag.len(), MAX_BAG_STACKS);
            assert!(vox_core::wire::sane_inventory(&bag, &equipped), "the client keeps it");
            let kept: i64 = Connection::open(&bags.0).unwrap().query_row("SELECT count(*) FROM player_bag WHERE account = 3", [], |r| r.get(0)).unwrap();
            assert_eq!(kept, 41, "every row stays in the database (40 items and the bad id)");
        });
    }

    #[test]
    fn inventory_equipment_is_kept_across_a_reopen() {
        let f = Tmp::new("equip");
        let c = cfg(Some(&f.0), &[]);
        with(&c, |s| {
            assert!(s.set_equip(7, Slot::Weapon, Some("iron_sword")));
            assert!(s.set_equip(7, Slot::Ammo, Some("arrow")));
            assert!(s.set_equip(7, Slot::Ammo, None));
        });
        with(&c, |s| {
            let inv = s.load(7).unwrap();
            assert_eq!(inv.equipped.get(&Slot::Weapon).map(String::as_str), Some("iron_sword"));
            assert_eq!(inv.equipped.get(&Slot::Ammo), None);
            let Some(ToClient::Inventory { equipped, .. }) = s.snapshot_message(7) else { panic!("a snapshot") };
            assert_eq!(equipped, vec![(0, "iron_sword".to_string())]);
        });
    }

    #[test]
    fn inventory_an_instance_keeps_its_loot_after_the_world_is_gone() {
        let f = Tmp::new("instance");
        // an instance's own db is ":memory:", so the bag file is all there is
        let c = cfg(Some(&f.0), &[]);
        with(&c, |s| assert_eq!(s.add_item(9, "healing_potion", 2), Some(2)));
        with(&c, |s| assert_eq!(s.load(9).unwrap().bag.get("healing_potion"), Some(&2)));
    }

    #[test]
    fn inventory_the_snapshot_lists_the_bag_and_the_purse() {
        let f = Tmp::new("snapshot");
        let c = cfg(Some(&f.0), &[]);
        with(&c, |s| {
            s.add_item(3, "apple", 4);
            let Some(ToClient::Inventory { coins, bag, equipped }) = s.snapshot_message(3) else { panic!("a snapshot") };
            assert_eq!((coins, bag, equipped), (STARTER_COINS, vec![ItemStack { id: "apple".into(), count: 4 }], vec![]));
        });
    }

    #[test]
    fn inventory_an_old_planet_bag_is_imported_once_from_any_world() {
        let planet = Tmp::new("planet");
        let bags = Tmp::new("bags");
        old_planet(&planet.0, &[(8, COIN_ITEM, 250), (8, "wheat", 6), (9, COIN_ITEM, 40)]);
        // Limbo has no planet database; a tile has one. Both share bags.db and the same import list
        let limbo = cfg(Some(&bags.0), &[&planet.0]);
        let tile = cfg(Some(&bags.0), &[&planet.0]);
        let in_limbo = with(&limbo, |s| s.load(8).unwrap());
        assert_eq!((in_limbo.coins, in_limbo.count("wheat")), (250, 6));
        // the old file is not touched again: change it and the tile still sees what Limbo imported
        Connection::open(&planet.0).unwrap().execute("UPDATE player_bag SET count = 999 WHERE account = 8", []).unwrap();
        assert_eq!(with(&tile, |s| s.load(8).unwrap()), in_limbo);
        assert_eq!(with(&tile, |s| s.add_item(8, COIN_ITEM, 10)), Some(10));
        assert_eq!(with(&limbo, |s| s.load(8).unwrap().coins), 260);
        let db = Connection::open(&bags.0).unwrap();
        let marks: i64 = db.query_row("SELECT count(*) FROM bag_imported WHERE account = 8", [], |r| r.get(0)).unwrap();
        assert_eq!(marks, 1);
        // an account the planet never saw gets the starter coins, and the other account's own purse
        assert_eq!(with(&tile, |s| s.load(10).unwrap().coins), STARTER_COINS);
        assert_eq!(with(&limbo, |s| s.load(9).unwrap().coins), 40);
    }

    #[test]
    fn inventory_worlds_touching_a_new_account_at_once_import_it_once() {
        let planet = Tmp::new("race-planet");
        let bags = Tmp::new("race-bags");
        old_planet(&planet.0, &[(4, COIN_ITEM, 250)]);
        let c = cfg(Some(&bags.0), &[&planet.0]);
        let coins: Vec<u32> = std::thread::scope(|sc| {
            let jobs: Vec<_> = (0..8).map(|_| sc.spawn(|| with(&c, |s| s.add_item(4, COIN_ITEM, 1)).map(|_| ()).and(with(&c, |s| s.load(4)).map(|i| i.coins)))).collect();
            jobs.into_iter().filter_map(|j| j.join().unwrap()).collect()
        });
        assert_eq!(coins.len(), 8, "no touch failed");
        assert_eq!(with(&c, |s| s.load(4).unwrap().coins), 258, "250 once, and one coin from each world");
    }

    #[test]
    fn inventory_a_planet_database_without_a_bag_table_counts_as_empty() {
        let planet = Tmp::new("bare-planet");
        let bags = Tmp::new("bare-bags");
        Connection::open(&planet.0).unwrap().execute_batch("CREATE TABLE other(x INTEGER);").unwrap();
        let c = cfg(Some(&bags.0), &[&planet.0, &bags.0.with_extension("missing")]);
        assert_eq!(with(&c, |s| s.load(1).unwrap().coins), STARTER_COINS);
        assert!(!bags.0.with_extension("missing").exists(), "a missing import file is not made");
    }

    #[test]
    fn inventory_an_unreadable_import_gives_no_starter_coins() {
        let planet = Tmp::new("garbage");
        let bags = Tmp::new("garbage-bags");
        std::fs::write(&planet.0, vec![7u8; 4096]).unwrap();
        let c = cfg(Some(&bags.0), &[&planet.0]);
        assert!(with(&c, |s| s.load(1)).is_none());
        assert!(with(&c, |s| s.add_item(1, COIN_ITEM, 5)).is_none());
        let db = Connection::open(&bags.0).unwrap();
        let rows: i64 = db.query_row("SELECT (SELECT count(*) FROM player_bag) + (SELECT count(*) FROM bag_imported)", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 0, "nothing was written, so the import can run when the file reads");
    }

    /// What a joining player is sent, in order.
    fn joined(bag: &Path, account: Option<u64>, witness: bool) -> Vec<ToClient> {
        use axum::extract::ws::Message;
        let mut c = cfg(Some(bag), &[]);
        c.name = "unit".into();
        let mut w = crate::WorldState::open(c).unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::channel(16_384);
        w.join_as(1, tx, vox_core::wire::PROTOCOL, "P".into(), vec![], account, Some([0.5, 3.0, 0.5]), None, witness);
        let mut out = Vec::new();
        while let Ok(Message::Binary(b)) = rx.try_recv() {
            out.push(vox_core::wire::decode(&b).unwrap());
        }
        out
    }

    #[test]
    fn inventory_a_signed_in_player_is_sent_their_bag_on_joining_and_a_guest_nothing() {
        let f = Tmp::new("join");
        with(&cfg(Some(&f.0), &[]), |s| assert_eq!(s.add_item(6, "apple", 2), Some(2)));
        let got = joined(&f.0, Some(6), false);
        let welcome = got.iter().position(|m| matches!(m, ToClient::Welcome { .. })).expect("a welcome");
        let inv = got.iter().position(|m| matches!(m, ToClient::Inventory { .. })).expect("an inventory");
        assert!(inv > welcome);
        assert_eq!(got[inv], ToClient::Inventory { coins: STARTER_COINS, bag: vec![ItemStack { id: "apple".into(), count: 2 }], equipped: vec![] });
        assert!(!joined(&f.0, None, false).iter().any(|m| matches!(m, ToClient::Inventory { .. })), "a guest has no bag");
        assert!(!joined(&f.0, Some(6), true).iter().any(|m| matches!(m, ToClient::Inventory { .. })), "a witness takes none");
    }
}
