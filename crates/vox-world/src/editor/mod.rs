//! The in-world editor: the edit mode a player turns on in a world they may change. It is
//! made of the [`bridge`] (the messages between the page and the client), the [`camera`] (the
//! edit flight and fly-to), picking, the ghosts and the gizmos (the handles that move, turn and
//! resize the selection), and undo and redo of the author's own changes ([`undo`]).
//!
//! [`EditorPlugin`] is added only when the client starts in edit mode. Its systems take the
//! page's commands from [`EditorInbox`], send the entity changes to the server, and put what
//! the page must hear (the world, the entities as they change, refusals, edits done) in
//! [`EditorOutbox`]. The page side (the window callbacks) is vox-client's, which moves the two
//! queues. The editor is a page feature: only the browser client adds it.
//!
//! # Telling the page an edit is done
//!
//! The server answers every Put or Remove it applies with [`ToClient::EntityDone`] (the edit's
//! number, the entity and the seq of the change), to the sender only, and every one it refuses
//! with [`ToClient::EntityRefused`]. An edit sent with a `ref` is tracked by its client number:
//! the echo becomes [`Event::Done`] or [`Event::Refused`] with that `ref`, and the edit is
//! forgotten (except after `Unavailable`, which keeps it so the page's retry reuses the number).

pub mod bridge;
pub mod camera;
pub mod fill;
pub mod gizmo;
pub mod ghost;
pub mod node;
pub mod paste;
pub mod pick;
pub mod slice;
pub mod template;
pub mod trigger;
pub mod undo;
pub mod view;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bevy::prelude::*;
use crate::client::HAND_REQUESTS;
use vox_core::entity::{Component, EntityId, EntityWhy};
use vox_core::wire::ToServer;
use vox_core::world::Cell;

use bridge::{Brush, Change, Command, Event, FillChoice, Tool, ViewChoice};
use undo::{FillSpec, Next};

use crate::client::{WorldClient, receive};
use crate::entities::WorldEntities;

/// Commands from the page, not yet acted on this frame.
#[derive(Resource, Default)]
pub struct EditorInbox(pub Vec<Command>);

/// Events for the page, to be sent this frame.
#[derive(Resource, Default)]
pub struct EditorOutbox(pub Vec<Event>);

/// Most edits tracked (by `ref`) at once; the oldest is forgotten past this.
const MAX_TRACKED: usize = 256;

/// An edit the page numbered, from sending to done or refused.
#[derive(Clone, Debug, PartialEq)]
struct Tracked {
    /// the page's `ref`
    page: u32,
    /// the client's number for it, kept across a retry so the server sees one edit
    id: u32,
    /// refused as Unavailable: the next command with this `ref` is a retry
    unavailable: bool,
}

/// What a command's `ref` says about how to send it.
#[derive(Debug, PartialEq)]
enum Slot {
    /// a new edit, with this client number
    Fresh(u32),
    /// a retry after `Unavailable`: the same number as before
    Again(u32),
    /// the same `ref` is still in flight: nothing to send, its answer is coming
    InFlight,
    /// every tracked edit is waiting for its retry, so none can be forgotten for this one: it is
    /// refused as Unavailable and the page tries again
    Full,
}

/// What the clipboard holds: the copied box's size and how many of its cells are not air. The
/// cells stay on the server (docs/design/copy-paste.md, section 2); the page only shows these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipInfo {
    pub size: [u8; 3],
    pub solid: u32,
}

/// What the editor holds: the tool, the block to paint with, the selection, a camera request
/// for the next step to take, the number the next server message carries, what the page has
/// been told of the entities, and the edits it is waiting on.
#[derive(Resource, Default)]
pub struct EditorState {
    pub tool: Option<Tool>,
    pub block: Option<String>,
    /// the catalogue prop the prop tool places (its version hash), chosen on the page
    pub prop: Option<[u8; 16]>,
    /// how a box fill writes its cells, and the block a Replace takes (a block of this world's
    /// palette, `None` when the page named none)
    pub fill_mode: FillChoice,
    pub fill_from: Option<u16>,
    /// the Blocks tool's brush size
    pub brush: Brush,
    /// a `Fill` from the page, taken by the Box tool with the page's `ref` for it (the outer
    /// `Option` is whether one is waiting)
    pub fill_request: Option<Option<u32>>,
    /// the page's `ref` for each box fill sent and not yet answered, by the client's number
    fill_refs: BTreeMap<u32, u32>,
    /// the box fills sent and not yet answered, by the client's number (the Box tool waits on them)
    fills_out: BTreeSet<u32>,
    /// the scripts the page sent and the world has not answered, by the client's number
    scripts_out: BTreeSet<u32>,
    /// the answers to `fills_out` since the Box tool last looked: the number, and true when the fill
    /// was finished (false when it was refused). Taken by the Box tool each frame.
    pub(crate) fill_answers: Vec<(u32, bool)>,
    /// a `Copy` from the page, taken by the Box tool with the page's `ref` for it (as `fill_request`)
    pub copy_request: Option<Option<u32>>,
    /// a `Paste` from the page, taken by the paste tool with the page's `ref` for it
    pub paste_request: Option<Option<u32>>,
    /// a `SaveTemplate` from the page, taken and sent by the box tool's system (`template::send_save`)
    pub save_request: Option<template::SaveRequest>,
    /// the template saves sent and not yet answered, by the client's number
    saves_out: BTreeSet<u32>,
    /// the clipboard, as the world last said it (None: nothing copied in this connection)
    pub clip: Option<ClipInfo>,
    /// the options the next paste uses, as the page set them (`PasteMode`)
    pub paste_turn: u8,
    pub paste_mirror: bool,
    pub paste_air: bool,
    /// the copies sent and not yet answered, by the client's number
    copies_out: BTreeSet<u32>,
    pub selected: Option<u32>,
    /// an entity the camera should fly to; taken by the edit camera
    pub fly_to: Option<u32>,
    /// the id of the next Put or Remove sent. It starts at the session base (see
    /// [`session_base`]) and counts up, across reconnects: the directory keys a portal request by
    /// it, so a number is not given to a second purchase in a session. Past the top it wraps back
    /// to the base (see `fresh_id`). 0 is never used (it stands for "no command")
    pub next_id: u32,
    /// the first number of the session, where the count wraps back to (see [`session_base`])
    base: u32,
    /// the author's own changes as undo steps, and the undo or redo on its way
    history: undo::History,
    /// the selected node's preview (see [`node`])
    pub(crate) preview: node::Preview,
    /// the seq of each entity as the page last heard it
    sent: BTreeMap<EntityId, u64>,
    /// the world has said Ready: nothing is reported to the page before it, so the first report
    /// after it is the whole list (every entity arrives before Ready)
    live: bool,
    /// Ready just came: the next change report is a full snapshot, even when empty
    snapshot_due: bool,
    /// edits sent with a `ref`, oldest first
    tracked: VecDeque<Tracked>,
    /// the others in the world as the page was last told (None: not told since the last world)
    present_sent: Option<Vec<String>>,
    /// whether the page was last told the link is up (None: not told yet). Kept across worlds:
    /// the link outlives a Welcome.
    link_sent: Option<bool>,
    /// the undo and redo depths as the page was last told (None: not told since the last world)
    history_sent: Option<undo::Depths>,
    /// the world the last Welcome named (None: none yet). A Welcome naming it again is a
    /// reconnect, which keeps the author's build undo (see `reset`).
    last_world: Option<String>,
    /// this frame's click captured the mouse (set by `client::controls`, which runs first):
    /// that click is not a pick. Cleared at the start of each frame's controls.
    pub pointer_claimed: bool,
}

impl EditorState {
    /// Whether the fill sent as `id` still waits for its answer.
    pub fn fill_pending(&self, id: u32) -> bool {
        self.fills_out.contains(&id) || self.fill_answers.iter().any(|a| a.0 == id)
    }

    /// A Welcome into `world`: what the page heard and what it waits on is about the last world,
    /// so forget it. The entities arrive again and are all reported as new. Edits still in flight
    /// are dropped without a refusal: the page drops its pending refs on `ready`, so there is
    /// nobody left to tell. The author's undo is kept only for a reconnect to the same world (its
    /// builds, which the server restores under their numbers, see `History::keep_builds`); any
    /// other world forgets it.
    pub(crate) fn reset(&mut self, world: &str) {
        self.sent.clear();
        self.tracked.clear();
        if self.last_world.as_deref() == Some(world) {
            self.history.keep_builds();
        } else {
            self.history.clear();
        }
        self.last_world = Some(world.to_string());
        self.preview.clear();
        self.live = false;
        self.snapshot_due = false;
        // the last world's players are gone; the page hears the new world's list (even when empty)
        self.present_sent = None;
        // the page's undo and redo depths are told again for the new history
        self.history_sent = None;
        // a block chosen in one world is not carried into another
        self.block = None;
        // a prop chosen in one world's catalogue is not carried into another
        self.prop = None;
        // the selection and a pending fly-to name entities of the last world
        self.selected = None;
        self.fly_to = None;
        // a fill's block is a palette id of the last world; a fill in flight is forgotten with
        // its refs, as the page drops its pending refs on `ready`
        self.fill_from = None;
        self.fill_request = None;
        self.fill_refs.clear();
        self.fills_out.clear();
        self.scripts_out.clear();
        self.fill_answers.clear();
        // a clipboard lives on one connection: the server forgets it on every Welcome, so does the client
        self.clip = None;
        self.paste_turn = 0;
        self.paste_mirror = false;
        self.paste_air = false;
        self.copy_request = None;
        self.save_request = None;
        self.saves_out.clear();
        self.paste_request = None;
        self.copies_out.clear();
    }

    /// The world says it has sent everything it has: tell the page the whole list next.
    pub(crate) fn ready(&mut self) {
        self.live = true;
        self.snapshot_due = true;
    }

    /// A state whose numbers start at `base` and wrap back to it.
    pub(crate) fn with_base(base: u32) -> Self {
        Self { next_id: base, base, ..Default::default() }
    }

    /// The next number for an edit. The numbers from the base up to `HAND_REQUESTS - 1` are the
    /// editor's: a refusal at or above `HAND_REQUESTS` is a prop in hand, which the client gives
    /// to its own refusal path (`hand_refused`) and not to the editor. So the count never reaches
    /// it: past the top it wraps back to the base, and it never gives 0.
    fn fresh_id(&mut self) -> u32 {
        let base = self.base.clamp(1, HAND_REQUESTS - 1);
        let id = if (base..HAND_REQUESTS).contains(&self.next_id) { self.next_id } else { base };
        self.next_id = if id + 1 < HAND_REQUESTS { id + 1 } else { base };
        id
    }

    /// Decides the client number for an entity command and starts tracking it when the page
    /// gave it a `ref`. A `ref` seen before and refused as Unavailable is a retry: same number.
    fn slot(&mut self, page: Option<u32>) -> Slot {
        let Some(page) = page else { return Slot::Fresh(self.fresh_id()) };
        if let Some(t) = self.tracked.iter_mut().find(|t| t.page == page) {
            if !t.unavailable {
                return Slot::InFlight;
            }
            t.unavailable = false;
            return Slot::Again(t.id);
        }
        if self.tracked.len() >= MAX_TRACKED {
            // an unavailable edit keeps its number for its retry, so it is never the one forgotten
            let Some(i) = self.tracked.iter().position(|t| !t.unavailable) else {
                return Slot::Full;
            };
            self.tracked.remove(i);
        }
        let id = self.fresh_id();
        self.tracked.push_back(Tracked { page, id, unavailable: false });
        Slot::Fresh(id)
    }

    /// The event for a refusal of the edit numbered `id`. Unavailable keeps the edit tracked, so
    /// the page's retry reuses its number; any other reason ends it. An undo or redo whose step
    /// was dropped says so in the text, so the author knows which step is gone and why.
    pub(crate) fn refused(&mut self, id: u32, why: EntityWhy) -> Event {
        // a script the page sent is refused to the page as a script, not as an edit
        if self.scripts_out.remove(&id) {
            return Event::ScriptRefused { why: format!("{why:?}"), message: why.to_string() };
        }
        let text = match self.history.refused(id, why) {
            undo::Refusal::Dropped { undo } => {
                format!("{} step dropped: {why}", if undo { "undo" } else { "redo" })
            }
            undo::Refusal::Kept | undo::Refusal::NoStep => why.to_string(),
        };
        if self.fills_out.remove(&id) {
            self.fill_answers.push((id, false));
        }
        // a refused copy is no clipboard; its page ref is kept apart, as a fill's is
        self.copies_out.remove(&id);
        self.saves_out.remove(&id);
        // a box fill is not tracked with the entity edits: its page ref is kept apart
        let mut page = self.fill_refs.remove(&id);
        if let Some(i) = self.tracked.iter().position(|t| t.id == id) {
            page = Some(self.tracked[i].page);
            if why == EntityWhy::Unavailable {
                self.tracked[i].unavailable = true;
            } else {
                self.tracked.remove(i);
            }
        }
        Event::Refused { id, r#ref: page, why: format!("{why:?}"), text }
    }

    /// The server applied edit `id` as `now` (see `undo::History::applied_as`).
    pub(crate) fn applied_as(&mut self, id: u32, now: &Component) {
        self.history.applied_as(id, now);
    }

    /// The server applied the edit numbered `id`: the page's `Done` for it, if the page gave it
    /// a `ref` (an edit without one, or one forgotten, has nobody waiting). The edit is
    /// forgotten.
    pub(crate) fn done(&mut self, id: u32, entity: EntityId, seq: u64) -> Option<Event> {
        self.history.done(id, entity, seq);
        let i = self.tracked.iter().position(|t| t.id == id)?;
        let t = self.tracked.remove(i)?;
        Some(Event::Done { r#ref: t.page, entity: entity.0, seq })
    }

    /// The world kept the script numbered `id` (`ToClient::ScriptDone`): the page's `ScriptDone`, with
    /// its name. None for an id this client did not send a script under.
    pub(crate) fn script_done(&mut self, id: u32, hash: [u8; 16]) -> Option<Event> {
        self.scripts_out.remove(&id).then_some(Event::ScriptDone { hash })
    }

    /// The server finished the box fill (or the undo or redo of one) numbered `id`. The history
    /// keeps it (see `History::fill_done`); the page hears `FillDone` with the `ref` it was sent
    /// under, if any. None for an id this client does not track.
    pub(crate) fn fill_done(&mut self, id: u32, changed: u32, left: u32) -> Option<Event> {
        if !self.history.fill_done(id, changed) {
            return None;
        }
        if self.fills_out.remove(&id) {
            self.fill_answers.push((id, true));
        }
        let page = self.fill_refs.remove(&id);
        Some(Event::FillDone { r#ref: page, changed, left })
    }
}

/// The editor's systems, so the page's callbacks can run before and after them.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct EditorSystems;

/// Adds the editor. Add it only in edit mode: without it there are no queues and nothing is
/// sent to the page.
pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EditorInbox>()
            .init_resource::<EditorOutbox>()
            .insert_resource(EditorState::with_base(session_base()))
            .init_resource::<camera::EditFly>()
            .init_resource::<view::EditorView>()
            .init_resource::<slice::EditorSlice>()
            .init_resource::<gizmo::GizmoDrag>()
            .init_resource::<fill::BoxTool>()
            .init_resource::<paste::PasteTool>()
            .add_systems(Update, (apply_commands, send_changes, send_presence, send_depths).chain().in_set(EditorSystems).after(receive))
            .add_systems(Update, camera::fly_to.after(EditorSystems).before(crate::client::controls))
            // the editor's view: started when the world is ready, then fed the pointer and keys before
            // the controls, which leave the body alone while it is on
            .add_systems(Update, (view::start_view, view::play_key, view::view_input).chain().after(EditorSystems).before(crate::client::controls))
            // the layer slice: its keys after the view has moved the focus, and its layer copied to the
            // client before the controls read the pointer's ray
            .add_systems(Update, (slice::slice_keys, slice::sync_pick_top).chain().after(view::view_input).before(crate::client::controls))
            // what the page mirrors from the keys: the slice, the view's mode and play mode
            .add_systems(Update, (report_slice, report_view).after(EditorSystems).after(view::view_input).after(slice::slice_keys).after(view::play_key))
            .add_systems(Update, slice::draw_grid)
            // the slice's height into the block and fluid materials, after the slice has been set this frame
            .add_systems(Update, slice::apply_slice.after(slice::slice_keys).after(view::view_input))
            // after the controls, so the click that captures the mouse is known (pointer_claimed)
            // gizmos before the pick, so a press on a handle claims the click and is not a pick
            .add_systems(Update, gizmo::gizmo.after(EditorSystems).after(crate::client::controls).before(pick::select))
            .add_systems(Update, pick::select.after(EditorSystems).after(crate::client::controls))
            // the Box tool takes the click (its press is `pointer_claimed`-checked), so it runs after the controls
            .add_systems(Update, fill::box_tool.after(EditorSystems).after(crate::client::controls))
            // the Paste tool's spot is set by the same click, so it runs after the controls too
            .add_systems(Update, paste::paste_tool.after(EditorSystems).after(crate::client::controls))
            .add_systems(Update, ghost::ghost.after(EditorSystems).after(crate::client::controls))
            .add_systems(Update, (node::outlines, node::paint_outlines, trigger::outlines, node::node_preview).after(EditorSystems));
    }
}

/// The first edit number of a page's session: a random number rather than 1, so a page reloaded
/// after a purchase does not number its edits as the last page did. The directory keys a portal
/// request by the world, the account and this number, and answers a repeat with the first answer,
/// so a new purchase under a used number would be given that old portal. It is in
/// `1..HAND_REQUESTS - 2^24`: the numbers above the base have room to count up from it before the
/// count wraps back (see `fresh_id`), and the top of the range is the props in hand's. Without
/// random numbers the session starts at 1, as before.
fn session_base() -> u32 {
    let mut b = [0u8; 4];
    match getrandom::fill(&mut b) {
        // the remainder is 0 to room - 1, so with the one added the base is 1 to room
        Ok(()) => (u32::from_le_bytes(b) % (HAND_REQUESTS - (1 << 24) - 1)) + 1,
        Err(e) => {
            crate::note!("edit numbers start at 1: no random numbers ({e})");
            1
        }
    }
}

/// The name as the page may hear it back in a refusal: no control characters, and at most 32
/// characters, so a long or hostile name cannot fill the page's message.
fn shown(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(32).collect()
}

/// Most names the page is told of in `Here`. A world holds a few dozen players (the audit's
/// estimate); the cap keeps a hostile world from filling the page's message.
const MAX_PRESENT: usize = 64;

/// The others in the world as the page hears them: each name without control characters and at
/// most 32 characters, empty names left out, sorted, and at most [`MAX_PRESENT`] of them (the
/// first in order). Names come from the network, so none is trusted.
pub(crate) fn present_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut v: Vec<String> = names.into_iter().map(shown).filter(|s| !s.is_empty()).collect();
    v.sort();
    v.truncate(MAX_PRESENT);
    v
}

/// Who else is in `w`, as the page hears it (see [`present_names`]). Yourself are not listed.
pub fn present(w: &WorldClient) -> Vec<String> {
    present_names(w.others_named().iter().map(|(_, name)| name.as_str()))
}

/// The link's state to tell the page, when it is not what the page was last told (`told`, None
/// when it has not been told). Nothing to say when it is the same.
pub(crate) fn link_news(told: Option<bool>, up: bool) -> Option<bool> {
    (told != Some(up)).then_some(up)
}

/// The server message a command makes, if it changes an entity: `Create`, `Set` or `Remove`,
/// or builds one: `Build`.
/// `id` is the client's number for the message, echoed back on a refusal.
pub fn to_server(command: &Command, id: u32) -> Option<ToServer> {
    match command {
        Command::Create { component, .. } => {
            Some(ToServer::Put { id, entity: None, expect: None, component: component.clone() })
        }
        Command::Set { entity, component, expect, .. } => {
            Some(ToServer::Put { id, entity: Some(EntityId(*entity)), expect: *expect, component: component.clone() })
        }
        Command::Remove { entity, expect, .. } => {
            Some(ToServer::Remove { id, entity: EntityId(*entity), expect: *expect })
        }
        Command::Build { node } => Some(ToServer::Build { id, node: EntityId(*node) }),
        _ => None,
    }
}

/// What changed since the last call, as the page hears it: each entity whose seq differs from
/// the one in `sent` (and `sent` is updated), then a removal (`component: None`, with the last
/// seq seen) for each entity that is no longer in `now`. The removal's seq is the one the page
/// had, since the server's own seq for a removal is not kept.
pub fn diff_entities(sent: &mut BTreeMap<EntityId, u64>, now: &BTreeMap<EntityId, (u64, Component)>) -> Vec<Change> {
    let mut changes = Vec::new();
    for (id, (seq, component)) in now {
        if sent.get(id) != Some(seq) {
            sent.insert(*id, *seq);
            changes.push(Change { entity: id.0, seq: *seq, component: Some(component.clone()) });
        }
    }
    let gone: Vec<EntityId> = sent.keys().filter(|id| !now.contains_key(id)).copied().collect();
    for id in gone {
        if let Some(seq) = sent.remove(&id) {
            changes.push(Change { entity: id.0, seq, component: None });
        }
    }
    changes
}

/// Acts on the page's commands in the order it sent them. Tool, block, selection and the
/// camera request are kept for the steps that use them; entity changes go to the server, or
/// are refused to the page when there is no link to send them on (`Offline`). A Build goes the
/// same way, unless the client's preview of the node is over the cap (`TooBig`, not sent).
fn apply_commands(
    mut inbox: ResMut<EditorInbox>,
    mut state: ResMut<EditorState>,
    mut outbox: ResMut<EditorOutbox>,
    w: ResMut<WorldClient>,
    entities: Res<WorldEntities>,
    mut editor_view: Option<ResMut<view::EditorView>>,
    mut editor_slice: Option<ResMut<slice::EditorSlice>>,
) {
    // a link that dropped takes its undo or redo on its way back: the answer will not come
    if !w.linked() {
        state.history.link_lost();
    }
    for command in inbox.0.drain(..) {
        match &command {
            Command::Tool { tool } => {
                state.tool = Some(*tool);
                continue;
            }
            Command::Block { name } => {
                // only a block of this world's palette can be painted with; the name is the
                // page's text, so it is checked against the palette, never trusted
                if w.block_ids().any(|id| w.block_name(id) == name.as_str()) {
                    state.block = Some(name.clone());
                } else {
                    outbox.0.push(Event::Refused {
                        id: 0,
                        r#ref: None,
                        why: "Invalid".into(),
                        text: format!("there's no block called {}", shown(name)),
                    });
                }
                continue;
            }
            Command::Prop { prop } => {
                // the hash is parsed by the bridge; the server checks it names a prop it accepts
                state.prop = Some(*prop);
                continue;
            }
            Command::FillMode { mode, from } => {
                // the block a Replace takes is the page's text: checked against the palette, as a paint block is
                let from_id = match from.as_deref() {
                    None => None,
                    Some(name) => match block_named(&w, name) {
                        Some(id) => Some(id),
                        None => {
                            outbox.0.push(Event::Refused {
                                id: 0,
                                r#ref: None,
                                why: "Invalid".into(),
                                text: format!("there's no block called {}", shown(name)),
                            });
                            continue;
                        }
                    },
                };
                state.fill_mode = *mode;
                state.fill_from = from_id;
                continue;
            }
            Command::Brush { size } => {
                state.brush = *size;
                continue;
            }
            Command::PutScript { source } => {
                put_script(&w, &mut state, &mut outbox, source);
                continue;
            }
            Command::Fill { r#ref } => {
                // the Box tool sends the box with this ref (see `send_fill`)
                state.fill_request = Some(*r#ref);
                continue;
            }
            Command::PasteMode { turn, mirror, air } => {
                // the outline follows these before any click, and the next paste uses them
                state.paste_turn = *turn;
                state.paste_mirror = *mirror;
                state.paste_air = *air;
                continue;
            }
            Command::SaveTemplate { name, tags, ground, anchors, r#ref } => {
                state.save_request = Some(template::SaveRequest { name: name.clone(), tags: tags.clone(), ground: *ground, anchors: anchors.clone(), page: *r#ref });
                continue;
            }
            Command::Copy { r#ref } => {
                // the Box tool copies its box with this ref (see `send_copy`)
                state.copy_request = Some(*r#ref);
                continue;
            }
            Command::Paste { r#ref } => {
                // the paste tool pastes at the held spot with this ref (see `send_paste`)
                state.paste_request = Some(*r#ref);
                continue;
            }
            Command::Slice { top } => {
                // the page hears the slice from `report_slice`, whichever way it changed
                if let Some(s) = editor_slice.as_deref_mut() {
                    s.top = *top;
                }
                continue;
            }
            Command::View { mode } => {
                if let Some(v) = editor_view.as_deref_mut() {
                    v.mode = match mode {
                        ViewChoice::Orbit => view::ViewMode::Orbit,
                        ViewChoice::Plan => view::ViewMode::Plan,
                    };
                }
                continue;
            }
            Command::Play { on } => {
                // play mode: the view lets go of the camera, so the controls drive the body again
                if let Some(v) = editor_view.as_deref_mut() {
                    v.set_playing(*on);
                }
                continue;
            }
            Command::Select { entity } => {
                state.selected = *entity;
                continue;
            }
            Command::FlyTo { entity } => {
                // with the editor's view on, the focus moves to the entity and the body stands
                // still; otherwise the body flies there (camera::fly_to)
                match editor_view.as_deref_mut().filter(|v| v.active) {
                    Some(v) => {
                        if let Some(t) = entities.map.get(&EntityId(*entity)).and_then(|(_, c)| camera::fly_target(c)) {
                            v.focus = Vec3::from(t) * w.block_size();
                        }
                    }
                    None => state.fly_to = Some(*entity),
                }
                continue;
            }
            Command::Undo {} => {
                send_history(&w, &mut state, &mut outbox, true);
                continue;
            }
            Command::Redo {} => {
                send_history(&w, &mut state, &mut outbox, false);
                continue;
            }
            Command::Build { node } => {
                // over the cap by the client's own preview: refused here, nothing is sent
                if let Some(refusal) = node::refuse_build(&state, &w, &entities, *node) {
                    outbox.0.push(refusal);
                    continue;
                }
            }
            Command::Create { .. } | Command::Set { .. } | Command::Remove { .. } => {}
        }
        send_edit(&w, &entities, &mut state, &mut outbox, &command);
    }
}

/// Undoes (or redoes) the author's newest step: sends the change that reverts it, numbered
/// with no `ref`. Refused as `Busy` while another undo or redo is on its way, and as `Nothing`
/// when there is no step to take. The step is only taken once the link is up.
fn send_history(w: &WorldClient, state: &mut EditorState, outbox: &mut EditorOutbox, undo: bool) {
    if !w.linked() {
        outbox.0.push(Event::Refused {
            id: 0,
            r#ref: None,
            why: "Offline".into(),
            text: "the world isn't connected right now".into(),
        });
        return;
    }
    if state.history.in_flight() {
        outbox.0.push(Event::Refused {
            id: 0,
            r#ref: None,
            why: "Busy".into(),
            text: "an undo or redo is still on its way".into(),
        });
        return;
    }
    let id = state.fresh_id();
    let Some(next) = state.history.take_next(id, undo) else {
        let text = if undo { "nothing to undo" } else { "nothing to redo" };
        outbox.0.push(Event::Refused { id: 0, r#ref: None, why: "Nothing".into(), text: text.into() });
        return;
    };
    match next {
        // the server undoes a build or a fill (a client would be held to the edit rate); its answer says how it went
        Next::Unbuild(build) => w.send_entity(&ToServer::Unbuild { id, build }),
        // a redo of a fill sends the same box again, under a new number
        Next::Fill(spec) => w.send_entity(&fill_message(id, spec)),
        Next::Command(command) => {
            if let Some(msg) = to_server(&command, id) {
                w.send_entity(&msg);
            }
        }
    }
}

/// The server message for a box fill, numbered `id`.
fn fill_message(id: u32, spec: FillSpec) -> ToServer {
    ToServer::Fill { id, min: spec.min, max: spec.max, block: spec.block, mode: spec.mode }
}

/// Sends a box fill as the author's own change: numbered like an edit, kept as a fill step when
/// the server finishes it (`fill_done`), and answered to the page under `page_ref` when it has
/// one. Returns the number it was sent under (the Box tool waits on that answer). Returns the
/// `Offline` refusal for the page when there is no link to send it on; nothing is sent then.
pub fn send_fill(w: &WorldClient, state: &mut EditorState, spec: FillSpec, page_ref: Option<u32>) -> Result<u32, Event> {
    if !w.linked() {
        return Err(Event::Refused {
            id: 0,
            r#ref: page_ref,
            why: "Offline".into(),
            text: "the world isn't connected right now".into(),
        });
    }
    let id = state.fresh_id();
    state.history.sent_fill(id, spec);
    state.fills_out.insert(id);
    while state.fills_out.len() > MAX_TRACKED {
        state.fills_out.pop_first();
    }
    if let Some(page) = page_ref {
        state.fill_refs.insert(id, page);
        while state.fill_refs.len() > MAX_TRACKED {
            state.fill_refs.pop_first();
        }
    }
    w.send_entity(&fill_message(id, spec));
    Ok(id)
}

/// Sends a copy of the box `min..=max` (corners in any order, inclusive) to the world, numbered like
/// an edit. The world's answer is `CopyDone` (see `EditorState::copy_done`), or a refusal under
/// `page_ref`. Returns the `Offline` refusal for the page when there is no link.
pub fn send_copy(w: &WorldClient, state: &mut EditorState, min: Cell, max: Cell, page_ref: Option<u32>) -> Result<u32, Event> {
    if !w.linked() {
        return Err(Event::Refused {
            id: 0,
            r#ref: page_ref,
            why: "Offline".into(),
            text: "the world isn't connected right now".into(),
        });
    }
    let id = state.fresh_id();
    state.copies_out.insert(id);
    while state.copies_out.len() > MAX_TRACKED {
        state.copies_out.pop_first();
    }
    if let Some(page) = page_ref {
        state.fill_refs.insert(id, page);
        while state.fill_refs.len() > MAX_TRACKED {
            state.fill_refs.pop_first();
        }
    }
    w.send_entity(&ToServer::Copy { id, min, max });
    Ok(id)
}

/// Sends a paste of the clipboard with its lowest corner at `at`, with the options the page set
/// (`paste_turn`, `paste_mirror`, `paste_air`). It is answered with `FillDone` and is kept as the
/// author's own step, so its `ref` is tracked as a fill's is. With no clipboard it is refused as
/// `Nothing` and nothing is sent; with no link, as `Offline`.
pub fn send_paste(w: &WorldClient, state: &mut EditorState, at: Cell, page_ref: Option<u32>) -> Result<u32, Event> {
    if state.clip.is_none() {
        return Err(Event::Refused { id: 0, r#ref: page_ref, why: "Nothing".into(), text: "copy a box first".into() });
    }
    if !w.linked() {
        return Err(Event::Refused {
            id: 0,
            r#ref: page_ref,
            why: "Offline".into(),
            text: "the world isn't connected right now".into(),
        });
    }
    let id = state.fresh_id();
    state.history.sent_paste(id);
    state.fills_out.insert(id);
    while state.fills_out.len() > MAX_TRACKED {
        state.fills_out.pop_first();
    }
    if let Some(page) = page_ref {
        state.fill_refs.insert(id, page);
        while state.fill_refs.len() > MAX_TRACKED {
            state.fill_refs.pop_first();
        }
    }
    let msg = ToServer::Paste { id, at, turn: state.paste_turn, mirror: state.paste_mirror, air: state.paste_air };
    w.send_entity(&msg);
    Ok(id)
}

/// Sends the editor's script to the world (`ToServer::PutScript`), numbered like an edit. It is
/// checked here first (size, UTF-8, control characters), and one too big for a message is not
/// sent. The world's answer comes as `ScriptDone` or `ScriptRefused` (see `EditorState::refused`).
fn put_script(w: &WorldClient, state: &mut EditorState, outbox: &mut EditorOutbox, source: &str) {
    if !w.linked() {
        outbox.0.push(Event::ScriptRefused { why: "Offline".into(), message: "the world isn't connected right now".into() });
        return;
    }
    if let Err(why) = vox_format::script::check(source.as_bytes()) {
        outbox.0.push(Event::ScriptRefused { why: "Invalid".into(), message: why.to_string() });
        return;
    }
    let id = state.fresh_id();
    let msg = ToServer::PutScript { id, source: source.to_owned() };
    if vox_core::wire::encode(&msg).len() > vox_core::wire::MAX_MESSAGE {
        outbox.0.push(Event::ScriptRefused { why: "Invalid".into(), message: "the script is too big to send in one message".into() });
        return;
    }
    state.scripts_out.insert(id);
    while state.scripts_out.len() > MAX_TRACKED {
        state.scripts_out.pop_first();
    }
    w.send_entity(&msg);
}

/// The palette's id of the block called `name`, if this world has one.
fn block_named(w: &WorldClient, name: &str) -> Option<u16> {
    w.block_ids().find(|&id| w.block_name(id) == name)
}

/// Sends an entity command (`Create`, `Set`, `Remove` or `Build`) to the server, numbered for its `ref`
/// (see [`EditorState::slot`]). Without a link it is refused to the page as `Offline`; an edit
/// whose `ref` is already in flight is not sent again. Used by the page's commands and by the
/// gizmo's drag, so both take the same path. `entities` is what the edit's `before` is read
/// from, at the moment it is sent.
pub(crate) fn send_edit(
    w: &WorldClient,
    entities: &WorldEntities,
    state: &mut EditorState,
    outbox: &mut EditorOutbox,
    command: &Command,
) {
    let page = command.page_ref();
    if !w.linked() {
        outbox.0.push(Event::Refused {
            id: 0,
            r#ref: page,
            why: "Offline".into(),
            text: "the world isn't connected right now".into(),
        });
        return;
    }
    let id = match state.slot(page) {
        Slot::Fresh(id) | Slot::Again(id) => id,
        Slot::InFlight => return,
        Slot::Full => {
            outbox.0.push(Event::Refused {
                id: 0,
                r#ref: page,
                why: format!("{:?}", EntityWhy::Unavailable),
                text: EntityWhy::Unavailable.to_string(),
            });
            return;
        }
    };
    let Some(msg) = to_server(command, id) else { return };
    let before = match command {
        Command::Set { entity, .. } | Command::Remove { entity, .. } => {
            entities.map.get(&EntityId(*entity)).map(|(_, c)| c.clone())
        }
        _ => None,
    };
    let after = match command {
        Command::Create { component, .. } | Command::Set { component, .. } => Some(component.clone()),
        _ => None,
    };
    if undoable(command, &before) {
        state.history.sent_own(id, before, after);
    } else if let Command::Build { node } = command {
        state.history.sent_build(id, EntityId(*node));
    }
    w.send_entity(&msg);
}

/// Whether an own change can become an undo step. Undoing it names the state it started from,
/// so a Set or Remove of an entity this client never saw (no `before`) is sent but not recorded:
/// its undo would send a Remove or nothing at all. Nor is one sent without `expect`: the server
/// applies it whatever the entity holds, so the `before` read here may not be what it replaced.
/// A Create has no `before` by nature.
fn undoable(command: &Command, before: &Option<Component>) -> bool {
    match command {
        Command::Create { .. } => before.is_none(),
        Command::Set { expect, .. } | Command::Remove { expect, .. } => before.is_some() && expect.is_some(),
        _ => false,
    }
}

/// Tells the page the undo and redo depths and whether the next undo or redo is a paid portal,
/// each time one of them changed since the page was last told.
fn send_depths(mut state: ResMut<EditorState>, mut outbox: ResMut<EditorOutbox>) {
    let now = state.history.depths();
    if state.history_sent != Some(now) {
        state.history_sent = Some(now);
        outbox.0.push(Event::History {
            undo: now.undo,
            redo: now.redo,
            undo_buys: now.undo_buys,
            undo_takes_back: now.undo_takes_back,
            redo_buys: now.redo_buys,
            redo_takes_back: now.redo_takes_back,
        });
    }
}

/// Tells the page who else is in the world and whether the link is up, each when it changed
/// since the page was last told. The link is up once the world has said Ready (`linked`), and
/// down when it drops or is reconnecting.
fn send_presence(w: Res<WorldClient>, mut state: ResMut<EditorState>, mut outbox: ResMut<EditorOutbox>) {
    let names = present(&w);
    if state.present_sent.as_ref() != Some(&names) {
        state.present_sent = Some(names.clone());
        outbox.0.push(Event::Here { players: names });
    }
    if let Some(up) = link_news(state.link_sent, w.linked()) {
        state.link_sent = Some(up);
        outbox.0.push(Event::Link { up });
    }
}

/// Tells the page the layer slice whenever it changes, however it changed: the page's command, or
/// the keys (`slice_keys`). Compared with the last value told, not by change detection, since the
/// view and the slice are borrowed mutably on frames they do not change.
fn report_slice(slice: Res<slice::EditorSlice>, mut told: Local<Option<Option<i32>>>, mut outbox: ResMut<EditorOutbox>) {
    if *told != Some(slice.top) {
        *told = Some(slice.top);
        outbox.0.push(Event::Slice { top: slice.top });
    }
}

/// Tells the page the view's mode and play mode, each when it changes (the page mirrors V and P).
fn report_view(view: Res<view::EditorView>, mut told: Local<(Option<ViewChoice>, Option<bool>)>, mut outbox: ResMut<EditorOutbox>) {
    let mode = match view.mode {
        view::ViewMode::Orbit => ViewChoice::Orbit,
        view::ViewMode::Plan => ViewChoice::Plan,
    };
    if told.0 != Some(mode) {
        told.0 = Some(mode);
        outbox.0.push(Event::View { mode });
    }
    if told.1 != Some(view.playing) {
        told.1 = Some(view.playing);
        outbox.0.push(Event::Play { on: view.playing });
    }
}

/// Sends the page the entities that changed since it last heard of them. Nothing goes before
/// the world's Ready (every entity arrives before it), so the first report after it is the
/// whole list, and it always goes, even when the world has no entities.
fn send_changes(entities: Res<WorldEntities>, mut state: ResMut<EditorState>, mut outbox: ResMut<EditorOutbox>) {
    if !state.live || (!entities.is_changed() && !state.snapshot_due) {
        return;
    }
    let changes = diff_entities(&mut state.sent, &entities.map);
    let snapshot = std::mem::take(&mut state.snapshot_due);
    if changes.is_empty() && !snapshot {
        return;
    }
    outbox.0.push(Event::Entities { changes });
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::entity::Spawn;

    fn spawn(x: f32) -> Component {
        Component::Spawn(Spawn { at: [x, 0.0, 0.0], yaw: 0.0 })
    }

    #[test]
    fn editor_diff_sends_only_what_changed() {
        let mut sent = BTreeMap::new();
        let mut now = BTreeMap::new();
        now.insert(EntityId(1), (5, spawn(1.0)));
        now.insert(EntityId(2), (6, spawn(2.0)));
        let first = diff_entities(&mut sent, &now);
        assert_eq!(first.len(), 2);

        // nothing changed: nothing sent
        assert!(diff_entities(&mut sent, &now).is_empty());

        // one moved (new seq), one removed
        now.insert(EntityId(1), (9, spawn(3.0)));
        now.remove(&EntityId(2));
        let next = diff_entities(&mut sent, &now);
        assert_eq!(
            next,
            vec![
                Change { entity: 1, seq: 9, component: Some(spawn(3.0)) },
                Change { entity: 2, seq: 6, component: None },
            ]
        );
        assert_eq!(sent.len(), 1);
    }

    #[test]
    fn editor_set_becomes_put_with_its_fields() {
        let cmd = Command::Set { entity: 4, component: spawn(7.0), expect: Some(12), r#ref: None };
        match to_server(&cmd, 3) {
            Some(ToServer::Put { id, entity, expect, component }) => {
                assert_eq!(id, 3);
                assert_eq!(entity, Some(EntityId(4)));
                assert_eq!(expect, Some(12));
                assert_eq!(component, spawn(7.0));
            }
            other => panic!("expected a Put, got {other:?}"),
        }
    }

    #[test]
    fn editor_create_and_remove_map_to_server_messages() {
        match to_server(&Command::Create { component: spawn(0.0), r#ref: None }, 1) {
            Some(ToServer::Put { id, entity, expect, .. }) => {
                assert_eq!((id, entity, expect), (1, None, None));
            }
            other => panic!("expected a Put, got {other:?}"),
        }
        match to_server(&Command::Remove { entity: 5, expect: None, r#ref: None }, 2) {
            Some(ToServer::Remove { id, entity, expect }) => {
                assert_eq!((id, entity, expect), (2, EntityId(5), None));
            }
            other => panic!("expected a Remove, got {other:?}"),
        }
        assert!(to_server(&Command::Tool { tool: Tool::Select }, 1).is_none());
        assert!(to_server(&Command::Undo {}, 1).is_none());
    }

    #[test]
    fn editor_build_becomes_a_build_message() {
        match to_server(&Command::Build { node: 8 }, 6) {
            Some(ToServer::Build { id, node }) => assert_eq!((id, node), (6, EntityId(8))),
            other => panic!("expected a Build, got {other:?}"),
        }
    }

    #[test]
    fn editor_retry_after_unavailable_reuses_the_client_id() {
        let mut st = EditorState::default();
        let Slot::Fresh(id) = st.slot(Some(7)) else { panic!("first send is fresh") };
        // still in flight: a duplicate sends nothing
        assert_eq!(st.slot(Some(7)), Slot::InFlight);
        let ev = st.refused(id, EntityWhy::Unavailable);
        assert_eq!(ev, Event::Refused { id, r#ref: Some(7), why: "Unavailable".into(), text: EntityWhy::Unavailable.to_string() });
        assert_eq!(st.slot(Some(7)), Slot::Again(id));
        // any other refusal ends it: the next use of the ref is a new edit
        st.refused(id, EntityWhy::TooFar);
        assert!(matches!(st.slot(Some(7)), Slot::Fresh(n) if n != id));
        // without a ref every send is fresh and a refusal carries none
        let Slot::Fresh(a) = st.slot(None) else { panic!() };
        assert_eq!(st.refused(a, EntityWhy::Blocked), Event::Refused { id: a, r#ref: None, why: "Blocked".into(), text: EntityWhy::Blocked.to_string() });
    }

    #[test]
    fn editor_undo_and_redo_refusals_say_which_step_was_dropped() {
        let spawn = |x: f32| Component::Spawn(Spawn { at: [x, 0.0, 0.0], yaw: 0.0 });
        let mut st = EditorState::default();
        st.history.sent_own(1, Some(spawn(1.0)), Some(spawn(2.0)));
        st.history.done(1, EntityId(4), 5);
        assert!(st.history.take(2, true).is_some());
        assert_eq!(
            st.refused(2, EntityWhy::NotYours),
            Event::Refused { id: 2, r#ref: None, why: "NotYours".into(), text: "undo step dropped: that's not yours".into() },
        );
        // a transient refusal keeps the step and says only the reason
        st.history.sent_own(3, Some(spawn(1.0)), Some(spawn(2.0)));
        st.history.done(3, EntityId(4), 6);
        assert!(st.history.take(4, true).is_some());
        assert_eq!(
            st.refused(4, EntityWhy::Unavailable),
            Event::Refused { id: 4, r#ref: None, why: "Unavailable".into(), text: EntityWhy::Unavailable.to_string() },
        );
        assert!(st.history.take(5, true).is_some());
        assert_eq!(
            st.refused(5, EntityWhy::Changed),
            Event::Refused { id: 5, r#ref: None, why: "Changed".into(), text: "undo step dropped: that changed since you looked".into() },
        );
        assert!(st.history.take(6, true).is_none());
    }

    fn fill_spec() -> FillSpec {
        FillSpec { min: [0; 3], max: [1; 3], block: 4, mode: vox_core::edit::FillMode::Solid }
    }

    #[test]
    fn editor_fill_is_answered_under_its_page_ref() {
        let mut st = EditorState::default();
        st.history.sent_fill(3, fill_spec());
        st.fill_refs.insert(3, 7);
        assert_eq!(st.fill_done(3, 16, 0), Some(Event::FillDone { r#ref: Some(7), changed: 16, left: 0 }));
        // a fill with no ref, and an answer for a fill this client never sent, are told without one
        st.history.sent_fill(4, fill_spec());
        assert_eq!(st.fill_done(4, 2, 1), Some(Event::FillDone { r#ref: None, changed: 2, left: 1 }));
        assert_eq!(st.fill_done(9, 0, 0), None);
    }

    #[test]
    fn editor_refused_fill_gives_its_page_ref_back_and_forgets_it() {
        let mut st = EditorState::default();
        st.history.sent_fill(5, fill_spec());
        st.fill_refs.insert(5, 11);
        assert_eq!(
            st.refused(5, EntityWhy::TooBig),
            Event::Refused { id: 5, r#ref: Some(11), why: "TooBig".into(), text: EntityWhy::TooBig.to_string() },
        );
        assert!(st.fill_refs.is_empty());
    }

    #[test]
    fn editor_tracking_is_bounded() {
        let mut st = EditorState::default();
        for r in 0..(MAX_TRACKED as u32 + 10) {
            st.slot(Some(r));
        }
        assert_eq!(st.tracked.len(), MAX_TRACKED);
        assert_eq!(st.tracked.front().map(|t| t.page), Some(10));
    }

    #[test]
    fn editor_tracking_never_forgets_an_unavailable_edit() {
        let mut st = EditorState::default();
        let Slot::Fresh(keep) = st.slot(Some(0)) else { panic!() };
        st.refused(keep, EntityWhy::Unavailable);
        for r in 1..(MAX_TRACKED as u32) {
            st.slot(Some(r));
        }
        // full: the oldest, unavailable edit is skipped, the next one goes
        assert!(matches!(st.slot(Some(1000)), Slot::Fresh(_)));
        assert!(st.tracked.iter().any(|t| t.page == 0 && t.unavailable));
        assert_eq!(st.slot(Some(0)), Slot::Again(keep));
    }

    #[test]
    fn editor_full_of_unavailable_edits_refuses_the_new_one() {
        let mut st = EditorState::default();
        for r in 0..(MAX_TRACKED as u32) {
            let Slot::Fresh(id) = st.slot(Some(r)) else { panic!() };
            st.refused(id, EntityWhy::Unavailable);
        }
        assert_eq!(st.slot(Some(5000)), Slot::Full);
        // nothing was forgotten to make room
        assert_eq!(st.tracked.len(), MAX_TRACKED);
        assert_eq!(st.tracked.front().map(|t| t.page), Some(0));
    }

    #[test]
    fn editor_numbers_keep_counting_after_a_reset() {
        // a new world (a Welcome, so a reconnect) keeps the count: an edit sent before it and its
        // retry after it must not share a number with an edit sent after it
        let mut st = EditorState { next_id: 40, ..Default::default() };
        st.reset("yard");
        assert_eq!(st.fresh_id(), 40);
        assert_eq!(st.fresh_id(), 41);
    }

    #[test]
    fn editor_numbers_stay_below_the_hand_requests() {
        // a refusal at or above HAND_REQUESTS goes to the prop in hand and is swallowed here, so
        // the editor's numbers must never reach it, however far the count has got
        let top = crate::client::HAND_REQUESTS;
        let mut st = EditorState { next_id: top - 2, ..Default::default() };
        assert_eq!(st.fresh_id(), top - 2);
        assert_eq!(st.fresh_id(), top - 1);
        let wrapped = st.fresh_id();
        assert!(wrapped >= 1 && wrapped < top, "the count wrapped to {wrapped}");
    }

    #[test]
    fn editor_numbers_wrap_back_to_the_session_base() {
        let top = crate::client::HAND_REQUESTS;
        let mut st = EditorState::with_base(5);
        st.next_id = top - 1;
        assert_eq!(st.fresh_id(), top - 1);
        assert_eq!(st.fresh_id(), 5, "past the top the count goes back to the base, never to 0");
        assert_eq!(st.fresh_id(), 6);
    }

    #[test]
    fn editor_refusals_near_the_top_reach_the_editor() {
        // a session from a high base: every number used is the editor's (below HAND_REQUESTS, so
        // the client does not hand its refusal to a prop in hand), and each refusal reaches `refused`
        let top = crate::client::HAND_REQUESTS;
        let mut st = EditorState::with_base(top - 3);
        for page in 0..5u32 {
            let Slot::Fresh(id) = st.slot(Some(page)) else { panic!("a new edit is fresh") };
            assert!(id >= top - 3 && id < top, "edit number {id} is outside the editor's range");
            assert!(matches!(st.refused(id, EntityWhy::Unavailable), Event::Refused { r#ref: Some(_), .. }));
        }
    }

    #[test]
    fn editor_session_base_is_a_number_the_count_can_climb_from() {
        // the base leaves room below HAND_REQUESTS (see session_base), and is never 0
        let top = crate::client::HAND_REQUESTS;
        for _ in 0..2000 {
            let base = session_base();
            assert!(base >= 1 && base < top - (1 << 24), "base {base} is out of range");
        }
    }

    #[test]
    fn editor_reset_clears_the_selection_and_fly_to() {
        let mut st = EditorState { selected: Some(4), fly_to: Some(4), ..Default::default() };
        st.reset("yard");
        assert_eq!((st.selected, st.fly_to), (None, None));
    }

    #[test]
    fn editor_done_is_the_servers_echo_for_the_page_ref() {
        let mut st = EditorState::default();
        let Slot::Fresh(a) = st.slot(Some(1)) else { panic!() };
        let Slot::Fresh(b) = st.slot(Some(2)) else { panic!() };
        let Slot::Fresh(c) = st.slot(None) else { panic!() };
        assert_eq!(st.done(b, EntityId(9), 22), Some(Event::Done { r#ref: 2, entity: 9, seq: 22 }));
        // forgotten once heard; an edit with no ref has nobody to tell
        assert_eq!(st.done(b, EntityId(9), 22), None);
        assert_eq!(st.done(c, EntityId(1), 5), None);
        // a retry after Unavailable keeps the number, and its echo still finds the ref
        st.refused(a, EntityWhy::Unavailable);
        assert_eq!(st.slot(Some(1)), Slot::Again(a));
        assert_eq!(st.done(a, EntityId(4), 21), Some(Event::Done { r#ref: 1, entity: 4, seq: 21 }));
        assert!(st.tracked.is_empty());
    }

    #[test]
    fn editor_a_refusal_with_no_tracked_edit_has_no_ref() {
        let mut st = EditorState::default();
        assert_eq!(st.refused(99, EntityWhy::Changed), Event::Refused { id: 99, r#ref: None, why: "Changed".into(), text: EntityWhy::Changed.to_string() });
    }

    #[test]
    fn editor_shown_strips_control_characters_and_caps_at_32() {
        assert_eq!(shown("ab\u{7}c\nd\u{0}e"), "abcde");
        let long = "x".repeat(40);
        assert_eq!(shown(&long).chars().count(), 32);
        // the cap counts characters after the controls are gone
        assert_eq!(shown(&format!("\u{1b}{}", "y".repeat(33))).chars().count(), 32);
        assert_eq!(shown("plain"), "plain");
    }

    #[test]
    fn present_names_are_sorted_clean_and_capped() {
        // sorted after cleaning; controls out, 32 characters each, empty ones left out
        assert_eq!(present_names(["Sam", "Ann", "\u{7}", ""]), vec!["Ann".to_string(), "Sam".to_string()]);
        let long = format!("{}\u{1b}", "z".repeat(40));
        assert_eq!(present_names([long.as_str()]), vec!["z".repeat(32)]);
        // at most 64 names: the first in order are kept, and the list is never longer
        let many: Vec<String> = (0..100).map(|i| format!("p{i:03}")).collect();
        let got = present_names(many.iter().map(String::as_str));
        assert_eq!(got.len(), 64);
        assert_eq!(got.first().map(String::as_str), Some("p000"));
        assert_eq!(got.last().map(String::as_str), Some("p063"));
        assert!(present_names(std::iter::empty()).is_empty());
    }

    #[test]
    fn present_lists_the_others_of_the_client() {
        let mut w = WorldClient::new(None, "me".into());
        assert!(present(&w).is_empty());
        w.add_other_for_test(7, "Sam");
        w.add_other_for_test(3, "Ann\u{0}");
        assert_eq!(present(&w), vec!["Ann".to_string(), "Sam".to_string()]);
    }

    #[test]
    fn link_is_told_only_when_it_changes() {
        // before anything is told, the first state is told, up or down
        assert_eq!(link_news(None, true), Some(true));
        assert_eq!(link_news(None, false), Some(false));
        // then only a change is told
        assert_eq!(link_news(Some(true), true), None);
        assert_eq!(link_news(Some(true), false), Some(false));
        assert_eq!(link_news(Some(false), false), None);
        assert_eq!(link_news(Some(false), true), Some(true));
    }

    #[test]
    fn reset_makes_the_next_players_list_go_to_the_page_and_keeps_the_link() {
        let mut st = EditorState { present_sent: Some(vec!["Sam".into()]), link_sent: Some(true), ..Default::default() };
        st.reset("yard");
        assert_eq!(st.present_sent, None);
        assert_eq!(st.link_sent, Some(true));
    }

    #[test]
    fn editor_reset_forgets_the_last_world() {
        let mut st = EditorState::default();
        st.slot(Some(1));
        st.sent.insert(EntityId(4), 3);
        st.block = Some("stone".into());
        st.reset("yard");
        assert!(st.sent.is_empty() && st.tracked.is_empty() && !st.snapshot_due && !st.live);
        assert_eq!(st.block, None);
        st.ready();
        assert!(st.snapshot_due && st.live);
    }

    #[test]
    fn editor_reset_to_the_same_world_keeps_the_build_undo() {
        // a reconnect to the same world (a Welcome naming it again): the server restores this
        // account's kept build under its number, so the author can still undo it
        let mut st = EditorState::default();
        st.reset("yard");
        st.history.sent_build(2, EntityId(8));
        st.history.done(2, EntityId(8), 40);
        st.reset("yard");
        assert_eq!(st.history.take_build(3), Some(2));
    }

    #[test]
    fn editor_reset_to_the_same_world_drops_the_entity_steps() {
        let mut st = EditorState::default();
        st.reset("yard");
        st.history.sent_own(1, Some(spawn(1.0)), Some(spawn(2.0)));
        st.history.done(1, EntityId(4), 5);
        st.history.sent_build(2, EntityId(8));
        st.history.done(2, EntityId(8), 40);
        st.reset("yard");
        assert!(st.history.take(3, true).is_none(), "an entity step's seq is not trusted on the new link");
        assert_eq!(st.history.take_build(3), Some(2));
    }

    #[test]
    fn editor_reset_to_another_world_clears_the_build_undo() {
        let mut st = EditorState::default();
        st.reset("yard");
        st.history.sent_build(2, EntityId(8));
        st.history.done(2, EntityId(8), 40);
        st.reset("sea");
        assert_eq!(st.history.take_build(3), None);
        // and coming back to the yard later is a new world too: the sea's steps are gone
        st.reset("yard");
        assert_eq!(st.history.take_build(4), None);
    }

    #[test]
    fn editor_reset_keeps_the_numbers_so_a_kept_build_is_never_renumbered() {
        // the count is the page session's: a new edit after a rejoin is not given the number of
        // a kept build (the server keys kept builds by it)
        let mut st = EditorState::with_base(40);
        st.reset("yard");
        let Slot::Fresh(build) = st.slot(None) else { panic!("a new edit is fresh") };
        st.history.sent_build(build, EntityId(8));
        st.history.done(build, EntityId(8), 40);
        st.reset("yard");
        assert_eq!(st.fresh_id(), build + 1);
        let unbuild = st.fresh_id();
        assert_eq!(st.history.take_build(unbuild), Some(build));
    }

    #[test]
    fn editor_undo_only_records_a_change_whose_before_is_known() {
        let set = Command::Set { entity: 4, component: spawn(2.0), expect: Some(3), r#ref: None };
        let remove = Command::Remove { entity: 4, expect: Some(3), r#ref: None };
        let create = Command::Create { component: spawn(2.0), r#ref: None };
        assert!(undoable(&set, &Some(spawn(1.0))));
        assert!(!undoable(&set, &None));
        assert!(undoable(&remove, &Some(spawn(1.0))));
        assert!(!undoable(&remove, &None));
        assert!(undoable(&create, &None));
        assert!(!undoable(&Command::Tool { tool: Tool::Select }, &None));
    }

    #[test]
    fn editor_paste_copy_done_keeps_the_clip_and_answers_with_the_ref() {
        let mut st = EditorState::default();
        st.copies_out.insert(4);
        st.fill_refs.insert(4, 9);
        assert_eq!(
            st.copy_done(4, [2, 3, 4], 17),
            Some(Event::CopyDone { r#ref: Some(9), size: [2, 3, 4], solid: 17 }),
        );
        assert_eq!(st.clip, Some(ClipInfo { size: [2, 3, 4], solid: 17 }));
        assert!(st.fill_refs.is_empty());
        // an answer for a copy this client never sent leaves the clipboard as it was
        assert_eq!(st.copy_done(4, [1, 1, 1], 0), None);
        assert_eq!(st.clip, Some(ClipInfo { size: [2, 3, 4], solid: 17 }));
    }

    #[test]
    fn editor_paste_refused_copy_gives_its_ref_and_no_clip() {
        let mut st = EditorState::default();
        st.copies_out.insert(6);
        st.fill_refs.insert(6, 3);
        assert_eq!(
            st.refused(6, EntityWhy::NotYours),
            Event::Refused { id: 6, r#ref: Some(3), why: "NotYours".into(), text: EntityWhy::NotYours.to_string() },
        );
        assert!(st.copies_out.is_empty() && st.fill_refs.is_empty());
        assert_eq!(st.copy_done(6, [1, 1, 1], 1), None);
        assert_eq!(st.clip, None);
    }

    #[test]
    fn editor_paste_reset_forgets_the_clip_and_the_options() {
        let mut st = EditorState {
            clip: Some(ClipInfo { size: [1, 2, 3], solid: 5 }),
            paste_turn: 2,
            paste_mirror: true,
            paste_air: true,
            copy_request: Some(Some(1)),
            paste_request: Some(None),
            ..Default::default()
        };
        st.copies_out.insert(7);
        st.reset("yard");
        assert_eq!(st.clip, None);
        assert_eq!((st.paste_turn, st.paste_mirror, st.paste_air), (0, false, false));
        assert_eq!((st.copy_request, st.paste_request), (None, None));
        assert!(st.copies_out.is_empty());
    }

    #[test]
    fn editor_paste_with_no_clip_sends_nothing() {
        let w = WorldClient::new(None, "me".into());
        let mut st = EditorState::default();
        assert_eq!(
            send_paste(&w, &mut st, [0, 0, 0], Some(5)),
            Err(Event::Refused { id: 0, r#ref: Some(5), why: "Nothing".into(), text: "copy a box first".into() }),
        );
        // no number was taken and nothing is waiting
        assert_eq!(st.next_id, 0);
        assert!(st.fills_out.is_empty() && st.fill_refs.is_empty());
    }

    #[test]
    fn editor_paste_offline_is_refused_and_takes_no_number() {
        let w = WorldClient::new(None, "me".into());
        let mut st = EditorState { clip: Some(ClipInfo { size: [1, 1, 1], solid: 1 }), ..Default::default() };
        assert_eq!(
            send_paste(&w, &mut st, [0, 0, 0], None),
            Err(Event::Refused { id: 0, r#ref: None, why: "Offline".into(), text: "the world isn't connected right now".into() }),
        );
        assert_eq!(
            send_copy(&w, &mut st, [0, 0, 0], [1, 1, 1], Some(2)),
            Err(Event::Refused { id: 0, r#ref: Some(2), why: "Offline".into(), text: "the world isn't connected right now".into() }),
        );
        assert_eq!(st.next_id, 0);
        assert!(st.copies_out.is_empty() && st.fills_out.is_empty() && st.fill_refs.is_empty());
    }

    /// Runs `send_depths` once on `world` and takes what it pushed.
    fn told_depths(world: &mut World) -> Vec<Event> {
        use bevy::ecs::system::RunSystemOnce;
        world.run_system_once(send_depths).expect("send_depths runs");
        std::mem::take(&mut world.resource_mut::<EditorOutbox>().0)
    }

    #[test]
    fn editor_depths_are_told_once_per_change_and_again_after_a_reset() {
        let mut world = World::new();
        world.insert_resource(EditorState::default());
        world.insert_resource(EditorOutbox::default());
        let empty = Event::History { undo: 0, redo: 0, undo_buys: false, undo_takes_back: false, redo_buys: false, redo_takes_back: false };
        // the first report is the empty history, then nothing while nothing changes
        assert_eq!(told_depths(&mut world), vec![empty.clone()]);
        assert!(told_depths(&mut world).is_empty());
        // one change (an own Create, applied): one report, with the new depth
        {
            let mut st = world.resource_mut::<EditorState>();
            st.history.sent_own(1, None, Some(spawn(1.0)));
            st.history.done(1, EntityId(4), 5);
        }
        let one = Event::History { undo: 1, redo: 0, undo_buys: false, undo_takes_back: false, redo_buys: false, redo_takes_back: false };
        assert_eq!(told_depths(&mut world), vec![one.clone()]);
        assert!(told_depths(&mut world).is_empty());
        // a reset to another world forgets the history and the last report: one resend, the empty depths
        world.resource_mut::<EditorState>().reset("yard");
        assert_eq!(told_depths(&mut world), vec![empty]);
        assert!(told_depths(&mut world).is_empty());
    }
}
