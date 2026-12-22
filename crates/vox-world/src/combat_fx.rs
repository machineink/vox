//! What a fight looks like (docs/design/combat.md): floating damage numbers, a flash on the agent
//! who was hit, and the arrows and bolts in the air.
//!
//! Everything here is drawn from what [`ClientCombat`] was told: each new [`CombatEvent`] is read
//! once (by a count, so a capped queue never replays one), and the latest `Shots` list is drawn as
//! small cuboids. Nothing is decided here and nothing is sent. The numbers are UI text nodes kept
//! in a pool (no spawn per hit once it is full), the flash swaps an agent's materials for tinted
//! copies for a moment and puts the originals back, and the arrows share one mesh and one material.
//!
//! The local player's own hurt is the hearts' shake (`hud`), which `Health` already drives.

use std::collections::{BTreeSet, HashMap, VecDeque};

use bevy::prelude::*;
use vox_core::combat::Who;
use vox_core::wire::{AGENT_UNITS, CombatEvent};

use crate::{
    WorldCamera,
    agents::AgentViews,
    client::WorldClient,
    combat::ClientCombat,
    detail::{Detail, Profile},
    input::hints::{HintStyle, pixel_shadow},
};

/// How long a number lives, in seconds.
const NUMBER_LIFE_S: f64 = 0.9;
/// How far a number rises over its life, in metres.
const NUMBER_RISE_M: f32 = 1.2;
/// Most numbers alive on a desktop, and on the low tiers.
const NUMBERS_MAX: usize = 24;
const NUMBERS_MAX_LOW: usize = 12;
/// A number's node is this wide in UI pixels, its text centred, so the point is its middle.
const NUMBER_W: f32 = 80.0;
const NUMBER_PX: f32 = 22.0;
/// Numbers farther from the camera than this, in metres, are hidden (the camera from above may sit
/// well back, so this is wider than a bubble's range).
const NUMBER_RANGE_M: f32 = 48.0;
/// How long an agent's materials stay tinted, and how long it is squashed, in seconds.
const FLASH_S: f64 = 0.15;
const SQUASH_S: f64 = 0.1;
/// The squashed height as a fraction of the whole.
const SQUASH_Y: f32 = 0.92;
/// How far a flash moves a colour toward red, 0 to 1.
const TINT: f32 = 0.65;
/// How far behind the newest sample a shot is drawn, as a near player is (`pose::DELAY`), in
/// seconds. A far player's avatar is held back longer (`pose::delay_for`), so its shots may
/// lead it by up to the difference.
const SHOT_DELAY_S: f64 = 0.1;
/// Samples kept per shot.
const SHOT_SAMPLES: usize = 4;
/// Most shots drawn at once (the wire's own cap).
const SHOTS_MAX: usize = vox_core::wire::MAX_SHOTS_SENT;
/// A shot with no update for this long goes, in seconds.
const SHOT_STALE_S: f64 = 1.0;
/// How long a shot that ended is remembered, so a late list cannot bring it back, in seconds.
const GONE_KEPT_S: f64 = 1.0;
/// An arrow's size in metres: thin, and long along its flight.
const SHOT_THICK_M: f32 = 0.05;
const SHOT_LONG_M: f32 = 0.7;
/// A puff is six specks, living this long, in seconds; at most [`PUFFS_MAX`] specks at once.
const PUFF_LIFE_S: f64 = 0.45;
const PUFF_SPECK_M: f32 = 0.08;
const PUFF_SPEED: f32 = 2.0;
const PUFFS_MAX: usize = 48;

/// Whose hit a number is, which sets its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberKind {
    /// a hit on you: red
    OnYou,
    /// a hit you did: white
    ByYou,
    /// the hit by you that was the last: yellow
    Kill,
}

/// The kind of number a hit shows, or `None` for a hit that is neither on you nor by you (nothing
/// there for you to read). A hit on you is red even when it kills.
pub fn number_kind(from: Who, to: Who, kill: bool, you: Option<u32>) -> Option<NumberKind> {
    let me = Who::Player(you?);
    if to == me {
        Some(NumberKind::OnYou)
    } else if from == me {
        Some(if kill { NumberKind::Kill } else { NumberKind::ByYou })
    } else {
        None
    }
}

/// A number's colour with `alpha`.
fn number_colour(kind: NumberKind, alpha: f32) -> Color {
    match kind {
        NumberKind::OnYou => Color::srgba(1.0, 0.22, 0.2, alpha),
        NumberKind::ByYou => Color::srgba(1.0, 1.0, 1.0, alpha),
        NumberKind::Kill => Color::srgba(1.0, 0.86, 0.2, alpha),
    }
}

/// How far up (metres) and how opaque (0 to 1) a number is `age` seconds after its hit, or `None`
/// once it is over (or not yet born). It rises fast and slows, and fades over its second half.
pub fn rise_fade(age: f64) -> Option<(f32, f32)> {
    if !age.is_finite() || !(0.0..NUMBER_LIFE_S).contains(&age) {
        return None;
    }
    let k = (age / NUMBER_LIFE_S) as f32;
    let rise = NUMBER_RISE_M * (1.0 - (1.0 - k) * (1.0 - k));
    let alpha = if k < 0.5 { 1.0 } else { (1.0 - k) / 0.5 };
    Some((rise, alpha))
}

/// How many numbers may be alive on `profile`.
pub fn number_cap(profile: Profile) -> usize {
    match profile {
        Profile::Desktop | Profile::High => NUMBERS_MAX,
        Profile::Deck | Profile::Browser | Profile::Mobile => NUMBERS_MAX_LOW,
    }
}

/// One floating number.
#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    /// client time of the hit
    pub born: f64,
    /// where it was, in world units
    pub at: Vec3,
    pub text: String,
    pub kind: NumberKind,
}

/// The numbers' slots and the UI nodes that draw them, one node a slot.
#[derive(Resource, Default)]
pub struct NumberPool {
    slots: Vec<Option<Number>>,
    nodes: Vec<Entity>,
}

impl NumberPool {
    /// Put `n` in a free or finished slot among the first `cap`, else a new slot while there are
    /// fewer than `cap`, else over the oldest. Returns the slot.
    pub fn push(&mut self, n: Number, cap: usize, now: f64) -> usize {
        let cap = cap.max(1);
        let usable = self.slots.len().min(cap);
        let free = (0..usable).find(|&i| self.slots[i].as_ref().is_none_or(|s| rise_fade(now - s.born).is_none()));
        let i = match free {
            Some(i) => i,
            None if self.slots.len() < cap => {
                self.slots.push(None);
                self.slots.len() - 1
            }
            None => (0..usable).min_by(|&a, &b| born_of(&self.slots[a]).total_cmp(&born_of(&self.slots[b]))).unwrap_or(0),
        };
        self.slots[i] = Some(n);
        i
    }

    /// How many numbers are still showing at `now`.
    pub fn alive(&self, now: f64) -> usize {
        self.slots.iter().flatten().filter(|s| rise_fade(now - s.born).is_some()).count()
    }
}

fn born_of(s: &Option<Number>) -> f64 {
    s.as_ref().map_or(f64::NEG_INFINITY, |n| n.born)
}

/// How many of the newest events in a queue of `len` have not been read: `pushed` is the count of
/// every event ever queued and `seen` the count already read. The queue keeps only its newest few,
/// so events that fell out of it are skipped, never replayed; a `pushed` below `seen` (a fresh
/// state) reads nothing.
pub fn unread(pushed: u64, seen: u64, len: usize) -> usize {
    let n = pushed.saturating_sub(seen);
    usize::try_from(n).unwrap_or(usize::MAX).min(len)
}

/// What the events handed on to the systems that draw them.
#[derive(Resource, Default)]
pub struct FxInbox {
    /// how many events have been read, in [`ClientCombat::pushed`]'s count
    seen: u64,
    /// agents to flash
    flash: BTreeSet<u32>,
    /// shots that ended: id, where (world units) and whether they hit
    gone: Vec<(u32, Vec3, bool)>,
}

/// Wire positions (1/[`AGENT_UNITS`] of a block) in world units.
fn world_at(at: [i32; 3], block_size: f32) -> Vec3 {
    Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32) / AGENT_UNITS as f32 * block_size
}

/// Reads the events not yet read: a number for each hit on you or by you, a flash for each agent
/// hit, and the end of each shot.
fn take_events(
    w: Res<WorldClient>,
    combat: Res<ClientCombat>,
    mut inbox: ResMut<FxInbox>,
    mut pool: ResMut<NumberPool>,
    detail: Option<Res<Detail>>,
) {
    let n = unread(combat.pushed, inbox.seen, combat.events.len());
    inbox.seen = combat.pushed;
    if n == 0 {
        return;
    }
    let size = if w.block_size() > 0.0 { w.block_size() } else { vox_core::BLOCK_M };
    let cap = detail.map_or(NUMBERS_MAX, |d| number_cap(d.profile));
    let first = combat.events.len() - n;
    for (t, ev) in combat.events.iter().skip(first) {
        match ev {
            CombatEvent::Hit { from, to, amount, kill, at } => {
                if let Some(kind) = number_kind(*from, *to, *kill, w.you) {
                    pool.push(Number { born: *t, at: world_at(*at, size), text: amount.to_string(), kind }, cap, w.now());
                }
                if let Who::Agent(id) = to {
                    inbox.flash.insert(*id);
                }
            }
            CombatEvent::ShotGone { id, at, hit } => inbox.gone.push((*id, world_at(*at, size), *hit)),
            _ => {}
        }
    }
}

/// Moves each live number to where its hit point is on screen, rising and fading. A number behind
/// the camera or past [`NUMBER_RANGE_M`] is hidden. Same projection as an agent's bubble.
#[allow(clippy::too_many_arguments)]
fn draw_numbers(
    w: Res<WorldClient>,
    mut pool: ResMut<NumberPool>,
    camera: Query<(&Camera, &GlobalTransform), With<WorldCamera>>,
    style: Option<Res<HintStyle>>,
    scale: Option<Res<bevy::ui::UiScale>>,
    mut nodes: Query<(&mut Node, &mut Visibility, &mut Text, &mut TextColor)>,
    mut commands: Commands,
) {
    while pool.nodes.len() < pool.slots.len() {
        let font = style.as_ref().map(|s| s.font.clone());
        let text_font = TextFont { font: font.map(Into::into).unwrap_or_default(), font_size: bevy::text::FontSize::Px(NUMBER_PX), ..default() };
        let id = commands
            .spawn((
                Node { position_type: PositionType::Absolute, width: Val::Px(NUMBER_W), ..default() },
                Visibility::Hidden,
                Name::new("damage number"),
                Text::new(""),
                text_font,
                TextLayout::justify(Justify::Center),
                TextColor(Color::WHITE),
                pixel_shadow(),
            ))
            .id();
        pool.nodes.push(id);
    }
    let now = w.now();
    let cam = camera.iter().find(|(c, _)| c.is_active);
    let ui_scale = scale.map_or(1.0, |s| s.0).max(0.01);
    for (slot, node) in pool.slots.iter().zip(&pool.nodes) {
        let Ok((mut n, mut vis, mut text, mut colour)) = nodes.get_mut(*node) else { continue };
        let shown = slot.as_ref().and_then(|s| rise_fade(now - s.born).map(|(rise, alpha)| (s, rise, alpha)));
        let spot = shown.and_then(|(s, rise, alpha)| match cam {
            Some((c, ct)) if s.at.distance(ct.translation()) <= NUMBER_RANGE_M => {
                c.world_to_viewport(ct, s.at + Vec3::Y * rise).ok().map(|p| (p, s, alpha))
            }
            _ => None,
        });
        match spot {
            Some((p, s, alpha)) => {
                n.left = Val::Px(p.x / ui_scale - NUMBER_W / 2.0);
                n.top = Val::Px(p.y / ui_scale - NUMBER_PX / 2.0);
                if text.0 != s.text {
                    text.0.clone_from(&s.text);
                }
                colour.0 = number_colour(s.kind, alpha);
                *vis = Visibility::Inherited;
            }
            None => {
                if *vis != Visibility::Hidden {
                    *vis = Visibility::Hidden;
                }
            }
        }
    }
}

/// An agent's tint and squash, while they last. The materials the agent's model had are held here
/// and put back when it ends: a glTF's materials are shared by every agent of the model, so the
/// flash swaps this agent's handles for tinted copies rather than touching the shared ones.
#[derive(Component)]
pub struct HitFlash {
    /// client time the tint ends
    tint_until: f64,
    /// client time the squash ends
    squash_until: f64,
    /// the mesh entities and the handles they had
    originals: Vec<(Entity, Handle<StandardMaterial>)>,
}

/// The scale's height for an agent `left` seconds before its squash ends: squashed while there is
/// time left, whole after.
pub fn squash_y(left: f64) -> f32 {
    if left > 0.0 { SQUASH_Y } else { 1.0 }
}

/// A colour moved `by` of the way toward red (0 leaves it, 1 is red).
fn toward_red(c: Color, by: f32) -> Color {
    let c = c.to_srgba();
    Color::srgba(c.red + (1.0 - c.red) * by, c.green * (1.0 - by), c.blue * (1.0 - by), c.alpha)
}

/// Starts the flash on each agent the events named: a flash already running only runs on.
#[allow(clippy::too_many_arguments)]
fn start_flashes(
    w: Res<WorldClient>,
    mut inbox: ResMut<FxInbox>,
    views: Option<Res<AgentViews>>,
    children: Query<&Children>,
    mut meshes: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut running: Query<&mut HitFlash>,
    mut assets: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    if inbox.flash.is_empty() {
        return;
    }
    let ids = std::mem::take(&mut inbox.flash);
    let Some(views) = views else { return };
    let now = w.now();
    for id in ids {
        let Some(agent) = views.entity(id) else { continue };
        if let Ok(mut f) = running.get_mut(agent) {
            f.tint_until = now + FLASH_S;
            f.squash_until = now + SQUASH_S;
            continue;
        }
        let mut originals = Vec::new();
        for e in children.iter_descendants(agent) {
            let Ok(mut m) = meshes.get_mut(e) else { continue };
            let Some(base) = assets.get(&m.0) else { continue };
            let mut tinted = base.clone();
            tinted.base_color = toward_red(tinted.base_color, TINT);
            let copy = assets.add(tinted);
            originals.push((e, std::mem::replace(&mut m.0, copy)));
        }
        commands.entity(agent).insert(HitFlash { tint_until: now + FLASH_S, squash_until: now + SQUASH_S, originals });
    }
}

/// Squashes each flashing agent and, when its time is up, puts its materials back.
fn run_flashes(
    w: Res<WorldClient>,
    mut flashing: Query<(Entity, &HitFlash, &mut Transform)>,
    mut meshes: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut commands: Commands,
) {
    let now = w.now();
    for (agent, f, mut tf) in &mut flashing {
        let y = squash_y(f.squash_until - now);
        if tf.scale.y != y {
            tf.scale.y = y;
        }
        if now < f.tint_until {
            continue;
        }
        for (e, original) in &f.originals {
            // the model may have been despawned with its agent
            if let Ok(mut m) = meshes.get_mut(*e) {
                m.0 = original.clone();
            }
        }
        tf.scale.y = 1.0;
        commands.entity(agent).remove::<HitFlash>();
    }
}

/// The shared look of arrows and puffs: one mesh each and one unlit material.
#[derive(Resource)]
struct FxAssets {
    arrow: Handle<Mesh>,
    speck: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

/// One shot on screen.
struct ShotView {
    /// (client receive time, world position), oldest first, at most [`SHOT_SAMPLES`]
    samples: VecDeque<(f64, Vec3)>,
    /// world units a second
    vel: Vec3,
    entity: Entity,
    /// client time of the last update
    updated: f64,
}

/// The shots in flight, by id.
#[derive(Resource, Default)]
pub struct ShotViews {
    map: HashMap<u32, ShotView>,
    /// shots that ended, with when: a list that arrives late must not draw them again
    gone: HashMap<u32, f64>,
    /// the last [`ClientCombat::shots_rev`] taken in
    rev: u64,
}

/// Add `sample` to a shot's samples, dropping the oldest past [`SHOT_SAMPLES`].
fn push_sample(samples: &mut VecDeque<(f64, Vec3)>, sample: (f64, Vec3)) {
    samples.push_back(sample);
    while samples.len() > SHOT_SAMPLES {
        samples.pop_front();
    }
}

/// Whether a shot not updated since `updated` is stale at `now`.
pub fn shot_stale(updated: f64, now: f64) -> bool {
    let age = now - updated;
    !age.is_finite() || age > SHOT_STALE_S
}

/// Whether one more shot may be drawn when `drawn` are.
pub fn may_add_shot(drawn: usize) -> bool {
    drawn < SHOTS_MAX
}

/// Where a shot is at `t` and which way it points, from its samples (oldest first, by time): the
/// first or last position before or after them, linear between two. It points along `vel`, or,
/// when that is zero, along its last two samples; with neither it points as it was made (`None`
/// when there are no samples at all).
pub fn shot_pose(samples: &[(f64, Vec3)], t: f64, vel: Vec3) -> Option<(Vec3, Quat)> {
    let (first, last) = (samples.first()?, samples.last()?);
    let pos = if !t.is_finite() || t <= first.0 {
        first.1
    } else if t >= last.0 {
        last.1
    } else {
        let i = samples.partition_point(|s| s.0 <= t);
        let (a, b) = (samples[i - 1], samples[i]);
        let span = b.0 - a.0;
        let k = if span > 0.0 { ((t - a.0) / span).clamp(0.0, 1.0) as f32 } else { 1.0 };
        a.1.lerp(b.1, k)
    };
    let along = if vel.length_squared() > 1e-6 {
        vel
    } else {
        match samples {
            [.., a, b] => b.1 - a.1,
            _ => Vec3::ZERO,
        }
    };
    let rot = if along.length_squared() > 1e-6 { Quat::from_rotation_arc(Vec3::Z, along.normalize()) } else { Quat::IDENTITY };
    Some((pos, rot))
}

/// Makes the shared mesh and material.
fn make_assets(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(FxAssets {
        arrow: meshes.add(Cuboid::new(SHOT_THICK_M, SHOT_THICK_M, SHOT_LONG_M)),
        speck: meshes.add(Cuboid::new(PUFF_SPECK_M, PUFF_SPECK_M, PUFF_SPECK_M)),
        material: materials.add(StandardMaterial { base_color: Color::srgb(0.96, 0.9, 0.7), unlit: true, ..default() }),
    });
}

/// One speck of a puff.
#[derive(Component)]
struct Speck {
    born: f64,
    vel: Vec3,
}

/// The six directions a puff's specks fly, as unit-ish vectors, mostly up and out.
fn puff_dirs() -> [Vec3; 6] {
    let ring = |a: f32| Vec3::new(a.cos(), 0.8, a.sin()).normalize();
    std::array::from_fn(|i| ring(i as f32 * std::f32::consts::TAU / 6.0))
}

/// Ends the shots the events said ended, with a puff where one hit.
fn end_shots(
    w: Res<WorldClient>,
    mut inbox: ResMut<FxInbox>,
    mut shots: ResMut<ShotViews>,
    fx: Option<Res<FxAssets>>,
    specks: Query<(), With<Speck>>,
    mut commands: Commands,
) {
    let now = w.now();
    shots.gone.retain(|_, t| now - *t <= GONE_KEPT_S);
    if inbox.gone.is_empty() {
        return;
    }
    let mut live = specks.iter().count();
    for (id, at, hit) in std::mem::take(&mut inbox.gone) {
        if let Some(v) = shots.map.remove(&id) {
            commands.entity(v.entity).try_despawn();
        }
        shots.gone.insert(id, now);
        let Some(fx) = fx.as_ref().filter(|_| hit) else { continue };
        for d in puff_dirs() {
            if live >= PUFFS_MAX {
                break;
            }
            live += 1;
            commands.spawn((
                Mesh3d(fx.speck.clone()),
                MeshMaterial3d(fx.material.clone()),
                Transform::from_translation(at),
                Speck { born: now, vel: d * PUFF_SPEED },
                Name::new("puff"),
            ));
        }
    }
}

/// Moves the specks, shrinking them to nothing over their life.
fn move_specks(w: Res<WorldClient>, time: Res<Time>, mut specks: Query<(Entity, &mut Speck, &mut Transform)>, mut commands: Commands) {
    let (now, dt) = (w.now(), time.delta_secs());
    for (e, mut s, mut tf) in &mut specks {
        let age = now - s.born;
        if !(0.0..PUFF_LIFE_S).contains(&age) {
            commands.entity(e).try_despawn();
            continue;
        }
        s.vel.y -= 6.0 * dt;
        tf.translation += s.vel * dt;
        tf.scale = Vec3::splat(1.0 - (age / PUFF_LIFE_S) as f32);
    }
}

/// Takes in the latest list of shots, drops stale ones and puts each arrow where it is.
fn sync_shots(w: Res<WorldClient>, combat: Res<ClientCombat>, mut shots: ResMut<ShotViews>, fx: Option<Res<FxAssets>>, mut commands: Commands, mut tfs: Query<&mut Transform>) {
    let Some(fx) = fx else { return };
    let now = w.now();
    let size = if w.block_size() > 0.0 { w.block_size() } else { vox_core::BLOCK_M };
    if combat.shots_rev != shots.rev {
        shots.rev = combat.shots_rev;
        for s in &combat.shots {
            if shots.gone.contains_key(&s.id) {
                continue;
            }
            let at = world_at(s.at, size);
            // 1/16 of a block per tenth of a second, as world units a second
            let vel = Vec3::new(f32::from(s.vel[0]), f32::from(s.vel[1]), f32::from(s.vel[2])) / AGENT_UNITS as f32 * 10.0 * size;
            if let Some(v) = shots.map.get_mut(&s.id) {
                push_sample(&mut v.samples, (now, at));
                v.vel = vel;
                v.updated = now;
            } else if may_add_shot(shots.map.len()) {
                let entity = commands
                    .spawn((Mesh3d(fx.arrow.clone()), MeshMaterial3d(fx.material.clone()), Transform::from_translation(at), Name::new("shot")))
                    .id();
                let mut samples = VecDeque::with_capacity(SHOT_SAMPLES);
                push_sample(&mut samples, (now, at));
                shots.map.insert(s.id, ShotView { samples, vel, entity, updated: now });
            }
        }
    }
    shots.map.retain(|_, v| {
        if shot_stale(v.updated, now) {
            commands.entity(v.entity).try_despawn();
            return false;
        }
        if let Some((pos, rot)) = shot_pose(v.samples.make_contiguous(), now - SHOT_DELAY_S, v.vel)
            && let Ok(mut tf) = tfs.get_mut(v.entity)
        {
            tf.translation = pos;
            tf.rotation = rot;
        }
        true
    });
}

/// Draws the fight: numbers, flashes and shots.
pub struct CombatFxPlugin;

impl Plugin for CombatFxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FxInbox>()
            .init_resource::<NumberPool>()
            .init_resource::<ShotViews>()
            .add_systems(Startup, make_assets)
            .add_systems(
                Update,
                (take_events, draw_numbers, start_flashes, run_flashes, end_shots, sync_shots, move_specks).chain().after(crate::client::receive),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(born: f64) -> Number {
        Number { born, at: Vec3::ZERO, text: "3".into(), kind: NumberKind::ByYou }
    }

    #[test]
    fn combat_fx_a_number_rises_and_fades_then_ends() {
        let (r0, a0) = rise_fade(0.0).unwrap();
        assert_eq!((r0, a0), (0.0, 1.0));
        let mut last = (0.0, 1.0);
        for i in 1..90 {
            let (r, a) = rise_fade(f64::from(i) * 0.01).unwrap();
            assert!(r >= last.0, "it only rises");
            assert!(a <= last.1, "it only fades");
            assert!((0.0..=NUMBER_RISE_M).contains(&r) && (0.0..=1.0).contains(&a));
            last = (r, a);
        }
        assert!(last.0 > 1.19, "nearly 1.2 m up at the end: {}", last.0);
        assert!(last.1 < 0.05, "nearly gone at the end: {}", last.1);
        assert_eq!(rise_fade(NUMBER_LIFE_S), None);
        assert_eq!(rise_fade(-0.1), None, "not born yet");
        assert_eq!(rise_fade(f64::NAN), None);
        assert_eq!(rise_fade(f64::INFINITY), None);
    }

    #[test]
    fn combat_fx_colours_follow_who_was_hit() {
        let me = Some(7);
        let (p, a) = (Who::Player(7), Who::Agent(3));
        assert_eq!(number_kind(a, p, false, me), Some(NumberKind::OnYou));
        assert_eq!(number_kind(a, p, true, me), Some(NumberKind::OnYou), "a killing blow on you is still red");
        assert_eq!(number_kind(p, a, false, me), Some(NumberKind::ByYou));
        assert_eq!(number_kind(p, a, true, me), Some(NumberKind::Kill));
        assert_eq!(number_kind(Who::Agent(1), Who::Agent(2), false, me), None, "not about you");
        assert_eq!(number_kind(Who::Player(8), a, false, me), None, "another player's hit");
        assert_eq!(number_kind(p, a, false, None), None, "before the world has said who you are");
    }

    #[test]
    fn combat_fx_the_pool_caps_and_reuses_its_slots() {
        let mut pool = NumberPool::default();
        // 30 hits in one instant: only 24 slots ever
        for _ in 0..30 {
            pool.push(number(1.0), NUMBERS_MAX, 1.0);
        }
        assert_eq!(pool.slots.len(), NUMBERS_MAX);
        assert_eq!(pool.alive(1.0), NUMBERS_MAX);
        // the low tier holds 12
        let mut low = NumberPool::default();
        for _ in 0..30 {
            low.push(number(1.0), number_cap(Profile::Deck), 1.0);
        }
        assert_eq!(low.slots.len(), 12);
        assert_eq!(number_cap(Profile::Mobile), 12);
        assert_eq!(number_cap(Profile::Browser), 12);
        assert_eq!(number_cap(Profile::Desktop), 24);
    }

    #[test]
    fn combat_fx_a_full_pool_takes_the_oldest_and_a_finished_slot_first() {
        let mut pool = NumberPool::default();
        for i in 0..3 {
            pool.push(number(f64::from(i) * 0.1), 3, f64::from(i) * 0.1);
        }
        // all three alive: the oldest (slot 0) is replaced
        assert_eq!(pool.push(number(0.3), 3, 0.3), 0);
        assert_eq!(pool.slots.len(), 3, "no new slot");
        // a long time later every slot is over: slot 0 is the first free one
        assert_eq!(pool.alive(5.0), 0);
        assert_eq!(pool.push(number(5.0), 3, 5.0), 0);
        assert_eq!(pool.push(number(5.0), 3, 5.0), 1);
        assert_eq!(pool.slots.len(), 3);
    }

    #[test]
    fn combat_fx_unread_events_are_counted_and_a_gap_is_skipped_not_replayed() {
        assert_eq!(unread(10, 10, 5), 0, "nothing new");
        assert_eq!(unread(12, 10, 5), 2);
        assert_eq!(unread(100, 10, 64), 64, "the queue lost the older ones: only what is left");
        assert_eq!(unread(3, 10, 5), 0, "a fresh state reads nothing");
        assert_eq!(unread(u64::MAX, 0, 64), 64);
        // reading twice with the count moved up reads nothing the second time
        let (pushed, mut seen) = (70, 0);
        assert_eq!(unread(pushed, seen, 64), 64);
        seen = pushed;
        assert_eq!(unread(pushed, seen, 64), 0);
    }

    #[test]
    fn combat_fx_the_squash_lasts_while_there_is_time_left() {
        assert_eq!(squash_y(0.05), SQUASH_Y);
        assert_eq!(squash_y(0.0), 1.0);
        assert_eq!(squash_y(-1.0), 1.0);
    }

    #[test]
    fn combat_fx_a_tint_moves_toward_red_and_keeps_alpha() {
        let c = toward_red(Color::srgba(0.2, 0.8, 0.4, 0.5), 0.5).to_srgba();
        assert!((c.red - 0.6).abs() < 1e-5 && (c.green - 0.4).abs() < 1e-5 && (c.blue - 0.2).abs() < 1e-5);
        assert_eq!(c.alpha, 0.5);
        let r = toward_red(Color::srgb(0.1, 0.9, 0.9), 1.0).to_srgba();
        assert_eq!((r.red, r.green, r.blue), (1.0, 0.0, 0.0));
    }

    #[test]
    fn combat_fx_a_shot_is_between_its_samples_and_points_along_its_velocity() {
        let s = [(1.0, Vec3::ZERO), (2.0, Vec3::new(4.0, 0.0, 0.0))];
        let (p, q) = shot_pose(&s, 1.5, Vec3::new(8.0, 0.0, 0.0)).unwrap();
        assert!((p - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-5);
        assert!(((q * Vec3::Z) - Vec3::X).length() < 1e-5, "its long side runs along +x");
        assert_eq!(shot_pose(&s, 0.0, Vec3::X).unwrap().0, Vec3::ZERO, "before the first: the first");
        assert_eq!(shot_pose(&s, 9.0, Vec3::X).unwrap().0, Vec3::new(4.0, 0.0, 0.0), "after the last: held, not extrapolated");
        // no velocity: along the last two samples
        let (_, q) = shot_pose(&s, 1.5, Vec3::ZERO).unwrap();
        assert!(((q * Vec3::Z) - Vec3::X).length() < 1e-5);
        // straight down, and backward, are fine
        let (_, q) = shot_pose(&s, 1.5, Vec3::NEG_Y).unwrap();
        assert!(((q * Vec3::Z) - Vec3::NEG_Y).length() < 1e-5);
        let (_, q) = shot_pose(&s, 1.5, Vec3::NEG_Z).unwrap();
        assert!(((q * Vec3::Z) - Vec3::NEG_Z).length() < 1e-5);
        // one sample and no velocity: as made
        assert_eq!(shot_pose(&s[..1], 1.0, Vec3::ZERO).unwrap().1, Quat::IDENTITY);
        assert_eq!(shot_pose(&[], 1.0, Vec3::X), None);
        assert!(shot_pose(&s, f64::NAN, Vec3::X).is_some(), "a bad time holds the first sample");
    }

    #[test]
    fn combat_fx_shots_are_capped_at_64_and_go_stale_after_a_second() {
        assert!(may_add_shot(0));
        assert!(may_add_shot(63));
        assert!(!may_add_shot(64));
        assert!(!shot_stale(10.0, 10.5));
        assert!(!shot_stale(10.0, 11.0));
        assert!(shot_stale(10.0, 11.01));
        assert!(shot_stale(f64::NAN, 11.0), "a time that is not a number is stale");
    }

    #[test]
    fn combat_fx_samples_keep_the_newest_four() {
        let mut q = VecDeque::new();
        for i in 0..10 {
            push_sample(&mut q, (f64::from(i), Vec3::ZERO));
        }
        assert_eq!(q.len(), SHOT_SAMPLES);
        assert_eq!(q.front().map(|s| s.0), Some(6.0));
    }

    #[test]
    fn combat_fx_a_puff_is_six_unit_directions_going_up() {
        let d = puff_dirs();
        assert_eq!(d.len(), 6);
        for v in d {
            assert!((v.length() - 1.0).abs() < 1e-5);
            assert!(v.y > 0.0);
        }
    }

    #[test]
    fn combat_fx_wire_positions_become_world_units() {
        // 16 units a block, a block 0.25 m: 32 units are 0.5 m
        assert_eq!(world_at([32, 16, -16], 0.25), Vec3::new(0.5, 0.25, -0.25));
    }
}
