//! Dialogue as data (docs/design/ai-navigation.md section 5): what an agent says when a player
//! talks to it, and the answers the player may give. A level's or pack's
//! `agents/dialogue/<id>.json` is a graph of named nodes, each a line and up to [`MAX_CHOICES`]
//! choices; lines and choices may carry a condition (what the agent remembers about this player,
//! the time of day, a chance, a quest's step or whether it is done, an item the player carries) and
//! effects (remember or forget something about the player, play a clip, start or advance a quest,
//! give or take items). This module reads a file into typed values, refusing anything outside the grammar, checks
//! that every `next` names a node, and walks the graph against [`Facts`]; keeping the conversations
//! and the memory is the world server's job.
//!
//! The file:
//!
//! ```json
//! { "dialogue": "gardener", "version": 1, "start": ["again", "hello"],
//!   "nodes": {
//!     "hello": { "line": "Oh! A new face.", "do": [{ "remember": "met" }],
//!                "choices": [{ "text": "What are you growing?", "next": "beds" }, { "text": "Bye." }] },
//!     "again": { "if": { "flag": "met" }, "line": "Back again?", "choices": [{ "text": "Bye." }] },
//!     "beds":  { "line": "Beans, mostly.", "choices": [{ "text": "Thanks.", "next": "again" }] } } }
//! ```
//!
//! `start` lists nodes in order: the first whose `if` holds is where a talk begins. A choice with
//! no `next` ends the talk; so does a node with no choices, once the player closes it. Lines are
//! authored text, never generated, and shown as plain text.
//!
//! Quests and items are named in the file and answered by [`Facts`]: a condition `{"quest_step":
//! "crypt_heart:return"}` (quest and step), `{"quest_done": "crypt_heart"}` and `{"has_item":
//! "ring"}` or `{"has_item": "ring:2"}` (an item and a count, 1 to [`crate::item::MAX_STACK`]); the
//! effects `{"start_quest": "crypt_heart"}`, `{"quest_advance": "crypt_heart"}`, `{"give_item":
//! "ring:2"}` and `{"take_item": "ring"}`. This module only reads them; the world server acts on
//! them.

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json};

/// Most bytes in a dialogue file's text, refused before it is parsed.
pub const MAX_DIALOGUE_BYTES: usize = 64 * 1024;
/// Most nodes in one dialogue.
pub const MAX_NODES: usize = 64;
/// Most choices a node offers.
pub const MAX_CHOICES: usize = 4;
/// Most nodes `start` may list.
pub const MAX_START: usize = 8;
/// Most effects on one node or choice.
pub const MAX_EFFECTS: usize = 4;
/// Longest choice text, in characters (a line is at most [`crate::wire::MAX_LINE`]).
pub const MAX_CHOICE_TEXT: usize = 80;
/// Longest node, flag or dialogue name, in bytes: a-z, 0-9 and _.
pub const MAX_NAME: usize = 32;
/// Most flags an agent remembers about one player; a `remember` past it is not kept.
pub const MAX_FLAGS: usize = 32;

/// When a line or a choice is offered. Every part given must hold; none given always holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Condition {
    /// the agent remembers this about the player
    pub flag: Option<String>,
    /// the agent does not remember this about the player
    pub not_flag: Option<String>,
    /// the time of day is in this span, in hours (`[22, 6]` wraps past midnight)
    pub hours: Option<(f64, f64)>,
    /// the agent is in this mood (`tired`, `hungry`: a def's `moods`, vox_core::agent_needs)
    pub mood: Option<String>,
    /// the player is on this step (the second name) of this quest (the first)
    pub quest_step: Option<(String, String)>,
    /// the player has finished this quest
    pub quest_done: Option<String>,
    /// the player carries at least this many of this item, 1 to [`crate::item::MAX_STACK`]
    pub has_item: Option<(String, u16)>,
    /// a draw in 0..1 falls below this
    pub chance: Option<f64>,
}

/// What showing a node or taking a choice does.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// the agent remembers this about the player (kept by the world, docs/design/ai-navigation.md
    /// section 5, "Memory")
    Remember(String),
    /// the agent forgets it
    Forget(String),
    /// the agent plays its model's clip of this name, as a brain's `emote` does
    Emote(String),
    /// the agent remembers this about the player, and after a while the other talkers near it hear
    /// of it and remember `heard_<flag>` (village gossip, ai-navigation.md section 5)
    Gossip(String),
    /// the talk becomes the agent's shop, on the server (agents/shop.rs): the player may buy what
    /// the agent carries and sell it what it buys; the value after `shop` is only a name
    Shop,
    /// the player starts this quest
    StartQuest(String),
    /// the player's step of this quest moves on to the next
    QuestAdvance(String),
    /// the player is given this many of this item (1 to [`crate::item::MAX_STACK`])
    GiveItem(String, u16),
    /// this many of this item are taken from the player (1 to [`crate::item::MAX_STACK`])
    TakeItem(String, u16),
}

/// One answer the player may give.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub text: String,
    /// the node it leads to; `None` ends the talk
    pub next: Option<String>,
    pub when: Condition,
    pub effects: Vec<Effect>,
}

/// One thing the agent says, and the answers to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub line: String,
    pub when: Condition,
    pub effects: Vec<Effect>,
    pub choices: Vec<Choice>,
}

/// A dialogue: its start list and its nodes, by name.
#[derive(Clone, Debug, PartialEq)]
pub struct Dialogue {
    pub id: String,
    pub start: Vec<String>,
    pub nodes: BTreeMap<String, Node>,
}

/// What a dialogue asks of the world while it runs.
pub trait Facts {
    /// Does the agent remember `flag` about this player?
    fn flag(&self, flag: &str) -> bool;
    /// The time of day, in hours (0 to 24).
    fn hour(&self) -> f64;
    /// A draw in 0..1.
    fn roll(&mut self) -> f64;
    /// The agent's mood, if its def has moods.
    fn mood(&self) -> Option<&str> {
        None
    }
    /// Is the player on step `step` of quest `quest`? A world with no quests says no.
    fn quest_step(&self, _quest: &str, _step: &str) -> bool {
        false
    }
    /// Has the player finished quest `quest`?
    fn quest_done(&self, _quest: &str) -> bool {
        false
    }
    /// Does the player carry at least `count` of `item`?
    fn has_item(&self, _item: &str, _count: u16) -> bool {
        false
    }
}

/// A node as shown to a player: its line, the choices offered (each with its index in the node,
/// which is what the player's pick maps back to), and the effects of showing it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown<'a> {
    pub node: &'a str,
    pub line: &'a str,
    pub offered: Vec<(u8, &'a str)>,
    pub effects: &'a [Effect],
}

impl Condition {
    /// Does it hold? Parts are checked in order (flags, quests and items, hours, mood, chance), so a
    /// chance is drawn only when the rest hold.
    pub fn holds(&self, facts: &mut dyn Facts) -> bool {
        if self.flag.as_deref().is_some_and(|f| !facts.flag(f)) || self.not_flag.as_deref().is_some_and(|f| facts.flag(f)) {
            return false;
        }
        if self.quest_step.as_ref().is_some_and(|(q, s)| !facts.quest_step(q, s))
            || self.quest_done.as_deref().is_some_and(|q| !facts.quest_done(q))
            || self.has_item.as_ref().is_some_and(|(i, n)| !facts.has_item(i, *n))
        {
            return false;
        }
        if let Some((from, to)) = self.hours {
            let h = facts.hour();
            let inside = if from <= to { (from..to).contains(&h) } else { h >= from || h < to };
            if !inside {
                return false;
            }
        }
        if self.mood.as_deref().is_some_and(|m| facts.mood() != Some(m)) {
            return false;
        }
        self.chance.is_none_or(|p| facts.roll() < p)
    }
}

impl Dialogue {
    /// Where a talk starts: the first node of `start` whose condition holds.
    pub fn start<'a>(&'a self, facts: &mut dyn Facts) -> Option<Shown<'a>> {
        self.start.iter().find_map(|n| self.show(n, facts))
    }

    /// The node `name` as shown now, or `None` when there is no such node or its condition does
    /// not hold.
    pub fn show<'a>(&'a self, name: &str, facts: &mut dyn Facts) -> Option<Shown<'a>> {
        let (key, node) = self.nodes.get_key_value(name)?;
        if !node.when.holds(facts) {
            return None;
        }
        let offered = node
            .choices
            .iter()
            .enumerate()
            .filter(|(_, c)| c.when.holds(facts))
            .map(|(i, c)| (i as u8, c.text.as_str()))
            .collect();
        Some(Shown { node: key, line: &node.line, offered, effects: &node.effects })
    }

    /// The choice at `index` of node `node`, as offered.
    pub fn choice(&self, node: &str, index: u8) -> Option<&Choice> {
        self.nodes.get(node)?.choices.get(usize::from(index))
    }

    /// Reads a dialogue file, refusing unknown keys, values out of their caps, a `next` or `start`
    /// that names no node, and text over [`MAX_DIALOGUE_BYTES`] before it is parsed. An error
    /// names where it is.
    pub fn parse(text: &str) -> Result<Dialogue, String> {
        if text.len() > MAX_DIALOGUE_BYTES {
            return Err(format!("over {MAX_DIALOGUE_BYTES} bytes"));
        }
        let root: Json = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let obj = root.as_object().ok_or("expected an object")?;
        only(obj, &["dialogue", "version", "start", "nodes"], "")?;
        if obj.get("version").and_then(Json::as_u64) != Some(1) {
            return Err("version must be 1".into());
        }
        let id = name(obj.get("dialogue"), "dialogue")?;
        let start_list = obj.get("start").and_then(Json::as_array).ok_or("start: expected a list of node names")?;
        if start_list.is_empty() || start_list.len() > MAX_START {
            return Err(format!("start: 1 to {MAX_START} node names"));
        }
        let start = start_list.iter().enumerate().map(|(i, v)| name(Some(v), &format!("start[{i}]"))).collect::<Result<Vec<_>, _>>()?;
        let map = obj.get("nodes").and_then(Json::as_object).ok_or("nodes: expected an object")?;
        if map.is_empty() || map.len() > MAX_NODES {
            return Err(format!("nodes: 1 to {MAX_NODES} nodes"));
        }
        let mut nodes = BTreeMap::new();
        for (k, v) in map {
            let path = format!("nodes.{k}");
            name(Some(&Json::String(k.clone())), &path)?;
            nodes.insert(k.clone(), node(v, &path)?);
        }
        for (i, s) in start.iter().enumerate() {
            if !nodes.contains_key(s) {
                return Err(format!("start[{i}]: no node {s:?}"));
            }
        }
        for (k, n) in &nodes {
            for (i, c) in n.choices.iter().enumerate() {
                if let Some(next) = &c.next
                    && !nodes.contains_key(next)
                {
                    return Err(format!("nodes.{k}.choices[{i}].next: no node {next:?}"));
                }
            }
        }
        Ok(Dialogue { id, start, nodes })
    }
}

fn node(v: &Json, path: &str) -> Result<Node, String> {
    let obj = v.as_object().ok_or_else(|| format!("{path}: expected an object"))?;
    only(obj, &["line", "if", "do", "choices"], path)?;
    let line = text(obj.get("line"), crate::wire::MAX_LINE, &format!("{path}.line"))?;
    let when = condition(obj.get("if"), &format!("{path}.if"))?;
    let effects = effects(obj.get("do"), &format!("{path}.do"))?;
    let choices = match obj.get("choices") {
        None => Vec::new(),
        Some(list) => {
            let list = list.as_array().ok_or_else(|| format!("{path}.choices: expected a list"))?;
            if list.len() > MAX_CHOICES {
                return Err(format!("{path}.choices: at most {MAX_CHOICES}"));
            }
            list.iter().enumerate().map(|(i, c)| choice(c, &format!("{path}.choices[{i}]"))).collect::<Result<_, _>>()?
        }
    };
    Ok(Node { line, when, effects, choices })
}

fn choice(v: &Json, path: &str) -> Result<Choice, String> {
    let obj = v.as_object().ok_or_else(|| format!("{path}: expected an object"))?;
    only(obj, &["text", "next", "if", "do"], path)?;
    Ok(Choice {
        text: text(obj.get("text"), MAX_CHOICE_TEXT, &format!("{path}.text"))?,
        next: obj.get("next").map(|n| name(Some(n), &format!("{path}.next"))).transpose()?,
        when: condition(obj.get("if"), &format!("{path}.if"))?,
        effects: effects(obj.get("do"), &format!("{path}.do"))?,
    })
}

fn condition(v: Option<&Json>, path: &str) -> Result<Condition, String> {
    let Some(v) = v else { return Ok(Condition::default()) };
    let obj = v.as_object().ok_or_else(|| format!("{path}: expected an object"))?;
    only(obj, &["flag", "not_flag", "hours", "mood", "chance", "quest_step", "quest_done", "has_item"], path)?;
    let hours = match obj.get("hours") {
        None => None,
        Some(h) => {
            let pair = h.as_array().filter(|a| a.len() == 2).ok_or_else(|| format!("{path}.hours: expected [from, to]"))?;
            let hour = |x: &Json| x.as_f64().filter(|h| (0.0..=24.0).contains(h));
            match (hour(&pair[0]), hour(&pair[1])) {
                (Some(a), Some(b)) => Some((a, b)),
                _ => return Err(format!("{path}.hours: two hours, 0 to 24")),
            }
        }
    };
    let chance = match obj.get("chance") {
        None => None,
        Some(c) => Some(c.as_f64().filter(|p| (0.0..=1.0).contains(p)).ok_or_else(|| format!("{path}.chance: 0 to 1"))?),
    };
    Ok(Condition {
        flag: obj.get("flag").map(|f| name(Some(f), &format!("{path}.flag"))).transpose()?,
        not_flag: obj.get("not_flag").map(|f| name(Some(f), &format!("{path}.not_flag"))).transpose()?,
        hours,
        mood: obj.get("mood").map(|f| name(Some(f), &format!("{path}.mood"))).transpose()?,
        quest_step: obj.get("quest_step").map(|q| quest_step(q, &format!("{path}.quest_step"))).transpose()?,
        quest_done: obj.get("quest_done").map(|q| name(Some(q), &format!("{path}.quest_done"))).transpose()?,
        has_item: obj.get("has_item").map(|i| item_count(i, &format!("{path}.has_item"))).transpose()?,
        chance,
    })
}

fn effects(v: Option<&Json>, path: &str) -> Result<Vec<Effect>, String> {
    let Some(v) = v else { return Ok(Vec::new()) };
    let list = v.as_array().ok_or_else(|| format!("{path}: expected a list"))?;
    if list.len() > MAX_EFFECTS {
        return Err(format!("{path}: at most {MAX_EFFECTS}"));
    }
    list.iter()
        .enumerate()
        .map(|(i, e)| {
            let p = format!("{path}[{i}]");
            let obj = e.as_object().filter(|o| o.len() == 1).ok_or_else(|| {
                format!("{p}: one of remember, forget, emote, gossip, shop, start_quest, quest_advance, give_item or take_item")
            })?;
            let (k, v) = obj.iter().next().ok_or_else(|| format!("{p}: empty"))?;
            // item effects carry a count, so their value is not a bare name
            match k.as_str() {
                "give_item" => return item_count(v, &format!("{p}.{k}")).map(|(i, n)| Effect::GiveItem(i, n)),
                "take_item" => return item_count(v, &format!("{p}.{k}")).map(|(i, n)| Effect::TakeItem(i, n)),
                _ => {}
            }
            let n = name(Some(v), &format!("{p}.{k}"))?;
            match k.as_str() {
                "start_quest" => Ok(Effect::StartQuest(n)),
                "quest_advance" => Ok(Effect::QuestAdvance(n)),
                "remember" => Ok(Effect::Remember(n)),
                "forget" => Ok(Effect::Forget(n)),
                "emote" => Ok(Effect::Emote(n)),
                "shop" => Ok(Effect::Shop),
                "gossip" if n.len() + GOSSIP_PREFIX.len() <= MAX_NAME => Ok(Effect::Gossip(n)),
                "gossip" => Err(format!("{p}.gossip: at most {} characters", MAX_NAME - GOSSIP_PREFIX.len())),
                _ => Err(format!("{p}: unknown effect {k:?}")),
            }
        })
        .collect()
}

/// A name: 1 to [`MAX_NAME`] of a-z, 0-9 and _.
fn name(v: Option<&Json>, path: &str) -> Result<String, String> {
    match v.and_then(Json::as_str) {
        Some(s) if is_name(s) => Ok(s.to_string()),
        _ => Err(format!("{path}: a name is 1 to {MAX_NAME} of a-z, 0-9 and _")),
    }
}

/// A quest's step, `quest:step`: two names.
fn quest_step(v: &Json, path: &str) -> Result<(String, String), String> {
    // a name has no colon, so a third part fails the second name's check
    match v.as_str().and_then(|s| s.split_once(':')) {
        Some((q, s)) if is_name(q) && is_name(s) => Ok((q.to_string(), s.to_string())),
        _ => Err(format!("{path}: quest:step, two names of 1 to {MAX_NAME} of a-z, 0-9 and _")),
    }
}

/// An item and how many, `item` or `item:n` (n is 1 to [`crate::item::MAX_STACK`]; none means 1).
fn item_count(v: &Json, path: &str) -> Result<(String, u16), String> {
    let bad = || format!("{path}: item or item:n, a name and a count of 1 to {}", crate::item::MAX_STACK);
    let s = v.as_str().ok_or_else(bad)?;
    let (item, count) = match s.split_once(':') {
        None => (s, 1),
        // digits only: `parse` alone would accept a leading +
        Some((i, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => (i, n.parse::<u16>().map_err(|_| bad())?),
        Some(_) => return Err(bad()),
    };
    if !is_name(item) || !(1..=crate::item::MAX_STACK).contains(&count) {
        return Err(bad());
    }
    Ok((item.to_string(), count))
}

/// What a listener's flag starts with when it heard of a [`Effect::Gossip`].
pub const GOSSIP_PREFIX: &str = "heard_";

/// Is `s` a dialogue, node or flag name?
pub fn is_name(s: &str) -> bool {
    (1..=MAX_NAME).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const GARDENER: &str = r#"{ "dialogue": "gardener", "version": 1, "start": ["again", "hello"],
      "nodes": {
        "hello": { "line": "Oh! A new face.", "do": [{ "remember": "met" }],
                   "choices": [{ "text": "What are you growing?", "next": "beds" },
                               { "text": "Any work?", "if": { "hours": [6, 18] }, "next": "work" },
                               { "text": "Bye." }] },
        "again": { "if": { "flag": "met" }, "line": "Back again?", "choices": [{ "text": "Bye.", "do": [{ "emote": "victory" }] }] },
        "beds": { "line": "Beans, mostly.", "choices": [{ "text": "Thanks.", "next": "again" }] },
        "work": { "line": "Water the far bed, would you?" } } }"#;

    struct World {
        flags: BTreeSet<String>,
        hour: f64,
        roll: f64,
    }

    impl Facts for World {
        fn flag(&self, f: &str) -> bool {
            self.flags.contains(f)
        }
        fn hour(&self) -> f64 {
            self.hour
        }
        fn roll(&mut self) -> f64 {
            self.roll
        }
    }

    fn world(flags: &[&str], hour: f64) -> World {
        World { flags: flags.iter().map(|s| s.to_string()).collect(), hour, roll: 0.5 }
    }

    #[test]
    fn a_first_talk_starts_at_hello_and_a_second_at_again() {
        let d = Dialogue::parse(GARDENER).unwrap();
        let first = d.start(&mut world(&[], 12.0)).unwrap();
        assert_eq!(first.node, "hello");
        assert_eq!(first.effects, &[Effect::Remember("met".into())]);
        assert_eq!(first.offered, vec![(0, "What are you growing?"), (1, "Any work?"), (2, "Bye.")]);
        assert_eq!(d.start(&mut world(&["met"], 12.0)).unwrap().node, "again");
    }

    #[test]
    fn choices_hide_by_condition_and_keep_their_index() {
        let d = Dialogue::parse(GARDENER).unwrap();
        // at night the work choice is not offered, and Bye keeps index 2
        let night = d.start(&mut world(&[], 22.0)).unwrap();
        assert_eq!(night.offered, vec![(0, "What are you growing?"), (2, "Bye.")]);
        assert_eq!(d.choice("hello", 2).unwrap().next, None, "Bye ends the talk");
        assert_eq!(d.choice("hello", 0).unwrap().next.as_deref(), Some("beds"));
        assert!(d.choice("hello", 3).is_none());
    }

    #[test]
    fn hours_wrap_past_midnight_and_chance_draws() {
        let night = Condition { hours: Some((22.0, 6.0)), ..Default::default() };
        assert!(night.holds(&mut world(&[], 23.0)));
        assert!(night.holds(&mut world(&[], 2.0)));
        assert!(!night.holds(&mut world(&[], 12.0)));
        let coin = Condition { chance: Some(0.4), ..Default::default() };
        assert!(!coin.holds(&mut world(&[], 0.0)), "a roll of 0.5 is not below 0.4");
    }

    #[test]
    fn bad_files_are_refused_with_where() {
        let bad = |t: &str| Dialogue::parse(t).unwrap_err();
        assert!(bad(r#"{"dialogue":"a","version":1,"start":["x"],"nodes":{"y":{"line":"hi"}}}"#).contains("start[0]"));
        assert!(bad(r#"{"dialogue":"a","version":1,"start":["y"],"nodes":{"y":{"line":"hi","choices":[{"text":"go","next":"z"}]}}}"#).contains("next"));
        assert!(bad(r#"{"dialogue":"a","version":1,"start":["y"],"nodes":{"y":{"line":"two\nlines"}}}"#).contains("line"));
        assert!(bad(r#"{"dialogue":"a","version":1,"start":["y"],"nodes":{"y":{"line":"hi","say":1}}}"#).contains("unknown key"));
        assert!(bad(r#"{"dialogue":"a","version":1,"start":["y"],"nodes":{"y":{"line":"hi","do":[{"teleport":"x"}]}}}"#).contains("unknown effect"));
        assert!(bad(r#"{"dialogue":"A","version":1,"start":["y"],"nodes":{"y":{"line":"hi"}}}"#).contains("dialogue"));
        let five = r#"{"text":"a"},"#.repeat(5);
        let many = format!(r#"{{"dialogue":"a","version":1,"start":["y"],"nodes":{{"y":{{"line":"hi","choices":[{}]}}}}}}"#, five.trim_end_matches(','));
        assert!(bad(&many).contains("at most"));
        assert!(bad(&"x".repeat(MAX_DIALOGUE_BYTES + 1)).contains("bytes"));
    }
    /// A mood, for the facts below.
    struct Moody(&'static str);

    impl Facts for Moody {
        fn flag(&self, _: &str) -> bool {
            false
        }
        fn hour(&self) -> f64 {
            12.0
        }
        fn roll(&mut self) -> f64 {
            0.5
        }
        fn mood(&self) -> Option<&str> {
            Some(self.0)
        }
    }

    #[test]
    fn a_line_can_wait_for_a_mood() {
        let d = Dialogue::parse(
            r#"{"dialogue":"a","version":1,"start":["tired","plain"],"nodes":{
              "tired":{"if":{"mood":"tired"},"line":"So tired."},"plain":{"line":"Hello."}}}"#,
        )
        .unwrap();
        assert_eq!(d.start(&mut Moody("tired")).unwrap().line, "So tired.");
        assert_eq!(d.start(&mut Moody("calm")).unwrap().line, "Hello.");
        // a world with no moods (the default `mood`) never takes the mood's line
        assert_eq!(d.start(&mut world(&[], 12.0)).unwrap().line, "Hello.");
        assert!(Dialogue::parse(r#"{"dialogue":"a","version":1,"start":["y"],"nodes":{"y":{"if":{"mood":"X Y"},"line":"hi"}}}"#).is_err());
    }

    #[test]
    fn the_yard_gardeners_dialogue_reads_and_both_copies_agree() {
        let level = include_str!("../../../data/levels/yard.agents/dialogue/gardener.json");
        let world = include_str!("../../../data/worlds/yard/agents/dialogue/gardener.json");
        assert_eq!(level, world, "data/levels and data/worlds hold the same file");
        let d = Dialogue::parse(level).expect("the gardener's dialogue reads");
        assert_eq!(d.id, "gardener");
    }


    #[test]
    fn a_shop_effect_parses_and_a_bad_one_does_not() {
        let ok = r#"{"dialogue":"s","version":1,"start":["a"],"nodes":{"a":{"line":"Hi","choices":[{"text":"Trade","do":[{"shop":"open"}]}]}}}"#;
        let d = Dialogue::parse(ok).unwrap();
        assert_eq!(d.choice("a", 0).unwrap().effects, vec![Effect::Shop]);
        assert!(Dialogue::parse(&ok.replace("open", "Not A Name")).is_err());
    }

    /// Quests and items, for the facts below.
    struct Journal;

    impl Facts for Journal {
        fn flag(&self, _: &str) -> bool {
            false
        }
        fn hour(&self) -> f64 {
            12.0
        }
        fn roll(&mut self) -> f64 {
            0.5
        }
        fn quest_step(&self, quest: &str, step: &str) -> bool {
            (quest, step) == ("crypt_heart", "return")
        }
        fn quest_done(&self, quest: &str) -> bool {
            quest == "old_debt"
        }
        fn has_item(&self, item: &str, count: u16) -> bool {
            item == "ring" && count <= 2
        }
    }

    fn one_if(cond: &str) -> Result<Dialogue, String> {
        Dialogue::parse(&format!(r#"{{"dialogue":"q","version":1,"start":["a"],"nodes":{{"a":{{"if":{cond},"line":"Hi"}}}}}}"#))
    }

    fn one_do(effect: &str) -> Result<Dialogue, String> {
        Dialogue::parse(&format!(r#"{{"dialogue":"q","version":1,"start":["a"],"nodes":{{"a":{{"line":"Hi","do":[{effect}]}}}}}}"#))
    }

    #[test]
    fn dialogue_quest_and_item_conditions_parse() {
        let c = one_if(r#"{"quest_step":"crypt_heart:return"}"#).unwrap().nodes["a"].when.clone();
        assert_eq!(c.quest_step, Some(("crypt_heart".into(), "return".into())));
        let c = one_if(r#"{"quest_done":"old_debt"}"#).unwrap().nodes["a"].when.clone();
        assert_eq!(c.quest_done.as_deref(), Some("old_debt"));
        let c = one_if(r#"{"has_item":"ring"}"#).unwrap().nodes["a"].when.clone();
        assert_eq!(c.has_item, Some(("ring".into(), 1)));
        let c = one_if(r#"{"has_item":"ring:2"}"#).unwrap().nodes["a"].when.clone();
        assert_eq!(c.has_item, Some(("ring".into(), 2)));
        assert_eq!(one_if(r#"{"has_item":"ring:99"}"#).unwrap().nodes["a"].when.has_item, Some(("ring".into(), 99)));
    }

    #[test]
    fn dialogue_quest_and_item_effects_parse() {
        let fx = |e: &str| one_do(e).unwrap().nodes["a"].effects.clone();
        assert_eq!(fx(r#"{"start_quest":"crypt_heart"}"#), vec![Effect::StartQuest("crypt_heart".into())]);
        assert_eq!(fx(r#"{"quest_advance":"crypt_heart"}"#), vec![Effect::QuestAdvance("crypt_heart".into())]);
        assert_eq!(fx(r#"{"give_item":"ring"}"#), vec![Effect::GiveItem("ring".into(), 1)]);
        assert_eq!(fx(r#"{"give_item":"ring:3"}"#), vec![Effect::GiveItem("ring".into(), 3)]);
        assert_eq!(fx(r#"{"take_item":"ring:2"}"#), vec![Effect::TakeItem("ring".into(), 2)]);
        // four effects are still the most
        let four = r#"{"remember":"a"},{"start_quest":"q"},{"give_item":"ring"},{"take_item":"ring"}"#;
        assert_eq!(one_do(four).unwrap().nodes["a"].effects.len(), MAX_EFFECTS);
        assert!(one_do(&format!(r#"{four},{{"quest_advance":"q"}}"#)).unwrap_err().contains("at most"));
    }

    #[test]
    fn dialogue_bad_quest_and_item_forms_are_refused_with_a_path() {
        for bad in [
            r#"{"quest_step":"a:b:c"}"#,
            r#"{"quest_step":"crypt_heart"}"#,
            r#"{"quest_step":"Crypt:return"}"#,
            r#"{"quest_step":":return"}"#,
            r#"{"quest_done":"Old Debt"}"#,
            r#"{"quest_done":"a:b"}"#,
            r#"{"has_item":"ring:0"}"#,
            r#"{"has_item":"ring:100"}"#,
            r#"{"has_item":"ring:+2"}"#,
            r#"{"has_item":"ring:"}"#,
            r#"{"has_item":"ring:2:3"}"#,
            r#"{"has_item":"Ring"}"#,
            r#"{"has_item":2}"#,
        ] {
            let e = one_if(bad).unwrap_err();
            assert!(e.contains("nodes.a.if.") && (e.contains("has_item") || e.contains("quest_")), "{bad}: {e}");
        }
        for bad in [
            r#"{"start_quest":"a:b"}"#,
            r#"{"start_quest":"Crypt"}"#,
            r#"{"quest_advance":"a b"}"#,
            r#"{"give_item":"ring:0"}"#,
            r#"{"give_item":"ring:100"}"#,
            r#"{"take_item":"Ring:2"}"#,
            r#"{"take_item":"a:b:c"}"#,
            r#"{"take_item":5}"#,
        ] {
            let e = one_do(bad).unwrap_err();
            assert!(e.contains("nodes.a.do[0]."), "{bad}: {e}");
        }
    }

    #[test]
    fn dialogue_quest_and_item_conditions_hold_against_the_facts() {
        let holds = |c: &str| Dialogue::parse(&format!(r#"{{"dialogue":"q","version":1,"start":["a"],"nodes":{{"a":{{"if":{c},"line":"Hi"}}}}}}"#)).unwrap().start(&mut Journal).is_some();
        assert!(holds(r#"{"quest_step":"crypt_heart:return"}"#));
        assert!(!holds(r#"{"quest_step":"crypt_heart:enter"}"#));
        assert!(!holds(r#"{"quest_step":"other:return"}"#));
        assert!(holds(r#"{"quest_done":"old_debt"}"#));
        assert!(!holds(r#"{"quest_done":"crypt_heart"}"#));
        assert!(holds(r#"{"has_item":"ring"}"#));
        assert!(holds(r#"{"has_item":"ring:2"}"#));
        assert!(!holds(r#"{"has_item":"ring:3"}"#));
        assert!(!holds(r#"{"has_item":"coin"}"#));
        // every part must hold
        assert!(holds(r#"{"quest_done":"old_debt","has_item":"ring"}"#));
        assert!(!holds(r#"{"quest_done":"old_debt","has_item":"coin"}"#));
        // a world that knows no quests or items (the default methods) holds none of them
        let d = one_if(r#"{"quest_done":"old_debt"}"#).unwrap();
        assert!(d.start(&mut world(&[], 12.0)).is_none());
        assert!(!Condition { has_item: Some(("ring".into(), 1)), ..Default::default() }.holds(&mut world(&[], 12.0)));
        assert!(!Condition { quest_step: Some(("a".into(), "b".into())), ..Default::default() }.holds(&mut world(&[], 12.0)));
    }
}
