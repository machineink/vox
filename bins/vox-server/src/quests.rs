//! The world's quests: each online player's book, kept in the directory.
//!
//! A world loads a signed-in player's book when they join, applies what they do to it
//! ([`QuestRuntime::event`]), and saves each change as it happens, one `PUT` in flight per account
//! with later changes queued behind it. Saving on the change (not only on leave) is what makes a
//! crossing safe: an instance's `GET` at join could otherwise beat the planet's `PUT` on leave,
//! and a quest the player had just started would be lost. The flush on leave is a backstop. A crash
//! before a `PUT` still loses that one event (accepted). So does a world that stops (an instance
//! whose time is up, a shutdown) with changes queued behind the save in flight: nothing flushes
//! them, because answers are no longer handled once the world's loop has ended (accepted).
//!
//! The directory is the store both ends reach, so the planet and its instances share a book without
//! sharing a database (`bins/vox-directory/src/quests.rs`): one row per quest (a
//! [`QuestState`]), and a `_book` row for the flags. A write says which version it read
//! (compare-and-set). A 409 carries the current row. If that row is the state just sent, the save did go through (a retry after a lost answer),
//! and nothing is applied again. Otherwise the runtime takes the row, applies the changes that
//! lost again, once, and saves. A second conflict in a row drops them and keeps the other world's
//! row.
//!
//! A reward is paid in two phases ([`QuestRuntime::claim`]): the quest is marked paid (and its flags
//! kept), the rows are saved, and only when the directory has confirmed them does the grant come out
//! of [`QuestRuntime::take_ready`] for the world to pay. A reward is never paid before its save, so
//! a crash between the two loses a reward at worst (the row says paid); it is never paid twice. A
//! 409 on the quest's row that shows it paid is never a confirmation: two worlds that claim at once
//! write the same paid row, and a 409 cannot say whose write landed. The claim is dropped, so at
//! most one of them (the one whose write was stored) pays. The loss that is accepted: a world's own
//! paid write that was stored while its answer was lost, whose retry then meets its own row as a
//! 409, pays nobody. A conflict that shows the row done and unpaid makes the claim again.
//!
//! Guests and witnesses have no book, and a world with no directory (no [`QuestRuntime::attach`])
//! does nothing. The runtime lives in `AgentWorld`; [`quest_office`] is the task that talks HTTP.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::mpsc;
use vox_core::quest::{Applied, Goal, QuestBook, QuestEvent, QuestSet, QuestState, Rewards, Start};

use crate::Event;

/// Calls waiting for the office; past this a call is held back and tried on the next tick.
pub(crate) const QUESTS_QUEUED: usize = 256;
/// The most events held for a player whose book has not loaded yet, and the most kept per quest
/// to apply again after a conflict.
const MAX_HELD: usize = 64;
/// The row that holds the flags of finished quests (the directory takes the name). Read when a book loads, and written by a claim's flags.
const BOOK: &str = "_book";
/// The most flags read back from a stored book.
const MAX_FLAGS: usize = 64;
/// How long a failed load or save waits before it is tried again.
const RETRY_AFTER: Duration = Duration::from_secs(30);
/// Loads tried for an account before the world goes without its book.
const MAX_LOAD_TRIES: u8 = 5;
/// The most failed saves of one row remembered as maybe stored.
const MAX_UNCONFIRMED: usize = 4;
/// Failed saves a player who has left is kept for.
const MAX_LEAVING_FAILS: u8 = 3;
/// The most step notices held for a player until the world sends them.
const MAX_NEWS: usize = 16;
/// How long a reward that could not be paid (a full bag, a bag that would not open) waits to try again.
pub(crate) const PAY_RETRY: Duration = Duration::from_secs(5);
/// How often a position is looked at for a quest's `reach` step, seconds.
const REACH_EVERY: f64 = 0.25;
/// Tries a call to the directory gets, with 2 and 4 seconds between them.
const TRIES: u64 = 3;

/// The quests every server knows, from the repository's `data/quests.json`.
pub(crate) fn quest_set() -> &'static QuestSet {
    static SET: OnceLock<QuestSet> = OnceLock::new();
    SET.get_or_init(|| QuestSet::from_json(include_str!("../../../data/quests.json")).expect("data/quests.json checks"))
}

/// A question for the directory, from the world to [`quest_office`].
#[derive(Debug, PartialEq)]
pub(crate) enum QuestCall {
    /// the account's rows
    Load { account: u64 },
    /// store `state` as the row `quest` if it is still at version `expect` (0: no row)
    Save { account: u64, quest: String, state: Value, expect: u64 },
}

/// One row as the directory keeps it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub quest: String,
    pub state: Value,
    pub version: u64,
}

/// The office's answer ([`Event::Quest`]).
#[derive(Debug)]
pub(crate) enum Answer {
    /// the account's rows (None: the directory could not be asked)
    Loaded { account: u64, rows: Option<Vec<Row>> },
    /// the row is stored, now at `version`
    Saved { account: u64, quest: String, version: u64 },
    /// another world wrote first: its row as it is now (a 409)
    Conflict { account: u64, quest: String, row: Row },
    /// the directory could not be reached: try again later
    Failed { account: u64, quest: String },
    /// the directory refused the row (a 4xx other than a conflict): trying again changes nothing
    Rejected { account: u64, quest: String },
}

/// The save in flight for an account: the row, the state sent, and the events that went into it.
struct Flight {
    quest: String,
    sent: Value,
    events: Vec<QuestEvent>,
}

/// A reward whose rows are being saved: paid only once every row in `waiting` is confirmed.
struct Pending {
    rewards: Rewards,
    waiting: BTreeSet<String>,
}

/// A reward whose rows are saved: the world pays it.
#[derive(Debug)]
pub(crate) struct Grant {
    pub account: u64,
    pub quest: String,
    pub rewards: Rewards,
}

/// One online account's book as this world holds it.
struct Cache {
    loaded: bool,
    /// a load is out
    asked: bool,
    load_tries: u8,
    /// no load or save before this (after a failure)
    retry_at: Option<Instant>,
    book: QuestBook,
    /// each row's version as last read or written
    versions: BTreeMap<String, u64>,
    /// what happened before the book loaded, applied after it
    queued: VecDeque<QuestEvent>,
    /// the rows with a change not yet sent
    dirty: BTreeSet<String>,
    /// what changed each dirty (or in-flight) row, for a conflict
    log: BTreeMap<String, Vec<QuestEvent>>,
    flight: Option<Flight>,
    /// per row, the states a failed save sent (and how many logged events went into each): the
    /// directory may have stored one though no answer came, so a conflict that shows it is not a
    /// reason to apply those events again
    unconfirmed: BTreeMap<String, Vec<(Value, usize)>>,
    /// conflicts a row has had since it was last saved
    conflicts: BTreeMap<String, u8>,
    fails: u8,
    /// rewards claimed and waiting for their saves, by quest
    pending: BTreeMap<String, Pending>,
    /// steps done by events, for the world to tell the player (quest id and what the event did)
    news: Vec<(String, Applied)>,
    /// when a position was last looked at for a `reach` step
    reach_at: f64,
    /// the player has left; the entry stays only until its saves are done
    leaving: bool,
    /// a rejoin is reading the rows again to merge them in
    merging: bool,
    /// the over-cap warning has been logged
    warned: bool,
}

impl Cache {
    fn new() -> Cache {
        Cache {
            loaded: false,
            asked: false,
            load_tries: 0,
            retry_at: None,
            book: QuestBook::default(),
            versions: BTreeMap::new(),
            queued: VecDeque::new(),
            dirty: BTreeSet::new(),
            log: BTreeMap::new(),
            flight: None,
            unconfirmed: BTreeMap::new(),
            conflicts: BTreeMap::new(),
            pending: BTreeMap::new(),
            news: Vec::new(),
            reach_at: f64::NEG_INFINITY,
            fails: 0,
            leaving: false,
            merging: false,
            warned: false,
        }
    }

    fn idle(&self) -> bool {
        self.flight.is_none() && self.dirty.is_empty()
    }

    fn waiting(&self) -> bool {
        self.retry_at.is_some_and(|t| Instant::now() < t)
    }

    /// Applies one event to one quest and notes the change.
    fn apply_one(&mut self, set: &QuestSet, id: &str, event: &QuestEvent) -> Applied {
        let applied = match (set.get(id), self.book.quests.get_mut(id)) {
            (Some(def), Some(state)) => def.apply(state, event),
            _ => Applied::default(),
        };
        if applied.changed {
            // kept for a conflict, which applies it to the other world's row
            self.dirty.insert(id.to_string());
            let log = self.log.entry(id.to_string()).or_default();
            log.push(event.clone());
            if log.len() > MAX_HELD {
                log.remove(0);
                // the failed saves' prefixes count from the log's start: one fewer is in them now
                if let Some(tried) = self.unconfirmed.get_mut(id) {
                    for (_, n) in tried.iter_mut() {
                        *n = n.saturating_sub(1);
                    }
                }
            }
        }
        applied
    }

    /// The directory has stored `sent` as the row `quest`: a claim waits no longer for it, if the
    /// state held what the claim needs (paid; or the flags).
    fn confirm(&mut self, quest: &str, sent: &Value) {
        for (id, p) in self.pending.iter_mut() {
            let holds = if quest == BOOK {
                let flags = flags_of(sent);
                p.rewards.flags.iter().all(|f| flags.contains(f))
            } else {
                quest == id && sent["paid"] == json!(true)
            };
            if holds {
                p.waiting.remove(quest);
            }
        }
    }

    /// Applies an event to one quest, or to every quest under way (`only` none), and keeps the
    /// steps it finished for the world to tell the player.
    fn apply_event(&mut self, set: &QuestSet, only: Option<&str>, event: &QuestEvent) {
        let ids: Vec<String> = match only {
            Some(id) => self.book.active().filter(|(q, _)| q.as_str() == id).map(|(q, _)| q.clone()).collect(),
            None => self.book.active().map(|(id, _)| id.clone()).collect(),
        };
        for id in ids {
            let applied = self.apply_one(set, &id, event);
            if applied.step_done && self.news.len() < MAX_NEWS {
                self.news.push((id, applied));
            }
        }
    }
}

/// The quest books of the players online, and the line to the directory's office. Without a line
/// (a world with no directory) every call does nothing.
pub(crate) struct QuestRuntime {
    calls: Option<mpsc::Sender<QuestCall>>,
    books: BTreeMap<u64, Cache>,
    /// rewards whose rows are saved and that the world has yet to pay
    ready: Vec<Grant>,
    /// accounts whose reward could not be paid just now, and when to try again
    hold: BTreeMap<u64, Instant>,
    /// accounts told their reward waits for room in the bag; cleared when it is paid or they leave
    told: BTreeSet<u64>,
    /// the quests the rules are read from (the shipped file; a test's own set)
    set: &'static QuestSet,
}

impl Default for QuestRuntime {
    fn default() -> Self {
        QuestRuntime { calls: None, books: BTreeMap::new(), ready: Vec::new(), hold: BTreeMap::new(), told: BTreeSet::new(), set: quest_set() }
    }
}

impl QuestRuntime {
    /// Gives the runtime its line to the office.
    pub(crate) fn attach(&mut self, calls: mpsc::Sender<QuestCall>) {
        self.calls = Some(calls);
    }

    /// A player joined: their book is loaded. A guest (no account) and a witness have none.
    pub(crate) fn join(&mut self, account: Option<u64>, witness: bool) {
        let (Some(account), false, Some(_)) = (account, witness, &self.calls) else { return };
        // a held reward is announced again to a player who comes back
        self.told.remove(&account);
        let c = self.books.entry(account).or_insert_with(Cache::new);
        // a rejoin while the last leave's saves are still out keeps what it holds, and reads the rows
        // again: another world (the one they crossed to) may have changed them meanwhile
        if c.leaving {
            c.leaving = false;
            c.merging = true;
            c.asked = false;
            c.retry_at = None;
        }
        self.ask_load(account);
    }

    /// A player left: whatever is unsaved goes out (the backstop; changes are saved as they happen).
    pub(crate) fn leave(&mut self, account: Option<u64>, witness: bool) {
        if let (Some(account), false) = (account, witness) {
            self.told.remove(&account);
            self.flush(account);
        }
    }

    /// Sends what is unsaved. The account's entry is dropped once nothing is left to send; until
    /// then it stays, to finish.
    pub(crate) fn flush(&mut self, account: u64) {
        self.pump(account);
        let Some(c) = self.books.get_mut(&account) else { return };
        // a book that never loaded has nothing to save; its queued events are lost
        if c.idle() || !c.loaded {
            self.books.remove(&account);
        } else {
            c.leaving = true;
        }
    }

    /// What the player did. Held (at most [`MAX_HELD`]) until the book loads.
    pub(crate) fn event(&mut self, account: u64, event: QuestEvent) {
        let set = self.set;
        let Some(c) = self.books.get_mut(&account) else { return };
        if !c.loaded {
            if c.queued.len() < MAX_HELD {
                c.queued.push_back(event);
            } else if !std::mem::replace(&mut c.warned, true) {
                tracing::warn!("quests: account {account} did {MAX_HELD} things before its book loaded; the rest are dropped");
            }
            return;
        }
        c.apply_event(set, None, &event);
        self.pump(account);
    }

    /// What the player did to one quest (a dialogue names it). Held, like [`event`](Self::event),
    /// only if the book has loaded: a dialogue's effect is not replayed later, so an unloaded book
    /// refuses. True if the quest took it.
    pub(crate) fn event_for(&mut self, account: u64, quest: &str, event: QuestEvent) -> bool {
        let set = self.set;
        let Some(c) = self.books.get_mut(&account).filter(|c| c.loaded && !c.leaving) else { return false };
        let before = c.book.quests.get(quest).cloned();
        c.apply_event(set, Some(quest), &event);
        let changed = c.book.quests.get(quest) != before.as_ref();
        self.pump(account);
        changed
    }

    /// A position for a quest's `reach` step. Nothing unless the book has an active reach step, and
    /// at most every [`REACH_EVERY`] seconds (poses come many times a second). True if it looked.
    pub(crate) fn reach(&mut self, account: u64, now: f64, event: QuestEvent) -> bool {
        let set = self.set;
        let Some(c) = self.books.get_mut(&account).filter(|c| c.loaded && !c.leaving) else { return false };
        let wants = c.book.active().any(|(id, s)| set.get(id).and_then(|d| d.steps.get(usize::from(s.step))).is_some_and(|st| matches!(st.goal, Goal::Reach { .. })));
        if !wants || now - c.reach_at < REACH_EVERY {
            return false;
        }
        c.reach_at = now;
        self.event(account, event);
        true
    }

    /// Starts a quest for a loaded book; none while the book has not loaded.
    pub(crate) fn start(&mut self, account: u64, id: &str) -> Option<Start> {
        let set = self.set;
        let c = self.books.get_mut(&account).filter(|c| c.loaded && !c.leaving)?;
        let out = c.book.start(set, id);
        if out == Start::Started {
            c.dirty.insert(id.to_string());
            self.pump(account);
        }
        Some(out)
    }

    /// The steps finished since this was last called, as (quest, what the event did).
    pub(crate) fn take_news(&mut self, account: u64) -> Vec<(String, Applied)> {
        self.books.get_mut(&account).map(|c| std::mem::take(&mut c.news)).unwrap_or_default()
    }

    /// The quests finished whose rewards nobody has claimed yet.
    pub(crate) fn unpaid(&self, account: u64) -> Vec<String> {
        let Some(c) = self.books.get(&account).filter(|c| c.loaded && !c.leaving) else { return Vec::new() };
        c.book.quests.iter().filter(|(id, s)| s.done && !s.paid && !c.pending.contains_key(*id)).map(|(id, _)| id.clone()).collect()
    }

    /// First phase of a reward: the quest is marked paid and its flags kept, and both rows are sent.
    /// Nothing is paid yet; [`take_ready`](Self::take_ready) has it once the directory has the rows.
    /// False if the quest is not finished and unpaid, or already claimed.
    pub(crate) fn claim(&mut self, account: u64, id: &str) -> bool {
        let set = self.set;
        let Some(def) = set.get(id) else { return false };
        let Some(c) = self.books.get_mut(&account).filter(|c| c.loaded && !c.leaving) else { return false };
        if c.pending.contains_key(id) {
            return false;
        }
        let Some(rewards) = c.book.claim(set, id) else { return false };
        let mut waiting = BTreeSet::from([id.to_string()]);
        c.dirty.insert(id.to_string());
        if !def.rewards.flags.is_empty() {
            waiting.insert(BOOK.to_string());
            c.dirty.insert(BOOK.to_string());
        }
        c.pending.insert(id.to_string(), Pending { rewards, waiting });
        self.pump(account);
        true
    }

    /// Second phase: the rewards of `account` whose rows the directory has confirmed.
    pub(crate) fn take_ready(&mut self, account: u64) -> Vec<Grant> {
        let (mine, rest): (Vec<Grant>, Vec<Grant>) = std::mem::take(&mut self.ready).into_iter().partition(|g| g.account == account);
        self.ready = rest;
        mine
    }

    /// True the first time it is asked for an account since its reward was last paid: the "make
    /// room" notice goes out once, not at every retry.
    pub(crate) fn tell_once(&mut self, account: u64) -> bool {
        self.told.insert(account)
    }

    /// The account's reward was paid: a later one may tell them again.
    pub(crate) fn told_clear(&mut self, account: u64) {
        self.told.remove(&account);
    }

    /// A reward the world could not pay now goes back, and the account waits [`PAY_RETRY`].
    pub(crate) fn requeue(&mut self, grant: Grant) {
        self.hold.insert(grant.account, Instant::now() + PAY_RETRY);
        self.ready.push(grant);
    }

    /// Rewards for this account wait for [`PAY_RETRY`] from now (a claim that would not fit).
    pub(crate) fn hold_off(&mut self, account: u64) {
        self.hold.insert(account, Instant::now() + PAY_RETRY);
    }

    /// The accounts whose wait for a reward is over: they are looked at again (once each).
    pub(crate) fn retry_due(&mut self) -> Vec<u64> {
        let now = Instant::now();
        let due: Vec<u64> = self.hold.iter().filter(|(_, t)| now >= **t).map(|(a, _)| *a).collect();
        for a in &due {
            self.hold.remove(a);
        }
        due
    }

    /// The tests' way to let every wait run out.
    #[cfg(test)]
    pub(crate) fn release_holds(&mut self) {
        for t in self.hold.values_mut() {
            *t = Instant::now();
        }
    }

    /// Whether a failed payment for this account is still being waited out.
    pub(crate) fn held_off(&mut self, account: u64) -> bool {
        match self.hold.get(&account) {
            Some(t) if Instant::now() < *t => true,
            Some(_) => {
                self.hold.remove(&account);
                false
            }
            None => false,
        }
    }

    /// A player's book once it has loaded.
    pub(crate) fn book(&self, account: u64) -> Option<&QuestBook> {
        self.books.get(&account).filter(|c| c.loaded).map(|c| &c.book)
    }

    /// Each tick: loads and saves that are waiting to be tried again or were held back.
    pub(crate) fn pump_all(&mut self) {
        if self.books.is_empty() {
            return;
        }
        let accounts: Vec<u64> = self.books.keys().copied().collect();
        for a in accounts {
            self.ask_load(a);
            self.pump(a);
        }
    }

    fn ask_load(&mut self, account: u64) {
        let (Some(calls), Some(c)) = (&self.calls, self.books.get_mut(&account)) else { return };
        if (c.loaded && !c.merging) || c.asked || c.waiting() || c.load_tries >= MAX_LOAD_TRIES {
            return;
        }
        c.asked = calls.try_send(QuestCall::Load { account }).is_ok();
    }

    /// Sends the next unsent row, if none is in flight.
    fn pump(&mut self, account: u64) {
        let (Some(calls), Some(c)) = (&self.calls, self.books.get_mut(&account)) else { return };
        if !c.loaded || c.flight.is_some() || c.waiting() {
            return;
        }
        while let Some(quest) = c.dirty.iter().next().cloned() {
            let state = if quest == BOOK { Some(json!({ "flags": c.book.flags })) } else { c.book.quests.get(&quest).and_then(|s| serde_json::to_value(s).ok()) };
            let Some(state) = state else {
                c.dirty.remove(&quest);
                continue;
            };
            let expect = c.versions.get(&quest).copied().unwrap_or(0);
            // a full line: the row stays dirty and goes on the next tick
            if calls.try_send(QuestCall::Save { account, quest: quest.clone(), state: state.clone(), expect }).is_ok() {
                c.dirty.remove(&quest);
                let events = c.log.remove(&quest).unwrap_or_default();
                c.flight = Some(Flight { quest, sent: state, events });
            }
            return;
        }
    }

    /// The office's answer ([`Event::Quest`]).
    pub(crate) fn answer(&mut self, answer: Answer) {
        match answer {
            Answer::Loaded { account, rows } => self.loaded(account, rows),
            Answer::Saved { account, quest, version } => {
                let Some(c) = self.books.get_mut(&account) else { return };
                let sent = c.flight.take_if(|f| f.quest == quest).map(|f| f.sent);
                if let Some(sent) = sent {
                    c.confirm(&quest, &sent);
                }
                c.versions.insert(quest.clone(), version);
                c.conflicts.remove(&quest);
                c.unconfirmed.remove(&quest);
                c.fails = 0;
                c.retry_at = None;
                self.settle(account);
            }
            Answer::Conflict { account, quest, row } => self.conflict(account, quest, row),
            Answer::Failed { account, quest } => {
                let Some(c) = self.books.get_mut(&account) else { return };
                if let Some(f) = c.flight.take().filter(|f| f.quest == quest) {
                    // what was in the save goes back in front of what came after it
                    let later = c.log.remove(&quest).unwrap_or_default();
                    // the directory may have stored it all the same (its answer lost): remembered, so a
                    // conflict that shows this state is not applied twice
                    let tried = c.unconfirmed.entry(quest.clone()).or_default();
                    tried.push((f.sent, f.events.len()));
                    if tried.len() > MAX_UNCONFIRMED {
                        tried.remove(0);
                    }
                    let mut log: Vec<_> = f.events.into_iter().chain(later).collect();
                    // held to MAX_HELD like any log; the prefixes counted from its start shift with it
                    let over = log.len().saturating_sub(MAX_HELD);
                    if over > 0 {
                        log.drain(..over);
                        for (_, n) in tried.iter_mut() {
                            *n = n.saturating_sub(over);
                        }
                    }
                    c.log.insert(quest.clone(), log);
                    c.dirty.insert(quest);
                }
                c.fails = c.fails.saturating_add(1);
                c.retry_at = Some(Instant::now() + RETRY_AFTER);
                if c.leaving && c.fails >= MAX_LEAVING_FAILS {
                    tracing::warn!("quests: account {account} left with unsaved progress and the directory did not answer");
                    self.books.remove(&account);
                }
            }
            Answer::Rejected { account, quest } => {
                tracing::warn!("quests: the directory refused account {account}'s row {quest:?}; it is not saved");
                let Some(c) = self.books.get_mut(&account) else { return };
                if c.flight.as_ref().is_some_and(|f| f.quest == quest) {
                    c.flight = None;
                }
                c.log.remove(&quest);
                c.conflicts.remove(&quest);
                c.unconfirmed.remove(&quest);
                // a refused row cannot be paid on: the quest keeps its paid mark in memory, unpaid
                c.pending.retain(|q, p| *q != quest && !(quest == BOOK && p.waiting.contains(BOOK)));
                self.settle(account);
            }
        }
    }

    /// After a save has ended: the next row goes out, or a player who left is forgotten.
    fn settle(&mut self, account: u64) {
        if let Some(c) = self.books.get_mut(&account) {
            let done: Vec<String> = c.pending.iter().filter(|(_, p)| p.waiting.is_empty()).map(|(q, _)| q.clone()).collect();
            for quest in done {
                if let Some(p) = c.pending.remove(&quest) {
                    self.ready.push(Grant { account, quest, rewards: p.rewards });
                }
            }
        }
        self.pump(account);
        if self.books.get(&account).is_some_and(|c| c.leaving && c.idle()) {
            self.books.remove(&account);
        }
    }

    fn loaded(&mut self, account: u64, rows: Option<Vec<Row>>) {
        let set = self.set;
        let Some(c) = self.books.get_mut(&account).filter(|c| !c.loaded || c.merging) else { return };
        c.asked = false;
        // a rejoin's reload: the rows are merged into a book that is already here
        let merging = std::mem::take(&mut c.merging);
        let Some(rows) = rows else {
            if merging {
                // what is held stands; a save that disagrees with the directory is a conflict, not an overwrite
                tracing::warn!("quests: account {account}'s rows could not be read again; the book held stands");
                return;
            }
            c.load_tries += 1;
            c.retry_at = Some(Instant::now() + RETRY_AFTER);
            if c.load_tries >= MAX_LOAD_TRIES {
                tracing::warn!("quests: no book for account {account}: the directory did not answer");
            }
            return;
        };
        for r in rows {
            // a row with a change not yet saved, or being saved, is this world's to say
            if merging && (c.dirty.contains(&r.quest) || c.flight.as_ref().is_some_and(|f| f.quest == r.quest)) {
                continue;
            }
            // Kept for rows skipped as damaged too: a damaged row of a known quest is not in the book,
            // so a later start (D5) saves over the row at its stored version (accepted; it is damaged data).
            c.versions.insert(r.quest.clone(), r.version);
            if r.quest == BOOK {
                c.book.flags = flags_of(&r.state);
            } else if let Some(state) = set.get(&r.quest).and_then(|def| QuestState::decode(&r.state.to_string(), def)) {
                c.book.quests.insert(r.quest, state);
            } else {
                // a row the quest file does not fit (a removed quest, or damage): it is left out
                tracing::warn!("quests: account {account}'s row {:?} does not fit its quest; it is not used", r.quest);
            }
        }
        c.loaded = true;
        c.retry_at = None;
        for event in std::mem::take(&mut c.queued) {
            c.apply_event(set, None, &event);
        }
        self.settle(account);
    }

    /// Another world wrote the row first, or this world's own save went through and its answer was
    /// lost, so its retry found it. Then the row is the state just sent, the save is done, and
    /// nothing is applied again (a count or an item would be counted twice). If the row is the state
    /// of an earlier try that failed (and a later one was sent with more in it), the events that went
    /// into that state are skipped. Otherwise the row is
    /// taken, and what this world did to the quest is applied to it again, once; a second conflict
    /// in a row keeps the other world's row.
    fn conflict(&mut self, account: u64, quest: String, row: Row) {
        let set = self.set;
        let Some(c) = self.books.get_mut(&account) else { return };
        // a paid row under a claim that waits on it: written by this world or by another one that
        // claimed too, and a 409 cannot tell which. Dropped, not confirmed: never paid twice.
        if row.state["paid"] == json!(true) && c.pending.get(&quest).is_some_and(|p| p.waiting.contains(&quest)) {
            c.pending.remove(&quest);
        }
        if c.flight.as_ref().is_some_and(|f| f.quest == quest && f.sent == row.state) {
            return self.answer(Answer::Saved { account, quest, version: row.version });
        }
        if quest == BOOK {
            return self.book_conflict(account, row);
        }
        let sent = c.flight.take().filter(|f| f.quest == quest).map(|f| f.events).unwrap_or_default();
        // events already in the row, if it is a state an earlier failed try sent (the log keeps its order)
        let stored = c.unconfirmed.remove(&quest).and_then(|tried| tried.into_iter().find(|(s, _)| *s == row.state)).map_or(0, |(_, n)| n);
        c.versions.insert(quest.clone(), row.version);
        let tries = c.conflicts.entry(quest.clone()).or_insert(0);
        *tries += 1;
        let tries = *tries;
        match set.get(&quest).and_then(|def| QuestState::decode(&row.state.to_string(), def)) {
            Some(theirs) => c.book.quests.insert(quest.clone(), theirs),
            None => c.book.quests.remove(&quest),
        };
        let later = c.log.remove(&quest).unwrap_or_default();
        if tries <= 1 {
            for event in sent.iter().chain(&later).skip(stored) {
                c.apply_one(set, &quest, event);
            }
            // nothing left to save: the next conflict on this row is a first one
            if !c.dirty.contains(&quest) {
                c.conflicts.remove(&quest);
            }
        } else {
            tracing::warn!("quests: account {account}'s row {quest:?} changed twice under a save; the other world's is kept");
            c.conflicts.remove(&quest);
        }
        // A claim whose row is not paid is dropped too: the other world's row is what stands, and
        // an unpaid one is claimed again from `unpaid`.
        c.pending.remove(&quest);
        self.settle(account);
    }

    /// The flags row changed under a save. Flags only grow, so the two sets are joined, and sent
    /// again if the other world's lacked any of ours.
    fn book_conflict(&mut self, account: u64, row: Row) {
        let Some(c) = self.books.get_mut(&account) else { return };
        c.flight.take_if(|f| f.quest == BOOK);
        c.unconfirmed.remove(BOOK);
        c.versions.insert(BOOK.to_string(), row.version);
        let theirs = flags_of(&row.state);
        let lacking = !c.book.flags.is_subset(&theirs);
        c.book.flags.extend(theirs.iter().cloned());
        // the row holds these flags whoever wrote it
        for p in c.pending.values_mut() {
            if p.rewards.flags.iter().all(|f| theirs.contains(f)) {
                p.waiting.remove(BOOK);
            }
        }
        if lacking {
            c.dirty.insert(BOOK.to_string());
        } else {
            c.conflicts.remove(BOOK);
        }
        self.settle(account);
    }
}

/// The flags of a `_book` row's state: names only, at most [`MAX_FLAGS`].
fn flags_of(state: &Value) -> BTreeSet<String> {
    let list = state["flags"].as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter().filter_map(Value::as_str).filter(|f| vox_core::dialogue::is_name(f)).take(MAX_FLAGS).map(String::from).collect()
}

/// The rows of a read's answer; one that does not read is left out.
fn rows_of(body: &Value) -> Vec<Row> {
    let list = body["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter().filter_map(|r| Some(Row { quest: r["quest"].as_str()?.to_string(), state: r["state"].clone(), version: r["version"].as_u64()? })).collect()
}

/// Talking to the directory for the worlds' books. Each call runs on its own task, so one slow
/// answer holds nobody else up (the runtime keeps one save in flight per account, so the tasks are
/// few). Three tries, 2 and 4 seconds apart, as `objective_reached` does; a directory that stays
/// down is a `Failed` the runtime tries again. The answer goes back as [`Event::Quest`].
pub(super) async fn quest_office(tx: mpsc::Sender<Event>, mut calls: mpsc::Receiver<QuestCall>, url: String, secret: String, world: String) {
    let http = match reqwest::Client::builder().timeout(Duration::from_secs(10)).build() {
        Ok(h) => h,
        Err(e) => return tracing::warn!("{world}: no link to the directory for quests: {e}"),
    };
    while let Some(call) = calls.recv().await {
        let (http, tx, url, secret) = (http.clone(), tx.clone(), url.clone(), secret.clone());
        tokio::spawn(async move {
            let answer = ask(&http, &url, &secret, call).await;
            let _ = tx.send(Event::Quest(answer)).await;
        });
    }
}

/// One call, tried up to [`TRIES`] times.
async fn ask(http: &reqwest::Client, url: &str, secret: &str, call: QuestCall) -> Answer {
    let route = format!("{url}/api/world/quests");
    let (account, quest) = match &call {
        QuestCall::Load { account } => (*account, String::new()),
        QuestCall::Save { account, quest, .. } => (*account, quest.clone()),
    };
    let gave_up = || match &call {
        QuestCall::Load { .. } => Answer::Loaded { account, rows: None },
        QuestCall::Save { .. } => Answer::Failed { account, quest: quest.clone() },
    };
    for attempt in 0..TRIES {
        let sent = match &call {
            QuestCall::Load { account } => http.get(&route).query(&[("account", account)]).bearer_auth(secret).send().await,
            QuestCall::Save { account, quest, state, expect } => {
                http.put(&route).bearer_auth(secret).json(&json!({ "account": account, "quest": quest, "state": state, "expect": expect })).send().await
            }
        };
        match sent {
            Ok(r) => {
                let status = r.status().as_u16();
                let body = r.json::<Value>().await.ok();
                match (&call, status, body) {
                    (QuestCall::Load { .. }, 200, Some(b)) => return Answer::Loaded { account, rows: Some(rows_of(&b)) },
                    (QuestCall::Save { .. }, 200, Some(b)) => {
                        if let Some(version) = b["version"].as_u64() {
                            return Answer::Saved { account, quest, version };
                        }
                    }
                    (QuestCall::Save { .. }, 409, Some(b)) => {
                        if let Some(version) = b["version"].as_u64() {
                            let row = Row { quest: quest.clone(), state: b["state"].clone(), version };
                            return Answer::Conflict { account, quest, row };
                        }
                    }
                    // the directory said no: asking again changes nothing
                    (QuestCall::Save { .. }, 400..=499, _) => return Answer::Rejected { account, quest },
                    (QuestCall::Load { .. }, 400..=499, _) => return gave_up(),
                    _ => {}
                }
            }
            Err(e) => tracing::debug!("quests: no answer from the directory: {e}"),
        }
        if attempt + 1 < TRIES {
            tokio::time::sleep(Duration::from_secs(2 << attempt)).await;
        }
    }
    gave_up()
}

#[cfg(test)]
mod tests {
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
}
