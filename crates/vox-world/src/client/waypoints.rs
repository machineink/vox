//! Waypoints on the client (docs/design/waypoints.md): which ones this player found here, as the
//! server says (`ToClient::Waypoints`), asking for a trip (`ToServer::GoTo`, from the menu's Travel
//! screen), and the arrival (`ToClient::Arrived`): the body is held where it came out, behind a veil,
//! until the ground there has streamed in, so a trip never drops you through ground not yet sent.

use std::collections::BTreeSet;

use bevy::prelude::*;
use vox_core::entity::{Component, EntityId, Waypoint};
use vox_core::wire::{MAX_WAYPOINTS, ToServer};

use super::{WorldClient, has_ground};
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
    arriving: Option<([f32; 3], f64)>,
    /// when the last arrival let go of the body, for the veil's fade
    released: Option<f64>,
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

    /// Where you stand (feet, blocks).
    pub fn feet(&self) -> [f32; 3] {
        self.body.pos
    }

    /// The found waypoints with their names and places, for the Travel screen.
    pub fn found_waypoints(&self, e: &WorldEntities) -> Vec<(EntityId, String, [f32; 3])> {
        let Some(found) = self.ways.found.as_ref() else { return Vec::new() };
        waypoints(e).filter(|(id, _)| found.contains(id)).map(|(id, w)| (id, w.name.clone(), w.at)).collect()
    }

    /// Asks to travel to waypoint `to` (the menu's Travel screen). Not while a trip is arriving.
    pub fn go_to(&mut self, to: EntityId) {
        if self.ready && self.ways.arriving.is_none() {
            self.stat_event("waypoint", format!("go to {}", to.0));
            self.send(&ToServer::GoTo { to });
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

    /// `ToClient::Arrived`: you are at `at` (feet, blocks) facing `yaw` (degrees, as level files),
    /// still. The body is held there until the ground has streamed in ([`Self::holding_arrival`]).
    pub(crate) fn arrived(&mut self, at: [f32; 3], yaw: f32, e: &WorldEntities) {
        if !at.iter().all(|v| v.is_finite()) || !yaw.is_finite() {
            return;
        }
        self.body.pos = at;
        self.vy = 0.0;
        self.move_v = [0.0; 2];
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
        self.stat_event("waypoint", format!("arrived at {name}"));
        crate::note!("[world] travelled to the waypoint {name}");
        if !name.is_empty() {
            self.notice(format!("Travelled to {name}"));
        }
    }

    /// Whether the body is held at a trip's arrival this frame: until the ground under it has
    /// streamed in, or `HOLD_MOST` has passed. While held it stays where it came out.
    pub(crate) fn holding_arrival(&mut self) -> bool {
        let Some((at, since)) = self.ways.arriving else { return false };
        let now = self.now();
        if has_ground(&self.view.confirmed, at) || now - since > HOLD_MOST {
            self.ways.arriving = None;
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
