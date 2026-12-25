//! Quests as data (docs/design/campaigns-and-quests.md section 3): a closed grammar for what a
//! quest asks of a player, checked when the file is read, and the pure rules that move one
//! player's progress. A pack's or level's quest file is untrusted, so [`QuestSet::from_json`]
//! refuses an unknown key, an over-long text, a count past its cap and a quest that cannot be
//! finished (an item handed in that was never granted, a last step that is not back at the
//! giver). Every error names its path, such as `quests[0].steps[2].goal`.
//!
//! The file (M1's grammar; reputation, waypoints and unlocks are not in it yet, nor are
//! use-a-block or entity goals, finish-a-campaign-stage goals, script-flag goals, branches and
//! failure, or scope; docs/design/campaigns-and-quests.md section 3.1):
//!
//! ```json
//! { "version": 1, "quests": [ { "quest": "crypt_heart", "title": "The Crypt's Heart",
//!   "giver": "warden", "about": "The Warden wants what the Crypt's lord guards.",
//!   "items": { "crypt_heart": "Heart of the Crypt" },
//!   "steps": [
//!     { "id": "boss", "text": "Defeat the Crypt Lord.",
//!       "goal": { "kill": { "def": "crypt_lord", "n": 1 } },
//!       "grants": { "crypt_heart": 1 }, "marker": { "objective": {} } },
//!     { "id": "return", "text": "Bring the heart to the Warden.",
//!       "goal": { "deliver": { "item": "crypt_heart", "n": 1, "to": "warden" } },
//!       "marker": { "agent": "warden" } } ],
//!   "rewards": { "coins": 150, "items": [{ "item": "ring", "n": 1 }], "flags": ["crypt_cleared"] } } ] }
//! ```
//!
//! A step's goal is one of `reach` (a world, by name prefix, and optionally a place `[x, y, z,
//! radius]`), `talk`, `kill`, `collect`, `deliver` or `objective`. `items` names the quest's own
//! items; `grants` are added to what the player holds when a step is done, and a `deliver` takes
//! them back. Reward item ids are not checked against the item table here: the world server's
//! quest loader must do that, and `tests/quest_data.rs` checks the shipped file.
//!
//! The world reports what happened as a [`QuestEvent`]; [`QuestDef::apply`] moves a
//! [`QuestState`] and says what changed. Nothing here grants a reward or reads a clock: that is
//! the realm's job, once [`QuestState::done`] is set. Everything decoded from storage or the
//! network is untrusted and checked against its definition.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};

/// Most bytes in a quest file's text, refused before it is parsed.
pub const MAX_QUEST_BYTES: usize = 128 * 1024;
/// Most quests in one file.
pub const MAX_QUESTS: usize = 64;
/// Most steps in one quest.
pub const MAX_STEPS: usize = 12;
/// Longest step text or about line, in characters.
pub const MAX_TEXT: usize = 120;
/// Longest title or quest item name, in characters.
pub const MAX_TITLE: usize = 48;
/// Largest count in a goal, a grant or a reward.
pub const MAX_COUNT: u32 = 999;
/// Most coins one quest pays.
pub const MAX_COINS: u32 = 100_000;
/// Most items one quest declares of its own.
pub const MAX_QUEST_ITEMS: usize = 8;
/// Most quests one player has under way at once.
pub const MAX_ACTIVE: usize = 16;
/// Most reward items of one quest.
pub const MAX_REWARD_ITEMS: usize = 4;
/// Most flags one quest sets.
pub const MAX_REWARD_FLAGS: usize = 4;
/// Longest world name in a `reach`, in bytes.
pub const MAX_WORLD: usize = 64;
/// Largest radius of a `reach` place, in blocks.
pub const MAX_RADIUS: f32 = 1000.0;
/// Largest coordinate of a place or marker, in blocks.
pub const MAX_COORD: f64 = 1_000_000.0;
/// Longest encoded [`QuestState`], in bytes.
pub const MAX_STATE_BYTES: usize = 1024;

/// What a step asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    /// be in a world whose name starts with `world` (and, if given, within `at`'s radius)
    Reach { world: String, at: Option<[f32; 4]> },
    /// talk to an agent of this def
    Talk { to: String },
    /// kill `n` of a def
    Kill { def: String, n: u32 },
    /// gain `n` of a quest item
    Collect { item: String, n: u32 },
    /// hand `n` of a held quest item to an agent of this def
    Deliver { item: String, n: u32, to: String },
    /// reach the world's objective (the one named, if a name is given)
    Objective { name: Option<String> },
}

/// Where the HUD points for a step.
#[derive(Clone, Debug, PartialEq)]
pub enum Marker {
    /// a portal's url or an entity's name
    Portal(String),
    /// an agent's def
    Agent(String),
    /// a place, in blocks
    At([f32; 3]),
    /// the world's Objective entity, which the server resolves
    Objective,
}

/// One step of a quest.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub id: String,
    pub text: String,
    pub goal: Goal,
    /// quest items added to what the player holds when the step is done
    pub grants: BTreeMap<String, u32>,
    pub marker: Option<Marker>,
}

/// What finishing a quest pays; the realm grants it, once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rewards {
    pub coins: u32,
    /// item id and count; the world server's quest loader must check the ids against the item table
    pub items: Vec<(String, u32)>,
    pub flags: Vec<String>,
}

/// One quest.
#[derive(Clone, Debug, PartialEq)]
pub struct QuestDef {
    pub id: String,
    pub title: String,
    /// the def of the agent who gives it and takes the last step
    pub giver: String,
    pub about: String,
    /// the quest's own items: id and shown name
    pub items: BTreeMap<String, String>,
    pub steps: Vec<Step>,
    pub rewards: Rewards,
}

/// A checked quest file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuestSet {
    pub quests: Vec<QuestDef>,
}

impl QuestSet {
    /// Reads and checks a quest file; the first problem is the error.
    pub fn from_json(text: &str) -> Result<QuestSet, String> {
        if text.len() > MAX_QUEST_BYTES {
            return Err(format!("over {MAX_QUEST_BYTES} bytes"));
        }
        let root: Json = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let obj = root.as_object().ok_or("expected an object")?;
        only(obj, &["version", "quests"], "")?;
        if obj.get("version").and_then(Json::as_u64) != Some(1) {
            return Err("version must be 1".into());
        }
        let list = obj.get("quests").and_then(Json::as_array).ok_or("quests: expected a list")?;
        if list.is_empty() || list.len() > MAX_QUESTS {
            return Err(format!("quests: 1 to {MAX_QUESTS} quests"));
        }
        let mut quests: Vec<QuestDef> = Vec::with_capacity(list.len());
        for (i, v) in list.iter().enumerate() {
            let q = quest(v, &format!("quests[{i}]"))?;
            if quests.iter().any(|o| o.id == q.id) {
                return Err(format!("quests[{i}].quest: {:?} is listed twice", q.id));
            }
            quests.push(q);
        }
        Ok(QuestSet { quests })
    }

    pub fn get(&self, id: &str) -> Option<&QuestDef> {
        self.quests.iter().find(|q| q.id == id)
    }
}

fn quest(v: &Json, path: &str) -> Result<QuestDef, String> {
    let obj = v.as_object().ok_or_else(|| format!("{path}: expected an object"))?;
    only(obj, &["quest", "title", "giver", "about", "items", "steps", "rewards"], path)?;
    let id = name(obj.get("quest"), &format!("{path}.quest"))?;
    let title = text(obj.get("title"), MAX_TITLE, &format!("{path}.title"))?;
    let giver = name(obj.get("giver"), &format!("{path}.giver"))?;
    let about = match obj.get("about") {
        None => String::new(),
        some => text(some, MAX_TEXT, &format!("{path}.about"))?,
    };
    let items = quest_items(obj.get("items"), &format!("{path}.items"))?;
    let list = obj.get("steps").and_then(Json::as_array).ok_or_else(|| format!("{path}.steps: expected a list"))?;
    if list.is_empty() || list.len() > MAX_STEPS {
        return Err(format!("{path}.steps: 1 to {MAX_STEPS} steps"));
    }
    let mut steps: Vec<Step> = Vec::with_capacity(list.len());
    for (i, s) in list.iter().enumerate() {
        let step = step(s, &items, &format!("{path}.steps[{i}]"))?;
        if steps.iter().any(|o| o.id == step.id) {
            return Err(format!("{path}.steps[{i}].id: {:?} is used twice", step.id));
        }
        steps.push(step);
    }
    // A deliver must find its items in hand: walk the steps in order, counting what was granted
    // or collected, so a quest that could never be finished is refused here and not met in play.
    let mut held: BTreeMap<&str, u64> = BTreeMap::new();
    for (i, s) in steps.iter().enumerate() {
        if let Goal::Deliver { item, n, .. } = &s.goal {
            let have = held.entry(item.as_str()).or_insert(0);
            if *have < u64::from(*n) {
                return Err(format!("{path}.steps[{i}].goal: {item:?} is not granted or collected in enough earlier steps"));
            }
            *have -= u64::from(*n);
        }
        if let Goal::Collect { item, n } = &s.goal {
            *held.entry(item.as_str()).or_insert(0) += u64::from(*n);
        }
        for (item, n) in &s.grants {
            *held.entry(item.as_str()).or_insert(0) += u64::from(*n);
        }
    }
    let last = steps.len() - 1;
    match &steps[last].goal {
        Goal::Talk { to } | Goal::Deliver { to, .. } if *to == giver => {}
        _ => return Err(format!("{path}.steps[{last}].goal: the last step is talk or deliver to the giver, {giver:?}")),
    }
    let rewards = rewards(obj.get("rewards"), &format!("{path}.rewards"))?;
    Ok(QuestDef { id, title, giver, about, items, steps, rewards })
}

fn quest_items(v: Option<&Json>, path: &str) -> Result<BTreeMap<String, String>, String> {
    let Some(v) = v else { return Ok(BTreeMap::new()) };
    let map = v.as_object().ok_or_else(|| format!("{path}: expected an object"))?;
    if map.len() > MAX_QUEST_ITEMS {
        return Err(format!("{path}: at most {MAX_QUEST_ITEMS} items"));
    }
    map.iter()
        .map(|(k, v)| {
            name(Some(&Json::String(k.clone())), &format!("{path}.{k}"))?;
            Ok((k.clone(), text(Some(v), MAX_TITLE, &format!("{path}.{k}"))?))
        })
        .collect()
}

fn step(v: &Json, items: &BTreeMap<String, String>, path: &str) -> Result<Step, String> {
    let obj = v.as_object().ok_or_else(|| format!("{path}: expected an object"))?;
    only(obj, &["id", "text", "goal", "grants", "marker"], path)?;
    let grants = match obj.get("grants") {
        None => BTreeMap::new(),
        Some(g) => {
            let p = format!("{path}.grants");
            let map = g.as_object().ok_or_else(|| format!("{p}: expected an object"))?;
            if map.len() > MAX_QUEST_ITEMS {
                return Err(format!("{p}: at most {MAX_QUEST_ITEMS} items"));
            }
            let mut out = BTreeMap::new();
            for (k, n) in map {
                declared(items, k, &format!("{p}.{k}"))?;
                out.insert(k.clone(), count(n, &format!("{p}.{k}"))?);
            }
            out
        }
    };
    Ok(Step {
        id: name(obj.get("id"), &format!("{path}.id"))?,
        text: text(obj.get("text"), MAX_TEXT, &format!("{path}.text"))?,
        goal: goal(obj.get("goal"), items, &format!("{path}.goal"))?,
        grants,
        marker: obj.get("marker").map(|m| marker(m, &format!("{path}.marker"))).transpose()?,
    })
}

fn goal(v: Option<&Json>, items: &BTreeMap<String, String>, path: &str) -> Result<Goal, String> {
    let obj = v.and_then(Json::as_object).filter(|o| o.len() == 1).ok_or_else(|| format!("{path}: one of reach, talk, kill, collect, deliver or objective"))?;
    let (kind, body) = obj.iter().next().ok_or_else(|| format!("{path}: empty"))?;
    let p = format!("{path}.{kind}");
    let body = body.as_object().ok_or_else(|| format!("{p}: expected an object"))?;
    match kind.as_str() {
        "reach" => {
            only(body, &["world", "at"], &p)?;
            let at = match body.get("at") {
                None => None,
                Some(a) => {
                    let list = a.as_array().filter(|l| l.len() == 4).ok_or_else(|| format!("{p}.at: expected [x, y, z, radius]"))?;
                    let n = |i: usize| coord(&list[i]).ok_or_else(|| format!("{p}.at: coordinates are numbers within {MAX_COORD}"));
                    let r = n(3)? as f32;
                    if r <= 0.0 || r > MAX_RADIUS {
                        return Err(format!("{p}.at: the radius is above 0 and at most {MAX_RADIUS}"));
                    }
                    Some([n(0)? as f32, n(1)? as f32, n(2)? as f32, r])
                }
            };
            Ok(Goal::Reach { world: world(body.get("world"), &format!("{p}.world"))?, at })
        }
        "talk" => {
            only(body, &["to"], &p)?;
            Ok(Goal::Talk { to: name(body.get("to"), &format!("{p}.to"))? })
        }
        "kill" => {
            only(body, &["def", "n"], &p)?;
            Ok(Goal::Kill { def: name(body.get("def"), &format!("{p}.def"))?, n: count_of(body, &p)? })
        }
        "collect" => {
            only(body, &["item", "n"], &p)?;
            let item = name(body.get("item"), &format!("{p}.item"))?;
            declared(items, &item, &format!("{p}.item"))?;
            Ok(Goal::Collect { item, n: count_of(body, &p)? })
        }
        "deliver" => {
            only(body, &["item", "n", "to"], &p)?;
            let item = name(body.get("item"), &format!("{p}.item"))?;
            declared(items, &item, &format!("{p}.item"))?;
            Ok(Goal::Deliver { item, n: count_of(body, &p)?, to: name(body.get("to"), &format!("{p}.to"))? })
        }
        "objective" => {
            only(body, &["name"], &p)?;
            Ok(Goal::Objective { name: body.get("name").map(|n| name(Some(n), &format!("{p}.name"))).transpose()? })
        }
        _ => Err(format!("{path}: unknown goal {kind:?}")),
    }
}

fn marker(v: &Json, path: &str) -> Result<Marker, String> {
    let obj = v.as_object().filter(|o| o.len() == 1).ok_or_else(|| format!("{path}: one of portal, agent, at or objective"))?;
    let (kind, body) = obj.iter().next().ok_or_else(|| format!("{path}: empty"))?;
    let p = format!("{path}.{kind}");
    match kind.as_str() {
        "portal" => Ok(Marker::Portal(text(Some(body), MAX_TEXT, &p)?)),
        "agent" => Ok(Marker::Agent(name(Some(body), &p)?)),
        "at" => {
            let list = body.as_array().filter(|l| l.len() == 3).ok_or_else(|| format!("{p}: expected [x, y, z]"))?;
            let n = |i: usize| coord(&list[i]).map(|c| c as f32).ok_or_else(|| format!("{p}: coordinates are numbers within {MAX_COORD}"));
            Ok(Marker::At([n(0)?, n(1)?, n(2)?]))
        }
        // The server resolves it to the world's Objective entity, so nothing may be given.
        "objective" if body.as_object().is_some_and(Map::is_empty) => Ok(Marker::Objective),
        "objective" => Err(format!("{p}: expected an empty object")),
        _ => Err(format!("{path}: unknown marker {kind:?}")),
    }
}

fn rewards(v: Option<&Json>, path: &str) -> Result<Rewards, String> {
    let Some(v) = v else { return Ok(Rewards::default()) };
    let obj = v.as_object().ok_or_else(|| format!("{path}: expected an object"))?;
    only(obj, &["coins", "items", "flags"], path)?;
    let coins = match obj.get("coins") {
        None => 0,
        Some(c) => c.as_u64().filter(|c| *c <= u64::from(MAX_COINS)).ok_or_else(|| format!("{path}.coins: 0 to {MAX_COINS}"))? as u32,
    };
    let items = match obj.get("items") {
        None => Vec::new(),
        Some(list) => {
            let list = list.as_array().ok_or_else(|| format!("{path}.items: expected a list"))?;
            if list.len() > MAX_REWARD_ITEMS {
                return Err(format!("{path}.items: at most {MAX_REWARD_ITEMS}"));
            }
            let mut out = Vec::new();
            for (i, e) in list.iter().enumerate() {
                let p = format!("{path}.items[{i}]");
                let e = e.as_object().ok_or_else(|| format!("{p}: expected an object"))?;
                only(e, &["item", "n"], &p)?;
                out.push((name(e.get("item"), &format!("{p}.item"))?, count_of(e, &p)?));
            }
            out
        }
    };
    let flags = match obj.get("flags") {
        None => Vec::new(),
        Some(list) => {
            let list = list.as_array().ok_or_else(|| format!("{path}.flags: expected a list"))?;
            if list.len() > MAX_REWARD_FLAGS {
                return Err(format!("{path}.flags: at most {MAX_REWARD_FLAGS}"));
            }
            list.iter().enumerate().map(|(i, f)| name(Some(f), &format!("{path}.flags[{i}]"))).collect::<Result<_, _>>()?
        }
    };
    Ok(Rewards { coins, items, flags })
}

fn declared(items: &BTreeMap<String, String>, id: &str, path: &str) -> Result<(), String> {
    if items.contains_key(id) { Ok(()) } else { Err(format!("{path}: {id:?} is not in this quest's items")) }
}

fn count(v: &Json, path: &str) -> Result<u32, String> {
    match v.as_u64() {
        Some(n) if (1..=u64::from(MAX_COUNT)).contains(&n) => Ok(n as u32),
        _ => Err(format!("{path}: a count is 1 to {MAX_COUNT}")),
    }
}

fn count_of(obj: &Map<String, Json>, path: &str) -> Result<u32, String> {
    count(obj.get("n").unwrap_or(&Json::Null), &format!("{path}.n"))
}

fn coord(v: &Json) -> Option<f64> {
    v.as_f64().filter(|c| c.is_finite() && c.abs() <= MAX_COORD)
}

/// A name: 1 to 32 of a-z, 0-9 and _ (the dialogue's rule).
fn name(v: Option<&Json>, path: &str) -> Result<String, String> {
    match v.and_then(Json::as_str) {
        Some(s) if crate::dialogue::is_name(s) => Ok(s.to_string()),
        _ => Err(format!("{path}: a name is 1 to {} of a-z, 0-9 and _", crate::dialogue::MAX_NAME)),
    }
}

/// A world name, which may hold `-` (`atlas-home`): 1 to [`MAX_WORLD`] of a-z, 0-9, _ and -.
fn world(v: Option<&Json>, path: &str) -> Result<String, String> {
    match v.and_then(Json::as_str) {
        Some(s) if (1..=MAX_WORLD).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-') => Ok(s.to_string()),
        _ => Err(format!("{path}: a world is 1 to {MAX_WORLD} of a-z, 0-9, _ and -")),
    }
}

fn text(v: Option<&Json>, max: usize, path: &str) -> Result<String, String> {
    match v.and_then(Json::as_str) {
        Some(s) if (1..=max).contains(&s.chars().count()) && !s.chars().any(char::is_control) => Ok(s.to_string()),
        _ => Err(format!("{path}: 1 to {max} characters, no control characters")),
    }
}

fn only(obj: &Map<String, Json>, allowed: &[&str], path: &str) -> Result<(), String> {
    match obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("{path}: unknown key {k:?}")),
        None => Ok(()),
    }
}

/// One player's progress in one quest.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestState {
    /// the step under way; the last step's index once the quest is done
    pub step: u8,
    /// kills or items gained toward this step's goal
    pub count: u32,
    /// quest items held, by id
    pub held: BTreeMap<String, u32>,
    /// every step is done
    pub done: bool,
    /// the rewards have been granted
    pub paid: bool,
}

impl QuestState {
    /// The state as JSON, at most [`MAX_STATE_BYTES`] for any state `decode` accepts.
    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Reads a stored state; none for anything that does not fit `def`: untrusted input.
    pub fn decode(text: &str, def: &QuestDef) -> Option<QuestState> {
        if text.len() > MAX_STATE_BYTES {
            return None;
        }
        let st: QuestState = serde_json::from_str(text).ok()?;
        if usize::from(st.step) >= def.steps.len() || st.count > MAX_COUNT || st.held.len() > MAX_QUEST_ITEMS {
            return None;
        }
        if st.held.keys().any(|k| !def.items.contains_key(k)) || (st.paid && !st.done) || (st.done && usize::from(st.step) + 1 != def.steps.len()) {
            return None;
        }
        // A count only means something on a counting step, and short of its goal: `apply` clears
        // it when a step is done, so a stored count at or past `n` would finish the step early.
        let count_ok = match &def.steps[usize::from(st.step)].goal {
            Goal::Kill { n, .. } | Goal::Collect { n, .. } => st.count < *n,
            _ => st.count == 0,
        };
        if !count_ok {
            return None;
        }
        Some(st)
    }
}

/// What the world saw a player do.
#[derive(Clone, Debug, PartialEq)]
pub enum QuestEvent {
    /// the player is in `world` at `at`, in blocks
    Reached { world: String, at: [f32; 3] },
    /// the player killed an agent of this def
    Killed { def: String },
    /// the player gained `n` of a quest item
    Gained { item: String, n: u32 },
    /// the player reached the world's objective
    Objective { name: String },
    /// the player finished talking to an agent of this def, handing in what the step asks
    Advance { def: String },
}

/// What one event did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// the state is not what it was
    pub changed: bool,
    /// a step was completed
    pub step_done: bool,
    /// the last step was completed
    pub finished: bool,
}

impl QuestDef {
    /// Moves `state` by `event`; an event the current step does not want changes nothing.
    pub fn apply(&self, state: &mut QuestState, event: &QuestEvent) -> Applied {
        let none = Applied::default();
        let Some(step) = self.steps.get(usize::from(state.step)) else { return none };
        if state.done {
            return none;
        }
        let mut changed = false;
        let complete = match (&step.goal, event) {
            (Goal::Reach { world, at }, QuestEvent::Reached { world: w, at: p }) => {
                // A prefix, so `atlas-home` is every tile of the planet and `generated` every copy.
                w.starts_with(world.as_str()) && at.is_none_or(|a| within(a, *p))
            }
            (Goal::Kill { def, n }, QuestEvent::Killed { def: d }) if def == d => {
                state.count = state.count.saturating_add(1);
                changed = true;
                state.count >= *n
            }
            (Goal::Collect { item, n }, QuestEvent::Gained { item: i, n: got }) if item == i && *got > 0 => {
                state.count = state.count.saturating_add(*got);
                let held = state.held.entry(item.clone()).or_insert(0);
                *held = held.saturating_add(*got);
                changed = true;
                state.count >= *n
            }
            (Goal::Objective { name }, QuestEvent::Objective { name: o }) => name.as_ref().is_none_or(|n| n == o),
            (Goal::Talk { to }, QuestEvent::Advance { def }) => to == def,
            (Goal::Deliver { item, n, to }, QuestEvent::Advance { def }) if to == def && state.held.get(item).is_some_and(|h| h >= n) => {
                if let Some(held) = state.held.get_mut(item) {
                    *held -= n;
                    if *held == 0 {
                        state.held.remove(item);
                    }
                }
                true
            }
            _ => false,
        };
        if !complete {
            return Applied { changed, ..none };
        }
        for (item, n) in &step.grants {
            let held = state.held.entry(item.clone()).or_insert(0);
            *held = held.saturating_add(*n);
        }
        state.count = 0;
        let finished = usize::from(state.step) + 1 >= self.steps.len();
        if finished {
            state.done = true;
        } else {
            state.step += 1;
        }
        Applied { changed: true, step_done: true, finished }
    }
}

/// Is `p` within the radius of the place `[x, y, z, r]`?
fn within(a: [f32; 4], p: [f32; 3]) -> bool {
    let (dx, dy, dz) = (p[0] - a[0], p[1] - a[1], p[2] - a[2]);
    // Compared as a squared distance, so a non-finite position is never within.
    dx * dx + dy * dy + dz * dz <= a[3] * a[3]
}

/// What happened to a [`QuestBook::start`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Started,
    /// the set has no such quest
    Unknown,
    /// the player has started it before, finished or not
    Already,
    /// [`MAX_ACTIVE`] quests are under way
    Full,
}

/// Every quest one player has started, and the flags finished quests set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestBook {
    pub quests: BTreeMap<String, QuestState>,
    pub flags: BTreeSet<String>,
}

impl QuestBook {
    /// Starts a quest at its first step; a quest starts once, however it ended.
    pub fn start(&mut self, set: &QuestSet, id: &str) -> Start {
        if set.get(id).is_none() {
            Start::Unknown
        } else if self.quests.contains_key(id) {
            Start::Already
        } else if self.active().count() >= MAX_ACTIVE {
            Start::Full
        } else {
            self.quests.insert(id.to_string(), QuestState::default());
            Start::Started
        }
    }

    /// The quests under way, by id.
    pub fn active(&self) -> impl Iterator<Item = (&String, &QuestState)> {
        self.quests.iter().filter(|(_, s)| !s.done)
    }

    /// Marks a finished quest's rewards as granted and keeps its flags; the rewards to grant, once.
    pub fn claim(&mut self, set: &QuestSet, id: &str) -> Option<Rewards> {
        let def = set.get(id)?;
        let state = self.quests.get_mut(id)?;
        if !state.done || state.paid {
            return None;
        }
        state.paid = true;
        self.flags.extend(def.rewards.flags.iter().cloned());
        Some(def.rewards.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"version":1,"quests":[{"quest":"crypt_heart","title":"The Crypt's Heart","giver":"warden","about":"The Warden wants what the Crypt's lord guards.","items":{"crypt_heart":"Heart of the Crypt"},"steps":[{"id":"enter","text":"Go through the Crypt's doorway east of the yard.","goal":{"reach":{"world":"generated"}},"marker":{"portal":"dungeon:generated"}},{"id":"boss","text":"Defeat the Crypt Lord.","goal":{"kill":{"def":"crypt_lord","n":1}},"grants":{"crypt_heart":1},"marker":{"objective":{}}},{"id":"exit","text":"Leave through the door where you came in.","goal":{"reach":{"world":"atlas-home"}},"marker":{"portal":"exit"}},{"id":"return","text":"Bring the heart to the Warden.","goal":{"deliver":{"item":"crypt_heart","n":1,"to":"warden"}},"marker":{"agent":"warden"}}],"rewards":{"coins":150,"items":[{"item":"ring","n":1}],"flags":["crypt_cleared"]}}]}"#;

    fn sample() -> QuestSet {
        QuestSet::from_json(SAMPLE).expect("the sample parses")
    }

    /// Edits the sample and returns the error it now gets.
    fn refused(edit: impl FnOnce(&mut Json)) -> String {
        let mut v: Json = serde_json::from_str(SAMPLE).unwrap();
        edit(&mut v);
        QuestSet::from_json(&v.to_string()).expect_err("should be refused")
    }

    fn reached(world: &str) -> QuestEvent {
        QuestEvent::Reached { world: world.into(), at: [1.0, 2.0, 3.0] }
    }

    #[test]
    fn quest_sample_parses() {
        let set = sample();
        let q = set.get("crypt_heart").unwrap();
        assert_eq!(q.title, "The Crypt's Heart");
        assert_eq!(q.steps.len(), 4);
        assert_eq!(q.steps[0].goal, Goal::Reach { world: "generated".into(), at: None });
        assert_eq!(q.steps[1].marker, Some(Marker::Objective));
        assert_eq!(q.steps[1].grants["crypt_heart"], 1);
        assert_eq!(q.rewards.coins, 150);
        assert_eq!(q.rewards.items, vec![("ring".to_string(), 1)]);
        assert_eq!(q.rewards.flags, vec!["crypt_cleared".to_string()]);
    }

    #[test]
    fn quest_other_goals_and_markers_parse() {
        let doc = r#"{"version":1,"quests":[{"quest":"q","title":"T","giver":"g","items":{"x":"X"},"steps":[
            {"id":"a","text":"a","goal":{"reach":{"world":"w","at":[1,2,3,10]}},"marker":{"at":[1,2,3]}},
            {"id":"b","text":"b","goal":{"objective":{"name":"gate"}}},
            {"id":"c","text":"c","goal":{"collect":{"item":"x","n":3}}},
            {"id":"d","text":"d","goal":{"talk":{"to":"g"}}}]}]}"#;
        let q = &QuestSet::from_json(doc).unwrap().quests[0];
        assert_eq!(q.steps[0].goal, Goal::Reach { world: "w".into(), at: Some([1.0, 2.0, 3.0, 10.0]) });
        assert_eq!(q.steps[0].marker, Some(Marker::At([1.0, 2.0, 3.0])));
        assert_eq!(q.steps[1].goal, Goal::Objective { name: Some("gate".into()) });
        assert_eq!(q.steps[2].goal, Goal::Collect { item: "x".into(), n: 3 });
    }

    #[test]
    fn quest_refuses_file_caps() {
        assert!(QuestSet::from_json(&" ".repeat(MAX_QUEST_BYTES + 1)).unwrap_err().contains("bytes"));
        assert!(refused(|v| v["version"] = 2.into()).contains("version"));
        assert!(refused(|v| v["extra"] = 1.into()).contains("unknown key"));
        assert!(refused(|v| v["quests"] = Json::Array(vec![])).contains("1 to 64"));
        let many = refused(|v| {
            let q = v["quests"][0].clone();
            v["quests"] = Json::Array(vec![q; MAX_QUESTS + 1]);
        });
        assert!(many.contains("1 to 64"), "{many}");
        let twice = refused(|v| {
            let q = v["quests"][0].clone();
            v["quests"] = Json::Array(vec![q.clone(), q]);
        });
        assert!(twice.contains("quests[1].quest") && twice.contains("twice"), "{twice}");
    }

    #[test]
    fn quest_refuses_unknown_keys_everywhere() {
        assert!(refused(|v| v["quests"][0]["x"] = 1.into()).contains("quests[0]: unknown key"));
        assert!(refused(|v| v["quests"][0]["steps"][1]["x"] = 1.into()).contains("quests[0].steps[1]: unknown key"));
        assert!(refused(|v| v["quests"][0]["steps"][1]["goal"]["kill"]["x"] = 1.into()).contains("goal.kill: unknown key"));
        assert!(refused(|v| v["quests"][0]["rewards"]["x"] = 1.into()).contains("rewards: unknown key"));
        assert!(refused(|v| v["quests"][0]["rewards"]["items"][0]["x"] = 1.into()).contains("rewards.items[0]: unknown key"));
        assert!(refused(|v| v["quests"][0]["steps"][1]["goal"] = serde_json::json!({"fly": {}})).contains("unknown goal"));
        assert!(refused(|v| v["quests"][0]["steps"][0]["marker"] = serde_json::json!({"warp": 1})).contains("unknown marker"));
    }

    #[test]
    fn quest_refuses_step_and_text_caps() {
        let steps = refused(|v| {
            let s = v["quests"][0]["steps"][2].clone();
            let list: Vec<Json> = (0..=MAX_STEPS).map(|i| {
                let mut s = s.clone();
                s["id"] = format!("s{i}").into();
                s
            }).collect();
            v["quests"][0]["steps"] = Json::Array(list);
        });
        assert!(steps.contains("steps: 1 to 12"), "{steps}");
        assert!(refused(|v| v["quests"][0]["steps"] = Json::Array(vec![])).contains("steps: 1 to 12"));
        let text = refused(|v| v["quests"][0]["steps"][2]["text"] = "x".repeat(MAX_TEXT + 1).into());
        assert!(text.contains("quests[0].steps[2].text"), "{text}");
        assert!(refused(|v| v["quests"][0]["about"] = "x".repeat(MAX_TEXT + 1).into()).contains("about"));
        assert!(refused(|v| v["quests"][0]["title"] = "x".repeat(MAX_TITLE + 1).into()).contains("quests[0].title"));
        assert!(refused(|v| v["quests"][0]["title"] = "a\nb".into()).contains("control"));
        assert!(refused(|v| v["quests"][0]["items"]["crypt_heart"] = "x".repeat(MAX_TITLE + 1).into()).contains("items.crypt_heart"));
        assert!(refused(|v| v["quests"][0]["quest"] = "Bad Name".into()).contains("quests[0].quest"));
        let dup = refused(|v| v["quests"][0]["steps"][2]["id"] = "boss".into());
        assert!(dup.contains("quests[0].steps[2].id") && dup.contains("twice"), "{dup}");
    }

    #[test]
    fn quest_refuses_count_and_item_caps() {
        assert!(refused(|v| v["quests"][0]["steps"][1]["goal"]["kill"]["n"] = (MAX_COUNT + 1).into()).contains("kill.n"));
        assert!(refused(|v| v["quests"][0]["steps"][1]["goal"]["kill"]["n"] = 0.into()).contains("kill.n"));
        assert!(refused(|v| v["quests"][0]["steps"][1]["grants"]["crypt_heart"] = (MAX_COUNT + 1).into()).contains("grants.crypt_heart"));
        assert!(refused(|v| v["quests"][0]["rewards"]["coins"] = (MAX_COINS + 1).into()).contains("rewards.coins"));
        assert!(refused(|v| v["quests"][0]["rewards"]["coins"] = (-1).into()).contains("rewards.coins"));
        let items = refused(|v| {
            for i in 0..=MAX_QUEST_ITEMS {
                v["quests"][0]["items"][format!("i{i}")] = "x".into();
            }
        });
        assert!(items.contains("quests[0].items: at most 8"), "{items}");
        let reward_items = refused(|v| {
            v["quests"][0]["rewards"]["items"] = Json::Array(vec![serde_json::json!({"item": "ring", "n": 1}); MAX_REWARD_ITEMS + 1]);
        });
        assert!(reward_items.contains("rewards.items: at most 4"), "{reward_items}");
        assert!(refused(|v| v["quests"][0]["rewards"]["items"][0]["n"] = 0.into()).contains("rewards.items[0].n"));
        let flags = refused(|v| {
            v["quests"][0]["rewards"]["flags"] = Json::Array((0..=MAX_REWARD_FLAGS).map(|i| format!("f{i}").into()).collect());
        });
        assert!(flags.contains("rewards.flags: at most 4"), "{flags}");
        assert!(refused(|v| v["quests"][0]["rewards"]["flags"][0] = "Bad Flag".into()).contains("rewards.flags[0]"));
    }

    #[test]
    fn quest_refuses_places_and_markers() {
        let at = |a: Json| refused(move |v| v["quests"][0]["steps"][0]["goal"]["reach"]["at"] = a);
        assert!(at(serde_json::json!([1, 2, 3])).contains("reach.at"));
        assert!(at(serde_json::json!([1, 2, 3, 0])).contains("radius"));
        assert!(at(serde_json::json!([1, 2, 3, MAX_RADIUS + 1.0])).contains("radius"));
        assert!(at(serde_json::json!([1e9, 2, 3, 5])).contains("coordinates"));
        assert!(at(serde_json::json!(["a", 2, 3, 5])).contains("coordinates"));
        assert!(refused(|v| v["quests"][0]["steps"][0]["goal"]["reach"]["world"] = "Bad World".into()).contains("reach.world"));
        let objective = refused(|v| v["quests"][0]["steps"][1]["marker"] = serde_json::json!({"objective": {"x": 1}}));
        assert!(objective.contains("marker.objective") && objective.contains("empty"), "{objective}");
        assert!(refused(|v| v["quests"][0]["steps"][0]["marker"] = serde_json::json!({"at": [1, 2]})).contains("marker.at"));
        assert!(refused(|v| v["quests"][0]["steps"][0]["marker"] = serde_json::json!({"portal": "a\nb"})).contains("marker.portal"));
        assert!(refused(|v| v["quests"][0]["steps"][0]["marker"] = serde_json::json!({"agent": "Bad"})).contains("marker.agent"));
    }

    #[test]
    fn quest_refuses_undeclared_and_unreachable_items() {
        let grant = refused(|v| v["quests"][0]["steps"][1]["grants"] = serde_json::json!({"gem": 1}));
        assert!(grant.contains("quests[0].steps[1].grants.gem") && grant.contains("not in this quest's items"), "{grant}");
        let collect = refused(|v| v["quests"][0]["steps"][1]["goal"] = serde_json::json!({"collect": {"item": "gem", "n": 1}}));
        assert!(collect.contains("steps[1].goal.collect.item"), "{collect}");
        let deliver = refused(|v| v["quests"][0]["steps"][3]["goal"]["deliver"]["item"] = "gem".into());
        assert!(deliver.contains("steps[3].goal.deliver.item"), "{deliver}");
        // Nothing granted before the deliver.
        let none = refused(|v| {
            v["quests"][0]["steps"][1].as_object_mut().unwrap().remove("grants");
        });
        assert!(none.contains("quests[0].steps[3].goal") && none.contains("not granted or collected"), "{none}");
        let short = refused(|v| v["quests"][0]["steps"][3]["goal"]["deliver"]["n"] = 2.into());
        assert!(short.contains("steps[3].goal"), "{short}");
    }

    #[test]
    fn quest_refuses_a_last_step_away_from_the_giver() {
        let kill = refused(|v| v["quests"][0]["steps"][3]["goal"] = serde_json::json!({"kill": {"def": "crypt_lord", "n": 1}}));
        assert!(kill.contains("quests[0].steps[3].goal") && kill.contains("giver"), "{kill}");
        let other = refused(|v| v["quests"][0]["steps"][3]["goal"]["deliver"]["to"] = "smith".into());
        assert!(other.contains("steps[3].goal") && other.contains("giver"), "{other}");
    }

    #[test]
    fn quest_plays_the_sample_to_the_end() {
        let set = sample();
        let q = set.get("crypt_heart").unwrap();
        let mut st = QuestState::default();
        // Another event does nothing.
        let miss = q.apply(&mut st, &QuestEvent::Killed { def: "crypt_lord".into() });
        assert_eq!(miss, Applied::default());
        assert_eq!(st, QuestState::default());
        assert_eq!(q.apply(&mut st, &reached("atlas-home-1-2")), Applied::default());

        let a = q.apply(&mut st, &reached("generated-7f3a"));
        assert_eq!(a, Applied { changed: true, step_done: true, finished: false });
        assert_eq!(st.step, 1);

        let a = q.apply(&mut st, &QuestEvent::Killed { def: "crypt_lord".into() });
        assert_eq!(a, Applied { changed: true, step_done: true, finished: false });
        assert_eq!(st.step, 2);
        assert_eq!(st.held["crypt_heart"], 1);
        assert_eq!(st.count, 0);

        let a = q.apply(&mut st, &reached("atlas-home-0-0"));
        assert!(a.step_done && !a.finished);
        assert_eq!(st.step, 3);

        let a = q.apply(&mut st, &QuestEvent::Advance { def: "warden".into() });
        assert_eq!(a, Applied { changed: true, step_done: true, finished: true });
        assert!(st.done && !st.paid);
        assert!(st.held.is_empty());
        assert_eq!(q.apply(&mut st, &QuestEvent::Advance { def: "warden".into() }), Applied::default());
    }

    #[test]
    fn quest_advance_without_the_item_does_nothing() {
        let set = sample();
        let q = set.get("crypt_heart").unwrap();
        let mut st = QuestState { step: 3, ..QuestState::default() };
        assert_eq!(q.apply(&mut st, &QuestEvent::Advance { def: "warden".into() }), Applied::default());
        assert_eq!(st, QuestState { step: 3, ..QuestState::default() });
        // The wrong agent does nothing either.
        st.held.insert("crypt_heart".into(), 1);
        assert_eq!(q.apply(&mut st, &QuestEvent::Advance { def: "smith".into() }), Applied::default());
        assert_eq!(st.held["crypt_heart"], 1);
    }

    #[test]
    fn quest_counts_kills_and_collects_and_checks_places() {
        let doc = r#"{"version":1,"quests":[{"quest":"q","title":"T","giver":"g","items":{"x":"X"},"steps":[
            {"id":"a","text":"a","goal":{"kill":{"def":"rat","n":2}}},
            {"id":"b","text":"b","goal":{"collect":{"item":"x","n":3}}},
            {"id":"c","text":"c","goal":{"reach":{"world":"w","at":[0,0,0,5]}}},
            {"id":"d","text":"d","goal":{"objective":{"name":"gate"}}},
            {"id":"e","text":"e","goal":{"deliver":{"item":"x","n":2,"to":"g"}}}]}]}"#;
        let set = QuestSet::from_json(doc).unwrap();
        let q = set.get("q").unwrap();
        let mut st = QuestState::default();
        let rat = QuestEvent::Killed { def: "rat".into() };
        assert_eq!(q.apply(&mut st, &rat), Applied { changed: true, step_done: false, finished: false });
        assert_eq!(st.count, 1);
        assert!(q.apply(&mut st, &rat).step_done);
        let gain = |n| QuestEvent::Gained { item: "x".into(), n };
        assert!(!q.apply(&mut st, &gain(2)).step_done);
        assert_eq!(q.apply(&mut st, &gain(0)), Applied::default());
        assert!(q.apply(&mut st, &gain(5)).step_done);
        assert_eq!(st.held["x"], 7);
        let far = QuestEvent::Reached { world: "w1".into(), at: [6.0, 0.0, 0.0] };
        assert_eq!(q.apply(&mut st, &far), Applied::default());
        let nan = QuestEvent::Reached { world: "w1".into(), at: [f32::NAN, 0.0, 0.0] };
        assert_eq!(q.apply(&mut st, &nan), Applied::default());
        let near = QuestEvent::Reached { world: "w1".into(), at: [3.0, 4.0, 0.0] };
        assert!(q.apply(&mut st, &near).step_done);
        assert_eq!(q.apply(&mut st, &QuestEvent::Objective { name: "other".into() }), Applied::default());
        assert!(q.apply(&mut st, &QuestEvent::Objective { name: "gate".into() }).step_done);
        let a = q.apply(&mut st, &QuestEvent::Advance { def: "g".into() });
        assert!(a.finished);
        assert_eq!(st.held["x"], 5);
    }

    #[test]
    fn quest_counts_saturate() {
        let doc = r#"{"version":1,"quests":[{"quest":"q","title":"T","giver":"g","items":{"x":"X"},"steps":[
            {"id":"a","text":"a","goal":{"collect":{"item":"x","n":999}}},
            {"id":"b","text":"b","goal":{"talk":{"to":"g"}}}]}]}"#;
        let set = QuestSet::from_json(doc).unwrap();
        let q = set.get("q").unwrap();
        let mut st = QuestState::default();
        st.held.insert("x".into(), u32::MAX - 1);
        q.apply(&mut st, &QuestEvent::Gained { item: "x".into(), n: u32::MAX });
        assert_eq!(st.held["x"], u32::MAX);
        assert_eq!(st.step, 1);
    }

    #[test]
    fn quest_state_round_trips_and_garbage_decodes_to_none() {
        let set = sample();
        let q = set.get("crypt_heart").unwrap();
        let mut st = QuestState { step: 3, count: 0, ..QuestState::default() };
        st.held.insert("crypt_heart".into(), 1);
        let text = st.encode();
        assert!(text.len() <= MAX_STATE_BYTES);
        assert_eq!(QuestState::decode(&text, q), Some(st.clone()));
        let done = QuestState { step: 3, done: true, paid: true, ..QuestState::default() };
        assert_eq!(QuestState::decode(&done.encode(), q), Some(done));

        for bad in [
            "",
            "{}",
            "null",
            "not json",
            r#"{"step":4,"count":0,"held":{},"done":false,"paid":false}"#,
            r#"{"step":300,"count":0,"held":{},"done":false,"paid":false}"#,
            r#"{"step":-1,"count":0,"held":{},"done":false,"paid":false}"#,
            r#"{"step":0,"count":1000,"held":{},"done":false,"paid":false}"#,
            r#"{"step":0,"count":0,"held":{"gem":1},"done":false,"paid":false}"#,
            r#"{"step":0,"count":0,"held":{},"done":false,"paid":true}"#,
            r#"{"step":0,"count":0,"held":{},"done":true,"paid":false}"#,
            r#"{"step":0,"count":0,"held":{},"done":false,"paid":false,"x":1}"#,
        ] {
            assert_eq!(QuestState::decode(bad, q), None, "{bad}");
        }
        let big = format!(r#"{{"step":0,"count":0,"held":{{}},"done":false,"paid":false}}{}"#, " ".repeat(MAX_STATE_BYTES));
        assert_eq!(QuestState::decode(&big, q), None);
    }

    #[test]
    fn quest_state_count_is_checked_against_the_step() {
        let set = sample();
        let q = set.get("crypt_heart").unwrap();
        let at = |step: u8, count: u32| format!(r#"{{"step":{step},"count":{count},"held":{{}},"done":false,"paid":false}}"#);
        // step 1 is `kill n:1`: only a count of 0 is short of the goal
        assert!(QuestState::decode(&at(1, 0), q).is_some());
        assert_eq!(QuestState::decode(&at(1, 1), q), None);
        assert_eq!(QuestState::decode(&at(1, 998), q), None);
        // steps 0 (reach) and 3 (deliver) do not count
        assert_eq!(QuestState::decode(&at(0, 1), q), None);
        assert_eq!(QuestState::decode(&at(3, 1), q), None);

        // a collect step of 3 allows 0 to 2
        let doc = r#"{"version":1,"quests":[{"quest":"q","title":"T","giver":"g","items":{"x":"X"},"steps":[
            {"id":"c","text":"c","goal":{"collect":{"item":"x","n":3}}},
            {"id":"d","text":"d","goal":{"talk":{"to":"g"}}}]}]}"#;
        let c = QuestSet::from_json(doc).unwrap();
        let c = c.get("q").unwrap();
        assert!(QuestState::decode(&at(0, 2), c).is_some());
        assert_eq!(QuestState::decode(&at(0, 3), c), None);
    }

    #[test]
    fn quest_hostile_json_is_refused() {
        let nested = "[".repeat(10_000);
        assert!(nested.len() < MAX_QUEST_BYTES);
        let step = |goal: &str, extra: &str| {
            format!(r#"{{"version":1,"quests":[{{"quest":"q","title":"T","giver":"g","steps":[{{"id":"a","text":"a","goal":{goal}{extra}}}]}}]}}"#)
        };
        for bad in [
            "null".to_string(),
            "[]".to_string(),
            "not json".to_string(),
            r#"{"version":1,"quests":[1]}"#.to_string(),
            step("5", ""),
            step(r#"{"talk":{"to":"g"}}"#, r#","marker":5"#),
            step(r#"{"talk":{"to":"g"},"kill":{"def":"d","n":1}}"#, ""),
            nested,
        ] {
            let head: String = bad.chars().take(60).collect();
            assert!(QuestSet::from_json(&bad).is_err(), "{head}");
        }
    }

    #[test]
    fn quest_book_starts_once_and_caps_active() {
        let set = sample();
        let mut book = QuestBook::default();
        assert_eq!(book.start(&set, "nope"), Start::Unknown);
        assert_eq!(book.start(&set, "crypt_heart"), Start::Started);
        assert_eq!(book.start(&set, "crypt_heart"), Start::Already);
        assert_eq!(book.active().count(), 1);

        // A finished quest is not active, and still not started again.
        book.quests.get_mut("crypt_heart").unwrap().done = true;
        assert_eq!(book.active().count(), 0);
        assert_eq!(book.start(&set, "crypt_heart"), Start::Already);

        let mut v: Json = serde_json::from_str(SAMPLE).unwrap();
        let q = v["quests"][0].clone();
        v["quests"] = Json::Array(
            (0..=MAX_ACTIVE)
                .map(|i| {
                    let mut q = q.clone();
                    q["quest"] = format!("q{i}").into();
                    q
                })
                .collect(),
        );
        let many = QuestSet::from_json(&v.to_string()).unwrap();
        let mut book = QuestBook::default();
        for i in 0..MAX_ACTIVE {
            assert_eq!(book.start(&many, &format!("q{i}")), Start::Started);
        }
        assert_eq!(book.start(&many, &format!("q{MAX_ACTIVE}")), Start::Full);
        book.quests.get_mut("q0").unwrap().done = true;
        assert_eq!(book.start(&many, &format!("q{MAX_ACTIVE}")), Start::Started);
    }

    #[test]
    fn quest_book_claims_rewards_once() {
        let set = sample();
        let mut book = QuestBook::default();
        assert_eq!(book.claim(&set, "crypt_heart"), None);
        book.start(&set, "crypt_heart");
        assert_eq!(book.claim(&set, "crypt_heart"), None);
        book.quests.get_mut("crypt_heart").unwrap().done = true;
        let r = book.claim(&set, "crypt_heart").unwrap();
        assert_eq!(r.coins, 150);
        assert!(book.flags.contains("crypt_cleared"));
        assert_eq!(book.claim(&set, "crypt_heart"), None);
    }
}
