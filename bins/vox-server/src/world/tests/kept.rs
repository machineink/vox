//! The builds kept for accounts that left: merged when a second connection of the account
//! leaves, capped per player, and forgotten once no build of theirs is left to undo. Only the
//! lists are checked here, without a socket.

use crate::world::*;

fn open(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-kept-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into()]);
    c.name = "unit".into();
    WorldState::open(c).unwrap()
}

/// A finished build that changed one cell at each `x` of `xs` (on the floor, at z 0).
fn build(n: u32, xs: std::ops::Range<i32>) -> KeptBuild {
    KeptBuild { build: n, changed: xs.map(|x| ([x, 0, 0], 0u16, 1u16)).collect(), fill: false, hand: false }
}

/// The build numbers kept for an account, oldest first.
fn ids(w: &WorldState, account: u64) -> Vec<u32> {
    w.kept_away.get(&account).map(|l| l.iter().map(|k| k.build).collect()).unwrap_or_default()
}

#[test]
fn kept_away_a_second_connection_of_an_account_adds_to_its_builds() {
    let mut w = open("merge");
    w.keep_away(5, VecDeque::from([build(1, 0..2)]));
    w.keep_away(5, VecDeque::from([build(2, 10..12)]));
    assert_eq!(ids(&w, 5), vec![1, 2], "the first connection's build is not replaced");
    assert_eq!(w.kept_away_order.iter().filter(|&&a| a == 5).count(), 1, "the account is listed once");
}

#[test]
fn kept_away_a_merge_keeps_the_per_player_cap() {
    let mut w = open("cap");
    w.keep_away(5, (1..=5).map(|n| build(n, 0..1)).collect());
    w.keep_away(5, (6..=10).map(|n| build(n, 0..1)).collect());
    // at most KEPT_BUILDS of them, the oldest dropped first
    assert_eq!(ids(&w, 5), (3..=10).collect::<Vec<_>>());
    assert_eq!(ids(&w, 5).len(), KEPT_BUILDS);
}

#[test]
fn kept_away_an_empty_list_keeps_what_is_kept() {
    let mut w = open("empty-merge");
    w.keep_away(5, VecDeque::from([build(1, 0..2)]));
    w.keep_away(5, VecDeque::new());
    assert_eq!(ids(&w, 5), vec![1]);
}

#[test]
fn kept_away_an_account_with_no_build_left_to_undo_is_forgotten() {
    let mut w = open("emptied");
    w.keep_away(5, VecDeque::from([build(1, 0..2)]));
    w.keep_away(6, VecDeque::from([build(2, 10..12)]));
    // another build relies on account 5's two cells: its only build has nothing left to undo
    w.rely_on(&HashSet::from([[0, 0, 0], [1, 0, 0]]));
    assert!(!w.kept_away.contains_key(&5), "the emptied list is removed");
    assert_eq!(w.kept_away_order.iter().copied().collect::<Vec<_>>(), vec![6], "and leaves the order");
    assert_eq!(ids(&w, 6), vec![2], "the other account keeps its build");
}
