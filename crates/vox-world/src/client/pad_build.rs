//! Build mode for a gamepad (prototyped in HTML first, then asked for in the game to try): the
//! shoulder buttons held together pick a shape by chord, A anchors it where you aim, the left
//! stick sizes it and the triggers raise and lower it, A again builds it. It is painted with the
//! block in your hand and an accent block in a pattern (stone trim round brick, say).
//!
//! A shape goes to the world as ordinary hand fills (`vox_core::edit::shapes::pieces`: one block
//! thick boxes, judged by the hand rule as a drag is), sent one after another as the world
//! answers each, and taken back together by Undo. While build mode is on, the buttons it uses are
//! taken from play ([`crate::input::Actions::block`]); D-pad right (C on the keyboard) leaves it.
//! A panel on the right of the HUD says what each button does in the current step.

use std::collections::VecDeque;

use bevy::{input::gamepad::{Gamepad, GamepadButton}, prelude::*};
use vox_core::edit::shapes::{self, Pattern, Piece, Shape};
use vox_core::edit::{FillMode, hand_fill};
use vox_core::entity::EntityWhy;
use vox_core::world::Cell;
use vox_core::wire::ToServer;

use super::WorldClient;
use crate::input::{Action, Actions, ActiveDevice, Device, InputSettings, UiMode, bindings, devices, hints};

/// How far a corner may be pulled from its anchor, in blocks (a fill's side is 64).
const MOST: i32 = vox_core::edit::MAX_FILL_SIDE - 1;
/// Builds kept for Undo: the world keeps a connection's last eight fills (`KEPT_BUILDS`).
const UNDO_KEPT: usize = 8;
/// A refused piece is tried again this many times when the world was only busy or the rate full.
const TRIES: u8 = 6;

/// Where build mode is: off, choosing (at rest), or sizing an anchored shape.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Stage {
    #[default]
    Rest,
    /// anchored at `anchor`; the far corner at `anchor + far`; `run_x` is the way stairs climb
    Sizing { anchor: Cell, far: Cell, run_x: bool },
}

/// Build mode's state: written by [`input`], drawn by [`preview`] and [`panel`].
#[derive(Resource, Debug)]
pub struct PadBuild {
    pub on: bool,
    pub shape: Shape,
    pub pattern: Pattern,
    /// the second block of a pattern; the block in hand when none was chosen
    pub accent: Option<u16>,
    pub stage: Stage,
    /// the shoulders held so far in the chord being pressed (they need not go down at once)
    chord: u8,
    /// the shoulders down now
    pub held: u8,
    /// when the left stick may nudge the corner again (it repeats while held)
    next_nudge: f64,
    /// when a held trigger may step the height again
    next_lift: f64,
}

impl Default for PadBuild {
    fn default() -> Self {
        PadBuild {
            on: false,
            shape: Shape::Wall,
            pattern: Pattern::Solid,
            accent: None,
            stage: Stage::Rest,
            chord: 0,
            held: 0,
            next_nudge: 0.0,
            next_lift: 0.0,
        }
    }
}

impl PadBuild {
    /// The box the shape covers now, ordered.
    pub fn bounds(&self) -> Option<(Cell, Cell)> {
        match self.stage {
            Stage::Rest => None,
            Stage::Sizing { anchor, far, .. } => {
                let to: Cell = std::array::from_fn(|i| anchor[i].saturating_add(far[i]));
                Some((std::array::from_fn(|i| anchor[i].min(to[i])), std::array::from_fn(|i| anchor[i].max(to[i]))))
            }
        }
    }

    /// The pieces the shape is sent as, with the block in hand as `main`.
    pub fn plan(&self, main: u16) -> Vec<Piece> {
        let Some((min, max)) = self.bounds() else { return Vec::new() };
        let run_x = matches!(self.stage, Stage::Sizing { run_x: true, .. });
        let cells = shapes::shape_cells(self.shape, min, max, run_x);
        shapes::pieces(&shapes::paint(self.shape, &cells, self.pattern, main, self.accent.unwrap_or(main)))
    }
}

/// The first corner a shape is pulled to: its start size, across your view to the right, away
/// from you and up. Returns the corner's offset and whether stairs and roofs run along x.
pub fn start_far(shape: Shape, right: Vec3, ahead: Vec3) -> (Cell, bool) {
    let [w, h, d] = shape.start_size();
    let mut far = [0, h - 1, 0];
    let ahead_x = ahead.x.abs() > ahead.z.abs();
    let (fwd, side) = if ahead_x { (0, 2) } else { (2, 0) };
    let sign = |v: f32| if v < 0.0 { -1 } else { 1 };
    far[fwd] = (d - 1) * sign(if fwd == 0 { ahead.x } else { ahead.z });
    far[side] = (w - 1) * sign(if side == 0 { right.x } else { right.z });
    (far, ahead_x)
}

/// One step of the corner along the ground: `dir` is the stick's way on the ground; the larger
/// of its x and z wins. The corner stays within [`MOST`] of the anchor.
pub fn nudge(far: Cell, dir: Vec3) -> Cell {
    let mut far = far;
    let (axis, v) = if dir.x.abs() >= dir.z.abs() { (0, dir.x) } else { (2, dir.z) };
    if v != 0.0 {
        far[axis] = (far[axis] + if v > 0.0 { 1 } else { -1 }).clamp(-MOST, MOST);
    }
    far
}

/// The pieces of shapes on their way to the world, one at a time: the world runs one fill per
/// player at a time, so the next waits for the last one's answer. Kept on [`WorldClient`] so the
/// answers ([`Sender::answered`], [`Sender::refused`]) find it.
#[derive(Default, Debug)]
pub struct Sender {
    todo: VecDeque<Out>,
    /// the request out, when it went, what it was and how often it was tried
    waiting: Option<(u32, f64, Out, u8)>,
    /// a piece refused for a moment: sent again at this time
    retry_at: Option<(f64, Out, u8)>,
    /// the fills of the shape being sent
    building: Vec<u32>,
    /// shapes sent, newest last, as their fills' ids, for Undo
    built: Vec<Vec<u32>>,
    /// cells left out (someone's plot, or in the way) and pieces refused, told when a shape is done
    left: u32,
    refused: Option<EntityWhy>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Out {
    Fill(Piece),
    Unbuild(u32),
    /// the end of a shape's pieces: its fills become one Undo step
    End,
}

impl Sender {
    /// Queues a shape's pieces.
    pub fn shape(&mut self, ps: &[Piece]) {
        self.todo.extend(ps.iter().map(|p| Out::Fill(*p)));
        self.todo.push_back(Out::End);
    }

    /// Queues the undo of the newest shape. False when there is none.
    pub fn undo(&mut self) -> bool {
        let Some(ids) = self.built.pop() else { return false };
        self.todo.extend(ids.into_iter().rev().map(Out::Unbuild));
        true
    }

    pub fn busy(&self) -> bool {
        !self.todo.is_empty() || self.waiting.is_some() || self.retry_at.is_some()
    }

    /// How many pieces are still to go, for the HUD.
    pub fn pending(&self) -> usize {
        self.todo.iter().filter(|o| !matches!(o, Out::End)).count() + usize::from(self.waiting.is_some() || self.retry_at.is_some())
    }

    /// The world answered `id` (a fill or its undo). True when it was ours.
    pub fn answered(&mut self, id: u32, left: u32) -> bool {
        match self.waiting {
            Some((w, _, out, _)) if w == id => {
                self.waiting = None;
                if matches!(out, Out::Fill(_)) {
                    self.building.push(id);
                }
                self.left = self.left.saturating_add(left);
                true
            }
            _ => false,
        }
    }

    /// The world refused `id`. True when it was ours: a busy world or a full rate tries again a
    /// little later, anything else drops that piece and is told when the shape is done.
    pub fn refused(&mut self, id: u32, why: &EntityWhy, now: f64) -> bool {
        match self.waiting {
            Some((w, _, out, tries)) if w == id => {
                self.waiting = None;
                if matches!(why, EntityWhy::TooFast | EntityWhy::Unavailable) && tries < TRIES {
                    self.retry_at = Some((now + 0.25 * f64::from(tries + 1), out, tries + 1));
                } else {
                    self.refused = Some(why.clone());
                }
                true
            }
            _ => false,
        }
    }

    /// Sends the next piece if nothing is out. Returns what to tell the player, if anything.
    pub fn pump(&mut self, w: &mut WorldClient, now: f64) -> Option<String> {
        // an answer that never came (a dropped link) frees the line after a while
        if self.waiting.is_some_and(|(_, at, _, _)| now - at > 8.0) {
            self.waiting = None;
        }
        if self.waiting.is_some() {
            return None;
        }
        let (out, tries) = match self.retry_at {
            Some((at, out, tries)) if now >= at => {
                self.retry_at = None;
                (out, tries)
            }
            Some(_) => return None,
            None => (self.todo.pop_front()?, 0),
        };
        let id = super::drag::next_hand_id(w);
        match out {
            Out::Fill(p) => w.send(&ToServer::Fill { id, min: p.min, max: p.max, block: p.block, mode: FillMode::Solid }),
            Out::Unbuild(build) => w.send(&ToServer::Unbuild { id, build }),
            Out::End => {
                let ids = std::mem::take(&mut self.building);
                if !ids.is_empty() {
                    if self.built.len() == UNDO_KEPT {
                        self.built.remove(0);
                    }
                    self.built.push(ids);
                }
                let mut said = Vec::new();
                if let Some(why) = self.refused.take() {
                    said.push(format!("Part of it was refused: {why}"));
                }
                if self.left > 0 {
                    said.push(format!("{} blocks left as they were", self.left));
                }
                self.left = 0;
                return (!said.is_empty()).then(|| said.join(". "));
            }
        }
        self.waiting = Some((id, now, out, tries));
        None
    }
}

/// The buttons build mode reads, from the pad in use or the keyboard, this frame and last.
#[derive(Default, Clone, Copy, Debug)]
pub struct Buttons {
    pub shoulders: u8,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub undo: bool,
    pub stick: Vec2,
}

/// The gamepad buttons build mode takes from play while it is on.
const PAD_TAKEN: [GamepadButton; 8] = [
    GamepadButton::LeftTrigger,
    GamepadButton::RightTrigger,
    GamepadButton::LeftTrigger2,
    GamepadButton::RightTrigger2,
    GamepadButton::South,
    GamepadButton::East,
    GamepadButton::West,
    GamepadButton::Select,
];

fn read_pad(p: &Gamepad, s: &InputSettings) -> Buttons {
    let face = |b: GamepadButton| p.pressed(if s.nintendo_confirm { bindings::nintendo_swap(b) } else { b });
    let bit = |b: GamepadButton, v: u8| if p.pressed(b) { v } else { 0 };
    Buttons {
        shoulders: bit(GamepadButton::LeftTrigger, shapes::LB)
            | bit(GamepadButton::RightTrigger, shapes::RB)
            | bit(GamepadButton::LeftTrigger2, shapes::LT)
            | bit(GamepadButton::RightTrigger2, shapes::RT),
        a: face(GamepadButton::South),
        b: face(GamepadButton::East),
        x: face(GamepadButton::West),
        undo: p.pressed(GamepadButton::Select),
        stick: crate::input::dead_zone(p.left_stick(), s.dead_zone),
    }
}

/// The keyboard's stand-ins (U I J K for the shoulders, as in the prototype; Enter, Backspace,
/// X, Z; the arrows for the stick), for trying build mode without a controller.
fn read_keys(k: &ButtonInput<KeyCode>) -> Buttons {
    let bit = |c: KeyCode, v: u8| if k.pressed(c) { v } else { 0 };
    let f = |c: KeyCode| k.pressed(c) as i32 as f32;
    Buttons {
        shoulders: bit(KeyCode::KeyU, shapes::LB) | bit(KeyCode::KeyI, shapes::RB) | bit(KeyCode::KeyJ, shapes::LT) | bit(KeyCode::KeyK, shapes::RT),
        a: k.pressed(KeyCode::Enter),
        b: k.pressed(KeyCode::Backspace),
        x: k.pressed(KeyCode::KeyX),
        undo: k.pressed(KeyCode::KeyZ) && !k.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight]),
        stick: Vec2::new(f(KeyCode::ArrowRight) - f(KeyCode::ArrowLeft), f(KeyCode::ArrowUp) - f(KeyCode::ArrowDown)),
    }
}

/// Build mode's input, after the frame's actions are read and before play reads them: toggles
/// the mode, takes the buttons it uses, and steps the shape.
#[allow(clippy::too_many_arguments)]
pub fn input(
    mut st: ResMut<PadBuild>,
    mut w: ResMut<WorldClient>,
    mut actions: ResMut<Actions>,
    active: Res<ActiveDevice>,
    settings: Res<InputSettings>,
    mode: Res<UiMode>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    binds: Res<crate::input::Bindings>,
    editor: Option<Res<crate::editor::EditorState>>,
    mut last: Local<Buttons>,
) {
    let now = w.now();
    // the queue goes on whatever the mode, so a shape finishes after leaving it
    let mut send = std::mem::take(&mut w.pad_send);
    if let Some(text) = send.pump(&mut w, now) {
        w.notice(text);
    }
    w.pad_send = send;
    let playing = w.active() && w.ready && !w.watch && *mode == UiMode::Game && editor.is_none();
    if !playing {
        *last = Buttons::default();
        return;
    }
    if actions.just_pressed(Action::BuildMode) {
        st.on = !st.on;
        st.stage = Stage::Rest;
        st.chord = 0;
        w.notice(if st.on { "Build mode" } else { "Build mode off" });
    }
    if !st.on {
        *last = Buttons::default();
        return;
    }
    let pad = active.gamepad.and_then(|e| pads.get(e).ok()).filter(|_| active.is_gamepad());
    let now_b = match pad {
        Some(p) => {
            // take every play action on the buttons build mode reads
            for a in Action::ALL {
                if a.layer() == 1 && a != Action::BuildMode {
                    let b = binds.pad(a);
                    if b.iter().any(|x| PAD_TAKEN.contains(x)) {
                        actions.block(a);
                    }
                }
            }
            read_pad(p, &settings)
        }
        None => read_keys(&keys),
    };
    let pressed = |now: bool, was: bool| now && !was;
    let (a, b, x, undo) = (pressed(now_b.a, last.a), pressed(now_b.b, last.b), pressed(now_b.x, last.x), pressed(now_b.undo, last.undo));
    let shoulders_down = now_b.shoulders & !last.shoulders;
    st.held = now_b.shoulders;
    let main = w.selected();
    match st.stage {
        Stage::Rest => {
            // a chord: the shoulders gather while any is held, and pick when all are up
            st.chord |= now_b.shoulders;
            if now_b.shoulders == 0 && st.chord != 0 {
                match Shape::from_chord(st.chord) {
                    Some(s) => {
                        st.shape = s;
                        w.notice(s.label());
                    }
                    None => w.notice("No shape on three shoulders"),
                }
                st.chord = 0;
            }
            if b {
                st.shape = Shape::Block;
                w.notice("Block");
            }
            if x && let Some(h) = w.target {
                // the block you aim at goes in your hand; the one you had becomes the accent
                let got = w.view.get(h.cell);
                if got != 0 && got != main {
                    st.accent = Some(main);
                    w.pick_block(got);
                }
            }
            if undo && !w.pad_send.undo() {
                w.notice("Nothing built to undo");
            }
            if a && now_b.shoulders == 0 && let Some(h) = w.target {
                let anchor = if st.shape == Shape::Erase { h.cell } else { std::array::from_fn(|i| h.cell[i] + h.normal[i]) };
                if st.shape == Shape::Block {
                    // one block needs no sizing
                    w.pad_send.shape(&[Piece { min: anchor, max: anchor, block: main }]);
                } else {
                    let (far, run_x) = start_far(st.shape, w.ground_dir(Vec2::X), w.ground_dir(Vec2::Y));
                    st.stage = Stage::Sizing { anchor, far, run_x };
                }
            }
        }
        Stage::Sizing { anchor, mut far, run_x } => {
            // you stand still while sizing: the left stick moves the corner instead
            actions.movement = Vec2::ZERO;
            if now_b.stick.length() > 0.5 {
                if now >= st.next_nudge {
                    far = nudge(far, w.ground_dir(now_b.stick));
                    st.next_nudge = now + if last.stick.length() > 0.5 { 0.09 } else { 0.28 };
                }
            } else {
                st.next_nudge = 0.0;
            }
            // the triggers raise and lower it, the bumpers step the pattern
            let lift = i32::from(now_b.shoulders & shapes::RT != 0) - i32::from(now_b.shoulders & shapes::LT != 0);
            if lift != 0 {
                if now >= st.next_lift {
                    far[1] = (far[1] + lift).clamp(-MOST, MOST);
                    let fresh = shoulders_down & (shapes::LT | shapes::RT) != 0;
                    st.next_lift = now + if fresh { 0.3 } else { 0.1 };
                }
            }
            if shoulders_down & shapes::LB != 0 {
                st.pattern = st.pattern.step(true);
            }
            if shoulders_down & shapes::RB != 0 {
                st.pattern = st.pattern.step(false);
            }
            if x {
                // swap the paint: the accent into your hand
                let accent = st.accent.unwrap_or(main);
                if accent != main {
                    st.accent = Some(main);
                    w.pick_block(accent);
                }
            }
            st.stage = Stage::Sizing { anchor, far, run_x };
            if b {
                st.stage = Stage::Rest;
            } else if a {
                let plan = st.plan(w.selected());
                if plan.is_empty() {
                    w.notice("Too big to build");
                } else {
                    w.pad_send.shape(&plan);
                    st.stage = Stage::Rest;
                }
            }
        }
    }
    *last = now_b;
}

/// Draws the shape being sized: each piece's outline, main green, accent gold, erasing red, grey
/// where the hand rule would refuse it (out of reach; an editor may build further). At rest, the
/// cell a shape would start from.
pub fn preview(st: Res<PadBuild>, w: Res<WorldClient>, mut draw: Gizmos) {
    if !st.on {
        return;
    }
    let size = if w.block_size > 0.0 { w.block_size } else { vox_core::BLOCK_M };
    let editor = w.rights.as_ref().is_some_and(|r| r.editor);
    let cube = |draw: &mut Gizmos, min: Cell, max: Cell, c: Color| {
        let centre: [f32; 3] = std::array::from_fn(|i| (min[i] as f32 + max[i] as f32 + 1.0) * 0.5);
        let extent: [f32; 3] = std::array::from_fn(|i| (i64::from(max[i]) - i64::from(min[i]) + 1) as f32);
        draw.cube(Transform::from_translation(Vec3::from_array(centre) * size).with_scale(Vec3::from_array(extent) * size * 1.002), c);
    };
    match st.stage {
        Stage::Rest => {
            if let Some(h) = w.target {
                let c = if st.shape == Shape::Erase { h.cell } else { std::array::from_fn(|i| h.cell[i] + h.normal[i]) };
                cube(&mut draw, c, c, Color::srgba(1.0, 1.0, 1.0, 0.8));
            }
        }
        Stage::Sizing { .. } => {
            let main = w.selected();
            let accent = st.accent.unwrap_or(main);
            for p in st.plan(main) {
                let colour = if !editor && !hand_fill(w.body.pos, p.min, p.max) {
                    Color::srgba(0.6, 0.6, 0.6, 0.7)
                } else if p.block == 0 {
                    Color::srgba(1.0, 0.3, 0.25, 0.9)
                } else if p.block == accent && accent != main {
                    Color::srgba(1.0, 0.8, 0.25, 0.95)
                } else {
                    Color::srgba(0.3, 1.0, 0.4, 0.9)
                };
                cube(&mut draw, p.min, p.max, colour);
            }
            if let Some((min, max)) = st.bounds() {
                cube(&mut draw, min, max, Color::srgba(1.0, 1.0, 1.0, 0.25));
            }
        }
    }
}

/// A button in a hint: a pad button by its place, or a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Btn {
    Pad(GamepadButton),
    Key(&'static str),
}

/// One line of the build panel: buttons, then what they do; `on` marks the line in use now.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub buttons: Vec<Btn>,
    pub text: String,
    pub on: bool,
}

fn chord_buttons(mask: u8, pad: bool) -> Vec<Btn> {
    let all = [
        (shapes::LB, GamepadButton::LeftTrigger, "U"),
        (shapes::RB, GamepadButton::RightTrigger, "I"),
        (shapes::LT, GamepadButton::LeftTrigger2, "J"),
        (shapes::RT, GamepadButton::RightTrigger2, "K"),
    ];
    all.iter().filter(|(bit, _, _)| mask & bit != 0).map(|(_, b, k)| if pad { Btn::Pad(*b) } else { Btn::Key(k) }).collect()
}

/// What the build panel says: a title, the paint, then a line per control for the step you're
/// in. At rest it lists the shapes by chord, the one your shoulders hold lit.
pub fn panel_lines(st: &PadBuild, pad: bool, hand: &str, accent: &str, queued: usize) -> (String, Vec<Line>) {
    let p = |b: GamepadButton, k: &'static str| if pad { Btn::Pad(b) } else { Btn::Key(k) };
    let line = |buttons: Vec<Btn>, text: &str| Line { buttons, text: text.to_string(), on: false };
    let mut title = format!("Build: {} · {}", st.shape.label(), st.pattern.label());
    if queued > 0 {
        title.push_str(&format!(" · sending {queued}"));
    }
    let mut out = vec![Line { buttons: Vec::new(), text: format!("Paint {hand}, accent {accent}"), on: false }];
    match st.stage {
        Stage::Rest => {
            let lit = if st.held != 0 { st.held } else { st.chord };
            for s in Shape::ALL.into_iter().filter(|s| *s != Shape::Block) {
                out.push(Line { buttons: chord_buttons(s.chord(), pad), text: s.label().to_string(), on: s.chord() == lit || (lit == 0 && s == st.shape) });
            }
            out.push(line(vec![p(GamepadButton::South, "Enter")], "Start the shape where you aim"));
            out.push(line(vec![p(GamepadButton::West, "X")], "Paint with the block you aim at"));
            out.push(line(vec![p(GamepadButton::East, "Backspace")], "One block"));
            out.push(line(vec![p(GamepadButton::Select, "Z")], "Undo the last shape"));
            out.push(line(vec![p(GamepadButton::DPadRight, "C")], "Leave build mode"));
        }
        Stage::Sizing { .. } => {
            out.push(line(vec![p(GamepadButton::LeftThumb, "Arrows")], "Pull the corner"));
            out.push(line(vec![p(GamepadButton::LeftTrigger2, "J"), p(GamepadButton::RightTrigger2, "K")], "Lower, raise"));
            out.push(line(vec![p(GamepadButton::LeftTrigger, "U"), p(GamepadButton::RightTrigger, "I")], "Pattern"));
            out.push(line(vec![p(GamepadButton::West, "X")], "Swap paint and accent"));
            out.push(line(vec![p(GamepadButton::South, "Enter")], "Build it"));
            out.push(line(vec![p(GamepadButton::East, "Backspace")], "Cancel"));
        }
    }
    (title, out)
}

#[derive(Component)]
struct PanelRoot;

/// The build panel on the right of the HUD: drawn while build mode is on, redrawn when what it
/// says changes (a step, a chord, the paint, the device).
#[allow(clippy::too_many_arguments)]
fn panel(
    mut commands: Commands,
    st: Res<PadBuild>,
    w: Res<WorldClient>,
    mode: Res<UiMode>,
    active: Res<ActiveDevice>,
    style: Option<Res<hints::HintStyle>>,
    mut root: Local<Option<Entity>>,
    mut shown: Local<Option<(String, Vec<Line>, u32)>>,
) {
    let Some(style) = style else { return };
    let e = *root.get_or_insert_with(|| {
        commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    // the right: the clock, the minimap and the hearts are on the left
                    right: Val::Px(14.0),
                    // under the performance overlay, top right
                    top: Val::Px(176.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(2.0),
                    padding: UiRect::all(Val::Px(10.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.06, 0.09, 0.72)),
                Pickable::IGNORE,
                Visibility::Hidden,
                PanelRoot,
            ))
            .id()
    });
    let want = st.on && w.active() && w.ready && !w.watch && *mode == UiMode::Game;
    commands.entity(e).insert(if want { Visibility::Inherited } else { Visibility::Hidden });
    if !want {
        return;
    }
    let name = |id: u16| crate::hud::pretty(w.block_name(id));
    let main = w.selected();
    let (title, lines) = panel_lines(&st, active.is_gamepad(), &name(main), &name(st.accent.unwrap_or(main)), w.pad_send.pending());
    let key = (title.clone(), lines.clone(), active.generation);
    if shown.as_ref() == Some(&key) {
        return;
    }
    *shown = Some(key);
    let brand = match active.device {
        Device::Gamepad(b) => b,
        Device::KeyboardMouse => devices::Brand::Xbox,
    };
    let text = |s: &str, px: f32, c: Color| (Text::new(s.to_string()), TextFont { font: style.font.clone().into(), font_size: bevy::text::FontSize::Px(px), ..default() }, TextColor(c), hints::pixel_shadow());
    commands.entity(e).despawn_related::<Children>();
    commands.entity(e).with_children(|col| {
        col.spawn((Text::new(title), TextFont { font: style.title.clone().into(), font_size: bevy::text::FontSize::Px(24.0), ..default() }, TextColor(Color::srgb(0.98, 0.98, 1.0)), hints::pixel_shadow()));
        for l in lines {
            col.spawn(hints::hint_node()).with_children(|row| {
                for b in &l.buttons {
                    let cap = match b {
                        Btn::Pad(p) => devices::pad_cap(brand, *p),
                        Btn::Key(k) => devices::key_cap(k),
                    };
                    hints::spawn_cap(row, cap, &style, 18.0);
                }
                let colour = if l.on { Color::srgb(1.0, 0.85, 0.3) } else { Color::srgb(0.92, 0.93, 0.96) };
                row.spawn(text(&l.text, 14.0, colour));
            });
        }
    });
}

/// Build mode: its state, its input before play's, the outline and the panel.
pub struct PadBuildPlugin;

impl Plugin for PadBuildPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PadBuild>()
            .add_systems(PreUpdate, input.after(crate::input::read_actions))
            .add_systems(Update, (preview, panel).after(super::controls));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_starts_across_the_view_and_stairs_run_away_from_you() {
        // looking north (-z), right is +x
        let (far, run_x) = start_far(Shape::Wall, Vec3::X, -Vec3::Z);
        assert_eq!(far, [5, 3, 0]);
        assert!(!run_x);
        let (far, run_x) = start_far(Shape::Stairs, Vec3::X, -Vec3::Z);
        assert_eq!(far, [2, 3, -3]);
        assert!(!run_x, "the stairs climb along z, away from you");
        // looking east (+x), right is +z
        let (far, run_x) = start_far(Shape::Stairs, Vec3::Z, Vec3::X);
        assert_eq!(far, [3, 3, 2]);
        assert!(run_x);
    }

    #[test]
    fn the_stick_nudges_the_corner_on_its_main_axis_within_reach() {
        assert_eq!(nudge([0, 0, 0], Vec3::new(0.9, 0.0, 0.2)), [1, 0, 0]);
        assert_eq!(nudge([0, 0, 0], Vec3::new(0.1, 0.0, -0.8)), [0, 0, -1]);
        assert_eq!(nudge([MOST, 0, 0], Vec3::X), [MOST, 0, 0]);
    }

    #[test]
    fn a_sized_room_plans_a_few_pieces_with_the_hand_block() {
        let st = PadBuild { on: true, shape: Shape::Room, stage: Stage::Sizing { anchor: [0, 0, 0], far: [5, 3, -5], run_x: false }, ..default() };
        let plan = st.plan(7);
        assert!(!plan.is_empty() && plan.len() <= 5);
        assert!(plan.iter().all(|p| p.block == 7));
        assert_eq!(st.bounds(), Some(([0, 0, -5], [5, 3, 0])));
    }

    #[test]
    fn the_sender_sends_one_at_a_time_and_keeps_a_shape_as_one_undo() {
        let mut s = Sender::default();
        let p = Piece { min: [0, 0, 0], max: [3, 0, 0], block: 1 };
        s.shape(&[p, p]);
        assert!(s.busy());
        assert_eq!(s.pending(), 2);
        // answers are matched by id: a stranger's is not ours
        s.waiting = Some((10, 0.0, Out::Fill(p), 0));
        s.todo.pop_front();
        assert!(!s.answered(99, 0));
        assert!(s.answered(10, 2));
        s.waiting = Some((11, 0.0, Out::Fill(p), 0));
        s.todo.pop_front();
        // a busy world is tried again; anything else is given up and told
        assert!(s.refused(11, &EntityWhy::Unavailable, 1.0));
        assert!(s.retry_at.is_some());
        s.retry_at = None;
        s.waiting = Some((12, 0.0, Out::Fill(p), 0));
        assert!(s.answered(12, 0));
        assert_eq!(s.building, vec![10, 12]);
    }

    #[test]
    fn the_panel_lists_chords_at_rest_and_the_sizing_controls_after() {
        let mut st = PadBuild { on: true, shape: Shape::Room, ..default() };
        let (title, lines) = panel_lines(&st, true, "Stone", "Brick", 0);
        assert!(title.contains("Room"));
        let room = lines.iter().find(|l| l.text == "Room").unwrap();
        assert!(room.on, "the shape in hand is lit");
        assert_eq!(room.buttons, vec![Btn::Pad(GamepadButton::LeftTrigger2), Btn::Pad(GamepadButton::RightTrigger2)]);
        st.held = shapes::LB;
        let (_, lines) = panel_lines(&st, true, "Stone", "Brick", 0);
        assert!(lines.iter().find(|l| l.text == "Line").unwrap().on, "the held chord is lit");
        st.stage = Stage::Sizing { anchor: [0, 0, 0], far: [1, 1, 1], run_x: true };
        let (_, lines) = panel_lines(&st, false, "Stone", "Brick", 3);
        assert!(lines.iter().any(|l| l.text == "Build it" && l.buttons == vec![Btn::Key("Enter")]));
    }
}
