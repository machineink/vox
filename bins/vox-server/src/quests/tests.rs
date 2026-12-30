//! Tests for the quest runtime, against a table that behaves like the directory's.

use super::*;
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::get,
};
use std::sync::{Arc, Mutex};

/// The directory's table, as a test double: the same compare-and-set as the real one.
#[derive(Default)]
struct Dir {
    rows: BTreeMap<(u64, String), (Value, u64)>,
    puts: usize,
}

impl Dir {
    fn read(&self, account: u64) -> Vec<Row> {
        self.rows.iter().filter(|((a, _), _)| *a == account).map(|((_, q), (s, v))| Row { quest: q.clone(), state: s.clone(), version: *v }).collect()
    }

    fn write(&mut self, account: u64, quest: &str, state: Value, expect: u64) -> Result<u64, Row> {
        self.puts += 1;
        let key = (account, quest.to_string());
        let have = self.rows.get(&key).map_or(0, |(_, v)| *v);
        if have != expect {
            let (state, version) = self.rows.get(&key).cloned().unwrap_or((json!({}), 0));
            return Err(Row { quest: quest.to_string(), state, version });
        }
        self.rows.insert(key, (state, have + 1));
        Ok(have + 1)
    }

    /// Answers every call waiting, and the ones those answers make, the way the directory would.
    fn serve(&mut self, rt: &mut QuestRuntime, rx: &mut mpsc::Receiver<QuestCall>) {
        while let Ok(call) = rx.try_recv() {
            let answer = match call {
                QuestCall::Load { account } => Answer::Loaded { account, rows: Some(self.read(account)) },
                QuestCall::Save { account, quest, state, expect } => match self.write(account, &quest, state, expect) {
                    Ok(version) => Answer::Saved { account, quest, version },
                    Err(row) => Answer::Conflict { account, quest, row },
                },
            };
            rt.answer(answer);
        }
    }
}

fn world() -> (QuestRuntime, mpsc::Receiver<QuestCall>) {
    let (tx, rx) = mpsc::channel(QUESTS_QUEUED);
    let mut rt = QuestRuntime::default();
    rt.attach(tx);
    (rt, rx)
}

fn reached(world: &str) -> QuestEvent {
    QuestEvent::Reached { world: world.into(), at: [0.0; 3] }
}

fn step_of(state: &Value) -> u64 {
    state["step"].as_u64().unwrap()
}

/// A quest just taken up, as the talk bead will store it.
fn fresh() -> Value {
    json!({ "step": 0, "count": 0, "held": {}, "done": false, "paid": false })
}

fn row(quest: &str, state: Value, version: u64) -> Row {
    Row { quest: quest.into(), state, version }
}

/// A runtime whose account 1 has joined and loaded `rows`; the load call is taken off the line.
fn loaded(rows: Vec<Row>) -> (QuestRuntime, mpsc::Receiver<QuestCall>) {
    let (mut rt, mut rx) = world();
    rt.join(Some(1), false);
    rx.try_recv().unwrap();
    rt.answer(Answer::Loaded { account: 1, rows: Some(rows) });
    (rt, rx)
}

#[test]
fn quest_data_loads_and_its_reward_items_exist() {
    let set = quest_set();
    assert!(set.get("crypt_heart").is_some());
    for q in &set.quests {
        for (item, _) in &q.rewards.items {
            assert!(crate::agents::trade::items().get(item).is_some(), "{}: reward item {item:?} is not in data/items.json", q.id);
        }
    }
}

#[test]
fn quest_event_before_the_load_is_applied_after_it() {
    let (mut rt, mut rx) = world();
    rt.join(Some(1), false);
    assert_eq!(rx.try_recv().unwrap(), QuestCall::Load { account: 1 });
    // both come before the directory has answered: nothing is saved yet
    rt.event(1, reached("generated-1"));
    rt.event(1, QuestEvent::Killed { def: "crypt_lord".into() });
    assert!(rx.try_recv().is_err());
    assert!(rt.book(1).is_none());
    rt.answer(Answer::Loaded { account: 1, rows: Some(vec![row("crypt_heart", fresh(), 1)]) });
    // one save, with both applied
    match rx.try_recv().unwrap() {
        QuestCall::Save { account: 1, quest, state, expect: 1 } => assert_eq!((quest.as_str(), step_of(&state)), ("crypt_heart", 2)),
        other => panic!("{other:?}"),
    }
    assert_eq!(rt.book(1).unwrap().quests["crypt_heart"].step, 2);
}

#[test]
fn quest_events_held_before_the_load_are_capped() {
    let (mut rt, _rx) = world();
    rt.join(Some(1), false);
    for _ in 0..MAX_HELD + 10 {
        rt.event(1, reached("generated"));
    }
    assert_eq!(rt.books[&1].queued.len(), MAX_HELD);
    assert!(rt.books[&1].warned, "the warning is logged, once");
}

#[test]
fn quest_a_step_change_is_saved_when_it_happens() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1)]);
    rt.event(1, reached("generated-1"));
    // saved now, with the player still here (no leave)
    assert!(matches!(rx.try_recv().unwrap(), QuestCall::Save { expect: 1, .. }));
    // a change while that save is out waits behind it: one in flight per account
    rt.event(1, QuestEvent::Killed { def: "crypt_lord".into() });
    assert!(rx.try_recv().is_err());
    rt.answer(Answer::Saved { account: 1, quest: "crypt_heart".into(), version: 2 });
    match rx.try_recv().unwrap() {
        QuestCall::Save { quest, state, expect: 2, .. } => assert_eq!((quest.as_str(), step_of(&state)), ("crypt_heart", 2)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn quest_a_conflict_reloads_and_applies_once() {
    let (mut rt, mut rx) = world();
    let mut dir = Dir::default();
    dir.write(1, "crypt_heart", fresh(), 0).unwrap();
    rt.join(Some(1), false);
    dir.serve(&mut rt, &mut rx);
    // another world writes the row (the same state, a newer version) after this one has read it
    let (state, _) = dir.rows[&(1, "crypt_heart".to_string())].clone();
    dir.write(1, "crypt_heart", state, 1).unwrap();
    let before = dir.puts;
    rt.event(1, reached("generated-1"));
    dir.serve(&mut rt, &mut rx);
    // one PUT lost, one made: the event was applied to the other world's row, once
    assert_eq!(dir.puts - before, 2);
    let (state, version) = dir.rows[&(1, "crypt_heart".to_string())].clone();
    assert_eq!((step_of(&state), version), (1, 3));
    assert_eq!(rt.book(1).unwrap().quests["crypt_heart"].step, 1);
}

#[test]
fn quest_a_save_that_went_through_is_not_applied_again() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1)]);
    let mut dir = Dir::default();
    dir.write(1, "crypt_heart", fresh(), 0).unwrap();
    rt.event(1, reached("generated-1"));
    let QuestCall::Save { account, quest, state, expect } = rx.try_recv().unwrap() else { panic!("a save") };
    // the directory stores it, the answer is lost, and the retry finds its own row at version 2
    let version = dir.write(account, &quest, state, expect).unwrap();
    let (stored, _) = dir.rows[&(1, "crypt_heart".to_string())].clone();
    rt.answer(Answer::Conflict { account, quest: quest.clone(), row: row(&quest, stored, version) });
    // it counts as saved: nothing more to send, no conflict kept, the version is the directory's
    assert!(rx.try_recv().is_err());
    let c = &rt.books[&1];
    assert!(c.flight.is_none() && c.dirty.is_empty() && c.conflicts.is_empty());
    assert_eq!(c.versions["crypt_heart"], 2);
    assert_eq!(c.book.quests["crypt_heart"].step, 1);
    assert_eq!(dir.puts, 2);
}

#[test]
fn quest_a_second_conflict_keeps_the_other_worlds_row() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1)]);
    rt.event(1, reached("generated-1"));
    let QuestCall::Save { .. } = rx.try_recv().unwrap() else { panic!("a save") };
    let theirs = row("crypt_heart", fresh(), 4);
    rt.answer(Answer::Conflict { account: 1, quest: "crypt_heart".into(), row: theirs.clone() });
    // the event is applied to their row and saved against its version
    let QuestCall::Save { expect: 4, .. } = rx.try_recv().unwrap() else { panic!("a save against 4") };
    rt.answer(Answer::Conflict { account: 1, quest: "crypt_heart".into(), row: Row { version: 5, ..theirs } });
    // no third try: their row stands
    assert!(rx.try_recv().is_err());
    assert_eq!(rt.book(1).unwrap().quests["crypt_heart"].step, 0);
}

#[test]
fn quest_a_conflict_that_leaves_nothing_to_save_clears_its_count() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1)]);
    rt.event(1, reached("generated-1"));
    rx.try_recv().unwrap();
    // the other world got further: the event does nothing to its row
    let ahead = json!({ "step": 1, "count": 0, "held": {}, "done": false, "paid": false });
    rt.answer(Answer::Conflict { account: 1, quest: "crypt_heart".into(), row: row("crypt_heart", ahead, 2) });
    assert!(rx.try_recv().is_err());
    assert!(rt.books[&1].conflicts.is_empty(), "a later conflict is a first one");
    assert_eq!(rt.book(1).unwrap().quests["crypt_heart"].step, 1);
}

#[test]
fn quest_a_book_saved_by_one_world_is_loaded_by_another() {
    let mut dir = Dir::default();
    dir.write(7, "crypt_heart", fresh(), 0).unwrap();
    // the planet's world
    let (mut planet, mut planet_rx) = world();
    planet.join(Some(7), false);
    dir.serve(&mut planet, &mut planet_rx);
    planet.event(7, reached("generated-1"));
    dir.serve(&mut planet, &mut planet_rx);
    // the player crosses: the instance's own runtime joins before the planet has even heard of the leave
    let (mut instance, mut instance_rx) = world();
    instance.join(Some(7), false);
    dir.serve(&mut instance, &mut instance_rx);
    assert_eq!(instance.book(7).unwrap().quests["crypt_heart"].step, 1);
    // the instance's progress is there for the planet when they come back
    instance.event(7, QuestEvent::Killed { def: "crypt_lord".into() });
    dir.serve(&mut instance, &mut instance_rx);
    instance.leave(Some(7), false);
    assert!(instance.books.is_empty());
    planet.leave(Some(7), false);
    let (mut back, mut back_rx) = world();
    back.join(Some(7), false);
    dir.serve(&mut back, &mut back_rx);
    assert_eq!(back.book(7).unwrap().quests["crypt_heart"].step, 2);
}

#[test]
fn quest_leave_keeps_an_unsaved_row_until_it_is_saved() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1)]);
    rt.event(1, reached("generated-1"));
    rx.try_recv().unwrap();
    rt.answer(Answer::Failed { account: 1, quest: "crypt_heart".into() });
    rt.leave(Some(1), false);
    assert!(rt.books.contains_key(&1), "the player has gone but their change is not saved");
    // the retry wait is over
    rt.books.get_mut(&1).unwrap().retry_at = None;
    rt.pump_all();
    let QuestCall::Save { expect: 1, .. } = rx.try_recv().unwrap() else { panic!("a save") };
    rt.answer(Answer::Saved { account: 1, quest: "crypt_heart".into(), version: 2 });
    assert!(rt.books.is_empty());
}

#[test]
fn quest_a_rejoin_reads_the_rows_again_and_keeps_what_is_unsaved() {
    let flagged = json!({ "flags": ["crypt_cleared"] });
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1)]);
    rt.event(1, reached("generated-1"));
    rx.try_recv().unwrap();
    rt.answer(Answer::Failed { account: 1, quest: "crypt_heart".into() });
    rt.leave(Some(1), false);
    // they come back from a world that changed rows meanwhile: the rows are read again
    rt.join(Some(1), false);
    assert_eq!(rx.try_recv().unwrap(), QuestCall::Load { account: 1 });
    let theirs = json!({ "step": 3, "count": 0, "held": {}, "done": false, "paid": false });
    rt.answer(Answer::Loaded { account: 1, rows: Some(vec![row("crypt_heart", theirs, 9), row(BOOK, flagged, 2)]) });
    let c = &rt.books[&1];
    assert!(!c.leaving && !c.merging);
    // the row with a change not yet sent is this world's; the one it had no change to is read in
    assert_eq!(c.book.quests["crypt_heart"].step, 1);
    assert_eq!(c.versions["crypt_heart"], 1);
    assert!(c.book.flags.contains("crypt_cleared"));
}

#[test]
fn quest_a_rejoin_does_not_take_a_row_older_than_the_one_held() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1), row(BOOK, json!({ "flags": ["crypt_cleared"] }), 3)]);
    rt.event(1, reached("generated-1"));
    rx.try_recv().unwrap();
    // they leave and come back while the save is still out: the read goes out beside it
    rt.leave(Some(1), false);
    rt.join(Some(1), false);
    assert_eq!(rx.try_recv().unwrap(), QuestCall::Load { account: 1 });
    // the save is confirmed, then the read that was served before it arrives
    rt.answer(Answer::Saved { account: 1, quest: "crypt_heart".into(), version: 2 });
    rt.answer(Answer::Loaded { account: 1, rows: Some(vec![row("crypt_heart", fresh(), 1), row(BOOK, json!({ "flags": [] }), 2)]) });
    let c = &rt.books[&1];
    assert!(c.loaded && !c.merging);
    assert_eq!(c.book.quests["crypt_heart"].step, 1, "the older row is not taken");
    assert_eq!(c.versions["crypt_heart"], 2);
    assert_eq!(c.versions[BOOK], 3);
    assert!(c.book.flags.contains("crypt_cleared"));
}

#[test]
fn quest_a_refused_book_row_takes_the_paid_mark_back_out_of_the_quest_row() {
    let done = json!({ "step": 3, "count": 0, "held": {}, "done": true, "paid": false });
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", done, 1)]);
    assert!(rt.claim(1, "crypt_heart"));
    // `_book` sorts first, so it goes out first
    let QuestCall::Save { quest, .. } = rx.try_recv().unwrap() else { panic!("a save") };
    assert_eq!(quest, BOOK);
    rt.answer(Answer::Rejected { account: 1, quest: BOOK.into() });
    // no reward is paid, and the quest row goes out unpaid
    assert!(rt.take_ready(1).is_empty());
    let QuestCall::Save { quest, state, expect: 1, .. } = rx.try_recv().unwrap() else { panic!("the quest row") };
    assert_eq!((quest.as_str(), &state["paid"]), ("crypt_heart", &json!(false)));
    assert!(!rt.book(1).unwrap().quests["crypt_heart"].paid);
    // saved as it is, it is finished and unpaid, and not claimed again until the next load
    rt.answer(Answer::Saved { account: 1, quest: "crypt_heart".into(), version: 2 });
    let c = &rt.books[&1];
    assert!(c.book.quests["crypt_heart"].done && !c.book.quests["crypt_heart"].paid && c.pending.is_empty());
    assert!(rt.unpaid(1).is_empty());
    assert!(rt.take_ready(1).is_empty());
}

#[test]
fn quest_a_directory_that_always_refuses_the_book_row_is_not_asked_over_and_over() {
    let done = json!({ "step": 3, "count": 0, "held": {}, "done": true, "paid": false });
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", done, 1)]);
    assert!(rt.claim(1, "crypt_heart"));
    let QuestCall::Save { quest, .. } = rx.try_recv().unwrap() else { panic!("a save") };
    assert_eq!(quest, BOOK);
    rt.answer(Answer::Rejected { account: 1, quest: BOOK.into() });
    // the quest row goes out unpaid, and is saved
    let QuestCall::Save { quest, .. } = rx.try_recv().unwrap() else { panic!("the quest row") };
    assert_eq!(quest, "crypt_heart");
    rt.answer(Answer::Saved { account: 1, quest: "crypt_heart".into(), version: 2 });
    // it is finished and unpaid, but not offered for a claim again: nothing more goes out
    assert!(rt.unpaid(1).is_empty());
    assert!(rx.try_recv().is_err());
    // a fresh read gives it another chance
    rt.books.get_mut(&1).unwrap().merging = true;
    rt.answer(Answer::Loaded { account: 1, rows: Some(vec![row("crypt_heart", json!({ "step": 3, "count": 0, "held": {}, "done": true, "paid": false }), 2)]) });
    assert_eq!(rt.unpaid(1), vec!["crypt_heart".to_string()]);
}

#[test]
fn quest_a_failure_for_another_row_keeps_the_save_in_flight() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1)]);
    rt.event(1, reached("generated-1"));
    rx.try_recv().unwrap();
    rt.answer(Answer::Failed { account: 1, quest: "other".into() });
    let flight = rt.books[&1].flight.as_ref().expect("the save is still out");
    assert_eq!((flight.quest.as_str(), flight.events.len()), ("crypt_heart", 1));
}

#[test]
fn quest_a_conflict_for_another_row_keeps_the_save_in_flight() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1)]);
    rt.event(1, reached("generated-1"));
    rx.try_recv().unwrap();
    rt.answer(Answer::Conflict { account: 1, quest: "other".into(), row: row("other", fresh(), 4) });
    let flight = rt.books[&1].flight.as_ref().expect("the save is still out");
    assert_eq!(flight.quest, "crypt_heart");
    assert_eq!(flight.events.len(), 1);
}

#[test]
fn quest_without_a_directory_is_inert() {
    let mut rt = QuestRuntime::default();
    rt.join(Some(1), false);
    rt.event(1, reached("generated"));
    rt.pump_all();
    assert!(rt.books.is_empty());
    assert!(rt.book(1).is_none());
}

#[test]
fn quest_a_guest_and_a_witness_get_no_book() {
    let (mut rt, mut rx) = world();
    rt.join(None, false);
    rt.join(Some(2), true);
    assert!(rx.try_recv().is_err());
    assert!(rt.books.is_empty());
    rt.event(2, reached("generated"));
    rt.leave(Some(2), true);
    assert!(rx.try_recv().is_err());
}

/// A quest with a kill count, which the shipped file has none of: applying an event twice shows.
fn counting() -> &'static QuestSet {
    let doc = r#"{"version":1,"quests":[{"quest":"rat_hunt","title":"Rats","giver":"g","items":{},"steps":[
        {"id":"a","text":"Kill three rats.","goal":{"kill":{"def":"rat","n":3}}},
        {"id":"b","text":"Tell g.","goal":{"talk":{"to":"g"}}}]}]}"#;
    Box::leak(Box::new(QuestSet::from_json(doc).expect("the counting set parses")))
}

fn rat() -> QuestEvent {
    QuestEvent::Killed { def: "rat".into() }
}

fn count_of(state: &Value) -> u64 {
    state["count"].as_u64().unwrap()
}

/// A runtime on the counting set with account 1's `rat_hunt` row at version 1, count 0.
fn hunting() -> (QuestRuntime, mpsc::Receiver<QuestCall>) {
    let (mut rt, mut rx) = world();
    rt.set = counting();
    rt.join(Some(1), false);
    rx.try_recv().unwrap();
    rt.answer(Answer::Loaded { account: 1, rows: Some(vec![row("rat_hunt", fresh(), 1)]) });
    (rt, rx)
}

#[test]
fn quest_a_stored_save_whose_answer_came_back_as_a_conflict_counts_once() {
    let (mut rt, mut rx) = hunting();
    let mut dir = Dir::default();
    dir.write(1, "rat_hunt", fresh(), 0).unwrap();
    rt.event(1, rat());
    let QuestCall::Save { account, quest, state, expect } = rx.try_recv().unwrap() else { panic!("a save") };
    // the directory stores it, the answer is lost, and the retry finds its own row
    let version = dir.write(account, &quest, state, expect).unwrap();
    let (stored, _) = dir.rows[&(1, "rat_hunt".to_string())].clone();
    rt.answer(Answer::Conflict { account, quest: quest.clone(), row: row(&quest, stored, version) });
    assert!(rx.try_recv().is_err());
    assert_eq!(count_of(&serde_json::to_value(&rt.book(1).unwrap().quests["rat_hunt"]).unwrap()), 1);
    assert_eq!(count_of(&dir.rows[&(1, "rat_hunt".to_string())].0), 1);
}

#[test]
fn quest_a_failed_save_that_was_stored_is_not_counted_again_after_more_is_done() {
    let (mut rt, mut rx) = hunting();
    let mut dir = Dir::default();
    dir.write(1, "rat_hunt", fresh(), 0).unwrap();
    rt.event(1, rat());
    let QuestCall::Save { account, quest, state, expect } = rx.try_recv().unwrap() else { panic!("a save") };
    // try 1 commits and its answer is lost; the other tries fail
    dir.write(account, &quest, state, expect).unwrap();
    rt.answer(Answer::Failed { account, quest: quest.clone() });
    // within the wait the player kills another, so the retry carries a newer state
    rt.event(1, rat());
    rt.books.get_mut(&1).unwrap().retry_at = None;
    rt.pump_all();
    let QuestCall::Save { state, expect, .. } = rx.try_recv().unwrap() else { panic!("the retry") };
    assert_eq!((count_of(&state), expect), (2, 1));
    // it meets the stored first state: that kill is in the row already
    let (stored, version) = dir.rows[&(1, "rat_hunt".to_string())].clone();
    assert_eq!(count_of(&stored), 1);
    rt.answer(Answer::Conflict { account, quest: quest.clone(), row: row(&quest, stored, version) });
    // only the second kill is applied to it, and saved against the row's version
    let QuestCall::Save { state, expect, .. } = rx.try_recv().unwrap() else { panic!("a save of the second kill") };
    assert_eq!((count_of(&state), expect), (2, 2));
    dir.write(account, &quest, state, expect).unwrap();
    assert_eq!(count_of(&dir.rows[&(1, "rat_hunt".to_string())].0), 2);
    assert_eq!(rt.book(1).unwrap().quests["rat_hunt"].count, 2);
}

#[derive(Clone, Default)]
struct Mock(Arc<Mutex<Dir>>);

async fn mock_list(State(m): State<Mock>, h: HeaderMap) -> Result<Json<Value>, StatusCode> {
    if h.get("authorization").and_then(|v| v.to_str().ok()) != Some("Bearer s3cret") {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let dir = m.0.lock().unwrap_or_else(|e| e.into_inner());
    Ok(Json(json!({ "rows": dir.read(1).iter().map(|r| json!({ "quest": r.quest, "state": r.state, "version": r.version })).collect::<Vec<_>>() })))
}

async fn mock_put(State(m): State<Mock>, Json(p): Json<Value>) -> (StatusCode, Json<Value>) {
    let mut dir = m.0.lock().unwrap_or_else(|e| e.into_inner());
    match dir.write(1, p["quest"].as_str().unwrap_or(""), p["state"].clone(), p["expect"].as_u64().unwrap_or(0)) {
        Ok(version) => (StatusCode::OK, Json(json!({ "version": version }))),
        Err(row) => (StatusCode::CONFLICT, Json(json!({ "error": "the quest has changed: read it again", "state": row.state, "version": row.version }))),
    }
}

#[tokio::test]
async fn quest_office_loads_saves_and_reports_a_conflict() {
    let app = Router::new().route("/api/world/quests", get(mock_list).put(mock_put)).with_state(Mock::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let http = reqwest::Client::new();
    let save = |expect| QuestCall::Save { account: 1, quest: "crypt_heart".into(), state: json!({ "step": 0 }), expect };
    assert!(matches!(ask(&http, &url, "s3cret", QuestCall::Load { account: 1 }).await, Answer::Loaded { rows: Some(r), .. } if r.is_empty()));
    assert!(matches!(ask(&http, &url, "s3cret", save(0)).await, Answer::Saved { version: 1, .. }));
    match ask(&http, &url, "s3cret", save(0)).await {
        Answer::Conflict { row, .. } => assert_eq!((row.version, row.state), (1, json!({ "step": 0 }))),
        other => panic!("{other:?}"),
    }
    // a wrong secret is a 401: refused, not retried
    assert!(matches!(ask(&http, &url, "wrong", QuestCall::Load { account: 1 }).await, Answer::Loaded { rows: None, .. }));
}

/// Lets a book's next read come due.
fn age(rt: &mut QuestRuntime, secs: u64) {
    let c = rt.books.get_mut(&1).unwrap();
    c.read_at = c.read_at.map(|t| t - Duration::from_secs(secs));
    c.retry_at = c.retry_at.map(|t| t - Duration::from_secs(secs));
}

/// The planet reads the rows before the instance's save of the kill lands: it reads them again.
#[test]
fn quest_a_save_that_lands_after_the_first_read_is_seen_without_a_rejoin() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", json!({ "step": 1, "count": 0, "held": {}, "done": false, "paid": false }), 2)]);
    rt.pump_all();
    assert!(rx.try_recv().is_err(), "not read again at once");
    age(&mut rt, 3);
    rt.pump_all();
    assert_eq!(rx.try_recv().unwrap(), QuestCall::Load { account: 1 });
    let after = json!({ "step": 2, "count": 0, "held": { "crypt_heart": 1 }, "done": false, "paid": false });
    rt.answer(Answer::Loaded { account: 1, rows: Some(vec![row("crypt_heart", after, 3)]) });
    assert_eq!(rt.book(1).unwrap().quests["crypt_heart"].step, 2);
    // less often from then on, and still while a quest is under way
    age(&mut rt, 3);
    rt.pump_all();
    assert!(rx.try_recv().is_err());
    for _ in 0..12 {
        age(&mut rt, 60);
        rt.pump_all();
        assert_eq!(rx.try_recv().unwrap(), QuestCall::Load { account: 1 });
        rt.answer(Answer::Loaded { account: 1, rows: Some(Vec::new()) });
    }
    assert_eq!(rt.book(1).unwrap().quests["crypt_heart"].step, 2, "a read without the row takes nothing away");
}

#[test]
fn quest_a_book_with_nothing_under_way_is_not_read_for_ever() {
    let (mut rt, mut rx) = loaded(Vec::new());
    let mut reads = 0;
    for _ in 0..20 {
        age(&mut rt, REREAD_MOST.as_secs() + 1);
        rt.pump_all();
        if rx.try_recv().is_ok() {
            reads += 1;
            rt.answer(Answer::Loaded { account: 1, rows: Some(Vec::new()) });
        }
    }
    assert_eq!(reads, usize::from(REREADS_ALWAYS));
}

#[test]
fn quest_a_talk_reads_the_book_again_and_a_reread_that_fails_changes_nothing() {
    let (mut rt, mut rx) = loaded(vec![row("crypt_heart", fresh(), 1)]);
    rt.asked_about(1);
    assert!(rx.try_recv().is_err(), "read a moment ago");
    age(&mut rt, 2);
    rt.asked_about(1);
    rt.asked_about(1);
    assert_eq!(rx.try_recv().unwrap(), QuestCall::Load { account: 1 });
    assert!(rx.try_recv().is_err(), "one read at a time");
    // what is done here meanwhile is kept, and so is the book when no answer comes
    rt.event(1, reached("generated-1"));
    rt.answer(Answer::Loaded { account: 1, rows: None });
    assert_eq!(rt.book(1).unwrap().quests["crypt_heart"].step, 1);
}

/// The boss falls before the book has loaded: the step that waits for the player to be here is done first.
#[test]
fn quest_a_kill_before_the_load_counts_after_the_step_that_brought_them_here() {
    let (mut rt, mut rx) = world();
    rt.join(Some(1), false);
    rx.try_recv().unwrap();
    assert!(!rt.reach(1, 0.0, reached("generated-1")));
    rt.event(1, QuestEvent::Killed { def: "crypt_lord".into() });
    rt.answer(Answer::Loaded { account: 1, rows: Some(vec![row("crypt_heart", fresh(), 1)]) });
    let q = &rt.book(1).unwrap().quests["crypt_heart"];
    assert_eq!((q.step, q.held.get("crypt_heart")), (2, Some(&1)));
}

#[test]
fn quest_a_book_that_will_not_load_is_asked_for_as_long_as_the_player_stays() {
    let (mut rt, mut rx) = world();
    rt.join(Some(1), false);
    for n in 0..12 {
        assert_eq!(rx.try_recv().unwrap(), QuestCall::Load { account: 1 }, "try {n}");
        rt.answer(Answer::Loaded { account: 1, rows: None });
        rt.pump_all();
        assert!(rx.try_recv().is_err(), "waits between tries");
        age(&mut rt, 301);
        rt.pump_all();
    }
    rx.try_recv().unwrap();
    rt.answer(Answer::Loaded { account: 1, rows: Some(vec![row("crypt_heart", fresh(), 1)]) });
    assert!(rt.book(1).is_some());
}
