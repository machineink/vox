//! Which keys, mouse buttons and gamepad buttons do what. Defaults below; the controls menu
//! changes them, and they're saved with the input settings (a file on the desktop, the
//! browser's local storage on the web).

use std::collections::BTreeMap;

use bevy::{input::gamepad::GamepadButton, prelude::*};
use vox_settings::{ControlSettings, Controls};

use super::{Action, InputSettings};

/// One thing that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(GamepadButton),
}

/// Keyboard and mouse bindings, and gamepad bindings (by button position), per action.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Bindings {
    kbm: BTreeMap<Action, Vec<Input>>,
    pad: BTreeMap<Action, Vec<GamepadButton>>,
}

impl Default for Bindings {
    fn default() -> Self {
        use Action::*;
        use GamepadButton as G;
        use Input::{Key as K, Mouse as M};
        let kbm: &[(Action, &[Input])] = &[
            (Forward, &[K(KeyCode::KeyW)]),
            (Backward, &[K(KeyCode::KeyS)]),
            (Left, &[K(KeyCode::KeyA)]),
            (Right, &[K(KeyCode::KeyD)]),
            (Jump, &[K(KeyCode::Space)]),
            (Down, &[K(KeyCode::ShiftLeft)]),
            (Sprint, &[K(KeyCode::ControlLeft)]),
            (Break, &[M(MouseButton::Left)]),
            (Place, &[M(MouseButton::Right)]),
            (Pick, &[M(MouseButton::Middle)]),
            (HotbarNext, &[]),
            (HotbarPrev, &[]),
            (Inventory, &[K(KeyCode::KeyE)]),
            (Menu, &[K(KeyCode::Escape)]),
            (Chat, &[K(KeyCode::KeyT)]),
            (View, &[K(KeyCode::F5)]),
            (Fly, &[K(KeyCode::KeyF)]),
            (Confirm, &[K(KeyCode::Enter)]),
            (Back, &[K(KeyCode::Escape), K(KeyCode::Backspace)]),
            (TabNext, &[K(KeyCode::Tab), K(KeyCode::PageDown)]),
            (TabPrev, &[K(KeyCode::KeyQ), K(KeyCode::PageUp)]),
            (Alternate, &[K(KeyCode::KeyX)]),
            (QuickWheel, &[]),
            (EmoteWheel, &[K(KeyCode::KeyB)]),
            (LockOn, &[M(MouseButton::Right)]),
            (PushToTalk, &[K(KeyCode::KeyV)]),
            (VoiceChannel, &[K(KeyCode::KeyN)]),
            (BuildMode, &[K(KeyCode::KeyC)]),
            // Z, not R: R (and Q) turn the Diablo view, the mode combat needs. Ctrl+Z is undo
            // (`client::drag`), which the toggle leaves alone (`combat::combat_input`).
            (CombatMode, &[K(KeyCode::KeyZ)]),
            // H, not Q: Q (and R) turn the Diablo view, where the potion strip is. Every pad
            // button of the game layer is taken, so a controller binds it by hand.
            (QuickUse, &[K(KeyCode::KeyH)]),
            // J is free of the game layer's actions (Jump is Space); keyboard build mode reads it as a shoulder
            // but the journal does not open then (`journal::keys`)
            (Journal, &[K(KeyCode::KeyJ)]),
        ];
        let pad: &[(Action, &[GamepadButton])] = &[
            (Jump, &[G::South]),
            (Down, &[G::East]),
            (Sprint, &[G::LeftThumb]),
            (Break, &[G::RightTrigger2]),
            (Place, &[G::LeftTrigger2]),
            (Pick, &[G::West]),
            // the bumpers step through the quick blocks (RB forward, LB back, both wrap); the block
            // wheel is off for now, so it has no button
            (HotbarNext, &[G::RightTrigger]),
            (HotbarPrev, &[G::LeftTrigger]),
            (QuickWheel, &[]),
            (EmoteWheel, &[G::DPadLeft]),
            (LockOn, &[G::LeftTrigger2]),
            (Inventory, &[G::North]),
            (Menu, &[G::Start]),
            // chat has no field yet, so its old d-pad button went to build mode (layout 3)
            (Chat, &[]),
            (BuildMode, &[G::DPadRight]),
            (View, &[G::DPadUp]),
            (Fly, &[G::DPadDown]),
            (Confirm, &[G::South]),
            (Back, &[G::East]),
            (TabNext, &[G::RightTrigger]),
            (TabPrev, &[G::LeftTrigger]),
            (Alternate, &[G::West]),
            (PushToTalk, &[G::RightThumb]),
            (VoiceChannel, &[G::Select]),
        ];
        Bindings {
            kbm: kbm.iter().map(|(a, i)| (*a, i.to_vec())).collect(),
            pad: pad.iter().map(|(a, b)| (*a, b.to_vec())).collect(),
        }
    }
}

/// Actions with no button in the defaults, on purpose, and why. Anything else must have a gamepad
/// button (the test below checks this), so a new action is either reachable on a controller or
/// listed here on purpose.
pub const UNBOUND: &[(Action, &str)] = &[(Action::QuickWheel, "the block wheel is off for now (wheel::BLOCK_WHEEL); the hotbar takes its place")];

/// Actions with a key but, on purpose, no gamepad button, and why.
pub const NO_PAD: &[(Action, &str)] = &[
    (Action::Chat, "the game's chat has no text field yet, so its d-pad button went to build mode (layout 3)"),
    (Action::CombatMode, "combat mode aims with the mouse pointer from above; a controller has no pointer to aim with yet"),
    (Action::QuickUse, "every gamepad button of the game layer is taken; it can be bound by hand"),
    (Action::Journal, "every gamepad button of the game layer is taken; it can be bound by hand"),
];

/// Actions the left stick drives (walking), so they have no button in the table above.
pub const STICK_ACTIONS: &[Action] = &[Action::Forward, Action::Backward, Action::Left, Action::Right];

impl Bindings {
    pub fn kbm(&self, a: Action) -> &[Input] {
        self.kbm.get(&a).map_or(&[], |v| v.as_slice())
    }
    pub fn pad(&self, a: Action) -> &[GamepadButton] {
        self.pad.get(&a).map_or(&[], |v| v.as_slice())
    }
    /// Bind `input` to `a`, replacing that device's bindings for it. Anything else that used
    /// the same input loses it (one input, one action), except actions of another layer (menus,
    /// the emote wheel's lock-on), which share buttons with the game on purpose.
    pub fn set(&mut self, a: Action, input: Input) {
        let clash = |b: Action| b != a && b.layer() == a.layer();
        match input {
            Input::Pad(b) => {
                for (k, v) in self.pad.iter_mut() {
                    if clash(*k) {
                        v.retain(|x| *x != b);
                    }
                }
                self.pad.insert(a, vec![b]);
            }
            other => {
                for (k, v) in self.kbm.iter_mut() {
                    if clash(*k) {
                        v.retain(|x| *x != other);
                    }
                }
                self.kbm.insert(a, vec![other]);
            }
        }
    }
    /// Back to the defaults for one action.
    pub fn reset(&mut self, a: Action) {
        let d = Bindings::default();
        self.kbm.insert(a, d.kbm(a).to_vec());
        self.pad.insert(a, d.pad(a).to_vec());
    }
}

/// Nintendo's convention: confirm on the right, back on the bottom (and X and Y swap).
pub fn nintendo_swap(b: GamepadButton) -> GamepadButton {
    use GamepadButton as G;
    match b {
        G::South => G::East,
        G::East => G::South,
        G::West => G::North,
        G::North => G::West,
        other => other,
    }
}

// ---- names, for saving and for showing

const KEYS: &[(KeyCode, &str)] = &[
    (KeyCode::KeyA, "A"),
    (KeyCode::KeyB, "B"),
    (KeyCode::KeyC, "C"),
    (KeyCode::KeyD, "D"),
    (KeyCode::KeyE, "E"),
    (KeyCode::KeyF, "F"),
    (KeyCode::KeyG, "G"),
    (KeyCode::KeyH, "H"),
    (KeyCode::KeyI, "I"),
    (KeyCode::KeyJ, "J"),
    (KeyCode::KeyK, "K"),
    (KeyCode::KeyL, "L"),
    (KeyCode::KeyM, "M"),
    (KeyCode::KeyN, "N"),
    (KeyCode::KeyO, "O"),
    (KeyCode::KeyP, "P"),
    (KeyCode::KeyQ, "Q"),
    (KeyCode::KeyR, "R"),
    (KeyCode::KeyS, "S"),
    (KeyCode::KeyT, "T"),
    (KeyCode::KeyU, "U"),
    (KeyCode::KeyV, "V"),
    (KeyCode::KeyW, "W"),
    (KeyCode::KeyX, "X"),
    (KeyCode::KeyY, "Y"),
    (KeyCode::KeyZ, "Z"),
    (KeyCode::Digit0, "0"),
    (KeyCode::Space, "Space"),
    (KeyCode::Enter, "Enter"),
    (KeyCode::Escape, "Esc"),
    (KeyCode::Backspace, "Backspace"),
    (KeyCode::Tab, "Tab"),
    (KeyCode::ShiftLeft, "Shift"),
    (KeyCode::ShiftRight, "Right Shift"),
    (KeyCode::ControlLeft, "Ctrl"),
    (KeyCode::ControlRight, "Right Ctrl"),
    (KeyCode::AltLeft, "Alt"),
    (KeyCode::CapsLock, "Caps Lock"),
    (KeyCode::PageUp, "Page Up"),
    (KeyCode::PageDown, "Page Down"),
    (KeyCode::Home, "Home"),
    (KeyCode::End, "End"),
    (KeyCode::Insert, "Insert"),
    (KeyCode::Delete, "Delete"),
    (KeyCode::ArrowUp, "Up"),
    (KeyCode::ArrowDown, "Down"),
    (KeyCode::ArrowLeft, "Left"),
    (KeyCode::ArrowRight, "Right"),
    (KeyCode::Backquote, "`"),
    (KeyCode::Minus, "-"),
    (KeyCode::Equal, "="),
    (KeyCode::BracketLeft, "["),
    (KeyCode::BracketRight, "]"),
    (KeyCode::Semicolon, ";"),
    (KeyCode::Quote, "'"),
    (KeyCode::Comma, ","),
    (KeyCode::Period, "."),
    (KeyCode::Slash, "/"),
    (KeyCode::Backslash, "\\"),
    (KeyCode::F1, "F1"),
    (KeyCode::F2, "F2"),
    (KeyCode::F3, "F3"),
    (KeyCode::F4, "F4"),
    (KeyCode::F5, "F5"),
    (KeyCode::F6, "F6"),
    (KeyCode::F7, "F7"),
    (KeyCode::F8, "F8"),
    (KeyCode::F9, "F9"),
    (KeyCode::F10, "F10"),
];

const MICE: &[(MouseButton, &str)] = &[
    (MouseButton::Left, "Left click"),
    (MouseButton::Right, "Right click"),
    (MouseButton::Middle, "Middle click"),
    (MouseButton::Back, "Mouse back"),
    (MouseButton::Forward, "Mouse forward"),
];

const PAD: &[(GamepadButton, &str)] = &[
    (GamepadButton::South, "South"),
    (GamepadButton::East, "East"),
    (GamepadButton::West, "West"),
    (GamepadButton::North, "North"),
    (GamepadButton::LeftTrigger, "LeftBumper"),
    (GamepadButton::RightTrigger, "RightBumper"),
    (GamepadButton::LeftTrigger2, "LeftTrigger"),
    (GamepadButton::RightTrigger2, "RightTrigger"),
    (GamepadButton::LeftThumb, "LeftStick"),
    (GamepadButton::RightThumb, "RightStick"),
    (GamepadButton::Select, "Select"),
    (GamepadButton::Start, "Start"),
    (GamepadButton::DPadUp, "DPadUp"),
    (GamepadButton::DPadDown, "DPadDown"),
    (GamepadButton::DPadLeft, "DPadLeft"),
    (GamepadButton::DPadRight, "DPadRight"),
];

/// A key's name on a keycap ("Space", "E"); `None` for keys that can't be bound.
pub fn key_name(k: KeyCode) -> Option<&'static str> {
    KEYS.iter().find(|(c, _)| *c == k).map(|(_, n)| *n)
}

pub fn mouse_name(m: MouseButton) -> Option<&'static str> {
    MICE.iter().find(|(c, _)| *c == m).map(|(_, n)| *n)
}

/// Can this key be bound (it has a name)?
pub fn bindable(k: KeyCode) -> bool {
    key_name(k).is_some()
}

fn input_to_str(i: &Input) -> Option<String> {
    match i {
        Input::Key(k) => key_name(*k).map(|n| format!("key:{n}")),
        Input::Mouse(m) => mouse_name(*m).map(|n| format!("mouse:{n}")),
        Input::Pad(b) => PAD.iter().find(|(c, _)| c == b).map(|(_, n)| format!("pad:{n}")),
    }
}

fn input_from_str(s: &str) -> Option<Input> {
    let (kind, name) = s.split_once(':')?;
    match kind {
        "key" => KEYS.iter().find(|(_, n)| *n == name).map(|(c, _)| Input::Key(*c)),
        "mouse" => MICE.iter().find(|(_, n)| *n == name).map(|(c, _)| Input::Mouse(*c)),
        "pad" => PAD.iter().find(|(_, n)| *n == name).map(|(c, _)| Input::Pad(*c)),
        _ => None,
    }
}

/// The layout of the default bindings that saved controls were made from. 1: the bumpers hold
/// the block and emote wheels instead of cycling the hotbar (2026-11-28). 2: the reference game's
/// defaults, and the block wheel off (2026-12). 3: the d-pad's right takes build mode from chat
/// (2026-12-15). Files from before have no version (0); older files are moved to the newest
/// layout once, by [`Bindings::migrate`].
const LAYOUT: u32 = 3;

/// The name an action is saved under (its variant's name, as serde writes it).
fn action_name(a: Action) -> String {
    serde_json::to_value(a).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

/// The action a saved name stands for; `None` for a name this version doesn't know.
fn action_from_name(name: &str) -> Option<Action> {
    Action::ALL.iter().copied().find(|a| action_name(*a) == name)
}

impl From<&InputSettings> for ControlSettings {
    fn from(s: &InputSettings) -> Self {
        ControlSettings {
            mouse_look: s.mouse_look,
            stick_look: s.stick_look,
            invert_y: s.invert_y,
            dead_zone: s.dead_zone,
            nintendo_confirm: s.nintendo_confirm,
            minimap: s.minimap.name().to_string(),
            minimap_zoom: s.minimap_zoom.min(2),
        }
    }
}

impl From<&ControlSettings> for InputSettings {
    fn from(s: &ControlSettings) -> Self {
        InputSettings {
            mouse_look: s.mouse_look,
            stick_look: s.stick_look,
            invert_y: s.invert_y,
            dead_zone: s.dead_zone,
            nintendo_confirm: s.nintendo_confirm,
            minimap: crate::minimap::Minimap::from_name(&s.minimap),
            minimap_zoom: s.minimap_zoom.min(2),
        }
    }
}

impl Bindings {
    /// What's saved: bindings by name (the file's format is `vox_settings::Controls`).
    fn to_saved(&self, settings: &InputSettings) -> Controls {
        let names = |v: Vec<Input>| v.iter().filter_map(input_to_str).collect::<Vec<_>>();
        Controls {
            version: LAYOUT,
            keyboard: self.kbm.iter().map(|(a, v)| (action_name(*a), names(v.clone()))).collect(),
            gamepad: self.pad.iter().map(|(a, v)| (action_name(*a), names(v.iter().map(|b| Input::Pad(*b)).collect()))).collect(),
            settings: settings.into(),
        }
    }

    fn from_saved(s: &Controls) -> Bindings {
        // a binding a file leaves out keeps the default of the layout the file was saved under
        let mut b = match s.version {
            v if v < 2 => layout_one_defaults(),
            2 => layout_two_defaults(),
            _ => Bindings::default(),
        };
        // an action this version doesn't know (from a newer one) is left out
        for (a, v) in s.keyboard.iter().filter_map(|(n, v)| Some((action_from_name(n)?, v))) {
            b.kbm.insert(a, v.iter().filter_map(|n| input_from_str(n)).filter(|i| !matches!(i, Input::Pad(_))).collect());
        }
        // a file from before combat mode has no entry for it: it gets Z only if the player has not
        // put Z on something else
        let z = Input::Key(KeyCode::KeyZ);
        if !s.keyboard.contains_key(&action_name(Action::CombatMode)) && Action::ALL.iter().any(|a| *a != Action::CombatMode && a.layer() == 1 && b.kbm(*a).contains(&z)) {
            b.kbm.insert(Action::CombatMode, Vec::new());
        }
        // the same for the potion key (H)
        let h = Input::Key(KeyCode::KeyH);
        if !s.keyboard.contains_key(&action_name(Action::QuickUse)) && Action::ALL.iter().any(|a| *a != Action::QuickUse && a.layer() == 1 && b.kbm(*a).contains(&h)) {
            b.kbm.insert(Action::QuickUse, Vec::new());
        }
        // and the journal key (J)
        let j = Input::Key(KeyCode::KeyJ);
        if !s.keyboard.contains_key(&action_name(Action::Journal)) && Action::ALL.iter().any(|a| *a != Action::Journal && a.layer() == 1 && b.kbm(*a).contains(&j)) {
            b.kbm.insert(Action::Journal, Vec::new());
        }
        for (a, v) in s.gamepad.iter().filter_map(|(n, v)| Some((action_from_name(n)?, v))) {
            let pads = v
                .iter()
                .filter_map(|n| match input_from_str(n) {
                    Some(Input::Pad(p)) => Some(p),
                    _ => None,
                })
                .collect();
            b.pad.insert(a, pads);
        }
        if s.version < LAYOUT {
            b.migrate(s.version);
        } else if !s.gamepad.contains_key("BuildMode") && b.pad(Action::Chat) == [GamepadButton::DPadRight] {
            // a layout-2 file the launcher saved again as layout 3 (it cannot migrate): chat's old
            // default button goes to build mode, as the migration would have moved it
            b.pad.insert(Action::Chat, Vec::new());
        }
        b
    }

    /// Move controls saved under an older layout to this one, keeping what the player chose
    /// where it doesn't clash. Layout 1: the bumpers stop cycling blocks and hold the wheels (the
    /// block wheel leaves the d-pad, which then gets the voice channel).
    fn migrate(&mut self, from: u32) {
        use GamepadButton as G;
        if from < 1 {
            for a in [Action::HotbarNext, Action::HotbarPrev] {
                if let Some(v) = self.pad.get_mut(&a) {
                    v.retain(|b| !matches!(b, G::LeftTrigger | G::RightTrigger));
                }
            }
            // the block wheel moves to the left bumper unless the player had put it elsewhere
            if matches!(self.pad(Action::QuickWheel), [] | [G::DPadLeft]) {
                self.set(Action::QuickWheel, Input::Pad(G::LeftTrigger));
            }
            if self.pad(Action::EmoteWheel).is_empty() {
                self.set(Action::EmoteWheel, Input::Pad(G::RightTrigger));
            }
            let taken = |b: &Bindings, btn: G| Action::ALL.iter().any(|a| a.layer() == 1 && b.pad(*a).contains(&btn));
            if self.pad(Action::VoiceChannel).is_empty() && !taken(self, G::DPadLeft) {
                self.set(Action::VoiceChannel, Input::Pad(G::DPadLeft));
            }
            let key_taken = Action::ALL.iter().any(|a| a.layer() == 1 && self.kbm(*a).contains(&Input::Key(KeyCode::KeyG)));
            if self.kbm(Action::EmoteWheel).is_empty() && !key_taken {
                self.kbm.insert(Action::EmoteWheel, vec![Input::Key(KeyCode::KeyG)]);
            }
        }
        if from < 2 {
            self.move_from_layout_one();
        } else if from < 3 {
            // layout 2 to 3: chat's d-pad button, if still there, goes to build mode
            let old = layout_two_defaults();
            let new = Bindings::default();
            move_defaults(&mut self.kbm, &old.kbm, &new.kbm);
            move_defaults(&mut self.pad, &old.pad, &new.pad);
        }
    }

    /// Layout 2 (the reference game's defaults, the block wheel off): each binding still at its
    /// layout-1 default moves to the new one, and a binding the player changed keeps its place.
    fn move_from_layout_one(&mut self) {
        let old = layout_one_defaults();
        let new = Bindings::default();
        move_defaults(&mut self.kbm, &old.kbm, &new.kbm);
        move_defaults(&mut self.pad, &old.pad, &new.pad);
    }
}

/// Moves one device's bindings from the layout-1 defaults to the new ones. The buttons the player
/// chose hold their places first. A moved default that would share a button with one of those (in
/// the same layer) stays where it is; if something else already holds its button, it is cleared,
/// so no two actions in a layer end up on one button.
fn move_defaults<T: Copy + PartialEq>(
    now: &mut BTreeMap<Action, Vec<T>>,
    old: &BTreeMap<Action, Vec<T>>,
    new: &BTreeMap<Action, Vec<T>>,
) {
    fn get<T: Copy>(m: &BTreeMap<Action, Vec<T>>, a: Action) -> Vec<T> {
        m.get(&a).cloned().unwrap_or_default()
    }
    let mut held: Vec<(u8, T)> = Vec::new();
    for a in Action::ALL {
        let current = get(now, a);
        if current != get(old, a) {
            held.extend(current.into_iter().map(|b| (a.layer(), b)));
        }
    }
    let free = |held: &[(u8, T)], a: Action, buttons: &[T]| buttons.iter().all(|b| !held.contains(&(a.layer(), *b)));
    for a in Action::ALL {
        let current = get(now, a);
        if current != get(old, a) {
            continue;
        }
        let target = get(new, a);
        if target != current && free(&held, a, &target) {
            held.extend(target.iter().map(|b| (a.layer(), *b)));
            now.insert(a, target);
        } else if free(&held, a, &current) {
            held.extend(current.iter().map(|b| (a.layer(), *b)));
        } else {
            now.insert(a, Vec::new());
        }
    }
}

/// The defaults of layout 2, as the controls were saved before layout 3: today's, with chat on
/// the d-pad's right and no build mode. Only loading and the migration read it.
fn layout_two_defaults() -> Bindings {
    let mut b = Bindings::default();
    b.kbm.remove(&Action::BuildMode);
    b.pad.remove(&Action::BuildMode);
    b.pad.insert(Action::Chat, vec![GamepadButton::DPadRight]);
    b
}

/// The defaults of layout 1, as the controls were saved before layout 2. Only the migration reads
/// it: a saved binding equal to one of these is one the player never changed.
fn layout_one_defaults() -> Bindings {
    use Action::*;
    use GamepadButton as G;
    use Input::{Key as K, Mouse as M};
    let kbm: &[(Action, &[Input])] = &[
        (Forward, &[K(KeyCode::KeyW)]),
        (Backward, &[K(KeyCode::KeyS)]),
        (Left, &[K(KeyCode::KeyA)]),
        (Right, &[K(KeyCode::KeyD)]),
        (Jump, &[K(KeyCode::Space)]),
        (Down, &[K(KeyCode::ShiftLeft)]),
        (Sprint, &[K(KeyCode::ControlLeft)]),
        (Break, &[M(MouseButton::Left)]),
        (Place, &[M(MouseButton::Right)]),
        (Pick, &[M(MouseButton::Middle)]),
        (HotbarNext, &[]),
        (HotbarPrev, &[]),
        (Inventory, &[K(KeyCode::KeyE)]),
        (Menu, &[K(KeyCode::Escape)]),
        (Chat, &[K(KeyCode::KeyT)]),
        (View, &[K(KeyCode::F5), K(KeyCode::KeyV)]),
        (Fly, &[K(KeyCode::KeyF)]),
        (Confirm, &[K(KeyCode::Enter)]),
        (Back, &[K(KeyCode::Escape), K(KeyCode::Backspace)]),
        (TabNext, &[K(KeyCode::Tab), K(KeyCode::PageDown)]),
        (TabPrev, &[K(KeyCode::KeyQ), K(KeyCode::PageUp)]),
        (Alternate, &[K(KeyCode::KeyX)]),
        (QuickWheel, &[K(KeyCode::Tab)]),
        (EmoteWheel, &[K(KeyCode::KeyG)]),
        (LockOn, &[M(MouseButton::Right)]),
        (PushToTalk, &[K(KeyCode::KeyB)]),
        (VoiceChannel, &[K(KeyCode::KeyN)]),
    ];
    let pad: &[(Action, &[GamepadButton])] = &[
        (Jump, &[G::South]),
        (Down, &[G::RightThumb]),
        (Sprint, &[G::LeftThumb]),
        (Break, &[G::RightTrigger2]),
        (Place, &[G::LeftTrigger2]),
        (Pick, &[G::West]),
        (HotbarNext, &[]),
        (HotbarPrev, &[]),
        (QuickWheel, &[G::LeftTrigger]),
        (EmoteWheel, &[G::RightTrigger]),
        (LockOn, &[G::LeftTrigger2]),
        (Inventory, &[G::North]),
        (Menu, &[G::Start]),
        (Chat, &[G::Select]),
        (View, &[G::DPadUp]),
        (Fly, &[G::DPadDown]),
        (Confirm, &[G::South]),
        (Back, &[G::East]),
        (TabNext, &[G::RightTrigger]),
        (TabPrev, &[G::LeftTrigger]),
        (Alternate, &[G::West]),
        (PushToTalk, &[G::DPadRight]),
        (VoiceChannel, &[G::DPadLeft]),
    ];
    Bindings {
        kbm: kbm.iter().map(|(a, i)| (*a, i.to_vec())).collect(),
        pad: pad.iter().map(|(a, b)| (*a, b.to_vec())).collect(),
    }
}

/// The saved bindings and settings as JSON.
pub fn to_json(b: &Bindings, s: &InputSettings) -> String {
    b.to_saved(s).to_json()
}

/// Bindings and settings from JSON; anything missing or unreadable keeps its default.
pub fn from_json(text: &str) -> (Bindings, InputSettings) {
    from_controls(&Controls::from_json(text))
}

fn from_controls(saved: &Controls) -> (Bindings, InputSettings) {
    let b = if saved.keyboard.is_empty() && saved.gamepad.is_empty() { Bindings::default() } else { Bindings::from_saved(saved) };
    (b, (&saved.settings).into())
}

/// The player's saved controls, or the defaults.
pub fn load() -> (Bindings, InputSettings) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        from_controls(&Controls::load(&crate::files::user_dir()))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let stored = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item("vox.controls").ok().flatten());
        match stored {
            Some(t) => from_json(&t),
            None => (Bindings::default(), InputSettings::default()),
        }
    }
}

/// Keep the player's controls for next time.
pub fn save(b: &Bindings, s: &InputSettings) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dir = crate::files::user_dir();
        if let Err(e) = b.to_saved(s).save(&dir) {
            crate::note!("[input] can't save {}: {e}", dir.join(vox_settings::CONTROLS_FILE).display());
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let text = to_json(b, s);
        if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = s.set_item("vox.controls", &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The controls as an older build saved them: the bindings, with the layout it wrote.
    fn saved_as(b: &Bindings, version: u32) -> String {
        let mut s = b.to_saved(&InputSettings::default());
        s.version = version;
        serde_json::to_string(&s).unwrap()
    }

    /// Two in-game actions that share a button (keyboard or gamepad). Menu actions may share with
    /// game ones (Confirm and Jump), and LockOn with Place: those pairs are on purpose.
    fn in_game_clashes(b: &Bindings) -> Vec<String> {
        let acts: Vec<Action> = Action::ALL.iter().copied().filter(|a| a.layer() == 1).collect();
        let mut out = Vec::new();
        for (i, a) in acts.iter().enumerate() {
            for c in &acts[i + 1..] {
                for k in b.kbm(*a) {
                    if b.kbm(*c).contains(k) {
                        out.push(format!("{a:?} and {c:?} share {k:?}"));
                    }
                }
                for p in b.pad(*a) {
                    if b.pad(*c).contains(p) {
                        out.push(format!("{a:?} and {c:?} share {p:?}"));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_action_is_on_a_controller_or_unbound_on_purpose() {
        let b = Bindings::default();
        for (a, reason) in UNBOUND {
            assert!(!reason.trim().is_empty(), "{a:?} needs a reason");
        }
        for a in Action::ALL {
            let stick = STICK_ACTIONS.contains(&a);
            let pad = !b.pad(a).is_empty();
            let unbound = UNBOUND.iter().any(|(k, _)| *k == a);
            let no_pad = NO_PAD.iter().any(|(k, _)| *k == a);
            assert!(!(no_pad && pad), "{a:?} is in NO_PAD but has a gamepad button");
            let unbound = unbound || no_pad;
            assert!(stick || pad || unbound, "{a:?} has no gamepad button and is not in UNBOUND");
            assert!(!(unbound && (stick || pad)), "{a:?} is in UNBOUND but has a gamepad button");
            assert!(no_pad || !(unbound && !b.kbm(a).is_empty()), "{a:?} is in UNBOUND but has a key");
        }
    }

    #[test]
    fn every_action_has_a_key_or_is_a_wheel_step() {
        let b = Bindings::default();
        for a in Action::ALL {
            // next and previous block are the number keys and the mouse wheel, and the bumpers
            let wheel = matches!(a, Action::HotbarNext | Action::HotbarPrev);
            let unbound = UNBOUND.iter().any(|(k, _)| *k == a);
            assert!(wheel || unbound || !b.kbm(a).is_empty(), "{a:?} has no key");
        }
    }

    #[test]
    fn combat_mode_is_bound_to_z_and_the_key_is_free() {
        let b = Bindings::default();
        assert_eq!(b.kbm(Action::CombatMode), &[Input::Key(KeyCode::KeyZ)]);
        assert!(b.pad(Action::CombatMode).is_empty(), "it is in NO_PAD on purpose");
        for a in Action::ALL.iter().filter(|a| **a != Action::CombatMode && a.layer() == 1) {
            assert!(!b.kbm(*a).contains(&Input::Key(KeyCode::KeyZ)), "{a:?} shares Z with combat mode");
        }
    }

    #[test]
    fn a_file_with_z_on_another_action_leaves_combat_mode_unbound() {
        let mut b = Bindings::default();
        b.kbm.remove(&Action::CombatMode);
        b.set(Action::Fly, Input::Key(KeyCode::KeyZ));
        let mut saved = b.to_saved(&InputSettings::default());
        saved.keyboard.remove("CombatMode");
        saved.gamepad.remove("CombatMode");
        let loaded = Bindings::from_saved(&saved);
        assert_eq!(loaded.kbm(Action::Fly), &[Input::Key(KeyCode::KeyZ)]);
        assert!(loaded.kbm(Action::CombatMode).is_empty(), "Z is taken, so combat mode has no key");
        // a file with Z free gets the default
        saved.keyboard.insert("Fly".into(), vec!["key:F".into()]);
        assert_eq!(Bindings::from_saved(&saved).kbm(Action::CombatMode), &[Input::Key(KeyCode::KeyZ)]);
        // a file that names it keeps what it says
        saved.keyboard.insert("CombatMode".into(), vec![]);
        saved.keyboard.insert("Fly".into(), vec!["key:Z".into()]);
        assert!(Bindings::from_saved(&saved).kbm(Action::CombatMode).is_empty());
    }

    #[test]
    fn combat_mode_is_labelled_and_in_game() {
        assert_eq!(Action::CombatMode.label(), "Combat mode");
        assert!(Action::CombatMode.in_game());
    }

    #[test]
    fn bindings_quick_use_is_the_last_action_on_h_with_no_pad_button() {
        assert_eq!(Action::ALL.iter().position(|a| *a == Action::QuickUse), Some(29));
        assert_eq!(Action::QuickUse.label(), "Use potion");
        assert!(Action::QuickUse.in_game());
        let b = Bindings::default();
        assert_eq!(b.kbm(Action::QuickUse), &[Input::Key(KeyCode::KeyH)]);
        assert!(b.pad(Action::QuickUse).is_empty(), "it is in NO_PAD on purpose");
        for a in Action::ALL.iter().filter(|a| **a != Action::QuickUse && a.layer() == 1) {
            assert!(!b.kbm(*a).contains(&Input::Key(KeyCode::KeyH)), "{a:?} shares H with quick use");
        }
    }

    #[test]
    fn bindings_a_file_with_h_on_another_action_leaves_quick_use_unbound() {
        let mut b = Bindings::default();
        b.kbm.remove(&Action::QuickUse);
        b.set(Action::Fly, Input::Key(KeyCode::KeyH));
        let mut saved = b.to_saved(&InputSettings::default());
        saved.keyboard.remove("QuickUse");
        saved.gamepad.remove("QuickUse");
        assert!(Bindings::from_saved(&saved).kbm(Action::QuickUse).is_empty(), "H is taken, so quick use has no key");
        // a file with H free gets the default
        saved.keyboard.insert("Fly".into(), vec!["key:F".into()]);
        assert_eq!(Bindings::from_saved(&saved).kbm(Action::QuickUse), &[Input::Key(KeyCode::KeyH)]);
    }

    #[test]
    fn bindings_journal_is_the_last_action_on_j_and_nothing_shares_it() {
        assert_eq!(Action::ALL.last(), Some(&Action::Journal));
        assert_eq!(Action::ALL.len(), 31);
        assert_eq!(Action::Journal.label(), "Journal");
        assert!(Action::Journal.in_game());
        let b = Bindings::default();
        assert_eq!(b.kbm(Action::Journal), &[Input::Key(KeyCode::KeyJ)]);
        assert!(b.pad(Action::Journal).is_empty(), "it is in NO_PAD on purpose");
        for a in Action::ALL.iter().filter(|a| **a != Action::Journal && a.layer() == 1) {
            assert!(!b.kbm(*a).contains(&Input::Key(KeyCode::KeyJ)), "{a:?} shares J with the journal");
        }
        assert_eq!(in_game_clashes(&b), Vec::<String>::new(), "no two default bindings collide");
    }

    #[test]
    fn bindings_a_file_with_j_on_another_action_leaves_the_journal_unbound() {
        let mut b = Bindings::default();
        b.kbm.remove(&Action::Journal);
        b.set(Action::Jump, Input::Key(KeyCode::KeyJ));
        let mut saved = b.to_saved(&InputSettings::default());
        saved.keyboard.remove("Journal");
        saved.gamepad.remove("Journal");
        assert!(Bindings::from_saved(&saved).kbm(Action::Journal).is_empty(), "J is taken, so the journal has no key");
        // a file with J free gets the default
        saved.keyboard.insert("Jump".into(), vec!["key:Space".into()]);
        assert_eq!(Bindings::from_saved(&saved).kbm(Action::Journal), &[Input::Key(KeyCode::KeyJ)]);
    }

    #[test]
    fn all_lists_every_action_once() {
        // Action's variants have no explicit numbers, so `as usize` is their place in the enum.
        // Journal is the last variant: when adding one after it, move this bound.
        let mut places: Vec<usize> = Action::ALL.iter().map(|a| *a as usize).collect();
        places.sort_unstable();
        assert_eq!(places, (0..=Action::Journal as usize).collect::<Vec<_>>());
    }

    #[test]
    fn saving_and_loading_keeps_bindings_and_settings() {
        let mut b = Bindings::default();
        b.set(Action::Jump, Input::Key(KeyCode::KeyJ));
        b.set(Action::Break, Input::Pad(GamepadButton::RightTrigger));
        let s = InputSettings { invert_y: true, ..default() };
        let (b2, s2) = from_json(&to_json(&b, &s));
        assert_eq!(b2, b);
        assert_eq!(s2, s);
        assert_eq!(from_json("not json").0, Bindings::default());
    }

    #[test]
    fn the_defaults_follow_the_reference_game() {
        use GamepadButton as G;
        use Input::{Key as K, Mouse as M};
        let b = Bindings::default();
        // keyboard and mouse
        assert_eq!(b.kbm(Action::Forward), &[K(KeyCode::KeyW)]);
        assert_eq!(b.kbm(Action::Jump), &[K(KeyCode::Space)]);
        assert_eq!(b.kbm(Action::Down), &[K(KeyCode::ShiftLeft)]);
        assert_eq!(b.kbm(Action::Sprint), &[K(KeyCode::ControlLeft)]);
        assert_eq!(b.kbm(Action::Break), &[M(MouseButton::Left)]);
        assert_eq!(b.kbm(Action::Place), &[M(MouseButton::Right)]);
        assert_eq!(b.kbm(Action::Pick), &[M(MouseButton::Middle)]);
        assert!(b.kbm(Action::HotbarNext).is_empty() && b.kbm(Action::HotbarPrev).is_empty(), "the mouse wheel and 1-9 pick slots");
        assert_eq!(b.kbm(Action::Inventory), &[K(KeyCode::KeyE)]);
        assert_eq!(b.kbm(Action::Menu), &[K(KeyCode::Escape)]);
        assert_eq!(b.kbm(Action::Chat), &[K(KeyCode::KeyT)]);
        assert_eq!(b.kbm(Action::View), &[K(KeyCode::F5)]);
        assert_eq!(b.kbm(Action::Fly), &[K(KeyCode::KeyF)]);
        assert_eq!(b.kbm(Action::EmoteWheel), &[K(KeyCode::KeyB)]);
        assert_eq!(b.kbm(Action::PushToTalk), &[K(KeyCode::KeyV)]);
        assert_eq!(b.kbm(Action::VoiceChannel), &[K(KeyCode::KeyN)]);
        assert_eq!(b.kbm(Action::LockOn), &[M(MouseButton::Right)]);
        assert!(b.kbm(Action::QuickWheel).is_empty(), "the block wheel is unbound");
        // menus, unchanged
        assert_eq!(b.kbm(Action::Confirm), &[K(KeyCode::Enter)]);
        assert_eq!(b.kbm(Action::TabNext), &[K(KeyCode::Tab), K(KeyCode::PageDown)]);
        assert_eq!(b.kbm(Action::TabPrev), &[K(KeyCode::KeyQ), K(KeyCode::PageUp)]);
        assert_eq!(b.kbm(Action::Alternate), &[K(KeyCode::KeyX)]);
        // gamepad
        assert_eq!(b.pad(Action::Jump), &[G::South]);
        assert_eq!(b.pad(Action::Down), &[G::East]);
        assert_eq!(b.pad(Action::Sprint), &[G::LeftThumb]);
        assert_eq!(b.pad(Action::Break), &[G::RightTrigger2]);
        assert_eq!(b.pad(Action::Place), &[G::LeftTrigger2]);
        assert_eq!(b.pad(Action::Pick), &[G::West]);
        assert_eq!(b.pad(Action::HotbarNext), &[G::RightTrigger], "RB: the next quick block, wrapping");
        assert_eq!(b.pad(Action::HotbarPrev), &[G::LeftTrigger], "LB: the previous quick block, wrapping");
        assert_eq!(b.pad(Action::EmoteWheel), &[G::DPadLeft]);
        assert_eq!(b.pad(Action::Inventory), &[G::North]);
        assert_eq!(b.pad(Action::Menu), &[G::Start]);
        assert!(b.pad(Action::Chat).is_empty(), "chat has no field yet: its button went to build mode");
        assert_eq!(b.pad(Action::BuildMode), &[G::DPadRight]);
        assert_eq!(b.kbm(Action::BuildMode), &[K(KeyCode::KeyC)]);
        assert_eq!(b.pad(Action::View), &[G::DPadUp]);
        assert_eq!(b.pad(Action::Fly), &[G::DPadDown]);
        assert_eq!(b.pad(Action::PushToTalk), &[G::RightThumb]);
        assert_eq!(b.pad(Action::VoiceChannel), &[G::Select]);
        assert_eq!(b.pad(Action::LockOn), &[G::LeftTrigger2]);
        assert!(b.pad(Action::QuickWheel).is_empty(), "the block wheel is unbound");
        assert_eq!(b.pad(Action::Confirm), &[G::South]);
        assert_eq!(b.pad(Action::Back), &[G::East]);
        assert_eq!(b.pad(Action::TabNext), &[G::RightTrigger]);
        assert_eq!(b.pad(Action::TabPrev), &[G::LeftTrigger]);
        assert_eq!(b.pad(Action::Alternate), &[G::West]);
    }

    #[test]
    fn no_two_in_game_actions_share_a_button() {
        assert_eq!(in_game_clashes(&Bindings::default()), Vec::<String>::new());
    }


    /// What the code before `vox-settings` wrote (key order aside) for Jump on J, Break on the
    /// right bumper's button, mouse look 0.005 and inverted Y.
    const WRITTEN_BEFORE: &str = r#"{"gamepad":{"Alternate":["pad:West"],"Back":["pad:East"],"Break":["pad:RightBumper"],"Chat":["pad:Select"],"Confirm":["pad:South"],"Down":["pad:RightStick"],"EmoteWheel":[],"Fly":["pad:DPadDown"],"HotbarNext":[],"HotbarPrev":[],"Inventory":["pad:North"],"Jump":["pad:South"],"LockOn":["pad:LeftTrigger"],"Menu":["pad:Start"],"Pick":["pad:West"],"Place":["pad:LeftTrigger"],"PushToTalk":["pad:DPadRight"],"QuickWheel":["pad:LeftBumper"],"Sprint":["pad:LeftStick"],"TabNext":["pad:RightBumper"],"TabPrev":["pad:LeftBumper"],"View":["pad:DPadUp"],"VoiceChannel":["pad:DPadLeft"]},"keyboard":{"Alternate":["key:X"],"Back":["key:Esc","key:Backspace"],"Backward":["key:S"],"Break":["mouse:Left click"],"Chat":["key:T"],"Confirm":["key:Enter"],"Down":["key:Shift"],"EmoteWheel":["key:G"],"Fly":["key:F"],"Forward":["key:W"],"HotbarNext":[],"HotbarPrev":[],"Inventory":["key:E"],"Jump":["key:J"],"Left":["key:A"],"LockOn":["mouse:Right click"],"Menu":["key:Esc"],"Pick":["mouse:Middle click"],"Place":["mouse:Right click"],"PushToTalk":["key:B"],"QuickWheel":["key:Tab"],"Right":["key:D"],"Sprint":["key:Ctrl"],"TabNext":["key:Tab","key:Page Down"],"TabPrev":["key:Q","key:Page Up"],"View":["key:F5","key:V"],"VoiceChannel":["key:N"]},"settings":{"dead_zone":0.15,"invert_y":true,"mouse_look":0.005,"nintendo_confirm":false,"stick_look":2.6},"version":1}"#;

    #[test]
    fn controls_written_by_the_old_code_load_the_same_and_save_the_same_shape() {
        let mut want = Bindings::default();
        want.set(Action::Jump, Input::Key(KeyCode::KeyJ));
        want.set(Action::Break, Input::Pad(GamepadButton::RightTrigger));
        let settings = InputSettings { invert_y: true, mouse_look: 0.005, ..default() };
        // the file is layout 1: it moves to layout 2 once, and what the player left empty (the emote
        // wheel had no button: Break had taken its bumper) stays empty
        want.pad.insert(Action::EmoteWheel, Vec::new());
        let (b, s) = from_json(WRITTEN_BEFORE);
        assert_eq!(b, want);
        assert_eq!(s, settings);
        // saved again it is layout 2, and reads back the same
        let again: serde_json::Value = serde_json::from_str(&to_json(&b, &s)).unwrap();
        assert_eq!(again["version"], LAYOUT);
        let (b2, s2) = from_json(&again.to_string());
        assert_eq!((b2, s2), (b.clone(), s));
        // the keys are the actions' serde names, one for each action, in both tables
        let keys: Vec<_> = again["keyboard"].as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys.len(), Action::ALL.len());
        assert!(Action::ALL.iter().all(|a| action_from_name(&action_name(*a)) == Some(*a)));
    }

    #[test]
    fn an_action_from_a_newer_version_is_left_out() {
        let (b, _) = from_json(r#"{"version":1,"keyboard":{"Teleport":["key:T"],"Jump":["key:J"]},"gamepad":{}}"#);
        assert_eq!(b.kbm(Action::Jump), &[Input::Key(KeyCode::KeyJ)]);
        assert_eq!(b.kbm(Action::Forward), &[Input::Key(KeyCode::KeyW)]);
    }

    #[test]
    fn the_default_settings_agree_with_the_mirror() {
        assert_eq!(ControlSettings::from(&InputSettings::default()), ControlSettings::default());
        assert_eq!(InputSettings::from(&ControlSettings::default()), InputSettings::default());
    }

    /// Controls saved before the wheels moved to the bumpers (no version, the old layout).
    fn old_layout(quick_wheel: &str) -> String {
        let mut v: serde_json::Value = serde_json::from_str(&saved_as(&layout_one_defaults(), 1)).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("version");
        let pad = o.get_mut("gamepad").unwrap().as_object_mut().unwrap();
        pad.insert("QuickWheel".into(), serde_json::json!([format!("pad:{quick_wheel}")]));
        pad.insert("HotbarNext".into(), serde_json::json!(["pad:RightBumper"]));
        pad.insert("HotbarPrev".into(), serde_json::json!(["pad:LeftBumper"]));
        pad.insert("VoiceChannel".into(), serde_json::json!([]));
        pad.remove("EmoteWheel");
        o.get_mut("keyboard").unwrap().as_object_mut().unwrap().remove("EmoteWheel");
        v.to_string()
    }

    #[test]
    fn old_saved_controls_move_to_the_new_defaults_once() {
        use GamepadButton as G;
        let old = old_layout("DPadLeft");
        let saved = Controls::from_json(&old);
        assert_eq!(saved.version, 0);
        // the old file really names the old buttons (so the move below is tested, not defaults)
        assert_eq!(input_from_str(&saved.gamepad["HotbarNext"][0]), Some(Input::Pad(G::RightTrigger)));
        let (b, _) = from_json(&old);
        assert_eq!(b, Bindings::default(), "the old defaults become the new defaults");
        // saved again, it is the new layout and isn't moved twice
        let (again, _) = from_json(&to_json(&b, &InputSettings::default()));
        assert_eq!(again, b);
        // a block wheel the player had moved elsewhere stays where they put it
        let (moved, _) = from_json(&old_layout("North"));
        assert_eq!(moved.pad(Action::QuickWheel), &[G::North]);
        assert_eq!(moved.pad(Action::EmoteWheel), &[G::DPadLeft]);
    }

    #[test]
    fn layout_one_files_move_to_the_new_defaults() {
        let (b, _) = from_json(&saved_as(&layout_one_defaults(), 1));
        assert_eq!(b, Bindings::default());
        assert_eq!(b.kbm(Action::View), &[Input::Key(KeyCode::F5)], "V left View");
    }

    #[test]
    fn layout_two_files_give_chats_dpad_button_to_build_mode() {
        use GamepadButton as G;
        let (b, _) = from_json(&saved_as(&layout_two_defaults(), 2));
        assert_eq!(b, Bindings::default());
        assert_eq!(b.pad(Action::BuildMode), &[G::DPadRight]);
        assert!(b.pad(Action::Chat).is_empty());
        // a player who had put Fly on the d-pad's right keeps it, and build mode waits for a button
        let mut old = layout_two_defaults();
        old.set(Action::Fly, Input::Pad(G::DPadRight));
        let (b, _) = from_json(&saved_as(&old, 2));
        assert_eq!(b.pad(Action::Fly), &[G::DPadRight]);
        assert!(!b.pad(Action::BuildMode).contains(&G::DPadRight));
        assert_eq!(in_game_clashes(&b), Vec::<String>::new());
    }

    #[test]
    fn a_layout_two_file_stamped_three_by_the_launcher_still_frees_build_modes_button() {
        let mut old = layout_two_defaults();
        old.set(Action::Jump, Input::Key(KeyCode::KeyJ));
        let (b, _) = from_json(&saved_as(&old, 3));
        assert_eq!(b.pad(Action::BuildMode), &[GamepadButton::DPadRight]);
        assert!(b.pad(Action::Chat).is_empty());
        assert_eq!(in_game_clashes(&b), Vec::<String>::new());
    }

    #[test]
    fn a_binding_the_player_changed_is_kept_when_the_defaults_move() {
        use GamepadButton as G;
        let mut old = layout_one_defaults();
        old.set(Action::Jump, Input::Key(KeyCode::KeyJ));
        let (b, _) = from_json(&saved_as(&old, 1));
        assert_eq!(b.kbm(Action::Jump), &[Input::Key(KeyCode::KeyJ)], "the player's Jump stays");
        assert_eq!(b.kbm(Action::EmoteWheel), &[Input::Key(KeyCode::KeyB)], "an untouched default moves");
        assert_eq!(b.pad(Action::Down), &[G::East]);
        assert_eq!(in_game_clashes(&b), Vec::<String>::new());
    }

    #[test]
    fn a_moved_default_never_shares_a_button_with_a_players_choice() {
        let mut old = layout_one_defaults();
        // the player put Fly on V, which the new defaults give to push to talk
        old.set(Action::Fly, Input::Key(KeyCode::KeyV));
        let (b, _) = from_json(&saved_as(&old, 1));
        assert_eq!(b.kbm(Action::Fly), &[Input::Key(KeyCode::KeyV)], "the player's Fly stays");
        assert_ne!(b.kbm(Action::PushToTalk), &[Input::Key(KeyCode::KeyV)], "push to talk does not share V");
        assert_eq!(in_game_clashes(&b), Vec::<String>::new());
    }

    #[test]
    fn binding_takes_the_input_from_another_game_action_but_not_from_menus() {
        let mut b = Bindings::default();
        b.set(Action::Fly, Input::Key(KeyCode::Space));
        assert_eq!(b.kbm(Action::Fly), &[Input::Key(KeyCode::Space)]);
        assert!(b.kbm(Action::Jump).is_empty(), "Jump lost Space");
        // South stays Confirm in menus while it becomes Pick in the game
        b.set(Action::Pick, Input::Pad(GamepadButton::South));
        assert_eq!(b.pad(Action::Confirm), &[GamepadButton::South]);
        b.reset(Action::Jump);
        assert_eq!(b.kbm(Action::Jump), &[Input::Key(KeyCode::Space)]);
    }

    #[test]
    fn nintendo_swaps_the_face_buttons_only() {
        assert_eq!(nintendo_swap(GamepadButton::South), GamepadButton::East);
        assert_eq!(nintendo_swap(GamepadButton::North), GamepadButton::West);
        assert_eq!(nintendo_swap(GamepadButton::Start), GamepadButton::Start);
    }
}
