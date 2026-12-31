//! Agents in the world: the characters the server moves (`ToClient::Agents`, protocol 18, see
//! docs/design/ai-navigation.md section 6), drawn on this client.
//!
//! Each agent keeps a short queue of samples, one per `Move`, stamped with this client's own
//! receive time (`WorldClient::now`). It is drawn [`DELAY`] seconds behind the newest sample, so
//! the moves between two samples blend instead of jumping. The server's agent tick is not used as
//! a clock (the two clocks differ); it only drops a `Move` older than the newest one already queued
//! for that agent.
//!
//! A character's model is its own: not a [`crate::pose::Remote`], which is posed from a player's
//! streamed transforms. Once its glTF is loaded the scene goes in under the agent's entity with a
//! graph of its `Idle` and `Walk` clips, and the agent walks or stands as its samples say, as the
//! client's own character does.
//!
//! What agents say and do comes in `ToClient::AgentActs` ([`act`]): a line is a bubble over the
//! agent's head for a few seconds ([`bubbles`]), and a clip (an emote, or any clip its model has,
//! named as the brain names it: "Water the plants" is `water_the_plants`) plays once and goes back
//! to standing or walking. A clip is added to the agent's graph the first time it is asked for.
//!
//! Only the agents nearest the camera are animated ([`crate::detail::Profile::animated_agents`]:
//! 64 on a desktop, 16 on a Steam Deck); the rest hold their last pose, so a crowd costs the CPU
//! no more than that many.
use std::collections::{HashMap, VecDeque};
use std::f32::consts::{PI, TAU};

use std::time::Duration;

use bevy::{gltf::Gltf, prelude::*, world_serialization::WorldAssetRoot};
use vox_core::agent::Look;
use vox_core::wire::{AGENT_UNITS, Act, AgentAct, AgentChange, Anim};

use crate::WorldCamera;
use crate::client::WorldClient;
use crate::detail::{Detail, Profile};
use crate::input::hints::HintStyle;
use crate::wardrobe::{Shape, load_shapes};

/// How far behind the newest sample agents are drawn, in seconds. Players are drawn 0.1 s behind
/// (`pose::DELAY`); agents are sent at up to 10 Hz, so they wait a little longer to keep a sample
/// either side of the play time.
const DELAY: f64 = 0.2;
/// Most samples kept per agent.
const MAX_SAMPLES: usize = 16;
/// The longest an agent is drawn behind: the server sends a far agent's moves every half second
/// (every fifth tick beyond 16 m), so the delay stretches to the gap between its last two samples,
/// up to this, and a far agent glides instead of walking and stopping in turn.
const MAX_DELAY: f64 = 0.6;
/// Most agents held at once. A world sends at most 256 (`MAX_PLACED` on the server); a server that
/// sends more gets no more entities or model loads out of this client.
const MAX_VIEWS: usize = 1024;
/// The blend between standing and walking, as the client's own character's.
const BLEND: Duration = Duration::from_millis(180);
/// Most clips besides `Idle` and `Walk` one agent's graph takes; a brain that asks for more gets
/// the first ones only.
const MAX_CLIPS: usize = 16;
/// How long a bubble shows: this, plus [`BUBBLE_PER_CHAR`] a character, at most [`BUBBLE_MAX`]
/// seconds.
const BUBBLE_MIN: f64 = 3.0;
const BUBBLE_PER_CHAR: f64 = 0.05;
const BUBBLE_MAX: f64 = 9.0;
/// A bubble's foot sits this far above the agent's feet, in metres (over a character's head).
const BUBBLE_HEIGHT_M: f32 = 2.0;
/// Bubbles farther than this from the camera, in metres, are hidden (the server sends lines only
/// to players within 16 m, and the camera may sit behind them).
const BUBBLE_RANGE_M: f32 = 24.0;
/// The widest a bubble grows, in UI pixels, before its text wraps.
const BUBBLE_WIDTH: f32 = 260.0;

/// What an agent's animation player is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown {
    Idle,
    Walk,
    /// a clip played once, then back to standing or walking
    Clip(AnimationNodeIndex),
    /// not animated: too far down the list of agents nearest the camera
    Held,
}

/// Where an agent is, at one moment of this client's clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// this client's receive time, seconds
    pub t: f64,
    /// world units (blocks times the world's block size, as `apply_others` places players)
    pub at: Vec3,
    /// radians
    pub yaw: f32,
    pub anim: Anim,
}

/// A character's model, as it loads and once it plays.
#[derive(Default)]
pub struct Model {
    /// the glTF, until its scene is in
    pub gltf: Option<Handle<Gltf>>,
    /// the scene's root, a child of the agent's entity
    pub inner: Option<Entity>,
    pub graph: Option<Handle<AnimationGraph>>,
    pub idle: Option<AnimationNodeIndex>,
    pub walk: Option<AnimationNodeIndex>,
    /// the scene's animation player, once found
    pub player: Option<Entity>,
    /// the clip playing: walking or not
    pub walking: Option<bool>,
    /// the loaded glTF, kept for the clips asked for later
    pub source: Option<Handle<Gltf>>,
    /// stands on the humanoid rig (`wardrobe::load_shapes` lists who does), so the social emotes fit it
    pub humanoid: Option<Shape>,
    /// the clips added to the graph beyond `Idle` and `Walk`, by the brain's name for them (`None`:
    /// the model has no such clip)
    pub clips: HashMap<String, Option<AnimationNodeIndex>>,
    /// what the player is on, once it has been given the graph
    pub shown: Option<Shown>,
}

/// A line over an agent's head.
pub struct Bubble {
    pub text: String,
    /// this client's clock when it goes
    pub until: f64,
    /// its UI node, once spawned
    pub node: Option<Entity>,
}

/// One agent on screen.
pub struct AgentView {
    pub entity: Entity,
    pub look: Look,
    pub model: Model,
    /// the newest `Move`'s server tick; an older one is dropped
    pub newest_tick: Option<u32>,
    /// oldest first, at most [`MAX_SAMPLES`]
    pub samples: VecDeque<Sample>,
    /// where [`place`] last put the agent, in world units; `None` until it has been placed
    pub drawn: Option<Vec3>,
    /// what it said last, while it shows
    pub bubble: Option<Bubble>,
    /// its name, from its `Appear`
    pub name: String,
    /// a clip asked for and not started yet
    pub clip: Option<String>,
}

impl AgentView {
    /// Despawns the agent and its bubble.
    fn despawn(self, commands: &mut Commands) {
        commands.entity(self.entity).try_despawn();
        if let Some(n) = self.bubble.and_then(|b| b.node) {
            commands.entity(n).try_despawn();
        }
    }
}

/// What an agent said to this player in a talk, and the answers offered (`crate::talk` draws it).
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub agent: u32,
    pub line: String,
    pub choices: Vec<String>,
}

/// Every agent in view, by id.
#[derive(Resource, Default)]
pub struct AgentViews {
    views: HashMap<u32, AgentView>,
    /// the agents the world said can be talked to (`ToClient::Talkable`)
    pub talkable: std::collections::HashSet<u32>,
    /// the tame animals the player can order (`ToClient::Companions`; the orders panel's list)
    pub companions: Vec<vox_core::wire::Companion>,
    /// the player's quests as the world last told them (`ToClient::Quests`; the tracker and the
    /// minimap's markers, `crate::journal`)
    pub quests: Vec<vox_core::wire::QuestView>,
    /// the talk going on, if any: the agent's last line and the choices
    pub dialogue: Option<Said>,
    /// the talkable agent a press of Place would talk to now (`crate::talk::target`)
    pub target: Option<u32>,
    /// the one-time note about a look that is not drawn yet has been logged
    noted: bool,
}

impl AgentViews {
    /// Forget every agent and despawn them: the client is in another world.
    pub fn clear(&mut self, commands: &mut Commands) {
        for (_, v) in self.views.drain() {
            v.despawn(commands);
        }
        self.talkable.clear();
        self.companions.clear();
        self.quests.clear();
        self.dialogue = None;
        self.target = None;
    }

    /// An agent's name, as its `Appear` gave it.
    pub fn name(&self, id: u32) -> Option<&str> {
        self.views.get(&id).map(|v| v.name.as_str())
    }

    /// An agent's entity, for what is drawn on it (`combat_fx`'s hit flash).
    pub fn entity(&self, id: u32) -> Option<Entity> {
        self.views.get(&id).map(|v| v.entity)
    }

    /// Where an agent is drawn, in world units, once it has been placed.
    pub fn drawn(&self, id: u32) -> Option<Vec3> {
        self.views.get(&id).and_then(|v| v.drawn)
    }

    /// Each placed agent's id and where it is drawn, in blocks (its world position divided by the
    /// world's block size, or `vox_core::BLOCK_M` when that is not above zero, as
    /// `client::WorldClient::others_at` does for players). An agent not yet placed is left out.
    pub fn drawn_blocks(&self, block_size: f32) -> Vec<(u32, [f32; 3])> {
        let size = if block_size > 0.0 { block_size } else { vox_core::BLOCK_M };
        self.views.iter().filter_map(|(id, v)| v.drawn.map(|at| (*id, (at / size).to_array()))).collect()
    }
}

/// The id an agent takes among the bodies a player is pushed off (`vox_core::movement::push_id`,
/// shared with the server's walk).
pub use vox_core::movement::push_id;

/// The model file for a character id, or `None` when the id is not a safe name: 1 to 64 bytes of
/// `a-z`, `0-9`, `_` and `-` (the bytes an agent def's ids may use, `vox_core::agent`). Anything
/// else (a path, a dot, a capital, an empty name) takes the fallback.
pub fn model_path(id: &str) -> Option<String> {
    let ok = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    ok.then(|| format!("models/{id}.glb"))
}

/// Blocks (as the wire sends them, in 1/[`AGENT_UNITS`]) to world units. Every value is an `i32`
/// divided by a constant, so it is always finite.
fn world_at(at: [i32; 3], block_size: f32) -> Vec3 {
    Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32) / AGENT_UNITS as f32 * block_size
}

/// A yaw in 256 steps of a full turn, in radians.
fn yaw_rad(yaw: u8) -> f32 {
    yaw as f32 / 256.0 * TAU
}

/// `x` wrapped into `(-PI, PI]`.
fn wrap_pi(x: f32) -> f32 {
    let r = x.rem_euclid(TAU);
    if r > PI { r - TAU } else { r }
}

/// Where an agent is at `t`, from its samples (oldest first): before the first, the first; after
/// the last, the last (held, never extrapolated); between two, linear in position, the shorter
/// way round in yaw, and the earlier sample's animation. `None` when there are no samples.
pub fn sample_at(samples: &[Sample], t: f64) -> Option<(Vec3, f32, Anim)> {
    if !t.is_finite() {
        return None;
    }
    let first = samples.first()?;
    if t <= first.t {
        return Some((first.at, first.yaw, first.anim));
    }
    let last = samples.last()?;
    if t >= last.t {
        return Some((last.at, last.yaw, last.anim));
    }
    // t is past the first sample and before the last, so 1 <= i < len
    let i = samples.partition_point(|s| s.t <= t);
    let (a, b) = (samples[i - 1], samples[i]);
    let span = b.t - a.t;
    let k = if span > 0.0 { ((t - a.t) / span).clamp(0.0, 1.0) as f32 } else { 1.0 };
    Some((a.at.lerp(b.at, k), a.yaw + wrap_pi(b.yaw - a.yaw) * k, a.anim))
}

/// Take in a list that has passed `wire::sane_agents`. `now` is this client's receive time;
/// `block_size` converts the wire's blocks to world units. A `Move` for an unknown id, or one older
/// than the newest queued for its agent, is dropped. An `Appear` for an id already held replaces
/// the old entity.
pub fn apply(views: &mut AgentViews, changes: Vec<AgentChange>, now: f64, block_size: f32, commands: &mut Commands, assets: &AssetServer, fallback: &str) {
    for change in changes {
        match change {
            AgentChange::Appear { id, look, name, at, yaw } => {
                if let Some(old) = views.views.remove(&id) {
                    old.despawn(commands);
                } else if views.views.len() >= MAX_VIEWS {
                    continue;
                }
                let entity = commands.spawn((Transform::default(), Visibility::default(), Name::new(format!("agent {name}")))).id();
                let model = match &look {
                    Look::Character { model } => {
                        let path = model_path(model).unwrap_or_else(|| fallback.to_string());
                        Model { gltf: Some(assets.load::<Gltf>(path)), ..default() }
                    }
                    other => {
                        if !views.noted {
                            views.noted = true;
                            crate::note!("[agents] a prop or invisible agent is not drawn yet (first seen: {other:?})");
                        }
                        Model::default()
                    }
                };
                let mut samples = VecDeque::with_capacity(MAX_SAMPLES);
                // an Appear carries no animation: it stands until its first Move, the next tick if it walks
                samples.push_back(Sample { t: now, at: world_at(at, block_size), yaw: yaw_rad(yaw), anim: Anim::Idle });
                views.views.insert(id, AgentView { entity, look, model, newest_tick: None, samples, drawn: None, bubble: None, clip: None, name: name.clone() });
            }
            AgentChange::Move { id, at, yaw, anim, tick } => {
                let Some(v) = views.views.get_mut(&id) else { continue };
                if v.newest_tick.is_some_and(|n| tick < n) {
                    continue;
                }
                v.newest_tick = Some(tick);
                v.samples.push_back(Sample { t: now, at: world_at(at, block_size), yaw: yaw_rad(yaw), anim });
                while v.samples.len() > MAX_SAMPLES {
                    v.samples.pop_front();
                }
            }
            AgentChange::Gone { id } => {
                if let Some(v) = views.views.remove(&id) {
                    v.despawn(commands);
                }
                views.talkable.remove(&id);
            }
        }
    }
}

/// Take in a list of acts that has passed `wire::sane_agent_acts`. `now` is this client's receive
/// time. A line replaces the agent's bubble (shown [`DELAY`] late, as its moves are); a clip waits
/// for [`animate`]. An act for an agent this client does not hold is dropped.
pub fn act(views: &mut AgentViews, acts: Vec<AgentAct>, now: f64, commands: &mut Commands) {
    for AgentAct { id, act } in acts {
        let Some(v) = views.views.get_mut(&id) else { continue };
        match act {
            Act::Say(text) => {
                if let Some(n) = v.bubble.take().and_then(|b| b.node) {
                    commands.entity(n).try_despawn();
                }
                let until = now + DELAY + bubble_seconds(&text);
                v.bubble = Some(Bubble { text, until, node: None });
            }
            Act::Clip(name) => v.clip = Some(name),
        }
    }
}

/// How long a line shows, in seconds: longer lines stay longer.
fn bubble_seconds(text: &str) -> f64 {
    (BUBBLE_MIN + BUBBLE_PER_CHAR * text.chars().count() as f64).min(BUBBLE_MAX)
}

/// A clip's name as a brain writes it: lower case, each run of anything but letters and digits one
/// `_`, none at either end ("Water the plants" is `water_the_plants`, "Face: Grin" is `face_grin`).
pub fn clip_key(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// Place every agent at its sample for [`DELAY`] seconds ago, and forget the samples before it.
pub fn place(w: Res<WorldClient>, mut views: ResMut<AgentViews>, mut tf: Query<&mut Transform, Without<WorldCamera>>) {
    if !w.ready {
        return;
    }
    let now = w.now();
    for v in views.views.values_mut() {
        let samples = v.samples.make_contiguous();
        let play = now - delay(samples);
        let Some((at, yaw, anim)) = sample_at(samples, play) else { continue };
        if let Ok(mut t) = tf.get_mut(v.entity) {
            t.translation = at;
            t.rotation = Quat::from_rotation_y(yaw);
            v.drawn = Some(at);
        }
        // `animate` plays what this asks for
        v.model.walking = Some(walks(anim));
        // Drop what is older than the sample just before the play time (that one still bounds
        // the interpolation).
        let before = v.samples.iter().rposition(|s| s.t <= play).unwrap_or(0);
        for _ in 0..before {
            v.samples.pop_front();
        }
    }
}

/// How far behind an agent is drawn: [`DELAY`], or the gap between its last two samples when that
/// is longer (a far agent's moves come every half second), at most [`MAX_DELAY`].
fn delay(samples: &[Sample]) -> f64 {
    let gap = match samples {
        [.., a, b] => b.t - a.t,
        _ => 0.0,
    };
    if gap.is_finite() { gap.clamp(DELAY, MAX_DELAY) } else { DELAY }
}

/// Whether an animation is drawn with the walk clip (a run is a walk until there is a run clip).
fn walks(anim: Anim) -> bool {
    matches!(anim, Anim::Walk | Anim::Run)
}

/// Puts each character's scene in once its glTF is loaded, with a graph of its `Idle` and `Walk`
/// clips. A model with neither stands as its scene was made.
pub fn load_models(mut views: ResMut<AgentViews>, gltfs: Res<Assets<Gltf>>, mut graphs: ResMut<Assets<AnimationGraph>>, mut shapes: Local<Option<HashMap<String, Shape>>>, mut socials: Option<ResMut<crate::socials::Socials>>, assets: Option<Res<AssetServer>>, mut commands: Commands) {
    for v in views.views.values_mut() {
        let Some(h) = &v.model.gltf else { continue };
        let Some(gltf) = gltfs.get(h) else { continue };
        let Some(scene) = gltf.default_scene.clone().or_else(|| gltf.scenes.first().cloned()) else {
            v.model.gltf = None;
            continue;
        };
        let mut graph = AnimationGraph::new();
        // (the characters' clips are `Idle` and `Walk`, the animals' `idle` and `walk`)
        for c in crate::clips::add_clips(&mut graph, gltf, |n| n.eq_ignore_ascii_case("idle") || n.eq_ignore_ascii_case("walk")) {
            if c.name.eq_ignore_ascii_case("idle") {
                v.model.idle = Some(c.node);
            } else {
                v.model.walk = Some(c.node);
            }
        }
        v.model.graph = Some(graphs.add(graph));
        v.model.source = Some(h.clone());
        let file = h.path().and_then(|p| p.path().file_name()).and_then(|n| n.to_str());
        let shapes = shapes.get_or_insert_with(load_shapes);
        v.model.humanoid = file.and_then(|f| shapes.get(f)).copied();
        if let (Some(shape), Some(s), Some(assets)) = (v.model.humanoid, socials.as_mut(), &assets) {
            s.want(shape, assets);
        }
        // the marker is inert unless the game runs the bevel pass (`--bevel on`), as for players
        let inner = commands
            .spawn((WorldAssetRoot(scene), Transform::default(), ChildOf(v.entity)))
            .observe(crate::bevel::mark_bevellable)
            .id();
        v.model.inner = Some(inner);
        v.model.gltf = None;
    }
}

/// Finds each loaded character's animation player and gives it the graph, then walks, stands or
/// plays a clip as `place` and [`act`] last asked (with the same blend as the client's own
/// character). Only the agents nearest the camera are animated (`Profile::animated_agents`); the
/// others are stopped where they are, which costs no pose a frame, and start again when they come
/// near. A clip plays once over standing; walking cuts it short, as it does a player's emote.
#[allow(clippy::too_many_arguments)]
pub fn animate(
    mut views: ResMut<AgentViews>,
    children: Query<&Children>,
    mut players: Query<(&mut AnimationPlayer, Option<&mut AnimationTransitions>)>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    camera: Query<&GlobalTransform, With<WorldCamera>>,
    detail: Option<Res<Detail>>,
    mut commands: Commands,
    socials: Option<Res<crate::socials::Socials>>,
) {
    let cap = detail.map_or_else(|| Profile::native().animated_agents(), |d| d.profile.animated_agents());
    let eye = camera.iter().next().map(GlobalTransform::translation);
    let lively = nearest(views.views.iter().map(|(id, v)| (*id, v.drawn)), eye, cap);
    for (id, v) in views.views.iter_mut() {
        let m = &mut v.model;
        let (Some(inner), Some(graph)) = (m.inner, m.graph.clone()) else { continue };
        let Some(e) = m.player.or_else(|| children.iter_descendants(inner).find(|c| players.contains(*c))) else { continue };
        let Ok((mut player, transitions)) = players.get_mut(e) else { continue };
        let walking = m.walking.unwrap_or(false);

        // a clip asked for: found in the model (and added to the graph) the first time
        let mut start_clip = None;
        if let Some(name) = v.clip.take()
            && !walking
        {
            start_clip = clip_node(m, &name, &graph, &gltfs, m.humanoid.and_then(|b| socials.as_ref()?.gltf(b, &gltfs)), &mut graphs);
        }

        let Some(mut t) = transitions else {
            // first sight of the player: the graph, and the clip it should be on now
            let mut t = AnimationTransitions::new();
            let base = if walking { m.walk.or(m.idle) } else { m.idle };
            if let Some(c) = base {
                t.play(&mut player, c, Duration::ZERO).repeat();
            }
            commands.entity(e).insert((AnimationGraphHandle(graph), t));
            m.player = Some(e);
            m.shown = Some(if walking { Shown::Walk } else { Shown::Idle });
            continue;
        };

        let want = if !lively.contains(id) {
            Shown::Held
        } else if let Some(c) = start_clip {
            Shown::Clip(c)
        } else {
            match m.shown {
                // a clip runs out, or a walk cuts it short
                Some(Shown::Clip(c)) if !walking && player.animation(c).is_some_and(|a| !a.is_finished()) => Shown::Clip(c),
                _ if walking => Shown::Walk,
                _ => Shown::Idle,
            }
        };
        if m.shown == Some(want) && start_clip.is_none() {
            continue;
        }
        match want {
            Shown::Held => {
                player.stop_all();
            }
            Shown::Clip(c) => {
                t.play(&mut player, c, BLEND).replay();
            }
            Shown::Walk | Shown::Idle => {
                let c = if want == Shown::Walk { m.walk.or(m.idle) } else { m.idle };
                if let Some(c) = c {
                    // from held, there is nothing to blend from
                    let blend = if m.shown == Some(Shown::Held) { Duration::ZERO } else { BLEND };
                    t.play(&mut player, c, blend).repeat();
                }
            }
        }
        m.shown = Some(want);
    }
}

/// The ids of the `cap` agents nearest `eye`, ties by id. Agents not yet drawn come last; with no
/// camera, the lowest ids.
fn nearest(agents: impl Iterator<Item = (u32, Option<Vec3>)>, eye: Option<Vec3>, cap: usize) -> std::collections::HashSet<u32> {
    let mut all: Vec<(f32, u32)> = agents
        .map(|(id, at)| (match (at, eye) {
            (Some(a), Some(e)) => a.distance_squared(e),
            _ => f32::INFINITY,
        }, id))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    all.into_iter().take(cap).map(|(_, id)| id).collect()
}

/// The graph node of the clip a brain names `name`, adding it from the model the first time; `None`
/// when there is no such clip or the agent already has [`MAX_CLIPS`].
fn clip_node(
    m: &mut Model,
    name: &str,
    graph: &Handle<AnimationGraph>,
    gltfs: &Assets<Gltf>,
    socials: Option<&Gltf>,
    graphs: &mut Assets<AnimationGraph>,
) -> Option<AnimationNodeIndex> {
    let key = clip_key(name);
    if let Some(known) = m.clips.get(&key) {
        return *known;
    }
    if m.clips.len() >= MAX_CLIPS {
        return None;
    }
    let model = m.source.as_ref().and_then(|h| gltfs.get(h));
    let mut add = |gltf: Option<&Gltf>, key: &str| {
        let mut g = graphs.get_mut(graph)?;
        crate::clips::add_clips(&mut g, gltf?, |n| clip_key(n) == key).into_iter().next().map(|c| c.node)
    };
    // the model's own clip first; then, for a character on the shared rig, a social emote by its name or
    // by a word for it (`bow`, `rofl`)
    let asked = crate::socials::catalogue().asked(&key).map(clip_key).filter(|_| m.humanoid.is_some());
    let found = add(model, &key).or_else(|| add(model, asked.as_ref()?)).or_else(|| add(socials, asked.as_ref()?));
    if found.is_none() && asked.is_some() && socials.is_none() {
        return None; // their file is still loading: look again next time
    }
    m.clips.insert(key, found);
    found
}

/// Draws each agent's bubble over its head while it lasts: a UI node placed where the head is on
/// screen, hidden when the head is behind the camera or farther than [`BUBBLE_RANGE_M`]. The text
/// is plain: the HUD's font, no markup.
pub fn bubbles(
    w: Res<WorldClient>,
    mut views: ResMut<AgentViews>,
    camera: Query<(&Camera, &GlobalTransform), With<WorldCamera>>,
    style: Option<Res<HintStyle>>,
    scale: Option<Res<bevy::ui::UiScale>>,
    mut nodes: Query<(&mut Node, &mut Visibility)>,
    mut commands: Commands,
) {
    let now = w.now();
    let cam = camera.iter().find(|(c, _)| c.is_active);
    let ui_scale = scale.map_or(1.0, |s| s.0).max(0.01);
    for v in views.views.values_mut() {
        let Some(b) = v.bubble.as_mut() else { continue };
        if now >= b.until {
            if let Some(n) = v.bubble.take().and_then(|b| b.node) {
                commands.entity(n).try_despawn();
            }
            continue;
        }
        // a line arrives with the move it was said on, so it shows when that move is drawn
        if now < b.until - bubble_seconds(&b.text) {
            continue;
        }
        let node = *b.node.get_or_insert_with(|| {
            let font = style.as_ref().map(|s| s.font.clone());
            let text_font = TextFont { font: font.map(Into::into).unwrap_or_default(), font_size: bevy::text::FontSize::Px(15.0), ..default() };
            // a row as wide as a bubble may grow, holding the bubble at its middle
            commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(BUBBLE_WIDTH),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    Visibility::Hidden,
                    Name::new("agent bubble"),
                    children![(
                        Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)), border_radius: BorderRadius::all(Val::Px(6.0)), ..default() },
                        BackgroundColor(Color::srgba(0.98, 0.98, 1.0, 0.92)),
                        children![(Text::new(b.text.clone()), text_font, TextColor(Color::srgb(0.08, 0.09, 0.12)))],
                    )],
                ))
                .id()
        });
        let Ok((mut n, mut vis)) = nodes.get_mut(node) else { continue };
        let spot = match (cam, v.drawn) {
            (Some((c, ct)), Some(at)) if at.distance(ct.translation()) <= BUBBLE_RANGE_M => {
                c.world_to_viewport(ct, at + Vec3::Y * BUBBLE_HEIGHT_M).ok()
            }
            _ => None,
        };
        match spot {
            Some(p) => {
                // centred over the head, its foot on the spot
                n.left = Val::Px(p.x / ui_scale - BUBBLE_WIDTH / 2.0);
                n.top = Val::Px(p.y / ui_scale - 28.0);
                *vis = Visibility::Inherited;
            }
            None => *vis = Visibility::Hidden,
        }
    }
}

/// Adds [`AgentViews`] and places, loads and animates the agents each frame, after the world's
/// messages are read.
pub struct AgentsPlugin;

impl Plugin for AgentsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AgentViews>().add_systems(Update, (place, load_models, animate, bubbles).chain().after(crate::client::receive));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: f64, at: [f32; 3], yaw: f32, anim: Anim) -> Sample {
        Sample { t, at: Vec3::from(at), yaw, anim }
    }

    #[test]
    fn clip_keys_match_how_brains_name_clips() {
        assert_eq!(clip_key("Water the plants"), "water_the_plants");
        assert_eq!(clip_key("Face: Grin"), "face_grin");
        assert_eq!(clip_key("3 a.m. walk"), "3_a_m_walk");
        assert_eq!(clip_key("Idle (long)"), "idle_long");
        assert_eq!(clip_key("wave"), "wave");
    }

    #[test]
    fn longer_lines_show_longer_up_to_a_cap() {
        assert!(bubble_seconds("hi") >= BUBBLE_MIN);
        assert!(bubble_seconds(&"x".repeat(100)) > bubble_seconds("hi"));
        assert_eq!(bubble_seconds(&"x".repeat(280)), BUBBLE_MAX);
    }

    #[test]
    fn only_the_nearest_agents_are_animated() {
        let agents = [(1, Some(Vec3::new(10.0, 0.0, 0.0))), (2, Some(Vec3::new(1.0, 0.0, 0.0))), (3, None), (4, Some(Vec3::new(5.0, 0.0, 0.0)))];
        let near = nearest(agents.into_iter(), Some(Vec3::ZERO), 2);
        assert_eq!(near, [2, 4].into_iter().collect());
        // not yet drawn comes last; with no camera, the lowest ids
        assert!(nearest(agents.into_iter(), Some(Vec3::ZERO), 4).contains(&3));
        assert_eq!(nearest(agents.into_iter(), None, 2), [1, 2].into_iter().collect());
        assert_eq!(Profile::Deck.animated_agents(), 16);
    }

    #[test]
    fn the_delay_stretches_to_the_gap_between_samples() {
        let near = [s(0.0, [0.0; 3], 0.0, Anim::Walk), s(0.1, [1.0, 0.0, 0.0], 0.0, Anim::Walk)];
        assert_eq!(delay(&near), DELAY);
        let far = [s(0.0, [0.0; 3], 0.0, Anim::Walk), s(0.5, [1.0, 0.0, 0.0], 0.0, Anim::Walk)];
        assert_eq!(delay(&far), 0.5);
        let stale = [s(0.0, [0.0; 3], 0.0, Anim::Idle), s(9.0, [1.0, 0.0, 0.0], 0.0, Anim::Walk)];
        assert_eq!(delay(&stale), MAX_DELAY);
        assert_eq!(delay(&near[..1]), DELAY);
    }

    #[test]
    fn between_two_samples_is_the_midpoint() {
        let v = [s(1.0, [0.0, 0.0, 0.0], 0.0, Anim::Walk), s(2.0, [2.0, 0.0, 4.0], 0.5, Anim::Idle)];
        let (at, yaw, anim) = sample_at(&v, 1.5).expect("two samples");
        assert!(at.distance(Vec3::new(1.0, 0.0, 2.0)) < 1e-5, "{at:?}");
        assert!((yaw - 0.25).abs() < 1e-5, "{yaw}");
        assert_eq!(anim, Anim::Walk, "the earlier sample's animation");
    }

    #[test]
    fn before_the_first_sample_is_the_first() {
        let v = [s(1.0, [5.0, 0.0, 0.0], 1.0, Anim::Run), s(2.0, [6.0, 0.0, 0.0], 2.0, Anim::Idle)];
        assert_eq!(sample_at(&v, 0.0), Some((Vec3::new(5.0, 0.0, 0.0), 1.0, Anim::Run)));
    }

    #[test]
    fn after_the_last_sample_holds_it() {
        let v = [s(1.0, [0.0, 0.0, 0.0], 0.0, Anim::Walk), s(2.0, [3.0, 0.0, 0.0], 0.0, Anim::Fall)];
        assert_eq!(sample_at(&v, 9.0), Some((Vec3::new(3.0, 0.0, 0.0), 0.0, Anim::Fall)));
        assert_eq!(sample_at(&[], 1.0), None);
        assert_eq!(sample_at(&v, f64::NAN), None);
    }

    #[test]
    fn yaw_goes_the_short_way_through_zero() {
        // 350 degrees to 10 degrees: through 0, not through 180
        let from = 350.0_f32.to_radians();
        let to = 10.0_f32.to_radians();
        let v = [s(1.0, [0.0; 3], from, Anim::Walk), s(2.0, [0.0; 3], to, Anim::Walk)];
        let (_, yaw, _) = sample_at(&v, 1.5).expect("two samples");
        assert!(wrap_pi(yaw).abs() < 1e-4, "midpoint should be 0 degrees, got {}", yaw.to_degrees());
    }

    #[test]
    fn wire_yaw_and_position_convert() {
        assert!((yaw_rad(64) - TAU / 4.0).abs() < 1e-6);
        assert!(world_at([16, -32, 8], 1.0).distance(Vec3::new(1.0, -2.0, 0.5)) < 1e-6);
    }

    #[test]
    fn push_id_sits_at_the_top_of_the_range() {
        assert_eq!(push_id(0), u32::MAX - 1);
        assert_eq!(push_id(5), u32::MAX - 6);
        // saturating: an id no world hands out gives 0 instead of wrapping
        assert_eq!(push_id(u32::MAX), 0);
        assert_ne!(push_id(0), u32::MAX);
    }

    #[test]
    fn model_path_accepts_only_plain_ids() {
        assert_eq!(model_path("../x"), None);
        assert_eq!(model_path("A"), None);
        assert_eq!(model_path(""), None);
        assert_eq!(model_path(&"a".repeat(65)), None);
        assert_eq!(model_path(&"a".repeat(64)).as_deref(), Some(format!("models/{}.glb", "a".repeat(64)).as_str()));
        assert_eq!(model_path("cat_chef").as_deref(), Some("models/cat_chef.glb"));
        assert_eq!(model_path("pack-villager").as_deref(), Some("models/pack-villager.glb"));
        assert_eq!(model_path("a.b"), None);
    }
}
