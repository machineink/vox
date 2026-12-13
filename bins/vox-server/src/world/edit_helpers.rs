//! Helpers of entity edits and the network's accounts: portal bodies and calls, owners stamped on edits, reach, the edit budget (moved verbatim from world.rs, G2).

use super::*;

/// The body of a directory `Make` call for a new portal: where, which way, how big, and where it
/// leads (a world by id, or a pair's key). Other destinations never reach here: the rules refuse
/// them for a builder first.
pub(super) fn make_body(p: &Portal) -> serde_json::Value {
    let mut body = serde_json::json!({ "at": p.at, "axis": axis_name(p.axis), "size": p.size, "yaw": p.yaw });
    match &p.to {
        Dest::World { world } => body["to"] = serde_json::json!(world),
        Dest::Pair { key } => body["pair"] = serde_json::json!(key),
        _ => {}
    }
    body
}

/// The directory call a keyed portal's edit needs, after the rules have passed it: `Update`
/// when its place, axis, size or yaw changed (and `moved` is not yet done), else `Link` when its
/// destination changed, else None. `current` is the world the portal leads to now (its rules
/// row's `to`). A pair is `Link` to its other end. A world is the portal's own world: from a
/// pair it is `Link` with no pair, and otherwise no call. Any other world is `Unavailable` (make
/// a new portal for it).
pub(super) fn keyed_call(old: &Portal, new: &Portal, moved: bool, current: Option<&str>) -> Result<Option<(PortalCall, serde_json::Value)>, EntityWhy> {
    let key = old.key.unwrap_or_default();
    let changed = old.at != new.at || old.axis != new.axis || old.size != new.size || old.yaw != new.yaw;
    if changed && !moved {
        let body = serde_json::json!({ "key": key, "at": new.at, "axis": axis_name(new.axis), "size": new.size, "yaw": new.yaw });
        return Ok(Some((PortalCall::Update, body)));
    }
    if old.to == new.to {
        return Ok(None);
    }
    let was_paired = matches!(old.to, Dest::Pair { .. });
    match &new.to {
        Dest::Pair { key: other } => Ok(Some((PortalCall::Link, serde_json::json!({ "key": key, "pair": other })))),
        Dest::World { world } if current == Some(world.as_str()) => {
            if was_paired { Ok(Some((PortalCall::Link, serde_json::json!({ "key": key, "pair": null })))) } else { Ok(None) }
        }
        _ => Err(EntityWhy::Unavailable),
    }
}

/// The account a guest's edits are judged as on a local `--editors-all` world (no directory).
/// A directory's accounts are small numbers counted up from one, so `u64::MAX - conn` never
/// matches a real one; the world only uses it to judge the edit and never sends it anywhere.
pub(super) fn guest_account(conn: u64) -> u64 {
    u64::MAX - conn
}

/// A new prop is owned by the account placing it (`judged`), whatever owner the client named.
/// An edit of an existing prop keeps the owner that prop has (`kept`), so nobody hands a prop
/// over or takes one; `vox_core::edit` still checks the owner is unchanged.
pub(super) fn stamp_prop_owner(mut edit: Edit, judged: Option<u64>, kept: Option<Option<u64>>) -> Edit {
    match (&mut edit, judged, kept) {
        (Edit::Put { entity: None, component: Component::Prop(p), .. }, Some(account), _) => p.owner = Some(account),
        (Edit::Put { entity: Some(_), component: Component::Prop(p), .. }, _, Some(owner)) => p.owner = owner,
        _ => {}
    }
    edit
}

/// A trigger's owner is the editor who last changed it, whatever owner the client named. This is
/// the owner rule `vox_core::edit::check_put` enforces (scripting.md, decision 8): a pause, or a
/// Put that changes nothing, keeps the owner the trigger has; any other change makes `judged` the
/// owner. It runs before the judge, so the owner that is checked is the one stored.
pub(super) fn stamp_trigger_owner(mut edit: Edit, judged: Option<u64>, old: Option<&Component>) -> Edit {
    if let Edit::Put { component: Component::Trigger(t), .. } = &mut edit {
        // compare without the client's owner: it is replaced below
        let mut probe = t.clone();
        t.owner = match old {
            Some(Component::Trigger(o)) => {
                probe.owner = o.owner;
                let pausing = o.enabled && !probe.enabled && probe == vox_core::trigger::Trigger { enabled: false, ..o.clone() };
                if probe == *o || pausing { o.owner } else { judged }
            }
            _ => judged,
        };
    }
    edit
}

/// The name the directory's wire form gives an axis.
pub(super) fn axis_name(a: Axis) -> &'static str {
    match a {
        Axis::X => "x",
        Axis::Z => "z",
    }
}

/// What a refused directory call says to the player: not enough Authority (the directory's 402)
/// is `CantAfford`, a portal not theirs or gone (403, 404) is `NotYours`, a request whose portal
/// was refunded (409, for a repeat of a `Make`) is `Changed`: the directory will not make it again,
/// so the player must not retry it. Anything else is `Unavailable`.
pub(super) fn portal_refusal(call: PortalCall, status: u16) -> EntityWhy {
    match status {
        402 if call == PortalCall::Make => EntityWhy::CantAfford,
        409 if call == PortalCall::Make => EntityWhy::Changed,
        403 | 404 => EntityWhy::NotYours,
        _ => EntityWhy::Unavailable,
    }
}

/// The directory's request id for a portal this world asks it to make: 32 hex characters
/// from the world's name, the account, the edit id and the request's body (the canonical JSON of
/// the `Make`, whose object keys serde_json sorts). Hashed because the directory accepts at most
/// 64 characters of `[A-Za-z0-9._:-]` and a world's name can be long or hold other characters;
/// two 64-bit FNV-1a hashes with different offsets make a collision between two requests
/// practically impossible (and the directory also checks the world and account of a repeat).
/// The body is in it because the directory answers a repeat with the first portal, whatever the
/// repeat asks: the same id with another place is another purchase, so it needs its own id. The
/// connection is not in it: a retry after a reconnect resends the same body, so it is the same
/// request.
pub(super) fn idem_key(world: &str, account: u64, id: u32, body: &serde_json::Value) -> String {
    let text = format!("{world}\u{0}{account}\u{0}{id}\u{0}{body}");
    let fnv = |offset: u64| text.bytes().fold(offset, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{:016x}{:016x}", fnv(0xcbf2_9ce4_8422_2325), fnv(0x6c62_272e_07bb_0142))
}

/// Is `cell` within the 8 m edit reach of a player standing at `at`, in a world of `scale`?
pub(super) fn within_reach(at: Option<[f32; 3]>, cell: [i32; 3], scale: vox_core::Scale) -> bool {
    let Some(at) = at else { return false };
    let eye = [at[0], at[1] + vox_core::body::Player::at(scale).eyes, at[2]];
    let d2: f32 = (0..3).map(|i| (cell[i] as f32 + 0.5 - eye[i]).powi(2)).sum();
    d2 <= scale.blocks(edit::REACH_M).powi(2)
}

/// The most blocks a report carries for one player, and the most a player's debt may be. The
/// directory pays for at most this many per report too (`EDITS_REPORTED_MOST` there), so the two
/// are kept equal on purpose. The debt cap keeps a long break spree to one report's worth of debt.
pub(super) const EDITS_REPORTED_MOST: i64 = 4_800;

/// How far (in blocks) a player must go across, or up or down, between two reports to count as
/// having moved. A player standing still does not drift this far; a walk or a jump does.
pub(super) const MOVED_ACROSS: f32 = 2.0;
pub(super) const MOVED_UP: f32 = 1.0;

/// Accounts whose net the world keeps (a bound on memory). The account whose net became non-zero
/// longest ago is dropped first.
pub(super) const NET_ACCOUNTS: usize = 4_096;

/// The blocks each signed-in account added net in this world: a block into air is +1, a block
/// broken to air is -1, and a replacement or no change is nothing. So placing and breaking the same
/// cell earns nothing, and a replacement is not a new block. Only non-zero values are stored. A
/// debt (negative) is kept until later placements pay it off, and it is kept across leaving and
/// rejoining: the account's, not the connection's.
#[derive(Default)]
pub(crate) struct Net {
    pub(crate) by_account: HashMap<u64, i64>,
    /// the accounts stored, the one that became non-zero longest ago first
    pub(crate) order: VecDeque<u64>,
}

impl Net {
    pub(super) fn get(&self, account: u64) -> i64 {
        self.by_account.get(&account).copied().unwrap_or(0)
    }

    /// Counts one accepted change to a block. Clamped to `EDITS_REPORTED_MOST` either way.
    pub(super) fn count(&mut self, account: u64, old: u16, block: u16) {
        let change = match (old, block) {
            (0, b) if b != 0 => 1,
            (o, 0) if o != 0 => -1,
            _ => 0,
        };
        if change != 0 {
            self.set(account, (self.get(account) + change).clamp(-EDITS_REPORTED_MOST, EDITS_REPORTED_MOST));
        }
    }

    /// Takes what a report owes an account: its positive net, which is then zero. A debt stays.
    pub(super) fn pay(&mut self, account: u64) -> i64 {
        let net = self.get(account);
        self.set(account, net.min(0));
        net.max(0)
    }

    pub(super) fn set(&mut self, account: u64, value: i64) {
        if value == 0 {
            if self.by_account.remove(&account).is_some() {
                self.order.retain(|&a| a != account);
            }
            return;
        }
        if self.by_account.insert(account, value).is_none() {
            self.order.push_back(account);
            while self.order.len() > NET_ACCOUNTS {
                let Some(old) = self.order.pop_front() else { break };
                self.by_account.remove(&old);
            }
        }
    }
}

/// Did a player move between two reports? See `MOVED_ACROSS`.
pub(super) fn moved(before: [f32; 3], now: [f32; 3]) -> bool {
    let across = ((now[0] - before[0]).powi(2) + (now[2] - before[2]).powi(2)).sqrt();
    across > MOVED_ACROSS || (now[1] - before[1]).abs() > MOVED_UP
}

/// The cell a position (feet, in blocks) stands in.
pub(super) fn cell_of(at: [f32; 3]) -> [i32; 3] {
    [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32]
}

/// Objective and Settings are the world's own: at most one of each, and a change to one is taken
/// up by the running world (`refresh_from_entities`).
pub(super) fn is_objective_or_settings(c: &Component) -> bool {
    matches!(c, Component::Objective(_) | Component::Settings(_))
}

/// The props standing in the plot that `cell` is in (0 when `cell` is in no plot). Counted from
/// the props' columns (`PropLibrary::count_in`), so a Put costs its plot, not every entity.
pub(super) fn props_in_plot(plots: &[PlotArea], props: &props::PropLibrary, ents: &Entities, cell: [i32; 3]) -> usize {
    let Some(plot) = plots.iter().find(|p| p.holds(cell[0], cell[2])) else { return 0 };
    props.count_in(plot.x0..plot.x1, plot.z0..plot.z1, |id| match ents.map.get(&id) {
        Some((_, Component::Prop(q))) => Some(q),
        _ => None,
    })
}

/// The keyed portals (the directory's player portals) already in the plot a new component
/// stands in: the cap a builder's new portal is checked against.
pub(super) fn plot_portals_at(plots: &[PlotArea], c: &Component, ents: &entities::Entities) -> usize {
    let Some(at) = entities::position(c) else { return 0 };
    let cell = cell_of(at);
    let Some(plot) = plots.iter().find(|p| p.holds(cell[0], cell[2])) else { return 0 };
    ents.map
        .values()
        .filter(|(_, c)| matches!(c, Component::Portal(Portal { key: Some(_), .. })))
        .filter(|(_, c)| entities::position(c).is_some_and(|p| plot.holds(cell_of(p)[0], cell_of(p)[2])))
        .count()
}
