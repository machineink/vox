//! A player's bag arranged in slots (docs/design/wearable-outfits.md, section 6, option C): 24 bag
//! slots, a hand that takes a tool, and 4 belt slots, each an item id or empty. The counts are the
//! game's `player_bag` table (`inventory.rs`); the arrangement is kept beside them in
//! `player_bag_layout` as JSON, both in the host's `<data>/bags.db`. The host's `/api/host/bag`
//! route reads and arranges it through [`read_at`] and [`arrange_at`]. Every id is checked here
//! against `data/items.json` and the account's counts, so a page cannot place what the account does
//! not hold. Coins are an item in the table but never sit in a slot. A weapon being worn has left
//! `player_bag` for `player_equip`: it is listed apart (`loose`) and cannot be arranged.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use vox_core::gear::Slot;
use vox_core::inventory::{BAG_STACKS, COIN_ITEM};

use crate::agents::trade::items;
use crate::inventory::{Store, slot_name};

/// Bag slots.
pub const SLOTS: usize = BAG_STACKS as usize;
/// Belt slots (the quick-use keys 1 to 4 in the game).
pub const BELT: usize = 4;
/// The most bytes an item id may have (the same cap `data/items.json` is checked with).
const MAX_ID: usize = 32;
/// Where each item sits. Slots, hand and belt hold item ids; `None` is empty.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub slots: Vec<Option<String>>,
    pub hand: Option<String>,
    pub belt: Vec<Option<String>>,
}

/// One item as the page shows it: what it is, and how many the account holds.
#[derive(Serialize)]
pub struct Held {
    pub id: String,
    pub name: String,
    pub group: String,
    pub stack: u16,
    pub value: u32,
    pub count: u32,
}

/// The bag as it is read: the coins, and each place's item.
#[derive(Serialize)]
pub struct Bag {
    pub coins: u32,
    pub slots: Vec<Option<Held>>,
    pub hand: Option<Held>,
    pub belt: Vec<Option<Held>>,
    /// what is held but has no place (the bag is full): shown apart so nothing held is hidden
    pub loose: Vec<Held>,
}

/// Every item the account holds, coins included, with its count; none at zero.
fn counts(db: &Connection, account: i64) -> rusqlite::Result<BTreeMap<String, u32>> {
    let mut stmt = db.prepare("SELECT item, count FROM player_bag WHERE account = ?1 AND count > 0")?;
    let rows = stmt.query_map(params![account], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (item, n) = row?;
        if let Ok(n) = u32::try_from(n) {
            out.insert(item, n);
        }
    }
    Ok(out)
}

/// Whether an item may sit in a slot: held, listed in `data/items.json`, and not the coins.
fn placeable(id: &str, counts: &BTreeMap<String, u32>) -> bool {
    id != COIN_ITEM && counts.get(id).is_some_and(|n| *n > 0) && items().get(id).is_some()
}

/// Keeps `id` at its place if it may be placed and no earlier place has it; the place is then taken.
fn keep(id: Option<&String>, placed: &mut BTreeSet<String>, ok: impl Fn(&str) -> bool) -> Option<String> {
    let id = id?;
    if !ok(id) || placed.contains(id) {
        return None;
    }
    placed.insert(id.clone());
    Some(id.clone())
}

/// The layout as the server keeps it, given what the account holds. Sizes are fixed (missing places
/// are empty, extra ones dropped). The first of hand, belt and slots to name an item keeps it. The
/// hand takes only a tool. Then each held item not yet placed goes into the first empty bag slot, in
/// id order; with no free slot it stays unplaced (it is still held, and not shown).
pub fn settle(layout: &Layout, counts: &BTreeMap<String, u32>) -> Layout {
    let items = items();
    let is_tool = |id: &str| items.get(id).is_some_and(|i| i.group == "tool");
    let mut placed = BTreeSet::new();
    let hand = keep(layout.hand.as_ref(), &mut placed, |id| placeable(id, counts) && is_tool(id));
    let belt: Vec<Option<String>> = (0..BELT).map(|i| keep(layout.belt.get(i).and_then(|o| o.as_ref()), &mut placed, |id| placeable(id, counts))).collect();
    let mut slots: Vec<Option<String>> = (0..SLOTS).map(|i| keep(layout.slots.get(i).and_then(|o| o.as_ref()), &mut placed, |id| placeable(id, counts))).collect();
    for id in counts.keys() {
        if placed.contains(id) || !placeable(id, counts) {
            continue;
        }
        if let Some(free) = slots.iter_mut().find(|s| s.is_none()) {
            *free = Some(id.clone());
        }
    }
    Layout { slots, hand, belt }
}

/// What one place shows: the item's details and the account's count.
fn held(id: &str, counts: &BTreeMap<String, u32>) -> Option<Held> {
    let item = items().get(id)?;
    Some(Held { id: id.to_string(), name: item.name.clone(), group: item.group.clone(), stack: item.stack, value: item.value, count: counts.get(id).copied().unwrap_or(0) })
}

/// The weapon the account is wearing, if any: `player_equip` holds it, not `player_bag`.
fn worn(db: &Connection, account: i64) -> rusqlite::Result<Option<String>> {
    db.query_row("SELECT item FROM player_equip WHERE account = ?1 AND slot = ?2", params![account, slot_name(Slot::Weapon)], |r| r.get(0)).optional()
}

/// The bag of `account`, as the tables have it. A stored arrangement that does not parse is read as
/// an empty one.
fn read(db: &Connection, account: i64) -> rusqlite::Result<Bag> {
    // one snapshot: a world moving a weapon on or off must not show it twice, or not at all
    let db = db.unchecked_transaction()?;
    let mut counts = counts(&db, account)?;
    let coins = counts.remove(COIN_ITEM).unwrap_or(0);
    let stored: Option<String> = db.query_row("SELECT layout FROM player_bag_layout WHERE account = ?1", params![account], |r| r.get(0)).optional()?;
    let layout = stored.and_then(|s| serde_json::from_str::<Layout>(&s).ok()).unwrap_or_default();
    let settled = settle(&layout, &counts);
    let placed: BTreeSet<&str> = settled.slots.iter().chain(&settled.belt).flatten().chain(settled.hand.as_ref()).map(String::as_str).collect();
    let mut loose: Vec<Held> = counts.keys().filter(|id| !placed.contains(id.as_str())).filter_map(|id| held(id, &counts)).collect();
    // still the player's, so it is shown; named for what it is, since it has no place to be moved to
    if let Some(item) = worn(&db, account)?.and_then(|id| items().get(&id)) {
        loose.push(Held { id: item.id.clone(), name: format!("{} (worn in the game)", item.name), group: item.group.clone(), stack: item.stack, value: item.value, count: 1 });
    }
    Ok(Bag {
        coins,
        slots: settled.slots.iter().map(|s| s.as_deref().and_then(|id| held(id, &counts))).collect(),
        hand: settled.hand.as_deref().and_then(|id| held(id, &counts)),
        belt: settled.belt.iter().map(|s| s.as_deref().and_then(|id| held(id, &counts))).collect(),
        loose,
    })
}

/// Why an arrangement was not stored. `Refused` is the player's mistake and its sentence goes to the
/// page as it is; `Internal` is the database or the encoder failing, and is not the player's to read.
#[derive(Debug, PartialEq, Eq)]
pub enum BagError {
    Refused(String),
    Internal(String),
}

/// Stores the arrangement the page asks for, after checking it, and returns the bag as it now reads.
/// Refused (with a short sentence for the page): a wrong number of slots or belt places, an id over
/// [`MAX_ID`] bytes, an id the account does not hold (coins included), an id in two places, or a
/// thing that is not a tool in the hand. A database or encoding error is [`BagError::Internal`].
fn arrange(db: &Connection, account: i64, want: &Layout) -> Result<Bag, BagError> {
    let refused = |s: String| BagError::Refused(s);
    let internal = |e: rusqlite::Error| BagError::Internal(e.to_string());
    if want.slots.len() != SLOTS {
        return Err(refused(format!("a bag has {SLOTS} slots")));
    }
    if want.belt.len() != BELT {
        return Err(refused(format!("the belt has {BELT} slots")));
    }
    let mut seen = BTreeSet::new();
    for id in want.slots.iter().chain(&want.belt).flatten().chain(want.hand.as_ref()) {
        if id.len() > MAX_ID {
            return Err(refused(format!("an item id is at most {MAX_ID} bytes")));
        }
        if !seen.insert(id.as_str()) {
            return Err(refused(format!("{id} is in the bag more than once")));
        }
    }
    if let Some(id) = &want.hand
        && items().get(id).is_none_or(|i| i.group != "tool")
    {
        return Err(refused(format!("{id} is not a tool, so it does not go in the hand")));
    }
    let held = counts(db, account).map_err(internal)?;
    for id in seen {
        if !placeable(id, &held) {
            return Err(refused(format!("{id} is not in this bag")));
        }
    }
    let json = serde_json::to_string(&settle(want, &held)).map_err(|e| BagError::Internal(e.to_string()))?;
    db.execute("INSERT OR REPLACE INTO player_bag_layout(account, layout) VALUES (?1, ?2)", params![account, json]).map_err(internal)?;
    read(db, account).map_err(internal)
}

/// The bag database with `account` in it, as a world's first touch would leave it: old rows and
/// their arrangement copied from `imports`, else the starter coins.
fn touched(bags: &Path, imports: &[PathBuf], account: i64) -> Result<Store<'static>, BagError> {
    let failed = || BagError::Internal(format!("the bag database {} would not open the account", bags.display()));
    let store = Store::file(bags, imports, "the bag route").ok_or_else(failed)?;
    store.load(u64::try_from(account).map_err(|_| failed())?).ok_or_else(failed)?;
    Ok(store)
}

/// The bag of `account` in the host's bag database, for the Character page.
pub fn read_at(bags: &Path, imports: &[PathBuf], account: i64) -> Result<Bag, BagError> {
    let store = touched(bags, imports, account)?;
    read(store.conn(), account).map_err(|e| BagError::Internal(e.to_string()))
}

/// Stores the page's arrangement of `account`'s bag, after checking it ([`BagError::Refused`] says
/// why not), and returns the bag as it now reads.
pub fn arrange_at(bags: &Path, imports: &[PathBuf], account: i64, want: &Layout) -> Result<Bag, BagError> {
    let store = touched(bags, imports, account)?;
    arrange(store.conn(), account, want)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let db = Connection::open_in_memory().expect("memory");
        db.execute_batch(crate::inventory::SCHEMA).expect("tables");
        db
    }

    fn give(db: &Connection, account: i64, item: &str, n: i64) {
        db.execute("INSERT INTO player_bag(account, item, count) VALUES (?1, ?2, ?3)", params![account, item, n]).expect("a row");
    }

    fn empty() -> Layout {
        Layout { slots: vec![None; SLOTS], hand: None, belt: vec![None; BELT] }
    }

    fn map(pairs: &[(&str, u32)]) -> BTreeMap<String, u32> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn settle_fills_free_slots_and_drops_unheld() {
        let counts = map(&[("carrot", 3), ("wheat", 1)]);
        let mut want = empty();
        want.slots[5] = Some("wheat".into());
        want.slots[0] = Some("nope".into());
        want.belt[2] = Some("potato".into());
        let got = settle(&want, &counts);
        assert_eq!(got.slots.len(), SLOTS);
        assert_eq!(got.belt.len(), BELT);
        assert_eq!(got.slots[5].as_deref(), Some("wheat"));
        // slot 0 lost "nope"; carrot, held but not placed, takes the first free slot
        assert_eq!(got.slots[0].as_deref(), Some("carrot"));
        assert_eq!(got.belt[2], None);
        assert_eq!(got.slots.iter().flatten().count(), 2);
    }

    #[test]
    fn a_hand_takes_only_a_tool() {
        let counts = map(&[("carrot", 1), ("hoe", 1)]);
        let carrot_in_hand = Layout { hand: Some("carrot".into()), ..empty() };
        assert_eq!(settle(&carrot_in_hand, &counts).hand, None);
        let hoe_in_hand = Layout { hand: Some("hoe".into()), ..empty() };
        assert_eq!(settle(&hoe_in_hand, &counts).hand.as_deref(), Some("hoe"));
        let db = db();
        give(&db, 1, "carrot", 1);
        let err = arrange(&db, 1, &carrot_in_hand).err().expect("refused");
        assert!(matches!(&err, BagError::Refused(s) if s.contains("hand")), "{err:?}");
    }

    #[test]
    fn the_players_mistakes_are_refused_and_a_database_error_is_internal() {
        let db = db();
        give(&db, 1, "carrot", 1);
        let mut dup = empty();
        dup.slots[0] = Some("carrot".into());
        dup.slots[1] = Some("carrot".into());
        assert!(matches!(arrange(&db, 1, &dup), Err(BagError::Refused(_))));
        let mut short = empty();
        short.belt.pop();
        assert!(matches!(arrange(&db, 1, &short), Err(BagError::Refused(_))));
        let mut long = empty();
        long.slots[0] = Some("x".repeat(MAX_ID + 1));
        assert!(matches!(arrange(&db, 1, &long), Err(BagError::Refused(_))));
        // a database that refuses the write: the page gets no sentence of the database's
        db.execute_batch("CREATE TRIGGER no_layout BEFORE INSERT ON player_bag_layout BEGIN SELECT RAISE(ABORT, 'full'); END;").expect("trigger");
        let mut ok = empty();
        ok.slots[0] = Some("carrot".into());
        assert!(matches!(arrange(&db, 1, &ok), Err(BagError::Internal(_))));
    }

    #[test]
    fn arrange_refuses_a_duplicate_an_unheld_id_and_a_wrong_size() {
        let db = db();
        give(&db, 1, "carrot", 2);
        let mut dup = empty();
        dup.slots[0] = Some("carrot".into());
        dup.slots[1] = Some("carrot".into());
        assert!(arrange(&db, 1, &dup).is_err());
        let mut unheld = empty();
        unheld.slots[0] = Some("wheat".into());
        assert!(arrange(&db, 1, &unheld).is_err());
        let mut coin = empty();
        coin.slots[0] = Some(COIN_ITEM.into());
        assert!(arrange(&db, 1, &coin).is_err());
        let mut short = empty();
        short.slots.pop();
        assert!(arrange(&db, 1, &short).is_err());
    }

    #[test]
    fn arrange_then_read_round_trips() {
        let db = db();
        give(&db, 1, "carrot", 5);
        give(&db, 1, "hoe", 1);
        give(&db, 1, COIN_ITEM, 40);
        let mut want = empty();
        want.slots[3] = Some("carrot".into());
        want.hand = Some("hoe".into());
        let bag = arrange(&db, 1, &want).expect("arranged");
        assert_eq!(bag.coins, 40);
        assert_eq!(bag.slots[3].as_ref().map(|h| h.id.as_str()), Some("carrot"));
        assert_eq!(bag.slots[3].as_ref().map(|h| h.count), Some(5));
        assert_eq!(bag.hand.as_ref().map(|h| h.id.as_str()), Some("hoe"));
        let again = read(&db, 1).expect("read");
        assert_eq!(again.slots[3].as_ref().map(|h| h.id.as_str()), Some("carrot"));
        assert_eq!(again.hand.as_ref().map(|h| h.id.as_str()), Some("hoe"));
        let other = read(&db, 2).expect("read");
        assert_eq!(other.coins, 0);
        assert!(other.slots.iter().all(Option::is_none));
    }

    #[test]
    fn coins_are_reported_and_not_placed() {
        let db = db();
        give(&db, 1, COIN_ITEM, 100);
        let bag = read(&db, 1).expect("read");
        assert_eq!(bag.coins, 100);
        assert!(bag.slots.iter().all(Option::is_none));
        assert!(bag.hand.is_none());
    }

    #[test]
    fn a_stored_layout_that_does_not_parse_reads_as_empty() {
        let db = db();
        give(&db, 1, "carrot", 1);
        db.execute("INSERT INTO player_bag_layout(account, layout) VALUES (1, 'not json')", []).expect("a row");
        let bag = read(&db, 1).expect("read");
        assert_eq!(bag.slots[0].as_ref().map(|h| h.id.as_str()), Some("carrot"));
    }

    /// A folder of its own for a test that needs real files; gone when the test ends.
    struct Dir(PathBuf);

    impl Dir {
        fn new(what: &str) -> Dir {
            let dir = std::env::temp_dir().join(format!("vox-bag-{}-{what}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("a folder");
            Dir(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A world of a host, with the host's bag file and import list.
    fn world(bags: &Path, imports: &[PathBuf]) -> crate::Config {
        let mut c = crate::Config::new(":memory:", Vec::new());
        c.bag_db = Some(bags.to_path_buf());
        c.bag_import = imports.to_vec();
        c
    }

    fn in_world<R>(c: &crate::Config, f: impl FnOnce(&Store) -> R) -> R {
        let mem = Connection::open_in_memory().expect("memory");
        f(&Store::open(c, &mem).expect("the store opens"))
    }

    /// Where the id sits, or how many of it are loose.
    fn count_of(bag: &Bag, id: &str) -> u32 {
        bag.slots.iter().chain(&bag.belt).flatten().chain(&bag.hand).chain(&bag.loose).filter(|h| h.id == id).map(|h| h.count).sum()
    }

    #[test]
    fn loot_added_in_a_world_shows_on_the_route_and_the_arrangement_survives() {
        let dir = Dir::new("loot");
        let bags = dir.0.join("bags.db");
        let c = world(&bags, &[]);
        assert_eq!(in_world(&c, |s| s.add_item(1, "carrot", 3)), Some(3));
        let bag = read_at(&bags, &[], 1).expect("read");
        assert_eq!((bag.coins, count_of(&bag, "carrot")), (crate::inventory::STARTER_COINS, 3));
        let mut want = empty();
        want.belt[2] = Some("carrot".into());
        arrange_at(&bags, &[], 1, &want).expect("arranged");
        assert_eq!(in_world(&c, |s| s.add_item(1, "carrot", 2)), Some(2));
        let again = read_at(&bags, &[], 1).expect("read");
        assert_eq!(again.belt[2].as_ref().map(|h| (h.id.as_str(), h.count)), Some(("carrot", 5)));
    }

    #[test]
    fn an_old_planet_bag_and_its_arrangement_appear_on_the_route() {
        let dir = Dir::new("old");
        let (bags, planet) = (dir.0.join("bags.db"), dir.0.join("atlas-home.db"));
        {
            // as main's shop and page left the planet's database: no bags.db, no import marker
            let db = Connection::open(&planet).expect("the planet's file");
            db.execute_batch("CREATE TABLE player_bag(account INTEGER NOT NULL, item TEXT NOT NULL, count INTEGER NOT NULL, PRIMARY KEY(account, item));
                              CREATE TABLE player_bag_layout(account INTEGER PRIMARY KEY, layout TEXT NOT NULL);")
                .expect("tables");
            give(&db, 1, "carrot", 4);
            give(&db, 1, COIN_ITEM, 70);
            let mut want = empty();
            want.slots[7] = Some("carrot".into());
            db.execute("INSERT INTO player_bag_layout(account, layout) VALUES (1, ?1)", params![serde_json::to_string(&want).expect("json")]).expect("a layout");
        }
        let imports = [planet.clone()];
        let bag = read_at(&bags, &imports, 1).expect("read");
        assert_eq!(bag.coins, 70, "no starter coins on top of an old purse");
        assert_eq!(bag.slots[7].as_ref().map(|h| (h.id.as_str(), h.count)), Some(("carrot", 4)));
        // a world sees the same bag, and the old file is not read again
        assert_eq!(in_world(&world(&bags, &imports), |s| s.load(1).map(|i| (i.coins, i.count("carrot")))), Some((70, 4)));
        assert_eq!(read_at(&bags, &imports, 2).expect("read").coins, crate::inventory::STARTER_COINS);
    }

    #[test]
    fn a_worn_weapon_is_listed_apart_and_cannot_be_placed() {
        let dir = Dir::new("worn");
        let bags = dir.0.join("bags.db");
        let c = world(&bags, &[]);
        in_world(&c, |s| {
            assert_eq!(s.add_item(1, "iron_sword", 1), Some(1));
            assert!(s.equip_item(1, "iron_sword"));
        });
        let bag = read_at(&bags, &[], 1).expect("read");
        assert_eq!(bag.loose.iter().map(|h| (h.id.as_str(), h.count)).collect::<Vec<_>>(), [("iron_sword", 1)]);
        assert!(bag.loose[0].name.ends_with("(worn in the game)"), "{}", bag.loose[0].name);
        assert!(bag.slots.iter().chain(&bag.belt).all(Option::is_none) && bag.hand.is_none());
        let mut want = empty();
        want.slots[0] = Some("iron_sword".into());
        assert!(matches!(arrange_at(&bags, &[], 1, &want), Err(BagError::Refused(_))));
    }

    #[test]
    fn two_worlds_and_the_route_on_one_file_lose_no_writes() {
        let dir = Dir::new("race");
        let bags = dir.0.join("bags.db");
        let c = world(&bags, &[]);
        std::thread::scope(|sc| {
            let loot = |item: &'static str| {
                let c = &c;
                move || {
                    for _ in 0..25 {
                        assert_eq!(in_world(c, |s| s.add_item(1, item, 1)), Some(1), "{item}");
                    }
                }
            };
            sc.spawn(loot("carrot"));
            sc.spawn(loot("wheat"));
            sc.spawn(|| {
                for i in 0..25 {
                    let mut want = empty();
                    want.slots[i % SLOTS] = None;
                    arrange_at(&bags, &[], 1, &want).expect("arranged");
                }
            });
        });
        let bag = read_at(&bags, &[], 1).expect("read");
        assert_eq!((count_of(&bag, "carrot"), count_of(&bag, "wheat"), bag.coins), (25, 25, crate::inventory::STARTER_COINS));
    }
}
