//! Waypoints on the client (docs/design/waypoints.md): which ones this player found here, as the
//! server says (`ToClient::Waypoints`), asking for a trip (`ToServer::GoTo`, from the menu's Travel
//! screen), and the arrival (`ToClient::Arrived`): the body is held where it came out, behind a veil,
//! until the ground there has streamed in, so a trip never drops you through ground not yet sent.
//! On a planet, the waypoints found on its other tiles come too (`ToClient::FarWaypoints`); a trip
//! to one (`ToServer::GoToFar`) is a crossing to that tile, answered like a portal's.

use std::collections::BTreeSet;

use bevy::prelude::*;
use vox_core::entity::{Component, EntityId, FarWaypoint, MAX_NAME, Waypoint};
use vox_core::wire::{MAX_WAYPOINTS, ToServer};

use super::WorldClient;
use crate::entities::WorldEntities;

/// How long an arrival holds the body at most, seconds: ground that has not come by then is not
/// waited for any more (the body is let go, as at a join).
const HOLD_MOST: f64 = 10.0;

/// How long the veil takes to clear once the ground is there, seconds.
const VEIL_FADE: f64 = 0.4;

/// The client's waypoint state, reset with each world (`WorldClient::welcome`).
#[derive(Default, Debug)]
pub struct Ways {
    /// the waypoints found here, as the server last said; None until it says
    pub found: Option<BTreeSet<EntityId>>,
    /// a trip's arrival: where (feet, blocks) and when (`WorldClient::now`); the body is held there
    pub(super) arriving: Option<([f32; 3], f64)>,
    /// when the last arrival let go of the body, for the veil's fade
    released: Option<f64>,
    /// the waypoints found on the planet's other tiles, placed from this tile, as the server said
    far: Vec<FarWaypoint>,
    /// when this world was joined (`WorldClient::now`): the spawn jump's clock
    arrived_at: Option<f64>,
    /// the spawn jump (`vox_core::travel::SPAWN_JUMP_S`) was asked for
    jump_used: bool,
    /// this world was reached from Limbo, so the Travel screen opens by itself to pick where to start
    pub(crate) spawn_pick: bool,
    /// when a trip to another tile was asked (`WorldClient::now`): the crossing that answers it turns
    /// you the way that waypoint faces; any other crossing keeps your facing
    far_asked: Option<f64>,
    /// a far trip's crossing was taken: where it comes out and when; armed as the arrival by the next
    /// world's welcome (`next_world`), because the welcome resets everything else here
    far_hold: Option<([f32; 3], f64)>,
    /// the held arrival's ground below but not at the feet: the chunks held then, and since when that
    /// number last changed (the server never sends an all-air chunk, so "the feet's chunk has not come"
    /// and "the feet's chunk is air" look the same; a stream that has gone quiet is how they differ)
    settle: Option<(usize, f64)>,
}

/// How long the chunks held must stay as they are before a ground below the feet (and none at them)
/// counts as the ground there is, seconds.
const SETTLE: f64 = 0.75;

/// A far trip's ask and its crossing are at most this far apart, seconds, for the crossing to be it.
const FAR_HOLD_FOR: f64 = 60.0;

impl Ways {
    /// The state for the world a welcome starts: everything is new but a far trip's arrival, which
    /// is held from the first frame (`now` is `WorldClient::now`).
    /// `from_limbo`: the first thing is where to start, so the menu offers the spawn jump at once.
    pub(super) fn next_world(&self, now: f64, from_limbo: bool) -> Ways {
        let arriving = self.far_hold.filter(|(_, at)| now - at <= FAR_HOLD_FOR).map(|(p, _)| (p, now));
        Ways { arriving, arrived_at: Some(now), spawn_pick: from_limbo, ..Ways::default() }
    }

    /// A crossing that failed and goes back: its arrival point is of the other world, not to be held at.
    pub(super) fn drop_far_hold(&mut self) {
        self.far_hold = None;
    }
}

/// How much ground a world has at a point: blocks in the chunk at the feet, only in one of the two
/// below, or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ground {
    Feet,
    Below,
    None,
}

fn ground_at(world: &vox_core::World, pos: [f32; 3]) -> Ground {
    let k = vox_core::world::ChunkKey::of(pos.map(|v| v.floor() as i32));
    let solid = |d: i32| world.chunk(vox_core::world::ChunkKey([k.0[0], k.0[1].saturating_sub(d), k.0[2]])).is_some_and(|c| !c.is_empty());
    if solid(0) {
        Ground::Feet
    } else if solid(1) || solid(2) {
        Ground::Below
    } else {
        Ground::None
    }
}

/// How long a far trip's ask turns the crossing that answers it, seconds: a trip refused leaves no
/// turn waiting for a later edge crossing.
const FAR_TURN_FOR: f64 = 30.0;

/// A destination on the Travel screen: a waypoint here, by entity, or one on another of the
/// planet's tiles, by its place in [`Ways`]'s far list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WayId {
    Here(EntityId),
    Far(u16),
}

/// The waypoint entities of this world, by id.
pub fn waypoints(e: &WorldEntities) -> impl Iterator<Item = (EntityId, &Waypoint)> {
    e.map.iter().filter_map(|(id, (_, c))| match c {
        Component::Waypoint(w) => Some((*id, w)),
        _ => None,
    })
}

impl WorldClient {
    /// The found waypoint you stand at, if any: where the Travel screen can be opened.
    pub fn at_waypoint(&self, e: &WorldEntities) -> Option<EntityId> {
        let found = self.ways.found.as_ref()?;
        waypoints(e).find(|(id, w)| found.contains(id) && w.reaches(self.body.pos, self.scale())).map(|(id, _)| id)
    }

    /// Whether the spawn jump is still yours: one trip to any found waypoint, from anywhere, just
    /// after arriving (the server's rule; a second early, so a trip asked at the edge is not refused).
    pub fn spawn_jump(&self) -> bool {
        self.ready && !self.ways.jump_used && self.ways.arrived_at.is_some_and(|t| self.now() - t < vox_core::travel::SPAWN_JUMP_S - 1.0)
    }

    /// Takes the "pick where to start" moment once it can be shown: reached from Limbo, the jump still
    /// yours, and somewhere found to go. The menu then opens the Travel screen.
    pub fn take_spawn_pick(&mut self, e: &WorldEntities) -> bool {
        if !self.ways.spawn_pick || !self.spawn_jump() || self.found_waypoints(e).is_empty() {
            return false;
        }
        self.ways.spawn_pick = false;
        true
    }

    /// Where you stand (feet, blocks).
    pub fn feet(&self) -> [f32; 3] {
        self.body.pos
    }

    /// The found waypoints with their names and places, for the Travel screen: this world's, then
    /// the planet's other tiles'.
    pub fn found_waypoints(&self, e: &WorldEntities) -> Vec<(WayId, String, [f32; 3])> {
        let Some(found) = self.ways.found.as_ref() else { return Vec::new() };
        let here = waypoints(e).filter(|(id, _)| found.contains(id)).map(|(id, w)| (WayId::Here(id), w.name.clone(), w.at));
        let far = self.ways.far.iter().enumerate().map(|(i, w)| (WayId::Far(i as u16), w.name.clone(), w.at));
        here.chain(far).collect()
    }

    /// Every waypoint for the minimap, with whether it was found: this world's (found or not, as
    /// a shrine stands there either way), then the found ones on the planet's other tiles.
    pub fn map_waypoints(&self, e: &WorldEntities) -> Vec<([f32; 3], bool)> {
        let found = self.ways.found.as_ref();
        let here = waypoints(e).map(|(id, w)| (w.at, found.is_some_and(|f| f.contains(&id))));
        here.chain(self.ways.far.iter().map(|w| (w.at, true))).collect()
    }

    /// Asks to travel to `to` (the menu's Travel screen). Not while a trip is arriving.
    pub fn go_to(&mut self, to: WayId) {
        if !self.ready || self.ways.arriving.is_some() {
            return;
        }
        // the spawn jump, if it is still yours, goes with any trip (the server takes it only away
        // from a waypoint; spending it here too errs on the side of not offering what may be refused)
        self.ways.jump_used = true;
        match to {
            WayId::Here(to) => {
                self.stat_event("waypoint", format!("go to {}", to.0));
                self.send(&ToServer::GoTo { to });
            }
            WayId::Far(i) => {
                let Some(name) = self.ways.far.get(usize::from(i)).map(|w| w.name.clone()) else { return };
                self.stat_event("waypoint", format!("go to {name} on another tile"));
                self.ways.far_asked = Some(self.now());
                self.send(&ToServer::GoToFar { name });
            }
        }
    }

    /// Asks to travel to the planet `name` (`vox_core::travel::PLANET_WAYS`) from the Worlds menu.
    /// The server answers as a doorway does, with a crossing, so the arrival is a portal's: no hold.
    pub fn go_world(&mut self, name: &str) {
        if !self.ready || self.ways.arriving.is_some() || vox_core::travel::planet_way(name).is_none() {
            return;
        }
        self.stat_event("travel", format!("go to {name} from the menu"));
        self.send(&ToServer::GoWorld { name: name.to_string() });
    }

    /// Asks to travel to the waypoint called `name`: a `GoTo` if this world has one by that name,
    /// otherwise a `GoToFar` (the server knows the planet's others). For scripts, which have no menu.
    pub fn travel_to_named(&mut self, name: &str, e: &WorldEntities) {
        if !self.ready || self.ways.arriving.is_some() {
            return;
        }
        match waypoints(e).find(|(_, w)| w.name == name) {
            Some((id, _)) => self.go_to(WayId::Here(id)),
            None => {
                self.stat_event("waypoint", format!("go to {name} on another tile"));
                self.ways.far_asked = Some(self.now());
                self.send(&ToServer::GoToFar { name: name.to_string() });
            }
        }
    }

    /// A crossing that failed and goes back: what it carried, and a far trip's arrival to hold at,
    /// are of the other world.
    pub(super) fn forget_crossing(&mut self) {
        self.crossing = None;
        self.ways.drop_far_hold();
    }

    /// A crossing's arrival, turned the way the waypoint faces when it answers a far trip (the
    /// server's motion yaw is the body's heading; the camera looks the other way, as at `arrived`).
    pub(super) fn far_turn(&mut self, a: &mut super::Arrival, motion_yaw: f32) {
        let Some(asked) = self.ways.far_asked.take() else { return };
        if self.now() - asked > FAR_TURN_FOR || !motion_yaw.is_finite() {
            return;
        }
        // the world there is held still behind the veil until its ground streams in, as a trip here is
        self.ways.far_hold = Some((a.pos, self.now()));
        a.yaw = motion_yaw;
        a.cam_yaw = motion_yaw - std::f32::consts::PI;
        a.move_yaw = None;
    }

    /// `ToClient::FarWaypoints`: the waypoints found on the planet's other tiles. A list too long, or
    /// with a name too long or a place not a number, is not taken.
    pub(crate) fn far_waypoints_said(&mut self, list: Vec<FarWaypoint>) {
        let sane = |w: &FarWaypoint| w.name.chars().count() <= MAX_NAME && w.at.iter().all(|v| v.is_finite());
        if list.len() <= MAX_WAYPOINTS && list.iter().all(sane) {
            self.ways.far = list;
        }
    }

    /// `ToClient::Waypoints`: the found waypoints. Any new since the last list are named in a
    /// notice; the first list a world sends is what you found before, so it names none.
    pub(crate) fn waypoints_said(&mut self, list: Vec<EntityId>, e: &WorldEntities) {
        if list.len() > MAX_WAYPOINTS {
            return;
        }
        let now: BTreeSet<EntityId> = list.into_iter().collect();
        if let Some(old) = &self.ways.found {
            let names: Vec<String> = waypoints(e).filter(|(id, _)| now.contains(id) && !old.contains(id)).map(|(_, w)| w.name.clone()).collect();
            if !names.is_empty() {
                self.notice(format!("Found {}: open the menu at a waypoint to travel", names.join(", ")));
            }
        }
        self.ways.found = Some(now);
    }

    /// `ToClient::Arrived` (a waypoint trip, or joining at the entrance of a party's own copy of a
    /// generated dungeon): you are at `at` (feet, blocks) facing `yaw` (degrees, as level files),
    /// still. The body is held there until the ground has streamed in ([`Self::holding_arrival`]).
    pub(crate) fn arrived(&mut self, at: [f32; 3], yaw: f32, e: &WorldEntities) {
        if !at.iter().all(|v| v.is_finite()) || !yaw.is_finite() {
            return;
        }
        self.body.pos = at;
        self.vy = 0.0;
        self.move_v = [0.0; 2];
        // the commands logged were for where you stood before the trip
        self.predict.clear_cmds();
        self.goal = None;
        self.focus = None;
        // the camera looks the way the waypoint faces; the body faces away from it (-Z forward)
        self.cam_yaw = yaw.to_radians();
        self.yaw = self.cam_yaw + std::f32::consts::PI;
        self.move_yaw = None;
        let now = self.now();
        self.ways.arriving = Some((at, now));
        self.ways.released = None;
        let name = waypoints(e).find(|(_, w)| w.at == at).map_or_else(String::new, |(_, w)| w.name.clone());
        // none: the entrance of a party's own copy of a dungeon, where the world put us on joining
        if !name.is_empty() {
            self.stat_event("waypoint", format!("arrived at {name}"));
            crate::note!("[world] travelled to the waypoint {name}");
            self.notice(format!("Travelled to {name}"));
        }
    }

    /// Whether the body is held at a trip's arrival this frame: until the ground under it has
    /// streamed in, or `HOLD_MOST` has passed. While held it stays where it came out.
    pub(crate) fn holding_arrival(&mut self) -> bool {
        let now = self.now();
        self.hold_arrival_at(now)
    }

    /// [`Self::holding_arrival`] at `now`. The feet's own chunk in lets go at once; a chunk below it
    /// alone lets go when the chunks held have not changed for `SETTLE` (the feet's chunk may still
    /// be coming, and the body would fall through it to the lower one); `HOLD_MOST` ends any wait.
    pub(super) fn hold_arrival_at(&mut self, now: f64) -> bool {
        let Some((at, since)) = self.ways.arriving else { return false };
        let count = self.view.confirmed.chunk_count();
        let settled = match ground_at(&self.view.confirmed, at) {
            Ground::Feet => true,
            Ground::Below => {
                let (_, since_change) = *self.ways.settle.filter(|(n, _)| *n == count).get_or_insert((count, now));
                self.ways.settle = Some((count, since_change));
                now - since_change >= SETTLE
            }
            Ground::None => false,
        };
        if settled || now - since > HOLD_MOST {
            self.ways.arriving = None;
            self.ways.settle = None;
            self.ways.released = Some(now);
            return false;
        }
        self.body.pos = at;
        self.vy = 0.0;
        true
    }

    /// How opaque the arrival veil is now: whole while held, then fading over `VEIL_FADE`.
    fn veil(&self) -> f32 {
        if self.ways.arriving.is_some() {
            return 1.0;
        }
        match self.ways.released {
            Some(at) => (1.0 - (self.now() - at) / VEIL_FADE).clamp(0.0, 1.0) as f32,
            None => 0.0,
        }
    }
}

/// The arrival veil's node.
#[derive(bevy::prelude::Component)]
pub struct ArrivalVeil;

/// Covers the screen while a trip's arrival waits for its ground, and fades it out after: the
/// far field's replan and the first meshes there happen behind it, not in view.
pub fn arrival_veil(mut commands: Commands, w: Res<WorldClient>, mut veils: Query<(Entity, &mut BackgroundColor), With<ArrivalVeil>>) {
    let alpha = w.veil();
    match veils.single_mut() {
        Ok((e, mut bg)) => {
            if alpha <= 0.0 {
                commands.entity(e).despawn();
            } else if bg.0.alpha() != alpha {
                bg.0.set_alpha(alpha);
            }
        }
        Err(_) if alpha > 0.0 => {
            commands.spawn((
                Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                BackgroundColor(Color::srgba(0.02, 0.02, 0.05, alpha)),
                // under the HUD (its notice names the trip) and the menus; the UI is drawn over the world
                GlobalZIndex(-1),
                ArrivalVeil,
            ));
        }
        Err(_) => {}
    }
}

#[cfg(test)]
pub(super) fn ground_for_test(world: &vox_core::World, pos: [f32; 3]) -> u8 {
    match ground_at(world, pos) {
        Ground::None => 0,
        Ground::Below => 1,
        Ground::Feet => 2,
    }
}

#[cfg(test)]
impl Ways {
    pub(super) fn far_asked_for_test(&mut self, now: f64) {
        self.far_asked = Some(now);
    }
}
