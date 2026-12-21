//! Fighting on this client (docs/design/combat.md): a combat mode you toggle on from above, where a
//! left click targets and attacks, a right click uses the second ability and the number keys use
//! the kit's abilities, all sent as [`ToServer::Ability`]. Build mode is what you have with combat
//! mode off.
//!
//! The server decides everything (cost, range, cooldown, damage). This side only keeps what it was
//! told ([`ClientCombat`]: cooldowns, stamina, the health of agents, the last events and shots) and
//! skips a send it already knows the server will refuse. Drawing is for other modules (health bars,
//! telegraphs and shots read [`ClientCombat`]).

use std::collections::{BTreeMap, VecDeque};

use bevy::{prelude::*, window::PrimaryWindow};
use vox_core::combat::{Body, Who, ability::builtin as abilities_builtin, geom};
use vox_core::wire::{self, CombatEvent, ShotState, ToServer};

use crate::{
    agents::AgentViews,
    client::{CamMode, WorldClient},
    input::{Action, Actions, UiMode},
};

/// The kit a client uses unless `--kit <id>` names another (and always in the browser).
const DEFAULT_KIT: &str = "warrior";
/// The farthest an agent can be picked under the pointer, in metres.
const PICK_M: f32 = 40.0;
/// Most events kept for the drawing modules.
const EVENTS_KEPT: usize = 64;
/// Most sent abilities remembered, to tell which one a `Refused` was about.
const PENDING_KEPT: usize = 16;
/// The least gap between two sends of a held button, in seconds, so a refusal cannot make a flood.
const MIN_REPEAT_S: f64 = 0.2;
/// How far along the pointer's ray the aim lands when it meets nothing, in blocks.
const SKY_AIM: f32 = 40.0;

/// What the client knows of its fight.
#[derive(Resource, Debug)]
pub struct ClientCombat {
    /// combat mode is on (left click attacks, the number keys use abilities)
    pub on: bool,
    /// the ability ids on keys 1 to 6, in order
    pub kit: Vec<String>,
    /// the latest list of shots in flight (`ToClient::Shots`), replaced by each. `ability_kind`
    /// is 0 for an arrow and 1 for a bolt on the wire today; a reader must not trust that.
    pub shots: Vec<ShotState>,
    /// how many lists of shots have been taken in; a drawing module that sees it change knows
    /// `shots` is a new list
    pub shots_rev: u64,
    /// until when (client time, `WorldClient::now`) an ability is on cooldown
    pub cooldown_until: BTreeMap<String, f64>,
    /// stamina and its most, in whole points; `(0, 0)` until the world has said
    pub stamina: (u16, u16),
    /// the agent the last left click picked
    pub target: Option<u32>,
    /// agents' health: (hp, max), from `CombatEvent::AgentHp`
    pub hp_of: BTreeMap<u32, (u8, u8)>,
    /// the latest events with the client time they came, oldest first, at most 64
    pub events: VecDeque<(f64, CombatEvent)>,
    /// how many events have ever been queued in `events`, so a reader that keeps the last count
    /// it saw reads each one once even though the queue drops its oldest
    pub pushed: u64,
    /// the `seq` of the last ability sent
    pub seq: u16,
    /// where the last ability sent was aimed (blocks), so your own wind-up's shape faces it
    pub last_aim: [f32; 3],
    /// the `seq` of the last one the world refused
    pub refused_seq: Option<u16>,
    /// the last few sends, to say which ability a refusal was for
    pending: VecDeque<(u16, String)>,
    /// when an ability was last sent (client time), for the held button's repeat
    last_sent: f64,
}

impl Default for ClientCombat {
    fn default() -> Self {
        ClientCombat {
            on: false,
            kit: kit_ids(DEFAULT_KIT).unwrap_or_default(),
            shots: Vec::new(),
            shots_rev: 0,
            cooldown_until: BTreeMap::new(),
            stamina: (0, 0),
            target: None,
            hp_of: BTreeMap::new(),
            events: VecDeque::new(),
            pushed: 0,
            seq: 0,
            last_aim: [0.0; 3],
            refused_seq: None,
            pending: VecDeque::new(),
            last_sent: f64::NEG_INFINITY,
        }
    }
}

/// The ability ids of the kit `id`, or `None` for a kit the file does not have.
fn kit_ids(id: &str) -> Option<Vec<String>> {
    abilities_builtin().kit(id).map(|k| k.abilities.clone())
}

/// The starting state with the kit `--kit` names, if it names one the file has.
#[cfg(not(target_arch = "wasm32"))]
fn from_args() -> ClientCombat {
    let mut state = ClientCombat::default();
    if let Some(id) = kit_flag(std::env::args().skip(1)) {
        match kit_ids(&id) {
            Some(kit) => state.kit = kit,
            None => crate::note!("[combat] no kit named {id:?}; keeping {DEFAULT_KIT}"),
        }
    }
    state
}

/// The kit named by `--kit <id>` or `--kit=<id>` among `args`, if any.
#[cfg(any(test, not(target_arch = "wasm32")))]
fn kit_flag(args: impl IntoIterator<Item = String>) -> Option<String> {
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        if a == "--kit" {
            return it.next();
        }
        if let Some(v) = a.strip_prefix("--kit=") {
            return Some(v.to_string());
        }
    }
    None
}

impl ClientCombat {
    /// Send the ability on key `slot` (0-based) if this side does not already know the world would
    /// refuse it. `repeat` is a held button coming round again: it waits out the ability's own
    /// cooldown (or recovery) first. Returns whether it was sent.
    fn use_slot(&mut self, w: &WorldClient, slot: usize, aim: [f32; 3], repeat: bool) -> bool {
        // borrowed, not cloned: a held button comes here every frame and mostly sends nothing
        let Some(id) = self.kit.get(slot) else {
            return false;
        };
        let now = w.now();
        if self.cooldown_until.get(id).is_some_and(|t| *t > now) {
            return false;
        }
        let def = abilities_builtin().get(id.as_str());
        if let Some(d) = def {
            // an unknown maximum (nothing heard yet) does not block: the world decides
            if self.stamina.1 > 0 && f32::from(self.stamina.0) < d.cost.stamina {
                return false;
            }
            let gap = f64::from(d.time.cooldown.max(d.time.cast + d.time.recover));
            if repeat && now < self.last_sent + gap.max(MIN_REPEAT_S) {
                return false;
            }
        } else if repeat && now < self.last_sent + MIN_REPEAT_S {
            return false;
        }
        if !wire::sane_ability(id, &aim) {
            return false;
        }
        let id = id.clone();
        let seq = self.seq.wrapping_add(1);
        w.send(&ToServer::Ability { id: id.clone(), aim, target: self.target, seq });
        self.seq = seq;
        self.last_aim = aim;
        self.last_sent = now;
        // the world's `Cooldown` replaces this; a `Refused` takes it away
        if let Some(d) = def.filter(|d| d.time.cooldown > 0.0) {
            self.cooldown_until.insert(id.clone(), now + f64::from(d.time.cooldown));
        }
        self.pending.push_back((seq, id));
        while self.pending.len() > PENDING_KEPT {
            self.pending.pop_front();
        }
        true
    }
}

/// Takes `--kit <id>` (desktop only; the browser keeps the warrior) and runs the input.
pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        let state = from_args();
        #[cfg(target_arch = "wasm32")]
        let state = ClientCombat::default();
        app.insert_resource(state)
            .add_systems(Update, combat_input.after(crate::client::controls))
            .add_plugins(crate::combat_hud::CombatHudPlugin)
            .add_plugins(crate::combat_fx::CombatFxPlugin)
            .add_plugins(crate::telegraph::TelegraphPlugin);
    }
}

/// The agent whose body the pointer's ray meets first within [`PICK_M`], from `origin` along `dir`
/// (blocks). `agents` are the placed agents' feet in blocks (`AgentViews::drawn_blocks`) and
/// `size` is a block in metres. The body is a player-sized stand-in (0.3 m either side and 1.8 m
/// tall, as `body::Player::at`), not the box the server builds from each agent's own size, so a
/// very small or large agent may be picked a little differently from how the server aims.
pub fn pointer_target(origin: [f32; 3], dir: [f32; 3], agents: &[(u32, [f32; 3])], size: f32) -> Option<u32> {
    let size = if size > 0.0 { size } else { vox_core::BLOCK_M };
    let max = PICK_M / size;
    agents
        .iter()
        .filter_map(|(id, feet)| {
            let body = Body { who: Who::Agent(*id), feet: *feet, half: 0.3 / size, height: 1.8 / size };
            geom::ray_vs_body(origin, dir, max, &body).map(|d| (*id, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// Whether this frame's press of the toggle counts: not with Ctrl held (undo), not while the game is
/// not being played (a menu, the editor, watch mode, arriving) and not in build mode, where plain Z
/// is undo too.
fn toggle_pressed(just: bool, ctrl: bool, playing: bool, building: bool) -> bool {
    just && !ctrl && playing && !building
}

/// Whether combat mode is on after this frame: it is only possible in a world with damage and
/// from above, and a press of the toggle flips it.
fn next_mode(on: bool, pressed: bool, damage: bool, diablo: bool) -> bool {
    if !damage || !diablo {
        return false;
    }
    on != pressed
}

/// Combat mode's input. Runs after `controls` (which settles walking, the camera and the cursor for
/// the frame). It works out the pointer's ray itself, as `controls` does, because `WorldClient::pick`
/// is private to `client`.
#[allow(clippy::too_many_arguments)]
pub fn combat_input(
    mut w: ResMut<WorldClient>,
    mut combat: ResMut<ClientCombat>,
    actions: Res<Actions>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<UiMode>,
    views: Option<Res<AgentViews>>,
    wheels: Option<Res<crate::wheel::Wheels>>,
    editor: Option<Res<crate::editor::EditorState>>,
    pad: Option<Res<crate::client::pad_build::PadBuild>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<crate::WorldCamera>>,
) {
    let diablo = w.cam_mode == CamMode::Diablo;
    // Ctrl+Z is undo (`client::drag`), not this key
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight]);
    let playing = w.active() && w.ready && !w.watch && *mode == UiMode::Game && editor.is_none();
    // keyboard build mode takes plain Z for its undo (`client::pad_build`)
    let building = pad.as_ref().is_some_and(|p| p.on);
    let pressed = toggle_pressed(actions.just_pressed(Action::CombatMode), ctrl, playing, building);
    let on = next_mode(combat.on, pressed, w.damage, diablo);
    if on != combat.on {
        combat.on = on;
        if pressed {
            w.notice(if on { "Combat mode on (Shift + left click walks)" } else { "Combat mode off" });
        }
        if !on {
            combat.target = None;
        }
    } else if pressed && !on {
        let why = if !w.damage { "No fighting here" } else { "Combat mode needs the view from above" };
        w.notice(why);
    }
    let wheel_open = wheels.as_ref().is_some_and(|q| q.is_open());
    if !combat.on || !w.active() || !w.ready || w.watch || *mode != UiMode::Game || wheel_open {
        return;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let left = mouse.pressed(MouseButton::Left) && !shift;
    let left_press = mouse.just_pressed(MouseButton::Left) && !shift;
    let right_press = mouse.just_pressed(MouseButton::Right);
    let digit = actions.digit.filter(|i| *i < 6);
    let input = left || right_press || digit.is_some();
    // the agents are only listed when something needs them: a press, or a target to check
    if !input && combat.target.is_none() {
        return;
    }
    let size = if w.block_size() > 0.0 { w.block_size() } else { vox_core::BLOCK_M };
    let agents = views.as_ref().map(|v| v.drawn_blocks(size)).unwrap_or_default();
    // an agent that left the view is no longer the target
    if combat.target.is_some_and(|t| !agents.iter().any(|(id, _)| *id == t)) {
        combat.target = None;
    }
    if !input {
        return;
    }
    let ray = windows.single().ok().and_then(|win| win.cursor_position()).zip(cams.single().ok()).and_then(|(pos, (cam, gt))| cam.viewport_to_world(gt, pos).ok());
    let Some(ray) = ray else {
        return;
    };
    let (o, d) = ((ray.origin / size).to_array(), Vec3::from(ray.direction).to_array());
    if left_press {
        combat.target = pointer_target(o, d, &agents, size);
    }
    // the target's chest if there is one, else the ground under the pointer, else a point out in
    // the direction it looks
    let chest = combat.target.and_then(|t| agents.iter().find(|(id, _)| *id == t)).map(|(_, f)| [f[0], f[1] + 0.9 / size, f[2]]);
    // the ground ray reaches as far as a click's does at this zoom, or zoomed out the top of the
    // screen would fall back to the sky point
    let reach = crate::client::controls::click_reach(w.zoom_now(), size);
    let aim = chest.unwrap_or_else(|| ground_aim(|c| w.pick_solid_at(c), o, d, reach));
    let c = &mut *combat;
    if left {
        c.use_slot(&w, 0, aim, !left_press);
    }
    if right_press {
        c.use_slot(&w, 1, aim, false);
    }
    if let Some(i) = digit {
        c.use_slot(&w, i, aim, false);
    }
}

/// A `ToClient::Combat` list arrived (`client::receive`): keep what the HUD and the drawing need.
/// A list that fails [`wire::sane_combat`] is dropped whole, as the wire says.
pub fn on_events(combat: Option<&mut ClientCombat>, now: f64, events: Vec<CombatEvent>) {
    let Some(c) = combat else {
        return;
    };
    if !wire::sane_combat(&events) {
        return;
    }
    for ev in events {
        match &ev {
            CombatEvent::Cooldown { id, secs_x10 } => {
                c.cooldown_until.insert(id.clone(), now + f64::from(*secs_x10) / 10.0);
            }
            CombatEvent::Resources { stamina, max } => c.stamina = (*stamina, *max),
            CombatEvent::AgentHp { id, hp, max } => {
                c.hp_of.insert(*id, (*hp, *max));
            }
            // a downed agent is no target (the target frame goes with it)
            CombatEvent::Down { id } => {
                // and its health is not kept: ids of new dungeon instances would build up
                c.hp_of.remove(id);
                if c.target == Some(*id) {
                    c.target = None;
                }
            }
            CombatEvent::Refused { seq, .. } => {
                c.refused_seq = Some(*seq);
                // the cooldown set when it was sent did not happen
                if let Some(i) = c.pending.iter().position(|(s, _)| s == seq)
                    && let Some((_, id)) = c.pending.remove(i)
                {
                    c.cooldown_until.remove(&id);
                }
            }
            _ => {}
        }
        c.events.push_back((now, ev));
        c.pushed = c.pushed.wrapping_add(1);
        while c.events.len() > EVENTS_KEPT {
            c.events.pop_front();
        }
    }
}

/// The client is on its way to another world: what it knew of agents and shots is the old world's.
/// Ids are only unique within a world, so a kept one could show a stranger's health.
pub fn on_travel(combat: Option<&mut ClientCombat>) {
    let Some(c) = combat else {
        return;
    };
    c.hp_of.clear();
    c.target = None;
    if !c.shots.is_empty() {
        c.shots.clear();
        // a new (empty) list, so the drawing of the old one goes
        c.shots_rev = c.shots_rev.wrapping_add(1);
    }
}

/// A `ToClient::Shots` list arrived: it replaces the last (a list that is too long is dropped).
pub fn on_shots(combat: Option<&mut ClientCombat>, shots: Vec<ShotState>) {
    if let Some(c) = combat
        && wire::sane_shots(&shots)
    {
        c.shots = shots;
        c.shots_rev = c.shots_rev.wrapping_add(1);
    }
}

/// Where the aim lands: the first solid block the pointer's ray meets within `reach` blocks, else
/// a point `SKY_AIM` blocks out along it.
fn ground_aim(solid: impl Fn([i32; 3]) -> bool, o: [f32; 3], d: [f32; 3], reach: f32) -> [f32; 3] {
    match vox_core::ray::raycast_with(solid, o, d, reach) {
        Some(h) => h.at,
        None => [o[0] + d[0] * SKY_AIM, o[1] + d[1] * SKY_AIM, o[2] + d[2] * SKY_AIM],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: f32 = 0.25;

    #[test]
    fn the_aim_ray_reaches_the_far_ground_at_full_zoom() {
        // flat ground below y = 0; a ray from 100 blocks up, aimed 300 blocks out along the ground
        let flat = |c: [i32; 3]| c[1] < 0;
        let o = [0.0, 100.0, 0.0];
        let len = (300.0f32 * 300.0 + 100.0 * 100.0).sqrt();
        let d = [0.0, -100.0 / len, 300.0 / len];
        let reach = crate::client::controls::click_reach(45.0, vox_core::BLOCK_M);
        let aim = ground_aim(flat, o, d, reach);
        assert!(aim[1].abs() < 1.5, "landed on the ground, not in the air: {aim:?}");
        assert!(aim[2] > 250.0, "far out, past the old 160 blocks: {aim:?}");
        // the old fixed reach fell back to the sky point
        let short = ground_aim(flat, o, d, 160.0);
        assert!(short[1] > 50.0, "{short:?}");
    }

    /// An agent whose feet are `x` metres east of the origin, `z` metres north, in blocks.
    fn agent(id: u32, x: f32, z: f32) -> (u32, [f32; 3]) {
        (id, [x / SIZE, 0.0, z / SIZE])
    }

    /// A ray from a point 1 m up, looking along +z.
    fn ahead(agents: &[(u32, [f32; 3])]) -> Option<u32> {
        pointer_target([0.0, 1.0 / SIZE, 0.0], [0.0, 0.0, 1.0], agents, SIZE)
    }

    #[test]
    fn a_ray_that_misses_picks_nothing() {
        assert_eq!(ahead(&[agent(1, 3.0, 5.0)]), None, "three metres to the side");
        assert_eq!(ahead(&[]), None);
    }

    #[test]
    fn a_ray_that_meets_a_body_picks_it() {
        assert_eq!(ahead(&[agent(7, 0.0, 5.0)]), Some(7));
        assert_eq!(ahead(&[agent(7, 0.2, 5.0)]), Some(7), "within its 0.3 m half width");
    }

    #[test]
    fn the_nearest_of_two_is_picked_and_the_far_one_out_of_reach_is_not() {
        assert_eq!(ahead(&[agent(1, 0.0, 9.0), agent(2, 0.0, 4.0)]), Some(2));
        assert_eq!(ahead(&[agent(1, 0.0, 41.0)]), None, "past 40 m");
        // behind the origin is not along the ray
        assert_eq!(ahead(&[agent(1, 0.0, -4.0)]), None);
    }

    #[test]
    fn combat_mode_toggles_only_in_a_damage_world_from_above() {
        assert!(next_mode(false, true, true, true), "pressed: on");
        assert!(!next_mode(true, true, true, true), "pressed again: off");
        assert!(next_mode(true, false, true, true), "stays on");
        assert!(!next_mode(false, true, false, true), "no damage: no combat");
        assert!(!next_mode(false, true, true, false), "not from above: no combat");
        assert!(!next_mode(true, false, true, false), "leaving the view from above turns it off");
        assert!(!next_mode(true, false, false, true), "a world without damage turns it off");
    }

    #[test]
    fn the_toggle_key_is_left_alone_for_undo_and_when_not_playing() {
        assert!(toggle_pressed(true, false, true, false));
        assert!(!toggle_pressed(false, false, true, false), "no press");
        assert!(!toggle_pressed(true, true, true, false), "Ctrl+Z is undo");
        assert!(!toggle_pressed(true, false, true, true), "Z undoes in build mode");
        assert!(!toggle_pressed(true, false, false, false), "a menu, the editor, watch mode or arriving");
    }

    #[test]
    fn the_default_kit_is_the_warriors() {
        let c = ClientCombat::default();
        assert!(!c.on);
        assert_eq!(c.kit, ["cleave", "shield_bash", "slam"]);
    }

    #[test]
    fn the_kit_flag_is_read_in_both_forms() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(kit_flag(args(&["--kit", "ranger"])), Some("ranger".into()));
        assert_eq!(kit_flag(args(&["--name", "Sam", "--kit=ranger"])), Some("ranger".into()));
        assert_eq!(kit_flag(args(&["--name", "Sam"])), None);
        assert_eq!(kit_flag(args(&["--kit"])), None);
        assert!(kit_ids("ranger").is_some());
        assert!(kit_ids("nobody").is_none());
    }

    #[test]
    fn events_update_the_state_and_are_capped() {
        let mut c = ClientCombat::default();
        c.pending.push_back((4, "cleave".into()));
        c.cooldown_until.insert("cleave".into(), 99.0);
        on_events(
            Some(&mut c),
            10.0,
            vec![
                CombatEvent::Cooldown { id: "slam".into(), secs_x10: 25 },
                CombatEvent::Resources { stamina: 60, max: 100 },
                CombatEvent::AgentHp { id: 3, hp: 5, max: 8 },
                CombatEvent::Refused { seq: 4, why: 2 },
            ],
        );
        assert_eq!(c.cooldown_until.get("slam"), Some(&12.5));
        assert_eq!(c.stamina, (60, 100));
        assert_eq!(c.hp_of.get(&3), Some(&(5, 8)));
        assert_eq!(c.refused_seq, Some(4));
        assert!(!c.cooldown_until.contains_key("cleave"), "a refusal takes its cooldown away");
        assert_eq!(c.events.len(), 4);
        for i in 0..70 {
            on_events(Some(&mut c), 11.0, vec![CombatEvent::Resources { stamina: i, max: 100 }]);
        }
        assert_eq!(c.events.len(), EVENTS_KEPT);
        assert_eq!(c.pushed, 74, "the count goes on past the queue's cap");
        // a list with a malformed id is dropped whole
        let before = c.events.len();
        on_events(Some(&mut c), 12.0, vec![CombatEvent::Cooldown { id: "Bad Id".into(), secs_x10: 1 }]);
        assert_eq!(c.events.len(), before);
        assert!(!c.cooldown_until.contains_key("Bad Id"));
    }

    #[test]
    fn a_downed_agents_health_and_a_trips_old_world_are_forgotten() {
        let mut c = ClientCombat::default();
        on_events(Some(&mut c), 1.0, vec![CombatEvent::AgentHp { id: 3, hp: 5, max: 8 }, CombatEvent::AgentHp { id: 4, hp: 2, max: 8 }]);
        on_events(Some(&mut c), 2.0, vec![CombatEvent::Down { id: 3 }]);
        assert!(!c.hp_of.contains_key(&3), "a downed agent's health goes");
        assert!(c.hp_of.contains_key(&4));
        let shot = |id, kind| ShotState { id, ability_kind: kind, at: [0; 3], vel: [0; 3] };
        on_shots(Some(&mut c), vec![shot(1, 0)]);
        c.target = Some(4);
        on_travel(Some(&mut c));
        assert!(c.hp_of.is_empty() && c.shots.is_empty() && c.target.is_none());
        assert_eq!(c.shots_rev, 2, "the drawing is told the list changed");
    }

    #[test]
    fn a_down_event_clears_that_agent_as_the_target() {
        let mut c = ClientCombat { target: Some(3), ..ClientCombat::default() };
        on_events(Some(&mut c), 1.0, vec![CombatEvent::Down { id: 4 }]);
        assert_eq!(c.target, Some(3), "another agent going down leaves it");
        on_events(Some(&mut c), 2.0, vec![CombatEvent::Down { id: 3 }]);
        assert_eq!(c.target, None);
    }

    #[test]
    fn shots_are_replaced_whatever_their_kind() {
        let mut c = ClientCombat::default();
        let shot = |id, kind| ShotState { id, ability_kind: kind, at: [0; 3], vel: [0; 3] };
        on_shots(Some(&mut c), vec![shot(1, 0), shot(2, 200)]);
        assert_eq!(c.shots.len(), 2);
        on_shots(Some(&mut c), vec![shot(3, 1)]);
        assert_eq!(c.shots, vec![shot(3, 1)]);
        on_shots(Some(&mut c), (0..65).map(|i| shot(i, 0)).collect());
        assert_eq!(c.shots.len(), 1, "a list over the cap is dropped");
        assert_eq!(c.shots_rev, 2, "only the lists taken in count");
    }
}
