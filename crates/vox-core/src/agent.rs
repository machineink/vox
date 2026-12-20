//! Agents: the data of the AI-driven characters (docs/design/ai-navigation.md, section 1).
//! An [`AgentDef`] is what an agent is, read from a pack's or a level's `agents/defs.json`
//! ([`AgentDefs::parse`]). An [`Agent`] is one placed in a world: an entity component that
//! names a def, a home point, a leash and its own parameters. This module holds the values and
//! checks them; moving the agents is the server's job.
//!
//! As with the other entities, the variant order of [`Component`](crate::entity::Component)
//! is part of the format; this module's types are only ever stored as its payload.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::entity::EntityWhy;

/// Most bytes of a defs file's text, refused before it is parsed.
pub const MAX_DEFS_TEXT: usize = 64 * 1024;
/// Most agent defs one file may hold.
pub const MAX_DEFS: usize = 64;
/// Longest agent id, in bytes (a pack prefix, one `:`, then the name).
pub const MAX_ID: usize = 64;
/// Longest profile, brain or dialogue id, in bytes.
pub const MAX_REF: usize = 32;
/// Longest agent name, in characters.
pub const MAX_NAME: usize = 32;
/// Longest character model id, in bytes.
pub const MAX_MODEL: usize = 64;
/// Slowest walk an agent may be given, in metres a second.
pub const MIN_SPEED: f32 = 0.1;
/// Longest leash, in metres: a planet tile's width, as an agent never leaves its world. Past a
/// chunk a goal is reached by a route over chunks (`nav_route`).
pub const MAX_LEASH_M: f32 = 256.0;
/// Most bytes of an agent's blackboard or placed parameters (JSON text): as the state cap.
pub const MAX_BLACKBOARD: usize = crate::trigger::MAX_STATE;

/// What an agent looks like: a character on the shared rig, a prop, or nothing at all. Its
/// variant order is part of the wire format (protocol 18, `ToClient::Agents`): append new
/// variants last.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Look {
    /// a character id, as `data/characters.json` names them
    Character { model: String },
    /// a prop hash: carts, drones, lights
    Prop { prop: [u8; 16] },
    /// invisible automata (a timer that walks a route)
    None,
}

/// Which brain drives an agent. Only a behaviour tree for now.
#[derive(Clone, Debug, PartialEq)]
pub enum BrainRef {
    /// the id of a tree in the pack's or level's brains
    Tree(String),
}

/// The farthest a def's `herd` may reach, metres.
pub const MAX_HERD_M: f32 = 32.0;

/// Most abilities one def may list.
pub const MAX_ABILITIES: usize = 6;
/// Longest ability id, in bytes.
pub const MAX_ABILITY_ID: usize = 32;
/// Aggro range when a def's `combat` block does not say, metres.
pub const DEFAULT_AGGRO_M: f32 = 12.0;

/// What an agent does in a fight, from a def's `combat` block. Loot is not here: the one link
/// from a def id to its table is `data/loot.json`'s `agents` map.
#[derive(Clone, Debug, PartialEq)]
pub struct CombatStats {
    /// half-hearts, 1 to 255
    pub max_hp: u8,
    /// ids of up to [`MAX_ABILITIES`] abilities, checked for form only: the server checks that
    /// each exists when it loads the world, as the abilities are in another file
    pub abilities: Vec<String>,
    /// how far away it notices a player, metres: 2 to 64
    pub aggro_m: f32,
    /// seconds until it comes back after it dies, 5 to 3600; none: gone until the world restarts
    pub respawn_s: Option<f32>,
}

/// One agent definition, as a defs file names it.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentDef {
    /// `<pack>:<name>`, or a plain name for a level's own
    pub id: String,
    /// shown over the head: at most [`MAX_NAME`] characters, no control characters
    pub name: String,
    pub look: Look,
    /// a nav profile id
    pub profile: String,
    pub brain: BrainRef,
    /// a dialogue graph id
    pub dialogue: Option<String>,
    /// metres a second walking, at most [`crate::moves::MAX_SPEED`] (which is in metres a second)
    pub speed: f32,
    /// A herd: agents of this def within this many metres of one another wander about their
    /// shared middle rather than each about its own home (a herd drifts together). 1 to
    /// [`MAX_HERD_M`]; none for an agent that goes alone.
    pub herd_m: Option<f32>,
    /// needs that rise with the game's hours, and the moods read from them
    pub needs: crate::agent_needs::Needs,
    /// a JSON object as text: its starting values, at most [`MAX_BLACKBOARD`] bytes
    pub blackboard: String,
    /// who it is to the world's laws, beside what its placed params say (from a profession, or its own)
    pub roles: Vec<String>,
    pub factions: Vec<String>,
    /// health, abilities, aggro and respawn; none for an agent that does not fight
    pub combat: Option<CombatStats>,
}

/// The agent definitions of one defs file, by id.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AgentDefs {
    pub defs: BTreeMap<String, AgentDef>,
}

impl AgentDefs {
    /// Reads an `agents/defs.json` file:
    /// `{ "version": 1, "agents": [ { "id", "name", "look", "profile", "brain", "dialogue"?,
    /// "speed", "blackboard"? } ] }`. Refuses unknown keys, duplicate ids and every value out of
    /// its cap; the text is refused before it is parsed when it is over [`MAX_DEFS_TEXT`].
    pub fn parse(text: &str) -> Result<AgentDefs, String> {
        Self::parse_with(text, &crate::agent_professions::Professions::default())
    }

    /// As [`AgentDefs::parse`], with the world's professions: a def naming one takes what it does not
    /// set from it (`agent_professions`).
    pub fn parse_with(text: &str, professions: &crate::agent_professions::Professions) -> Result<AgentDefs, String> {
        if text.len() > MAX_DEFS_TEXT {
            return Err(format!("agents/defs.json is over {MAX_DEFS_TEXT} bytes"));
        }
        let root: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("agents/defs.json: {e}"))?;
        let obj = root.as_object().ok_or("agents/defs.json: expected an object")?;
        only_keys(obj, &["version", "agents"], "agents/defs.json")?;
        if obj.get("version").and_then(serde_json::Value::as_u64) != Some(1) {
            return Err("agents/defs.json: version must be 1".into());
        }
        let list = obj.get("agents").and_then(serde_json::Value::as_array).ok_or("agents/defs.json: agents must be a list")?;
        if list.len() > MAX_DEFS {
            return Err(format!("agents/defs.json: at most {MAX_DEFS} agents"));
        }
        let mut defs = BTreeMap::new();
        for (i, v) in list.iter().enumerate() {
            let path = format!("agents[{i}]");
            let merged = match v.as_object() {
                Some(o) => serde_json::Value::Object(professions.merge(o, &path)?),
                None => v.clone(),
            };
            let def = parse_def(&merged, &path)?;
            if defs.contains_key(&def.id) {
                return Err(format!("{path}: duplicate id {}", def.id));
            }
            defs.insert(def.id.clone(), def);
        }
        Ok(AgentDefs { defs })
    }
}

/// Most bytes of a lines file's text, refused before it is parsed.
pub const MAX_LINES_TEXT: usize = 64 * 1024;
/// Most lines one lines file may hold.
pub const MAX_LINES: usize = 256;

/// What agents say, by line name: a level's or pack's `agents/lines.json`. A brain's `say` node
/// names a line ([`Lines::text`]); the text is what players see in a bubble over the agent's head
/// (docs/design/ai-navigation.md section 5). Lines are authored, never generated, and drawn as
/// plain text.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Lines {
    pub lines: BTreeMap<String, String>,
}

impl Lines {
    /// Reads an `agents/lines.json` file: `{ "version": 1, "lines": { "<name>": "<text>", ... } }`.
    /// A name is 1 to [`crate::brain::MAX_NAME`] characters and a text 1 to
    /// [`crate::wire::MAX_LINE`], neither with control characters; at most [`MAX_LINES`] lines. The
    /// text is refused before it is parsed when it is over [`MAX_LINES_TEXT`].
    pub fn parse(text: &str) -> Result<Lines, String> {
        if text.len() > MAX_LINES_TEXT {
            return Err(format!("agents/lines.json is over {MAX_LINES_TEXT} bytes"));
        }
        let root: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("agents/lines.json: {e}"))?;
        let obj = root.as_object().ok_or("agents/lines.json: expected an object")?;
        only_keys(obj, &["version", "lines"], "agents/lines.json")?;
        if obj.get("version").and_then(serde_json::Value::as_u64) != Some(1) {
            return Err("agents/lines.json: version must be 1".into());
        }
        let map = obj.get("lines").and_then(serde_json::Value::as_object).ok_or("agents/lines.json: lines must be an object")?;
        if map.len() > MAX_LINES {
            return Err(format!("agents/lines.json: at most {MAX_LINES} lines"));
        }
        let clean = |t: &str, max: usize| (1..=max).contains(&t.chars().count()) && !t.chars().any(char::is_control);
        let mut lines = BTreeMap::new();
        for (name, v) in map {
            if !clean(name, crate::brain::MAX_NAME) {
                return Err(format!("agents/lines.json: line name {name:?}: 1 to {} characters, no control characters", crate::brain::MAX_NAME));
            }
            let text = v.as_str().ok_or_else(|| format!("agents/lines.json: line {name:?}: expected a string"))?;
            if !clean(text, crate::wire::MAX_LINE) {
                return Err(format!("agents/lines.json: line {name:?}: 1 to {} characters, no control characters", crate::wire::MAX_LINE));
            }
            lines.insert(name.clone(), text.to_string());
        }
        Ok(Lines { lines })
    }

    /// What a `say` node naming `name` shows: the line of that name, or else the name itself (a
    /// brain's names are a-z, 0-9 and _, so `{ "say": "hello" }` with no line shows "hello": handy
    /// while drafting a brain, and visibly unfinished).
    pub fn text<'a>(&'a self, name: &'a str) -> &'a str {
        self.lines.get(name).map_or(name, String::as_str)
    }
}

fn parse_def(v: &serde_json::Value, path: &str) -> Result<AgentDef, String> {
    let obj = v.as_object().ok_or_else(|| format!("{path}: expected an object"))?;
    only_keys(obj, &["id", "name", "look", "profile", "brain", "dialogue", "speed", "herd", "needs", "moods", "blackboard", "roles", "factions", "combat"], path)?;
    let id = string(obj, "id", path)?;
    if !is_id(&id) {
        return Err(format!("{path}.id: an id is 1 to {MAX_ID} of a-z, 0-9, _ and -, with at most one ':' between a pack and a name"));
    }
    let name = string(obj, "name", path)?;
    if !(1..=MAX_NAME).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(format!("{path}.name: 1 to {MAX_NAME} characters, no control characters"));
    }
    let look = parse_look(obj.get("look").ok_or_else(|| format!("{path}: missing look"))?, path)?;
    let profile = short_ref(obj, "profile", path)?;
    let brain = BrainRef::Tree(short_ref(obj, "brain", path)?);
    let dialogue = if obj.contains_key("dialogue") { Some(short_ref(obj, "dialogue", path)?) } else { None };
    let speed = obj.get("speed").and_then(serde_json::Value::as_f64).ok_or_else(|| format!("{path}.speed: expected a number"))? as f32;
    if !speed.is_finite() || !(MIN_SPEED..=crate::moves::MAX_SPEED).contains(&speed) {
        return Err(format!("{path}.speed: {MIN_SPEED} to {} metres a second", crate::moves::MAX_SPEED));
    }
    let herd_m = match obj.get("herd") {
        None => None,
        Some(h) => match h.as_f64() {
            Some(m) if m.is_finite() && (1.0..=f64::from(MAX_HERD_M)).contains(&m) => Some(m as f32),
            _ => return Err(format!("{path}.herd: 1 to {MAX_HERD_M} metres")),
        },
    };
    let needs = crate::agent_needs::Needs::parse(obj.get("needs"), obj.get("moods"), path)?;
    let blackboard = match obj.get("blackboard") {
        None => "{}".to_string(),
        Some(b) => {
            let text = b.to_string();
            crate::trigger::check_state_json(&text).map_err(|e| format!("{path}.blackboard: {e:?}"))?;
            text
        }
    };
    let (roles, factions) = (names(obj, "roles", path)?, names(obj, "factions", path)?);
    let combat = match obj.get("combat") {
        None => None,
        Some(c) => Some(parse_combat(c, &format!("{path}.combat"))?),
    };
    Ok(AgentDef { id, name, look, profile, brain, dialogue, speed, herd_m, needs, blackboard, roles, factions, combat })
}

/// A def's `combat` block: `{ "hp", "abilities"?, "aggro"?, "respawn"? }`. Unknown keys (`loot`
/// among them) are refused.
fn parse_combat(v: &serde_json::Value, path: &str) -> Result<CombatStats, String> {
    let obj = v.as_object().ok_or_else(|| format!("{path}: expected an object"))?;
    only_keys(obj, &["hp", "abilities", "aggro", "respawn"], path)?;
    let max_hp = obj
        .get("hp")
        .and_then(serde_json::Value::as_u64)
        .and_then(|h| u8::try_from(h).ok())
        .filter(|h| *h >= 1)
        .ok_or_else(|| format!("{path}.hp: a whole number, 1 to 255"))?;
    let abilities = name_list(obj, "abilities", path, MAX_ABILITIES, MAX_ABILITY_ID)?;
    let in_range = |key: &str, lo: f64, hi: f64| match obj.get(key) {
        None => Ok(None),
        Some(n) => match n.as_f64() {
            Some(x) if x.is_finite() && (lo..=hi).contains(&x) => Ok(Some(x as f32)),
            _ => Err(format!("{path}.{key}: {lo} to {hi}")),
        },
    };
    let aggro_m = in_range("aggro", 2.0, 64.0)?.unwrap_or(DEFAULT_AGGRO_M);
    let respawn_s = in_range("respawn", 5.0, 3600.0)?;
    Ok(CombatStats { max_hp, abilities, aggro_m, respawn_s })
}

/// A list of at most 8 role or faction names (a-z, 0-9, _; 1 to 24 bytes each); none when absent.
fn names(obj: &serde_json::Map<String, serde_json::Value>, key: &str, path: &str) -> Result<Vec<String>, String> {
    name_list(obj, key, path, 8, 24)
}

/// A list of at most `max_count` names of a-z, 0-9 and _, each 1 to `max_len` bytes; none when absent.
fn name_list(obj: &serde_json::Map<String, serde_json::Value>, key: &str, path: &str, max_count: usize, max_len: usize) -> Result<Vec<String>, String> {
    let Some(v) = obj.get(key) else { return Ok(Vec::new()) };
    let bad = || format!("{path}.{key}: at most {max_count} names of a-z, 0-9 and _, 1 to {max_len} characters");
    let list = v.as_array().filter(|l| l.len() <= max_count).ok_or_else(bad)?;
    list.iter()
        .map(|n| n.as_str().filter(|s| (1..=max_len).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')).map(str::to_string).ok_or_else(bad))
        .collect()
}

fn parse_look(v: &serde_json::Value, path: &str) -> Result<Look, String> {
    if v.as_str() == Some("none") {
        return Ok(Look::None);
    }
    let obj = v.as_object().ok_or_else(|| format!("{path}.look: expected \"none\", or a character or a prop"))?;
    if obj.len() != 1 {
        return Err(format!("{path}.look: exactly one of character or prop"));
    }
    if let Some(m) = obj.get("character") {
        let model = m.as_str().ok_or_else(|| format!("{path}.look.character: expected a string"))?;
        if (1..=MAX_MODEL).contains(&model.len()) && model.bytes().all(is_token_byte) {
            return Ok(Look::Character { model: model.to_string() });
        }
        return Err(format!("{path}.look.character: a model id is 1 to {MAX_MODEL} of a-z, 0-9, _ and -"));
    }
    if let Some(p) = obj.get("prop") {
        let hex = p.as_str().ok_or_else(|| format!("{path}.look.prop: expected a string"))?;
        return Ok(Look::Prop { prop: parse_hex16(hex).ok_or_else(|| format!("{path}.look.prop: 32 hex characters"))? });
    }
    Err(format!("{path}.look: expected character or prop"))
}

fn parse_hex16(hex: &str) -> Option<[u8; 16]> {
    if hex.len() != 32 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn only_keys(obj: &serde_json::Map<String, serde_json::Value>, allowed: &[&str], path: &str) -> Result<(), String> {
    match obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("{path}: unknown key {k:?}")),
        None => Ok(()),
    }
}

fn string(obj: &serde_json::Map<String, serde_json::Value>, key: &str, path: &str) -> Result<String, String> {
    obj.get(key).and_then(serde_json::Value::as_str).map(str::to_string).ok_or_else(|| format!("{path}.{key}: expected a string"))
}

/// A profile, brain or dialogue id: 1 to [`MAX_REF`] of a-z, 0-9, _ and -.
fn short_ref(obj: &serde_json::Map<String, serde_json::Value>, key: &str, path: &str) -> Result<String, String> {
    let s = string(obj, key, path)?;
    if (1..=MAX_REF).contains(&s.len()) && s.bytes().all(is_token_byte) {
        Ok(s)
    } else {
        Err(format!("{path}.{key}: 1 to {MAX_REF} of a-z, 0-9, _ and -"))
    }
}

fn is_token_byte(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-'
}

/// An agent id: `[pack:]name`, each part of [`is_token_byte`] characters, at most [`MAX_ID`]
/// bytes in all. A `:` is allowed once, between two non-empty parts.
pub(crate) fn is_id(s: &str) -> bool {
    if !(1..=MAX_ID).contains(&s.len()) {
        return false;
    }
    let parts: Vec<&str> = s.split(':').collect();
    match parts.as_slice() {
        [name] => !name.is_empty() && name.bytes().all(is_token_byte),
        [pack, name] => {
            !pack.is_empty() && !name.is_empty() && pack.bytes().all(is_token_byte) && name.bytes().all(is_token_byte)
        }
        _ => false,
    }
}

/// An agent placed in a world (`Component::Agent`, appended last in `Component`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Agent {
    /// the id of its [`AgentDef`]: at most [`MAX_ID`] bytes, the same rule as a def's id
    pub def: String,
    /// its home point, in blocks
    pub home: [f32; 3],
    /// how far it may wander from home, in metres: 1 to [`MAX_LEASH_M`]
    pub leash_m: f32,
    /// a JSON object as text, at most [`crate::trigger::MAX_PARAMS`] bytes
    pub params: String,
}

impl Agent {
    pub const VERSION: u16 = 1;

    /// Re-writes the parameters compactly when they parse as an object; the rest is left for
    /// [`Agent::validate`] to refuse. For authored input only.
    pub fn tidy(&mut self) {
        if let Ok(v @ serde_json::Value::Object(_)) = serde_json::from_str::<serde_json::Value>(&self.params) {
            self.params = v.to_string();
        }
    }

    /// Checks the def id, the home point (finite and within the world's coordinate bound), the
    /// leash, and the parameters (a JSON object of at most 4 KiB).
    pub fn validate(&self) -> Result<(), EntityWhy> {
        if !is_id(&self.def) {
            return Err(EntityWhy::Invalid);
        }
        let bound = crate::trigger::MAX_TRIGGER_COORD as f32;
        if !self.home.iter().all(|c| c.is_finite() && c.abs() <= bound) {
            return Err(EntityWhy::Invalid);
        }
        if !(1.0..=MAX_LEASH_M).contains(&self.leash_m) {
            return Err(EntityWhy::Invalid);
        }
        crate::trigger::check_params(&self.params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defs(agents: &str) -> String {
        format!(r#"{{"version": 1, "agents": [{agents}]}}"#)
    }

    fn one(agent: &str) -> String {
        defs(agent)
    }

    const GUARD: &str = r#"{"id": "guard", "name": "Guard", "look": {"character": "dog"}, "profile": "walker", "brain": "guard_tree", "speed": 3.0}"#;

    #[test]
    fn parses_a_character_a_prop_and_a_none() {
        let text = defs(&format!(
            r#"{GUARD},
            {{"id": "crate-counter:cart", "name": "Cart", "look": {{"prop": "0123456789abcdef0123456789ABCDEF"}}, "profile": "rolling", "brain": "cart", "dialogue": "cart_talk", "speed": 0.5, "blackboard": {{"lap": 0, "name": "x", "on": true}}}},
            {{"id": "timer", "name": "Timer", "look": "none", "profile": "walker", "brain": "route", "speed": 1}}"#
        ));
        let d = AgentDefs::parse(&text).expect("parses");
        assert_eq!(d.defs.len(), 3);
        let g = &d.defs["guard"];
        assert_eq!(g.look, Look::Character { model: "dog".into() });
        assert_eq!(g.blackboard, "{}");
        assert_eq!(g.dialogue, None);
        assert_eq!(g.brain, BrainRef::Tree("guard_tree".into()));
        let c = &d.defs["crate-counter:cart"];
        let bytes = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
        assert_eq!(c.look, Look::Prop { prop: bytes });
        assert_eq!(c.dialogue.as_deref(), Some("cart_talk"));
        assert_eq!(c.blackboard, r#"{"lap":0,"name":"x","on":true}"#);
        assert_eq!(d.defs["timer"].look, Look::None);
    }

    #[test]
    fn refuses_bad_defs() {
        let bad = |agent: &str| AgentDefs::parse(&one(agent)).is_err();
        assert!(bad(&GUARD.replace(r#""id": "guard""#, r#""id": "Guard""#)), "bad id");
        assert!(bad(&GUARD.replace(r#""id": "guard""#, r#""id": ":guard""#)), "empty pack");
        assert!(bad(&GUARD.replace(r#""id": "guard""#, r#""id": "a:b:c""#)), "two colons");
        assert!(bad(&GUARD.replace(r#""name": "Guard""#, &format!(r#""name": "{}""#, "n".repeat(33)))), "long name");
        assert!(bad(&GUARD.replace(r#""name": "Guard""#, r#""name": "Gu\u0007rd""#)), "control character");
        assert!(bad(&GUARD.replace("3.0", "0")), "speed 0");
        assert!(bad(&GUARD.replace("3.0", "12.0")), "too fast");
        assert!(bad(&GUARD.replace(r#""speed": 3.0"#, r#""speed": 3.0, "colour": 1"#)), "unknown key");
        assert!(bad(&GUARD.replace(r#""speed": 3.0"#, r#""speed": 3.0, "blackboard": {"a": [1]}"#)), "bad blackboard");
        assert!(bad(&GUARD.replace(r#""profile": "walker""#, r#""profile": "Walker""#)), "bad profile");
        assert!(bad(&GUARD.replace(r#""look": {"character": "dog"}"#, r#""look": {"prop": "xyz"}"#)), "bad prop hex");
        let long = format!(r#"{{"version": 1, "agents": [{GUARD}], "pad": "{}"}}"#, "x".repeat(MAX_DEFS_TEXT));
        assert!(AgentDefs::parse(&long).is_err(), "text over 64 KiB");
        let many = format!(r#"{{"version": 1, "agents": [{}]}}"#, vec![GUARD; MAX_DEFS + 1].join(","));
        assert!(AgentDefs::parse(&many).is_err(), "65 defs");
        let dup = defs(&format!("{GUARD},{GUARD}"));
        assert!(AgentDefs::parse(&dup).is_err(), "duplicate id");
        assert!(AgentDefs::parse(r#"{"version": 2, "agents": []}"#).is_err(), "version");
    }

    fn agent(def: &str, home: [f32; 3], leash_m: f32, params: &str) -> Agent {
        Agent { def: def.into(), home, leash_m, params: params.into() }
    }

    #[test]
    fn agent_validate_checks_its_values() {
        assert_eq!(agent("guard", [1.0, 0.0, 2.0], 8.0, "{}").validate(), Ok(()));
        assert_eq!(agent("guard", [0.0; 3], 0.5, "{}").validate(), Err(EntityWhy::Invalid));
        assert_eq!(agent("guard", [0.0; 3], 257.0, "{}").validate(), Err(EntityWhy::Invalid));
        assert_eq!(agent("guard", [f32::NAN, 0.0, 0.0], 8.0, "{}").validate(), Err(EntityWhy::Invalid));
        assert_eq!(agent("guard", [0.0; 3], 8.0, "[1]").validate(), Err(EntityWhy::Invalid));
        assert_eq!(agent("guard", [0.0; 3], 8.0, &format!(r#"{{"x":"{}"}}"#, "a".repeat(5000))).validate(), Err(EntityWhy::TooBig));
    }

    #[test]
    fn agent_tidy_compacts_params() {
        let mut a = agent("guard", [0.0; 3], 8.0, "{ \"a\" : 1 }");
        a.tidy();
        assert_eq!(a.params, r#"{"a":1}"#);
    }

    #[test]
    fn lines_parse_and_fall_back_to_the_name() {
        let lines = Lines::parse(r#"{"version":1,"lines":{"greet":"Morning! The tomatoes are nearly in."}}"#).unwrap();
        assert_eq!(lines.text("greet"), "Morning! The tomatoes are nearly in.");
        assert_eq!(lines.text("hello"), "hello", "a name with no line is said as written");
        assert!(Lines::parse(r#"{"version":2,"lines":{}}"#).is_err());
        assert!(Lines::parse(r#"{"version":1,"lines":{"a":"two\nlines"}}"#).is_err());
        assert!(Lines::parse(r#"{"version":1,"lines":{"a":""}}"#).is_err());
        assert!(Lines::parse(r#"{"version":1,"lines":{"a":1}}"#).is_err());
        assert!(Lines::parse(r#"{"version":1,"lines":{},"extra":0}"#).is_err());
        let long = format!(r#"{{"version":1,"lines":{{"a":"{}"}}}}"#, "x".repeat(crate::wire::MAX_LINE + 1));
        assert!(Lines::parse(&long).is_err());
        let name = format!(r#"{{"version":1,"lines":{{"{}":"x"}}}}"#, "n".repeat(crate::brain::MAX_NAME + 1));
        assert!(Lines::parse(&name).is_err());
    }
    #[test]
    fn a_herd_is_one_to_thirty_two_metres() {
        let def = |h: &str| format!(r#"{{"version": 1, "agents": [{{"id": "cow", "name": "Cow", "look": {{"character": "cow"}}, "profile": "cow", "brain": "grazer", "speed": 1.0{h}}}]}}"#);
        let herd = |h: &str| AgentDefs::parse(&def(h)).map(|d| d.defs["cow"].herd_m);
        assert_eq!(herd("").unwrap(), None);
        assert_eq!(herd(r#", "herd": 12"#).unwrap(), Some(12.0));
        for bad in ["0", "33", "-1", r#""far""#, "null"] {
            assert!(herd(&format!(r#", "herd": {bad}"#)).is_err(), "herd {bad}");
        }
    }

    /// GUARD with a `combat` block spliced in.
    fn with_combat(block: &str) -> String {
        GUARD.replace(r#""speed": 3.0"#, &format!(r#""speed": 3.0, "combat": {block}"#))
    }

    #[test]
    fn a_combat_block_parses_and_keeps_its_fields() {
        let d = AgentDefs::parse(&one(&with_combat(r#"{"hp": 40, "abilities": ["bite", "howl_2"], "aggro": 20, "respawn": 90.5}"#))).expect("parses");
        let c = d.defs["guard"].combat.clone().expect("has combat");
        assert_eq!(c, CombatStats { max_hp: 40, abilities: vec!["bite".into(), "howl_2".into()], aggro_m: 20.0, respawn_s: Some(90.5) });
        let d = AgentDefs::parse(&one(&with_combat(r#"{"hp": 255}"#))).expect("parses");
        let c = d.defs["guard"].combat.clone().expect("has combat");
        assert_eq!(c, CombatStats { max_hp: 255, abilities: vec![], aggro_m: DEFAULT_AGGRO_M, respawn_s: None });
        let edge = AgentDefs::parse(&one(&with_combat(&format!(r#"{{"hp": 1, "abilities": ["{}"], "aggro": 2, "respawn": 5}}"#, "a".repeat(32))))).expect("edges");
        assert_eq!(edge.defs["guard"].combat.as_ref().map(|c| (c.aggro_m, c.respawn_s)), Some((2.0, Some(5.0))));
        let six = AgentDefs::parse(&one(&with_combat(r#"{"hp": 1, "abilities": ["a","b","c","d","e","f"]}"#))).expect("six abilities");
        assert_eq!(six.defs["guard"].combat.as_ref().map(|c| c.abilities.len()), Some(6));
    }

    #[test]
    fn a_def_without_combat_has_none() {
        assert_eq!(AgentDefs::parse(&one(GUARD)).unwrap().defs["guard"].combat, None);
    }

    #[test]
    fn bad_combat_blocks_are_refused() {
        let bad = |block: &str| AgentDefs::parse(&one(&with_combat(block))).is_err();
        assert!(bad(r#"{"hp": 0}"#), "hp 0");
        assert!(bad(r#"{"hp": 256}"#), "hp 256");
        assert!(bad(r#"{"hp": 1.5}"#), "hp fraction");
        assert!(bad(r#"{}"#), "no hp");
        assert!(bad(r#"[1]"#), "not an object");
        assert!(bad(r#"{"hp": 5, "abilities": ["a","b","c","d","e","f","g"]}"#), "7 abilities");
        assert!(bad(r#"{"hp": 5, "abilities": ["Bite"]}"#), "bad id");
        assert!(bad(r#"{"hp": 5, "abilities": [""]}"#), "empty id");
        assert!(bad(&format!(r#"{{"hp": 5, "abilities": ["{}"]}}"#, "a".repeat(33))), "long id");
        assert!(bad(r#"{"hp": 5, "colour": 1}"#), "unknown key");
        assert!(bad(r#"{"hp": 5, "loot": "wolf"}"#), "loot is an unknown key");
        assert!(bad(r#"{"hp": 5, "aggro": 1}"#), "aggro too small");
        assert!(bad(r#"{"hp": 5, "aggro": 65}"#), "aggro too large");
        assert!(bad(r#"{"hp": 5, "respawn": 4}"#), "respawn too small");
        assert!(bad(r#"{"hp": 5, "respawn": 3601}"#), "respawn too large");
        assert!(bad(r#"{"hp": 5, "respawn": null}"#), "respawn null");
    }

    #[test]
    fn a_profession_can_carry_combat() {
        let mut p = crate::agent_professions::Professions::default();
        p.add("wolf", r#"{"profession":"wolf","version":1,"profile":"walker","brain":"guard_tree","speed":3.0,"combat":{"hp":30,"abilities":["bite"]}}"#).unwrap();
        let text = one(r#"{"id": "grey", "name": "Grey", "look": "none", "profession": "wolf"}"#);
        let d = AgentDefs::parse_with(&text, &p).expect("merges");
        let c = d.defs["grey"].combat.clone().expect("takes the profession's combat");
        assert_eq!((c.max_hp, c.abilities), (30, vec!["bite".to_string()]));
    }
}
