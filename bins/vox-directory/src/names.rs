//! Names with tags, and how often a name may change (ADR 0011 items 3 and 4, B4).
//!
//! - **Tags.** Every account has a tag shown as `Sam#0420`. `(lower(name), tag)` is unique. Tags
//!   start at four digits and widen by a digit for a name whose tags of the current width are
//!   mostly taken ([`WIDEN_AT`]). A rename keeps the tag if it is free under the new name, and
//!   draws a new one if not. Nothing uses names for identity: that is the URN's job (ADR 0010).
//!   Names are still unique today (the unique index on `accounts.name` goes when password sign-in
//!   does, B3); until then the tag rides along, so everything that will need it has it.
//! - **How often.** [`wait`], [`effective`], [`allowed_at`] and [`after_change`] are the rules of
//!   the rename ladder as pure functions: the first change is free, and each change raises the
//!   level, which sets the wait before the next (7, 14, 30, then 90 days). Quiet time beyond a wait
//!   brings the level down a step at a time, each step taking as long as the wait of the level it
//!   leaves: 90 days of quiet beyond the wait takes you from the 90-day level to the 30-day one.
//!   *The ADR's sentence about the drop can be read two ways;* this is the reading under which the
//!   ladder can be climbed at all (a drop counted inside the wait would undo every raise). The owner
//!   confirms it before these rules replace the single 30-day wait that `routes::rename` applies
//!   now. Changing only capitals is always free and does not move the level.

#[allow(unused_imports)]
use super::*;

/// The wait, in days, at each level: 0 is "never renamed" (free), 4 is the longest.
const WAITS_DAYS: [u64; 5] = [0, 7, 14, 30, 90];
/// The top level.
pub const TOP: u8 = 4;
const DAY: u64 = 86_400;
/// How many of a width's tags may be taken before the next draw is a digit wider.
const WIDEN_AT: u64 = 5;
/// Tags are at most this many digits.
const WIDTH_MOST: u32 = 8;
/// Draws tried at one width before widening anyway.
const DRAWS: u32 = 24;

/// The wait, in seconds, after a change that left the account at `level`.
pub fn wait(level: u8) -> u64 {
    WAITS_DAYS[usize::from(level.min(TOP))] * DAY
}

/// The level once `since` seconds have passed since the last change: the wait is served first
/// (the level holds), then each quiet stretch as long as the wait of the level being left takes it
/// down one step.
pub fn effective(level: u8, since: u64) -> u8 {
    let mut l = level.min(TOP);
    if l == 0 || since < wait(l) {
        return l;
    }
    let mut quiet = since - wait(l);
    while l > 0 && quiet >= wait(l) {
        quiet -= wait(l);
        l -= 1;
    }
    l
}

/// When a change is next allowed: the last change plus the wait of the level it left. None when
/// the account has never changed its name.
pub fn allowed_at(level: u8, last_change: Option<u64>) -> Option<u64> {
    last_change.map(|t| t + wait(level))
}

/// The level a change made `since` seconds after the last one leaves: one up from where the quiet
/// time had brought it, at most [`TOP`]. The first change (`None`) leaves level 1.
pub fn after_change(level: u8, since: Option<u64>) -> u8 {
    match since {
        None => 1,
        Some(s) => (effective(level, s) + 1).min(TOP),
    }
}

/// A tag as shown: zero-padded to its width.
pub fn show(tag: u64, width: u32) -> String {
    format!("{tag:0w$}", w = width as usize)
}

/// A name with its tag, `Sam#0420`.
pub fn tagged(name: &str, tag: &str) -> String {
    format!("{name}#{tag}")
}

/// Makes the column and index, and gives every account without a tag one.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    let err = |e: rusqlite::Error| e.to_string();
    let has: i64 = db.query_row("SELECT COUNT(*) FROM pragma_table_info('accounts') WHERE name = 'tag'", [], |r| r.get(0)).map_err(err)?;
    if has == 0 {
        db.execute_batch("ALTER TABLE accounts ADD COLUMN tag TEXT").map_err(err)?;
    }
    let untagged: Vec<i64> = {
        let mut q = db.prepare("SELECT id FROM accounts WHERE tag IS NULL").map_err(err)?;
        q.query_map([], |r| r.get(0)).map_err(err)?.collect::<Result<_, _>>().map_err(err)?
    };
    for id in untagged {
        assign(db, id as u64).ok_or("couldn't give an account its tag")?;
    }
    // after the backfill, so it holds from the first row
    db.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS accounts_name_tag ON accounts (name COLLATE NOCASE, tag)").map_err(err)?;
    Ok(())
}

fn random_below(n: u64) -> u64 {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("random");
    u64::from_le_bytes(b) % n
}

/// How many accounts go by this name (any case) with a tag of exactly `width` digits.
fn taken_at(db: &Connection, name: &str, width: u32, except: u64) -> u64 {
    db.query_row(
        "SELECT COUNT(*) FROM accounts WHERE name = ?1 COLLATE NOCASE AND length(tag) = ?2 AND id != ?3",
        params![name, width as i64, except as i64],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(i64::MAX) as u64
}

fn is_taken(db: &Connection, name: &str, tag: &str, except: u64) -> bool {
    db.query_row("SELECT 1 FROM accounts WHERE name = ?1 COLLATE NOCASE AND tag = ?2 AND id != ?3", params![name, tag, except as i64], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some()
}

/// Draws a tag free under `name` for `account`: four digits, a digit wider for each width whose
/// tags are mostly taken. None only if the database refuses.
fn draw(db: &Connection, name: &str, account: u64) -> Option<String> {
    let mut width = 4;
    while width <= WIDTH_MOST {
        let space = 10u64.pow(width);
        // mostly taken: don't draw at this width, the next one is wide open
        if taken_at(db, name, width, account).saturating_mul(10) >= space * WIDEN_AT {
            width += 1;
            continue;
        }
        for _ in 0..DRAWS {
            let tag = show(random_below(space), width);
            if !is_taken(db, name, &tag, account) {
                return Some(tag);
            }
        }
        width += 1;
    }
    None
}

/// Gives `account` a tag under its current name. Returns it.
pub(crate) fn assign(db: &Connection, account: u64) -> Option<String> {
    let name: String = db.query_row("SELECT name FROM accounts WHERE id = ?1", params![account as i64], |r| r.get(0)).ok()?;
    let tag = draw(db, &name, account)?;
    db.execute("UPDATE accounts SET tag = ?1 WHERE id = ?2", params![tag, account as i64]).ok()?;
    Some(tag)
}

/// The tag `account` has once it takes `name`: its own if that is free under `name`, else a new
/// draw. Chosen before the name changes, so the two are written together and a clash on
/// `(name, tag)` can't fail the rename.
pub(crate) fn tag_for(db: &Connection, account: u64, name: &str) -> Option<String> {
    let tag: Option<String> = db.query_row("SELECT tag FROM accounts WHERE id = ?1", params![account as i64], |r| r.get(0)).ok()?;
    match tag {
        Some(t) if !is_taken(db, name, &t, account) => Some(t),
        _ => draw(db, name, account),
    }
}

/// An account's tag.
pub(crate) fn tag_of(db: &Connection, account: u64) -> Option<String> {
    db.query_row("SELECT tag FROM accounts WHERE id = ?1", params![account as i64], |r| r.get(0)).optional().ok().flatten().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: u64 = DAY;

    #[test]
    fn the_waits_are_the_adrs() {
        assert_eq!([0, 1, 2, 3, 4].map(|l| wait(l) / D), [0, 7, 14, 30, 90]);
        assert_eq!(wait(200) / D, 90, "capped");
    }

    #[test]
    fn the_first_change_is_free_and_each_change_raises_the_level_by_one() {
        assert_eq!(allowed_at(0, None), None, "never renamed: free");
        assert_eq!(after_change(0, None), 1);
        // changing the moment each wait ends climbs the ladder, to the top and no further
        let mut level = after_change(0, None);
        let mut climbed = vec![level];
        for _ in 0..6 {
            level = after_change(level, Some(wait(level)));
            climbed.push(level);
        }
        assert_eq!(climbed, [1, 2, 3, 4, 4, 4, 4]);
        // a change is allowed when the wait of the level it left is over
        assert_eq!(allowed_at(3, Some(1000)), Some(1000 + 30 * D));
    }

    #[test]
    fn quiet_time_beyond_the_wait_brings_the_level_down_a_step_at_a_time() {
        // serving the wait holds the level
        assert_eq!(effective(4, 89 * D), 4);
        assert_eq!(effective(4, 90 * D), 4);
        // ninety quiet days beyond the 90-day wait: from the 90-day level back to the 30-day one
        assert_eq!(effective(4, 90 * D + 89 * D), 4);
        assert_eq!(effective(4, 90 * D + 90 * D), 3);
        // then each step takes the wait of the level it leaves: 30, 14, 7
        assert_eq!(effective(4, 180 * D + 29 * D), 3);
        assert_eq!(effective(4, 180 * D + 30 * D), 2);
        assert_eq!(effective(4, 210 * D + 14 * D), 1);
        assert_eq!(effective(4, 224 * D + 7 * D), 0);
        assert_eq!(effective(4, 10_000 * D), 0, "and no lower");
        // someone who changes right after a drop climbs again from there
        assert_eq!(after_change(4, Some(180 * D)), 4, "dropped to 3, raised to 4");
        assert_eq!(after_change(4, Some(210 * D)), 3, "dropped to 2, raised to 3");
        assert_eq!(after_change(1, Some(7 * D)), 2, "changed the moment the wait ended: up");
        assert_eq!(after_change(1, Some(14 * D)), 1, "a quiet stretch as long as the wait too: down to 0, raised to 1");
        assert_eq!(after_change(2, Some(14 * D)), 3);
    }

    #[test]
    fn effective_never_rises_or_goes_below_zero() {
        for level in 0..=TOP {
            let mut last = level;
            for days in (0..500).step_by(3) {
                let e = effective(level, days * D);
                assert!(e <= last && e <= level, "level {level} at {days} days: {e}");
                last = e;
            }
        }
    }

    #[test]
    fn tags_are_zero_padded() {
        assert_eq!(show(420, 4), "0420");
        assert_eq!(show(7, 5), "00007");
        assert_eq!(tagged("Sam", "0420"), "Sam#0420");
    }

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE accounts (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, pass TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL DEFAULT 0);").unwrap();
        db
    }

    #[test]
    fn every_account_gets_a_four_digit_tag_and_they_are_unique_per_name() {
        let db = db();
        for (i, n) in ["Sam", "Kim", "Lee"].iter().enumerate() {
            db.execute("INSERT INTO accounts (id, name) VALUES (?1, ?2)", params![i as i64 + 1, n]).unwrap();
        }
        migrate(&db).unwrap();
        for id in 1..=3 {
            let t = tag_of(&db, id).unwrap();
            assert_eq!(t.len(), 4);
            assert!(t.bytes().all(|b| b.is_ascii_digit()));
        }
        // idempotent: a second run changes nothing
        let before = tag_of(&db, 1);
        migrate(&db).unwrap();
        assert_eq!(tag_of(&db, 1), before);
    }

    #[test]
    fn a_rename_keeps_the_tag_when_free_and_draws_another_when_not() {
        // names aren't unique in the end (B3 drops the unique index), so the test table doesn't force it
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE accounts (id INTEGER PRIMARY KEY, name TEXT NOT NULL COLLATE NOCASE, tag TEXT);").unwrap();
        db.execute_batch("INSERT INTO accounts (id, name, tag) VALUES (1, 'Sam', '0420'), (2, 'Pat', '0420')").unwrap();
        // Sam becomes Robin: nobody is Robin, so the tag stays
        assert_eq!(tag_for(&db, 1, "Robin").unwrap(), "0420");
        db.execute("UPDATE accounts SET name = 'Robin', tag = '0420' WHERE id = 1", []).unwrap();
        // Pat becomes Robin too (any case): 0420 is taken under Robin, so another is drawn
        let pat = tag_for(&db, 2, "robin").unwrap();
        assert_ne!(pat, "0420");
        assert_eq!(pat.len(), 4);
        assert!(!is_taken(&db, "Robin", &pat, 2));
        // and Sam keeps his
        assert_eq!(tag_of(&db, 1).as_deref(), Some("0420"));
    }

    #[test]
    fn tags_widen_for_a_name_whose_tags_are_mostly_taken() {
        // a table with no unique name, to hold 5,000 accounts that all go by one name
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE accounts (id INTEGER PRIMARY KEY, name TEXT NOT NULL COLLATE NOCASE, tag TEXT);").unwrap();
        db.execute_batch("BEGIN").unwrap();
        for i in 0..4999 {
            db.execute("INSERT INTO accounts (id, name, tag) VALUES (?1, 'Crowd', ?2)", params![i + 1, format!("{i:04}")]).unwrap();
        }
        db.execute_batch("COMMIT").unwrap();
        // just under half of the four-digit tags: still four wide
        db.execute("INSERT INTO accounts (id, name) VALUES (9998, 'Crowd')", []).unwrap();
        assert_eq!(assign(&db, 9998).unwrap().len(), 4);
        // half taken: the next draw is five wide
        db.execute("INSERT INTO accounts (id, name) VALUES (9999, 'Crowd')", []).unwrap();
        db.execute("INSERT INTO accounts (id, name, tag) VALUES (10000, 'Crowd', '9999')", []).unwrap();
        let wide = assign(&db, 9999).unwrap();
        assert_eq!(wide.len(), 5, "{wide}");
        // a name with few tags stays at four
        db.execute("INSERT INTO accounts (id, name) VALUES (20000, 'Quiet')", []).unwrap();
        assert_eq!(assign(&db, 20000).unwrap().len(), 4);
    }
}
