//! The author's undo and redo in the editor. Each change this client made that the server
//! applied is kept as a [`Step`]: the entity, its component before and after (None where it did
//! not exist), and the seq the entity has in the state the step sits at. Undo sends the step
//! back as a change of its own, expecting that seq, so a change someone else made since is
//! refused (`Changed`) rather than overwritten; redo sends it forward again. The rules are in
//! docs/design/world-editor.md (Undo). This is plain data and logic with no Bevy types, so it
//! is unit-tested on its own; the editor's systems send what it returns.
//!
//! A Build the server finished is a step of another kind (`Step::build`): undoing it sends
//! `Unbuild` and the server puts back the blocks it can (it kept what the build changed). That
//! step is not redoable: it is dropped when its undo is answered, and the server's notice tells
//! the author how many blocks were left because they had changed since.
//!
//! A box fill is a step of the same kind (`Step::fill`): it is undone by `Unbuild` as a build is,
//! and its `FillDone` for that undo moves it to the redo stack, where redo sends the same box again
//! under a new number. A fill's undo and redo are answered with `FillDone`, not `EntityDone`.
//!
//! A paste is a build-like step too (`build` set, `fill` not): the server keeps what it wrote and
//! answers the paste with `FillDone`, and its undo (`Unbuild`) is answered with `FillDone` as well.
//! It is not redoable, since the clipboard may have changed, so its undo drops it.

use std::collections::{BTreeMap, VecDeque};

use vox_core::edit::FillMode;
use vox_core::entity::{Component, EntityId, EntityWhy, Portal};

use super::bridge::Command;

/// Most steps kept for undo. Redo can never hold more, since a step only moves between the two.
pub const MAX_STEPS: usize = 100;

/// Most edits sent and not yet answered that are kept. An answer that never comes (the link
/// dropped) must not grow the map without bound; the oldest is forgotten past this.
const MAX_SENT: usize = 256;

/// One change: the entity, its component before and after, and the seq the entity has in the
/// state the step sits at. On the undo stack that is the seq of the `after` state; on the redo
/// stack, the seq of the `before` state. A build step (`build` is the number the Build was sent
/// under) names no entity's state: its `entity` is the node and the rest is unused. A fill step
/// is a build step too (`build` is the number of the fill in effect, which its undo names) and
/// also carries the box (`fill`).
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub entity: EntityId,
    pub before: Option<Component>,
    pub after: Option<Component>,
    pub seq: u64,
    pub build: Option<u32>,
    pub fill: Option<FillSpec>,
}

/// A box fill as the author sent it: its inclusive corners, the block and the mode. Redo sends
/// the same spec again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillSpec {
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub block: u16,
    pub mode: FillMode,
}

/// What the caller sends for the step [`History::take_next`] took.
#[derive(Debug, PartialEq)]
pub enum Next {
    /// an entity change: the undo or redo of an own change
    Command(Command),
    /// undo of a finished build or fill: `Unbuild` names the number the build or fill was sent under
    Unbuild(u32),
    /// redo of a fill: the same box, sent under a new number
    Fill(FillSpec),
}

impl Step {
    /// Whether this step is a change of `entity` (a build step is of no entity's state).
    fn names(&self, entity: EntityId) -> bool {
        self.build.is_none() && self.entity == entity
    }
}

/// An edit this client sent and is waiting on.
#[derive(Debug, PartialEq)]
enum Sent {
    /// the author's own change: it becomes an undo step when the server applies it
    Own { before: Option<Component>, after: Option<Component> },
    /// a Build of `node`: it becomes a build step when the server finishes it
    Build { node: EntityId },
    /// a box fill: it becomes a fill step when the server finishes it (`FillDone`)
    Fill { spec: FillSpec },
    /// a paste: it becomes a build-like step when the server finishes it (`FillDone`)
    Paste,
    /// an undo or redo, with the step it took: back on its stack if the refusal may pass later
    /// (see [`may_pass_later`])
    Taken { step: Step, undo: bool },
}

/// The author's steps, and the edits on their way.
#[derive(Debug, Default)]
pub struct History {
    undo: VecDeque<Step>,
    redo: VecDeque<Step>,
    /// edits sent and not yet answered, by the client's number
    sent: BTreeMap<u32, Sent>,
    /// the number of the undo or redo on its way; only one at a time
    flight: Option<u32>,
}

/// Sets the seq of the newest step on `stack` that names `entity`.
fn stamp(stack: &mut VecDeque<Step>, entity: EntityId, seq: u64) {
    if let Some(step) = stack.iter_mut().rev().find(|s| s.names(entity)) {
        step.seq = seq;
    }
}

/// Brings the steps on `stack` that name `from` up to date with the entity now being `to` in the
/// state `state`. Only the newest of them, the one the next undo or redo from this stack takes,
/// is checked: it must show the entity in `state` on the side this stack reads (`after` on the
/// undo stack, `before` on the redo stack). If it does not, it is not the change the entity was
/// left in, and every step for the entity on this stack is dropped: taking any of them would
/// overwrite a change this client never saw. If it does, the steps are renamed to `to`, since a
/// re-created entity has a new id.
fn settle(stack: &mut VecDeque<Step>, from: EntityId, to: EntityId, state: &Option<Component>, undo_stack: bool) {
    let Some(newest) = stack.iter().rposition(|s| s.names(from)) else { return };
    let shown = if undo_stack { &stack[newest].after } else { &stack[newest].before };
    if shown != state {
        stack.retain(|s| !s.names(from));
    } else {
        for step in stack.iter_mut().filter(|s| s.names(from)) {
            step.entity = to;
        }
    }
}

/// What a refusal did to the history.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// the refused edit was not an undo or redo: no step is involved
    NoStep,
    /// the step is back on its stack: the refusal may pass later
    Kept,
    /// the step is gone; `undo` says which stack it was taken from
    Dropped { undo: bool },
}

/// Whether an undo or redo refused for `why` may succeed if it is tried again. TooFast,
/// Unavailable and CantAfford clear with time, a retry or money. TooFar clears when the author
/// walks closer, and Blocked when the way is cleared: both are things the author does next, so
/// the step stays on top. Changed does not: the step's seq is stale, so the same change is
/// refused again. The others name a state that stays as it is (not the author's, a value not
/// allowed, nothing to see there), so a step left on top would never clear.
pub fn may_pass_later(why: EntityWhy) -> bool {
    match why {
        EntityWhy::TooFast
        | EntityWhy::Unavailable
        | EntityWhy::CantAfford
        | EntityWhy::TooFar
        | EntityWhy::Blocked => true,
        EntityWhy::NotYours
        | EntityWhy::Outside
        | EntityWhy::TooMany
        | EntityWhy::TooBig
        | EntityWhy::BadDest
        | EntityWhy::NoSuchProp
        | EntityWhy::Changed
        | EntityWhy::Invalid
        | EntityWhy::NoSupport
        | EntityWhy::NoSuchScript => false,
    }
}

/// The change that takes `entity` from the state `from` to the state `to` (None: it does not
/// exist), expecting `seq` where the entity exists already. Undoing a Create removes it;
/// undoing a Remove makes it again, under a new id the server gives.
pub fn transition(entity: EntityId, from: Option<Component>, to: Option<Component>, seq: u64) -> Option<Command> {
    match (from, to) {
        (Some(_), Some(component)) => Some(Command::Set { entity: entity.0, component, expect: Some(seq), r#ref: None }),
        (None, Some(component)) => Some(Command::Create { component: as_new(component), r#ref: None }),
        (Some(_), None) => Some(Command::Remove { entity: entity.0, expect: Some(seq), r#ref: None }),
        (None, None) => None,
    }
}

/// A component as a new one is sent. A keyed portal is one the directory charged and keeps the
/// key of; putting it back (undo of its Remove, redo of its Create) is a new purchase, so it
/// goes without the key (the server refuses a new portal that has one). Anything else is as it is.
fn as_new(component: Component) -> Component {
    match component {
        Component::Portal(mut portal) => {
            portal.key = None;
            Component::Portal(portal)
        }
        other => other,
    }
}

/// Whether a state is a keyed (paid) portal.
fn paid(state: &Option<Component>) -> bool {
    matches!(state, Some(Component::Portal(portal)) if portal.key.is_some())
}

/// Whether an undo or redo of a step is a re-create: a Create, which makes the entity again
/// under a new id.
fn recreates(step: &Step, undo: bool) -> bool {
    if undo {
        step.after.is_none() && step.before.is_some()
    } else {
        step.before.is_none() && step.after.is_some()
    }
}

/// Gives the portal every step naming `entity` on `stack` the key the server now holds it under.
/// The directory keys a re-created portal anew, so the keys the steps carry are stale; a Set that
/// carried one would be refused (NotYours). Only portal states change.
fn rekey(stack: &mut VecDeque<Step>, entity: EntityId, now: &Portal) {
    for step in stack.iter_mut().filter(|s| s.names(entity)) {
        for state in [&mut step.before, &mut step.after] {
            if let Some(Component::Portal(portal)) = state {
                portal.key = now.key;
            }
        }
    }
}

/// What the page's undo and redo buttons show: how many steps each stack holds, and what the next
/// undo or redo would send when that step is a paid portal. `buys` is a Create of a keyed portal
/// (a new purchase); `takes_back` is a Remove of one (its Authority comes back only when it was
/// placed in the last minute). Each is read from the command `take` would send, without taking
/// the step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Depths {
    pub undo: u32,
    pub redo: u32,
    pub undo_buys: bool,
    pub undo_takes_back: bool,
    pub redo_buys: bool,
    pub redo_takes_back: bool,
}

impl History {
    /// The depths of both stacks and the paid flags of the next step on each (see [`Depths`]).
    pub fn depths(&self) -> Depths {
        // (buys, takes back) for the step `take` would send next on this stack
        let next = |stack: &VecDeque<Step>, undo: bool| -> (bool, bool) {
            let Some(s) = stack.back() else { return (false, false) };
            if s.build.is_some() {
                return (false, false);
            }
            let (from, to) = if undo { (s.after.clone(), s.before.clone()) } else { (s.before.clone(), s.after.clone()) };
            match transition(s.entity, from.clone(), to.clone(), s.seq) {
                Some(Command::Create { .. }) => (paid(&to), false),
                Some(Command::Remove { .. }) => (false, paid(&from)),
                _ => (false, false),
            }
        };
        let (undo_buys, undo_takes_back) = next(&self.undo, true);
        let (redo_buys, redo_takes_back) = next(&self.redo, false);
        Depths {
            undo: self.undo.len() as u32,
            redo: self.redo.len() as u32,
            undo_buys,
            undo_takes_back,
            redo_buys,
            redo_takes_back,
        }
    }

    /// Notes the state the server applied edit `id` as. For an own new portal, the directory gives
    /// it its key, which the author's Create was sent without, so the step knows it is paid (see
    /// [`Depths`]). For an undo or redo that re-creates an entity, the server's state becomes the
    /// step's state on the side it now sits at, and every step naming the old entity takes the
    /// key the server gave the new one (see [`rekey`]); `done` then renames them.
    pub fn applied_as(&mut self, id: u32, now: &Component) {
        match self.sent.get_mut(&id) {
            Some(Sent::Own { before: None, after: Some(after) }) => {
                if matches!(after, Component::Portal(_)) && matches!(now, Component::Portal(_)) {
                    *after = now.clone();
                }
            }
            Some(Sent::Taken { step, undo }) if step.build.is_none() && recreates(step, *undo) => {
                let old = step.entity;
                if *undo {
                    step.before = Some(now.clone());
                } else {
                    step.after = Some(now.clone());
                }
                if let Component::Portal(portal) = now {
                    rekey(&mut self.undo, old, portal);
                    rekey(&mut self.redo, old, portal);
                }
            }
            _ => {}
        }
    }

    /// Notes an own change sent as `id`. It becomes a step when the server applies it, and is
    /// forgotten when the server refuses it.
    pub fn sent_own(&mut self, id: u32, before: Option<Component>, after: Option<Component>) {
        self.track(id, Sent::Own { before, after });
    }

    /// Notes a Build of `node` sent as `id`. When the server finishes it, it becomes a build step
    /// (undone by `Unbuild`, which names `id`); when it is refused it is nothing.
    pub fn sent_build(&mut self, id: u32, node: EntityId) {
        self.track(id, Sent::Build { node });
    }

    /// Notes a box fill sent as `id`. When the server finishes it ([`History::fill_done`]) it
    /// becomes a fill step; when it is refused it is nothing.
    pub fn sent_fill(&mut self, id: u32, spec: FillSpec) {
        self.track(id, Sent::Fill { spec });
    }

    /// Notes a paste sent as `id`. When the server finishes it ([`History::fill_done`]) it becomes
    /// a build-like step, undone by `Unbuild` with the number `id`; when it is refused it is nothing.
    pub fn sent_paste(&mut self, id: u32) {
        self.track(id, Sent::Paste);
    }

    /// The server finished the box fill or paste `id`, or the undo or redo of one (`FillDone`). A
    /// new fill becomes the newest undo step and clears redo, as an own change does; a new paste
    /// does too, as a build step. The answer to an undo moves a fill step to redo; the answer to a
    /// redo makes it the newest undo step again, under the new number. The answer to the undo of a
    /// paste drops it (no redo). A new fill or paste that wrote no cell (`changed` is 0) is no
    /// step: nothing to undo, and redo is left as it was. False when `id` is not a fill or paste
    /// this history tracks.
    pub fn fill_done(&mut self, id: u32, changed: u32) -> bool {
        let known = match self.sent.get(&id) {
            Some(Sent::Fill { .. } | Sent::Paste) => true,
            Some(Sent::Taken { step, .. }) => step.fill.is_some() || step.build.is_some(),
            _ => false,
        };
        if !known {
            return false;
        }
        match self.sent.remove(&id) {
            Some(Sent::Fill { spec }) => {
                if changed == 0 {
                    return true;
                }
                self.redo.clear();
                self.push_undo(Step {
                    entity: EntityId(0),
                    before: None,
                    after: None,
                    seq: 0,
                    build: Some(id),
                    fill: Some(spec),
                });
            }
            Some(Sent::Paste) => {
                if changed == 0 {
                    return true;
                }
                self.redo.clear();
                self.push_undo(Step {
                    entity: EntityId(0),
                    before: None,
                    after: None,
                    seq: 0,
                    build: Some(id),
                    fill: None,
                });
            }
            Some(Sent::Taken { step, .. }) if step.build.is_some() && step.fill.is_none() => {
                // the undo of a paste is answered as a fill's, and a paste has no redo: the step is gone
                self.flight = None;
            }
            Some(Sent::Taken { step, undo: true }) => {
                // the fill is undone: it can be redone, as the same box
                self.flight = None;
                self.redo.push_back(step);
            }
            Some(Sent::Taken { step, undo: false }) => {
                // the fill is redone under `id`: its undo names this number now. A redo that wrote
                // nothing is kept by the server for no undo, so it is no step here either
                self.flight = None;
                if changed > 0 {
                    self.push_undo(Step { build: Some(id), ..step });
                }
            }
            _ => {}
        }
        true
    }

    /// Whether an undo or redo is on its way.
    pub fn in_flight(&self) -> bool {
        self.flight.is_some()
    }

    /// Takes the newest step to undo (or to redo), numbered `id`, and returns the change that
    /// does it. None when there is nothing to take, or one is already on its way. The step
    /// waits with the edit until the server answers.
    pub fn take(&mut self, id: u32, undo: bool) -> Option<Command> {
        if self.flight.is_some() {
            return None;
        }
        loop {
            let newest = if undo { self.undo.back() } else { self.redo.back() }?;
            // a build step is taken by `take_build`, never as an entity change
            if newest.build.is_some() {
                return None;
            }
            let (from, to) = if undo {
                (newest.after.clone(), newest.before.clone())
            } else {
                (newest.before.clone(), newest.after.clone())
            };
            let command = transition(newest.entity, from, to, newest.seq);
            let step = if undo { self.undo.pop_back() } else { self.redo.pop_back() }?;
            // a step with nothing to send is dropped, so it cannot block the older steps behind it
            let Some(command) = command else { continue };
            self.track(id, Sent::Taken { step, undo });
            self.flight = Some(id);
            return Some(command);
        }
    }

    /// What the next undo (or redo) sends: an `Unbuild` for a build or fill step on the undo stack,
    /// the same box again for a fill step on the redo stack, or else the entity change
    /// [`History::take`] gives. Numbered `id` and waiting like [`History::take`] does.
    pub fn take_next(&mut self, id: u32, undo: bool) -> Option<Next> {
        if self.flight.is_some() {
            return None;
        }
        if undo {
            if let Some(build) = self.take_build(id) {
                return Some(Next::Unbuild(build));
            }
        } else if let Some(spec) = self.redo.back().and_then(|s| s.fill) {
            let step = self.redo.pop_back()?;
            self.track(id, Sent::Taken { step, undo: false });
            self.flight = Some(id);
            return Some(Next::Fill(spec));
        }
        self.take(id, undo).map(Next::Command)
    }

    /// The number of the Build the next undo would undo, if the newest step is a build step and
    /// nothing is on its way; it is then taken, numbered `id` (the `Unbuild`'s own number), and
    /// waits with the edit until the server answers. None otherwise: use [`History::take`]. A
    /// build step is only ever on the undo stack, so redo takes none.
    pub fn take_build(&mut self, id: u32) -> Option<u32> {
        if self.flight.is_some() {
            return None;
        }
        let build = self.undo.back()?.build?;
        let step = self.undo.pop_back()?;
        self.track(id, Sent::Taken { step, undo: true });
        self.flight = Some(id);
        Some(build)
    }

    /// The server applied edit `id`, now at `seq`. An own change becomes the newest undo step
    /// and clears redo, since a new change ends what could be redone. An undo or redo moves its
    /// step to the other stack. A Create that gave the entity a new id renames the steps that
    /// named the old one.
    pub fn done(&mut self, id: u32, entity: EntityId, seq: u64) {
        match self.sent.remove(&id) {
            Some(Sent::Own { before, after }) => {
                self.redo.clear();
                self.push_undo(Step { entity, before, after, seq, build: None, fill: None });
            }
            Some(Sent::Build { node }) => {
                self.redo.clear();
                self.push_undo(Step { entity: node, before: None, after: None, seq, build: Some(id), fill: None });
            }
            Some(Sent::Taken { step, .. }) if step.build.is_some() => {
                // the build is undone; there is no redo of a build, so the step is gone
                self.flight = None;
            }
            Some(Sent::Taken { step, undo }) => {
                self.flight = None;
                // the entity is at `seq` now, in the state the step took it to. On each stack, the
                // next step naming it must chain from that state (see `settle`). On the stack the
                // step came from, the newest step that names it is the one whose state this is,
                // so its seq is updated too, or its own undo or redo would be refused as Changed.
                if undo {
                    // undone: the entity is at `before`, and the step's redo leaves it at `after`
                    settle(&mut self.undo, step.entity, entity, &step.before, true);
                    stamp(&mut self.undo, entity, seq);
                    settle(&mut self.redo, step.entity, entity, &step.after, false);
                    self.redo.push_back(Step { entity, seq, ..step });
                } else {
                    // redone: the entity is at `after`, and the step's undo leaves it at `before`
                    settle(&mut self.redo, step.entity, entity, &step.after, false);
                    stamp(&mut self.redo, entity, seq);
                    settle(&mut self.undo, step.entity, entity, &step.before, true);
                    self.push_undo(Step { entity, seq, ..step });
                }
            }
            // a fill's or a paste's answer comes as `FillDone` (see `fill_done`), never as an entity's
            Some(Sent::Fill { .. }) | Some(Sent::Paste) | None => {}
        }
    }

    /// The server refused edit `id`. An own change is simply not a step. A refused undo or redo
    /// goes back on its stack only if the refusal may pass later ([`may_pass_later`]). Any other
    /// would be refused again, and left on top it would keep every older step out of reach, so
    /// it is dropped. Says what it did, so the page can be told which step went.
    pub fn refused(&mut self, id: u32, why: EntityWhy) -> Refusal {
        let Some(Sent::Taken { step, undo }) = self.sent.remove(&id) else { return Refusal::NoStep };
        self.flight = None;
        if !may_pass_later(why) {
            return Refusal::Dropped { undo };
        }
        if undo {
            self.push_undo(step);
        } else {
            self.redo.push_back(step);
        }
        Refusal::Kept
    }

    /// A new world: none of the author's steps or edits apply to it.
    pub fn clear(&mut self) {
        *self = History::default();
    }

    /// A reconnect to the same world. The server keeps a signed-in account's finished builds when
    /// it leaves and restores them under their numbers when it rejoins, so the build steps still
    /// undo (`Unbuild` names the number). Entity steps are dropped: their seqs are from the old
    /// link, which the new one cannot vouch for. Edits sent on the old link are forgotten, as an
    /// answer for them never comes. An undo or redo on its way goes back first (see
    /// [`History::link_lost`]), so a build undo lost with the link is still a step.
    pub fn keep_builds(&mut self) {
        self.link_lost();
        self.undo.retain(|s| s.build.is_some());
        self.redo.clear();
        self.sent.clear();
    }

    /// The link dropped while an undo or redo was on its way: its answer will not come, so the
    /// step goes back on its stack and the undo or redo can be tried again. If the server did
    /// apply it after all, the step's seq is stale and its next try is refused as Changed.
    pub fn link_lost(&mut self) {
        let Some(id) = self.flight.take() else { return };
        if let Some(Sent::Taken { step, undo }) = self.sent.remove(&id) {
            if undo {
                self.push_undo(step);
            } else {
                self.redo.push_back(step);
            }
        }
    }

    fn push_undo(&mut self, step: Step) {
        self.undo.push_back(step);
        while self.undo.len() > MAX_STEPS {
            self.undo.pop_front();
        }
    }

    /// Records an edit as sent and waiting. Past `MAX_SENT` the oldest is forgotten, so an answer
    /// lost with a dropped link cannot grow the map; if that edit was the undo or redo on its way,
    /// the flight is freed too, so the author is not left with Busy.
    fn track(&mut self, id: u32, what: Sent) {
        self.sent.insert(id, what);
        while self.sent.len() > MAX_SENT {
            let Some((&oldest, _)) = self.sent.first_key_value() else { break };
            self.sent.remove(&oldest);
            if self.flight == Some(oldest) {
                self.flight = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::entity::Spawn;

    fn at(x: f32) -> Component {
        Component::Spawn(Spawn { at: [x, 0.0, 0.0], yaw: 0.0 })
    }

    fn set(entity: u32, component: Component, seq: u64) -> Command {
        Command::Set { entity, component, expect: Some(seq), r#ref: None }
    }

    #[test]
    fn editor_undo_set_restores_the_before_value_and_redo_replays_it() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert_eq!(h.take(2, true), Some(set(4, at(1.0), 5)));
        assert!(h.in_flight());
        h.done(2, EntityId(4), 6);
        assert!(!h.in_flight());
        // the undone step waits on redo, at the seq the entity now has
        assert_eq!(h.take(3, false), Some(set(4, at(2.0), 6)));
        h.done(3, EntityId(4), 7);
        assert_eq!(h.take(4, true), Some(set(4, at(1.0), 7)));
    }

    #[test]
    fn editor_undo_create_is_undone_by_a_remove() {
        let mut h = History::default();
        h.sent_own(1, None, Some(at(3.0)));
        h.done(1, EntityId(9), 2);
        assert_eq!(h.take(2, true), Some(Command::Remove { entity: 9, expect: Some(2), r#ref: None }));
        h.done(2, EntityId(9), 3);
        // redo makes it again, under the id the server gives
        assert_eq!(h.take(3, false), Some(Command::Create { component: at(3.0), r#ref: None }));
    }

    #[test]
    fn editor_undo_remove_is_undone_by_a_create_of_the_component() {
        let mut h = History::default();
        h.sent_own(1, Some(at(4.0)), None);
        h.done(1, EntityId(7), 8);
        assert_eq!(h.take(2, true), Some(Command::Create { component: at(4.0), r#ref: None }));
        h.done(2, EntityId(11), 1);
        assert_eq!(h.take(3, false), Some(Command::Remove { entity: 11, expect: Some(1), r#ref: None }));
    }

    #[test]
    fn editor_undo_changed_drops_the_step() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        h.refused(2, EntityWhy::Changed);
        assert!(!h.in_flight());
        assert!(h.take(3, true).is_none());
        assert!(h.take(4, false).is_none());
    }

    #[test]
    fn editor_undo_other_refusal_keeps_the_step() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        h.refused(2, EntityWhy::Unavailable);
        assert_eq!(h.take(3, true), Some(set(4, at(1.0), 5)));
    }

    #[test]
    fn editor_undo_a_refusal_that_cannot_pass_drops_the_step_so_the_older_ones_are_reachable() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        // B removed an entity; its undo is a Create that brings it back under a new id
        h.sent_own(2, Some(at(3.0)), None);
        h.done(2, EntityId(6), 7);
        assert_eq!(h.take(3, true), Some(Command::Create { component: at(3.0), r#ref: None }));
        h.refused(3, EntityWhy::NotYours);
        assert!(!h.in_flight());
        // B can never be undone, so it is gone and A is the next undo
        assert_eq!(h.take(4, true), Some(set(4, at(1.0), 5)));
    }

    #[test]
    fn editor_undo_a_transient_refusal_keeps_the_step_on_top() {
        for why in [EntityWhy::TooFast, EntityWhy::Unavailable, EntityWhy::CantAfford, EntityWhy::TooFar, EntityWhy::Blocked] {
            let mut h = History::default();
            h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
            h.done(1, EntityId(4), 5);
            h.sent_own(2, Some(at(3.0)), None);
            h.done(2, EntityId(6), 7);
            assert!(h.take(3, true).is_some());
            h.refused(3, why);
            // it may pass later: it is still the newest undo
            assert_eq!(h.take(4, true), Some(Command::Create { component: at(3.0), r#ref: None }), "{why:?}");
        }
    }

    #[test]
    fn editor_undo_a_redo_refused_for_good_is_dropped_and_a_transient_one_kept() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        h.done(2, EntityId(4), 6);
        assert_eq!(h.take(3, false), Some(set(4, at(2.0), 6)));
        h.refused(3, EntityWhy::NotYours);
        assert!(h.take(4, false).is_none());
        assert!(h.take(5, true).is_none());

        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        h.done(2, EntityId(4), 6);
        assert_eq!(h.take(3, false), Some(set(4, at(2.0), 6)));
        h.refused(3, EntityWhy::Unavailable);
        assert_eq!(h.take(4, false), Some(set(4, at(2.0), 6)));
    }

    /// The row of each reason in the table of [`every_reason_is_classified`]. No wildcard: a new
    /// `EntityWhy` fails to compile here until it is given a row, so it cannot be left unclassified.
    fn row(why: EntityWhy) -> usize {
        match why {
            EntityWhy::NotYours => 0,
            EntityWhy::Outside => 1,
            EntityWhy::TooFar => 2,
            EntityWhy::TooMany => 3,
            EntityWhy::TooBig => 4,
            EntityWhy::Blocked => 5,
            EntityWhy::BadDest => 6,
            EntityWhy::NoSuchProp => 7,
            EntityWhy::CantAfford => 8,
            EntityWhy::TooFast => 9,
            EntityWhy::Changed => 10,
            EntityWhy::Unavailable => 11,
            EntityWhy::Invalid => 12,
            EntityWhy::NoSupport => 13,
            EntityWhy::NoSuchScript => 14,
        }
    }

    #[test]
    fn every_reason_is_classified() {
        let table: [(EntityWhy, bool); 15] = [
            (EntityWhy::NotYours, false),
            (EntityWhy::Outside, false),
            (EntityWhy::TooFar, true),
            (EntityWhy::TooMany, false),
            (EntityWhy::TooBig, false),
            (EntityWhy::Blocked, true),
            (EntityWhy::BadDest, false),
            (EntityWhy::NoSuchProp, false),
            (EntityWhy::CantAfford, true),
            (EntityWhy::TooFast, true),
            (EntityWhy::Changed, false),
            (EntityWhy::Unavailable, true),
            (EntityWhy::Invalid, false),
            (EntityWhy::NoSupport, false),
            (EntityWhy::NoSuchScript, false),
        ];
        for (i, (why, pass)) in table.iter().enumerate() {
            assert_eq!(row(*why), i, "{why:?} is listed in the wrong row");
            assert_eq!(may_pass_later(*why), *pass, "{why:?}");
        }
    }

    #[test]
    fn editor_undo_refusal_says_whether_the_step_was_kept_or_dropped() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        assert_eq!(h.refused(2, EntityWhy::NotYours), Refusal::Dropped { undo: true });
        assert_eq!(h.refused(9, EntityWhy::Blocked), Refusal::NoStep);
        h.sent_own(3, Some(at(1.0)), Some(at(2.0)));
        h.done(3, EntityId(4), 6);
        assert!(h.take(4, true).is_some());
        assert_eq!(h.refused(4, EntityWhy::CantAfford), Refusal::Kept);
        assert!(h.take(5, true).is_some());
        assert_eq!(h.refused(5, EntityWhy::Changed), Refusal::Dropped { undo: true });
    }

    #[test]
    fn editor_undo_refused_own_change_is_no_step() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.refused(1, EntityWhy::TooFar);
        assert!(h.take(2, true).is_none());
    }

    #[test]
    fn editor_undo_one_at_a_time() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        // a second undo while the first is on its way takes nothing
        assert!(h.take(3, true).is_none());
    }

    #[test]
    fn editor_undo_new_change_clears_redo() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        h.done(2, EntityId(4), 6);
        h.sent_own(3, Some(at(2.0)), Some(at(5.0)));
        h.done(3, EntityId(4), 7);
        assert!(h.take(4, false).is_none());
        assert_eq!(h.take(5, true), Some(set(4, at(2.0), 7)));
    }

    #[test]
    fn editor_undo_keeps_at_most_100_steps() {
        let mut h = History::default();
        for n in 0..(MAX_STEPS as u32 + 5) {
            h.sent_own(n + 1, Some(at(0.0)), Some(at(n as f32)));
            h.done(n + 1, EntityId(1), n as u64 + 1);
        }
        assert_eq!(h.undo.len(), MAX_STEPS);
        // the oldest five were dropped: the first one left is the sixth change
        assert_eq!(h.undo.front().map(|s| s.after.clone()), Some(Some(at(5.0))));
    }

    #[test]
    fn editor_undo_reset_clears_both_stacks_and_the_flight() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        h.clear();
        assert!(!h.in_flight());
        assert!(h.take(3, true).is_none());
        // an answer for an edit from before the reset is nothing
        h.done(2, EntityId(4), 6);
        assert!(h.undo.is_empty() && h.redo.is_empty());
    }

    #[test]
    fn editor_undo_stepping_back_keeps_the_seq_current() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        h.sent_own(2, Some(at(2.0)), Some(at(3.0)));
        h.done(2, EntityId(4), 6);
        // undo the newer change at seq 6; the older one is then at seq 7, so its undo expects 7
        assert_eq!(h.take(3, true), Some(set(4, at(2.0), 6)));
        h.done(3, EntityId(4), 7);
        assert_eq!(h.take(4, true), Some(set(4, at(1.0), 7)));
        h.done(4, EntityId(4), 8);
        // redo the older change at seq 8; the newer one is then at seq 9
        assert_eq!(h.take(5, false), Some(set(4, at(2.0), 8)));
        h.done(5, EntityId(4), 9);
        assert_eq!(h.take(6, false), Some(set(4, at(3.0), 9)));
    }

    #[test]
    fn editor_undo_recreated_id_is_remapped() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        h.sent_own(2, Some(at(2.0)), None);
        h.done(2, EntityId(4), 6);
        // undoing the removal makes the entity again as 9: the earlier Set now names 9
        assert_eq!(h.take(3, true), Some(Command::Create { component: at(2.0), r#ref: None }));
        h.done(3, EntityId(9), 1);
        assert_eq!(h.take(4, true), Some(set(9, at(1.0), 1)));
    }

    #[test]
    fn editor_undo_a_step_whose_neighbour_moved_on_is_not_undoable() {
        // this client sets entity 4 from X to Y; another client sets it to Z (not seen here);
        // this client sets it from Z to W and undoes that. The older step would set X over Z.
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        h.sent_own(2, Some(at(3.0)), Some(at(4.0)));
        h.done(2, EntityId(4), 7);
        assert_eq!(h.take(3, true), Some(set(4, at(3.0), 7)));
        h.done(3, EntityId(4), 8);
        assert!(h.take(4, true).is_none());
        // the undone change is still redoable, at the seq the entity now has
        assert_eq!(h.take(5, false), Some(set(4, at(4.0), 8)));
    }

    #[test]
    fn editor_undo_redo_drops_a_neighbour_that_does_not_chain() {
        let mut h = History::default();
        // two undone steps on entity 4. The redo taken first leaves the entity at 2, but the
        // step behind it expects it to start from 9, so that one cannot be redone safely
        h.redo.push_back(Step { entity: EntityId(4), before: Some(at(9.0)), after: Some(at(10.0)), seq: 3, build: None, fill: None });
        h.redo.push_back(Step { entity: EntityId(4), before: Some(at(1.0)), after: Some(at(2.0)), seq: 5, build: None, fill: None });
        assert_eq!(h.take(1, false), Some(set(4, at(2.0), 5)));
        h.done(1, EntityId(4), 6);
        assert!(h.redo.is_empty());
        assert_eq!(h.take(2, true), Some(set(4, at(1.0), 6)));
    }

    #[test]
    fn editor_undo_recreated_id_drops_steps_that_do_not_chain_from_it() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        // the removal was of 3: another client changed the entity from the 2 that step left
        h.sent_own(2, Some(at(3.0)), None);
        h.done(2, EntityId(4), 6);
        assert_eq!(h.take(3, true), Some(Command::Create { component: at(3.0), r#ref: None }));
        h.done(3, EntityId(9), 1);
        assert!(h.take(4, true).is_none());
        assert_eq!(h.take(5, false), Some(Command::Remove { entity: 9, expect: Some(1), r#ref: None }));
    }

    #[test]
    fn editor_undo_a_step_with_nothing_to_send_does_not_block_older_ones() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        h.sent_own(2, None, None);
        h.done(2, EntityId(7), 3);
        assert_eq!(h.take(3, true), Some(set(4, at(1.0), 5)));
        h.done(3, EntityId(4), 6);
        assert!(h.take(4, true).is_none());
    }

    #[test]
    fn editor_undo_link_lost_puts_the_step_back() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        h.link_lost();
        assert!(!h.in_flight());
        assert_eq!(h.take(3, true), Some(set(4, at(1.0), 5)));
    }

    #[test]
    fn editor_undo_unanswered_sends_are_capped() {
        let mut h = History::default();
        for n in 0..(MAX_SENT as u32 + 10) {
            h.sent_own(n + 1, None, Some(at(n as f32)));
        }
        assert_eq!(h.sent.len(), MAX_SENT);
        assert!(!h.sent.contains_key(&1));
        assert!(h.sent.contains_key(&(MAX_SENT as u32 + 10)));
    }

    #[test]
    fn editor_undo_a_finished_build_is_undone_by_unbuild_and_not_redoable() {
        let mut h = History::default();
        h.sent_build(2, EntityId(8));
        h.done(2, EntityId(8), 40);
        // an entity step taking it by `take` is not how a build is undone
        assert!(h.take(3, true).is_none());
        assert_eq!(h.take_build(3), Some(2));
        assert!(h.in_flight());
        h.done(3, EntityId(0), 90);
        assert!(!h.in_flight());
        // no redo of a build, and the step is gone
        assert!(h.take(4, false).is_none());
        assert!(h.take_build(4).is_none());
        assert!(h.undo.is_empty() && h.redo.is_empty());
    }

    #[test]
    fn editor_undo_a_build_and_an_entity_step_share_one_stack_in_order() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        h.sent_build(2, EntityId(4));
        h.done(2, EntityId(4), 6);
        h.sent_own(3, Some(at(2.0)), Some(at(3.0)));
        h.done(3, EntityId(4), 7);
        // newest first: the entity change, then the build, then the older entity change
        assert!(h.take_build(4).is_none(), "the newest step is an entity change");
        assert_eq!(h.take(4, true), Some(set(4, at(2.0), 7)));
        h.done(4, EntityId(4), 8);
        assert_eq!(h.take_build(5), Some(2));
        h.done(5, EntityId(0), 9);
        // the build step on the same node did not disturb the entity steps' chain
        assert_eq!(h.take(6, true), Some(set(4, at(1.0), 8)));
    }

    #[test]
    fn editor_undo_unbuild_refused_changed_drops_the_step_and_other_reasons_keep_it() {
        let mut h = History::default();
        h.sent_build(2, EntityId(8));
        h.done(2, EntityId(8), 40);
        assert_eq!(h.take_build(3), Some(2));
        h.refused(3, EntityWhy::Unavailable);
        assert!(!h.in_flight());
        assert_eq!(h.take_build(4), Some(2));
        // the server no longer keeps that build
        h.refused(4, EntityWhy::Changed);
        assert!(h.take_build(5).is_none());
    }

    #[test]
    fn editor_undo_a_refused_build_is_no_step_and_one_unbuild_at_a_time() {
        let mut h = History::default();
        h.sent_build(2, EntityId(8));
        h.refused(2, EntityWhy::TooFast);
        h.done(2, EntityId(8), 40);
        assert!(h.take_build(3).is_none(), "a refused build is not a step");
        h.sent_build(4, EntityId(8));
        h.done(4, EntityId(8), 50);
        h.sent_build(5, EntityId(8));
        h.done(5, EntityId(8), 60);
        assert_eq!(h.take_build(6), Some(5));
        assert!(h.take_build(7).is_none(), "one undo at a time");
    }

    #[test]
    fn editor_undo_a_new_build_clears_redo() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        h.done(2, EntityId(4), 6);
        h.sent_build(3, EntityId(4));
        h.done(3, EntityId(4), 7);
        assert!(h.take(4, false).is_none());
    }

    #[test]
    fn editor_undo_a_build_is_kept_across_a_rejoin() {
        // the server keeps the account's build when it leaves and restores it under the same
        // number on rejoin, so the Unbuild after the rejoin names the old build number
        let mut h = History::default();
        h.sent_build(2, EntityId(8));
        h.done(2, EntityId(8), 40);
        h.keep_builds();
        assert_eq!(h.take_build(3), Some(2));
        h.done(3, EntityId(0), 90);
        assert!(h.undo.is_empty() && h.redo.is_empty());
    }

    #[test]
    fn editor_undo_a_rejoin_drops_the_entity_steps_and_keeps_the_builds() {
        // entity steps carry seqs from the old connection, which the new one cannot trust
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        h.sent_build(2, EntityId(8));
        h.done(2, EntityId(8), 40);
        h.sent_own(3, Some(at(2.0)), Some(at(3.0)));
        h.done(3, EntityId(4), 6);
        assert!(h.take(4, true).is_some());
        h.done(4, EntityId(4), 7);
        assert_eq!(h.redo.len(), 1);
        h.keep_builds();
        assert_eq!(h.undo.len(), 1, "only the build step is left");
        assert!(h.redo.is_empty());
        assert!(h.take(5, true).is_none(), "no entity step is taken after a rejoin");
        assert_eq!(h.take_build(5), Some(2));
    }

    #[test]
    fn editor_undo_a_rejoin_forgets_the_edits_sent_on_the_old_link() {
        // an answer for an edit sent before the rejoin never comes; if one did, it is nothing
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.keep_builds();
        h.done(1, EntityId(4), 9);
        assert!(h.undo.is_empty() && h.redo.is_empty());
    }

    #[test]
    fn editor_undo_a_rejoin_during_a_build_undo_puts_it_back() {
        // the Unbuild was sent on the old link and its answer is lost: the build is still kept
        // on the server (a refused or applied answer would have settled it), so it is undoable again
        let mut h = History::default();
        h.sent_build(2, EntityId(8));
        h.done(2, EntityId(8), 40);
        assert_eq!(h.take_build(3), Some(2));
        h.keep_builds();
        assert!(!h.in_flight());
        assert_eq!(h.take_build(4), Some(2));
    }

    fn box_spec(block: u16) -> FillSpec {
        FillSpec { min: [0, 0, 0], max: [3, 1, 3], block, mode: FillMode::Solid }
    }

    #[test]
    fn editor_undo_a_finished_fill_is_undone_by_unbuild_and_is_redoable() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        assert!(h.fill_done(2, 1));
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        assert!(h.in_flight());
        // the Unbuild's answer is a FillDone under its number: the step moves to redo
        assert!(h.fill_done(3, 1));
        assert!(!h.in_flight());
        // redo sends the same box under a new number, which becomes a new step
        assert_eq!(h.take_next(4, false), Some(Next::Fill(box_spec(4))));
        assert!(h.fill_done(4, 1));
        assert_eq!(h.take_next(5, true), Some(Next::Unbuild(4)));
    }

    #[test]
    fn editor_undo_a_fill_is_never_taken_as_an_entity_change() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        h.fill_done(2, 1);
        assert!(h.take(3, true).is_none());
        assert!(h.take(3, false).is_none());
    }

    #[test]
    fn editor_undo_a_refused_fill_leaves_no_step() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        assert_eq!(h.refused(2, EntityWhy::TooBig), Refusal::NoStep);
        assert!(!h.fill_done(2, 1));
        assert!(h.take_next(3, true).is_none());
    }

    #[test]
    fn editor_undo_a_refused_fill_undo_is_dropped_or_kept_as_for_a_build() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        h.fill_done(2, 1);
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        assert_eq!(h.refused(3, EntityWhy::Changed), Refusal::Dropped { undo: true });
        assert!(h.take_next(4, false).is_none());

        h.sent_fill(5, box_spec(7));
        h.fill_done(5, 1);
        assert_eq!(h.take_next(6, true), Some(Next::Unbuild(5)));
        assert_eq!(h.refused(6, EntityWhy::Unavailable), Refusal::Kept);
        assert_eq!(h.take_next(7, true), Some(Next::Unbuild(5)));
    }

    #[test]
    fn editor_undo_a_new_fill_clears_redo() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        h.fill_done(2, 1);
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        assert!(h.fill_done(3, 1));
        h.sent_fill(4, box_spec(9));
        h.fill_done(4, 1);
        assert!(h.take_next(5, false).is_none());
        assert_eq!(h.take_next(6, true), Some(Next::Unbuild(4)));
    }

    #[test]
    fn editor_undo_a_fill_and_an_entity_change_keep_their_order() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        h.sent_fill(2, box_spec(4));
        h.fill_done(2, 1);
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        assert!(h.fill_done(3, 1));
        assert_eq!(h.take_next(4, true), Some(Next::Command(set(4, at(1.0), 5))));
    }

    #[test]
    fn editor_undo_link_lost_during_a_fill_undo_puts_it_back() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        h.fill_done(2, 1);
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        h.link_lost();
        assert!(!h.in_flight());
        assert_eq!(h.take_next(4, true), Some(Next::Unbuild(2)));
    }

    #[test]
    fn editor_undo_link_lost_during_a_fill_redo_puts_it_back() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        h.fill_done(2, 1);
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        assert!(h.fill_done(3, 1));
        assert_eq!(h.take_next(4, false), Some(Next::Fill(box_spec(4))));
        h.link_lost();
        assert_eq!(h.take_next(5, false), Some(Next::Fill(box_spec(4))));
    }

    #[test]
    fn editor_undo_a_fill_is_kept_across_a_rejoin_like_a_build() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        h.fill_done(2, 1);
        h.keep_builds();
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
    }

    #[test]
    fn editor_undo_a_fill_that_changed_nothing_is_no_step() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        h.sent_fill(2, box_spec(4));
        // answered, but it wrote no cell: the undo on top is still the entity change
        assert!(h.fill_done(2, 0));
        assert_eq!(h.take_next(3, true), Some(Next::Command(set(4, at(1.0), 5))));
    }

    #[test]
    fn editor_undo_paste_finished_is_undone_by_unbuild_and_not_redoable() {
        let mut h = History::default();
        h.sent_paste(2);
        assert!(h.fill_done(2, 3));
        assert_eq!(h.depths().undo, 1);
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        assert!(h.in_flight());
        // the Unbuild is answered as a fill's undo: the paste is dropped, not moved to redo
        assert!(h.fill_done(3, 3));
        assert!(!h.in_flight());
        assert_eq!(h.depths().undo, 0);
        assert_eq!(h.depths().redo, 0);
        assert!(h.take_next(4, false).is_none());
        assert!(h.take_next(5, true).is_none());
    }

    #[test]
    fn editor_undo_paste_undo_answered_as_entity_change_also_drops_it() {
        let mut h = History::default();
        h.sent_paste(2);
        h.fill_done(2, 3);
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        h.done(3, EntityId(0), 90);
        assert!(!h.in_flight());
        assert_eq!(h.depths().undo, 0);
        assert_eq!(h.depths().redo, 0);
    }

    #[test]
    fn editor_undo_paste_that_changed_nothing_is_no_step() {
        let mut h = History::default();
        h.sent_own(1, Some(at(1.0)), Some(at(2.0)));
        h.done(1, EntityId(4), 5);
        h.sent_paste(2);
        assert!(h.fill_done(2, 0));
        assert_eq!(h.depths().undo, 1);
        assert_eq!(h.take_next(3, true), Some(Next::Command(set(4, at(1.0), 5))));
    }

    #[test]
    fn editor_undo_paste_refused_leaves_no_step() {
        let mut h = History::default();
        h.sent_paste(2);
        assert_eq!(h.refused(2, EntityWhy::NotYours), Refusal::NoStep);
        assert!(!h.fill_done(2, 1));
        assert!(h.take_next(3, true).is_none());
        assert_eq!((h.depths().undo, h.depths().redo), (0, 0));
    }

    #[test]
    fn editor_undo_paste_refused_undo_is_dropped_or_kept_as_for_a_build() {
        let mut h = History::default();
        h.sent_paste(2);
        h.fill_done(2, 3);
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        assert_eq!(h.refused(3, EntityWhy::Changed), Refusal::Dropped { undo: true });
        assert_eq!((h.depths().undo, h.depths().redo), (0, 0));

        h.sent_paste(5);
        h.fill_done(5, 3);
        assert_eq!(h.take_next(6, true), Some(Next::Unbuild(5)));
        assert_eq!(h.refused(6, EntityWhy::Unavailable), Refusal::Kept);
        assert_eq!(h.take_next(7, true), Some(Next::Unbuild(5)));
    }

    #[test]
    fn editor_undo_paste_new_paste_clears_redo() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        h.fill_done(2, 1);
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        assert!(h.fill_done(3, 1));
        assert_eq!(h.depths().redo, 1);
        h.sent_paste(4);
        assert!(h.fill_done(4, 2));
        assert_eq!(h.depths().redo, 0);
        assert!(h.take_next(5, false).is_none());
        assert_eq!(h.take_next(6, true), Some(Next::Unbuild(4)));
    }

    #[test]
    fn editor_undo_a_redo_that_changed_nothing_is_no_step() {
        let mut h = History::default();
        h.sent_fill(2, box_spec(4));
        assert!(h.fill_done(2, 1));
        assert_eq!(h.take_next(3, true), Some(Next::Unbuild(2)));
        assert!(h.fill_done(3, 1));
        assert_eq!(h.take_next(4, false), Some(Next::Fill(box_spec(4))));
        // someone filled the box meanwhile: the redo writes nothing, and the server keeps nothing
        assert!(h.fill_done(4, 0));
        assert!(!h.in_flight());
        assert_eq!(h.take_next(5, true), None);
    }

    #[test]
    fn editor_undo_link_lost_puts_a_build_back() {
        let mut h = History::default();
        h.sent_build(2, EntityId(8));
        h.done(2, EntityId(8), 40);
        assert_eq!(h.take_build(3), Some(2));
        h.link_lost();
        assert!(!h.in_flight());
        assert_eq!(h.take_build(4), Some(2));
    }
}

#[cfg(test)]
mod purchases {
    //! A portal the directory charged is keyed; putting one back (undo of its Remove, redo of its
    //! Create) is a new purchase, so the Create goes without the key. The depths the page's
    //! buttons read say which next step would take a paid portal (see [`Depths`]).
    use super::*;
    use vox_core::entity::{Axis, Dest, Portal, Spawn};

    fn portal(key: Option<i64>) -> Component {
        Component::Portal(Portal {
            name: "door".into(),
            at: [3.5, 0.0, 2.5],
            axis: Axis::X,
            size: [8.0, 12.0],
            yaw: 0.0,
            level: "test".into(),
            to: Dest::World { world: "yard".into() },
            key,
        })
    }

    fn spawn(x: f32) -> Component {
        Component::Spawn(Spawn { at: [x, 0.0, 0.0], yaw: 0.0 })
    }

    fn create(component: Component) -> Command {
        Command::Create { component, r#ref: None }
    }

    #[test]
    fn editor_undo_of_a_remove_recreates_a_keyed_portal_without_its_key() {
        let mut h = History::default();
        h.sent_own(1, Some(portal(Some(7))), None);
        h.done(1, EntityId(4), 5);
        assert_eq!(h.take(2, true), Some(create(portal(None))));
    }

    #[test]
    fn editor_redo_of_a_create_of_a_keyed_portal_is_a_new_purchase() {
        let mut h = History::default();
        h.sent_own(1, None, Some(portal(Some(100))));
        h.done(1, EntityId(4), 5);
        assert_eq!(h.take(2, true), Some(Command::Remove { entity: 4, expect: Some(5), r#ref: None }));
        h.done(2, EntityId(4), 6);
        assert_eq!(h.take(3, false), Some(create(portal(None))));
        h.done(3, EntityId(9), 11);
        // the redone portal is keyed again by the directory: its undo removes it
        assert_eq!(h.take(4, true), Some(Command::Remove { entity: 9, expect: Some(11), r#ref: None }));
    }

    #[test]
    fn editor_an_unkeyed_portal_is_put_back_as_it_was() {
        let mut h = History::default();
        h.sent_own(1, None, Some(portal(None)));
        h.done(1, EntityId(4), 5);
        assert_eq!(h.take(2, true), Some(Command::Remove { entity: 4, expect: Some(5), r#ref: None }));
        h.done(2, EntityId(4), 6);
        assert_eq!(h.take(3, false), Some(create(portal(None))));
    }

    #[test]
    fn editor_other_entities_and_keyed_sets_are_untouched() {
        let mut h = History::default();
        h.sent_own(1, None, Some(spawn(2.0)));
        h.done(1, EntityId(4), 5);
        assert_eq!(h.take(2, true), Some(Command::Remove { entity: 4, expect: Some(5), r#ref: None }));
        h.done(2, EntityId(4), 6);
        assert_eq!(h.take(3, false), Some(create(spawn(2.0))));
        // a keyed portal moved (a Set) keeps its key: the directory's key is not the page's to drop
        let mut h = History::default();
        h.sent_own(1, Some(portal(Some(5))), Some(Component::Portal(Portal { at: [4.5, 0.0, 2.5], ..match portal(Some(5)) { Component::Portal(p) => p, _ => unreachable!() } })));
        h.done(1, EntityId(4), 5);
        assert!(matches!(h.take(2, true), Some(Command::Set { entity: 4, expect: Some(5), .. })));
    }

    #[test]
    fn editor_the_server_key_is_learned_for_a_new_portal() {
        let mut h = History::default();
        h.sent_own(1, None, Some(portal(None)));
        h.applied_as(1, &portal(Some(100)));
        h.done(1, EntityId(4), 5);
        assert!(h.depths().undo_takes_back);
        assert_eq!(h.take(2, true), Some(Command::Remove { entity: 4, expect: Some(5), r#ref: None }));
        h.done(2, EntityId(4), 6);
        assert!(h.depths().redo_buys);
    }

    /// The depths with no paid next step, and the given stack sizes.
    fn plain(undo: u32, redo: u32) -> Depths {
        Depths { undo, redo, undo_buys: false, undo_takes_back: false, redo_buys: false, redo_takes_back: false }
    }

    /// The portal as the move leaves it: the same portal, moved.
    fn moved(key: Option<i64>) -> Component {
        match portal(key) {
            Component::Portal(p) => Component::Portal(Portal { at: [4.5, 0.0, 2.5], ..p }),
            _ => unreachable!("portal() is a portal"),
        }
    }

    #[test]
    fn editor_depths_count_the_stacks_and_flag_the_paid_next_step() {
        let mut h = History::default();
        assert_eq!(h.depths(), plain(0, 0));
        h.sent_own(1, None, Some(spawn(1.0)));
        h.done(1, EntityId(4), 5);
        assert_eq!(h.depths(), plain(1, 0));
        h.sent_own(2, None, Some(portal(Some(100))));
        h.done(2, EntityId(6), 7);
        // undoing the purchase takes the keyed portal back: a refund only in its first minute
        assert_eq!(h.depths(), Depths { undo_takes_back: true, ..plain(2, 0) });
        assert!(h.take(3, true).is_some());
        h.done(3, EntityId(6), 8);
        // the portal is gone; its redo puts it back as a new purchase
        assert_eq!(h.depths(), Depths { redo_buys: true, ..plain(1, 1) });
    }

    #[test]
    fn editor_depths_read_a_removed_keyed_portal_as_a_buy_on_undo() {
        // the Remove of a keyed portal: its undo is a Create of it, a new purchase
        let mut h = History::default();
        h.sent_own(1, Some(portal(Some(7))), None);
        h.done(1, EntityId(4), 5);
        assert_eq!(h.depths(), Depths { undo_buys: true, ..plain(1, 0) });
        assert!(h.take(2, true).is_some());
        h.done(2, EntityId(9), 6);
        // its redo is the Remove again, which refunds only in the first minute
        assert_eq!(h.depths(), Depths { redo_takes_back: true, ..plain(0, 1) });
    }

    #[test]
    fn editor_depths_read_the_top_step_only_and_a_build_is_no_paid_step() {
        let mut h = History::default();
        h.sent_own(1, None, Some(portal(Some(100))));
        h.done(1, EntityId(4), 5);
        h.sent_build(2, EntityId(8));
        h.done(2, EntityId(8), 40);
        // the build is on top: nothing paid is next, though the portal below is keyed
        assert_eq!(h.depths(), plain(2, 0));
    }

    #[test]
    fn editor_depths_drop_with_a_reset_and_an_unkeyed_redo_is_not_paid() {
        let mut h = History::default();
        h.sent_own(1, None, Some(portal(None)));
        h.done(1, EntityId(4), 5);
        assert!(h.take(2, true).is_some());
        h.done(2, EntityId(4), 6);
        assert_eq!(h.depths(), plain(0, 1));
        h.clear();
        assert_eq!(h.depths(), plain(0, 0));
    }

    #[test]
    fn editor_a_redone_purchase_gives_its_steps_the_new_key() {
        // create (the directory keys it 100), move it, undo both, redo the create: the directory
        // keys the new portal 200, so the move's redo must carry 200 (a Set with 100 is refused)
        let mut h = History::default();
        h.sent_own(1, None, Some(portal(None)));
        h.applied_as(1, &portal(Some(100)));
        h.done(1, EntityId(4), 5);
        h.sent_own(2, Some(portal(Some(100))), Some(moved(Some(100))));
        h.done(2, EntityId(4), 6);
        assert_eq!(h.take(3, true), Some(Command::Set { entity: 4, component: portal(Some(100)), expect: Some(6), r#ref: None }));
        h.done(3, EntityId(4), 7);
        assert_eq!(h.take(4, true), Some(Command::Remove { entity: 4, expect: Some(7), r#ref: None }));
        h.done(4, EntityId(4), 8);
        assert_eq!(h.take(5, false), Some(create(portal(None))));
        h.applied_as(5, &portal(Some(200)));
        h.done(5, EntityId(9), 11);
        assert_eq!(h.take(6, false), Some(Command::Set { entity: 9, component: moved(Some(200)), expect: Some(11), r#ref: None }));
        h.done(6, EntityId(9), 12);
        assert_eq!(h.take(7, true), Some(Command::Set { entity: 9, component: portal(Some(200)), expect: Some(12), r#ref: None }));
    }
}
