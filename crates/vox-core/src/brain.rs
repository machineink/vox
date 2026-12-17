//! Behaviour trees as data (docs/design/ai-navigation.md, section 2). A brain is a tree of nodes
//! that each return success, failure or running. This module reads a tree file's JSON into typed
//! values, refusing anything outside the grammar, and checks a set of trees together: every
//! subtree resolves, no subtree cycles, and the depth counted through subtrees stays bounded.
//! The checks are the same wherever a pack is loaded (the server, `vox-pack`, the directory), so
//! they live in one place. The second half is the interpreter: [`tick`] walks a tree from the root
//! to its running leaf against a world it sees only through [`Senses`], charged one unit of
//! budget a node visited, and returns [`Intent`]s for the movement layer. It is deterministic: the
//! agent's state ([`Mind`]) is in ordered maps and every random draw comes from [`seed`].
//! Left for later: utility curves read blackboard values only; the blackboard holds 32 keys,
//! not the design's 4 KiB.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json};

use crate::trigger::{MAX_FUNC, MAX_STATE, MAX_STATE_KEYS, MAX_STATE_STR, MAX_TRIGGER_COORD};
use crate::world::Cell;

/// Most bytes in a tree file's text, checked before parsing.
pub const MAX_TREE_BYTES: usize = 64 * 1024;
/// Deepest a tree may nest (root = 1), refused while walking so a deep file can't overflow.
pub const MAX_DEPTH: usize = 16;
/// Most nodes in one tree.
pub const MAX_NODES: usize = 256;
/// Most trees in one set (one pack).
pub const MAX_TREES: usize = 64;
/// Most children of a sequence, selector or random node.
pub const MAX_CHILDREN: usize = 16;
/// Most children of a parallel node.
pub const MAX_PARALLEL: usize = 4;
/// Most options of a utility node.
pub const MAX_UTILITY: usize = 8;
/// Most curves an option is scored by.
pub const MAX_CURVES: usize = 4;
/// Most cells in a patrol route.
pub const MAX_PATROL: usize = 64;
/// Most times a repeat node may run its child.
pub const MAX_REPEAT: i64 = 1000;
/// Most sense keys in one condition.
pub const MAX_SENSES: usize = 8;
/// Largest weight of a random child.
pub const MAX_WEIGHT: f64 = 1000.0;
/// Largest radius, and largest follow or flee distance, in metres.
pub const MAX_RADIUS_M: f64 = 64.0;
/// See [`MAX_RADIUS_M`].
pub const MAX_DISTANCE_M: f64 = 64.0;
/// Longest a timed node may name, in seconds.
pub const MAX_SECONDS: f64 = 3600.0;
/// Most characters in a brain, line, animation, emote or route name.
pub const MAX_NAME: usize = 32;
/// Highest state a `prop_state` sense may name.
pub const MAX_PROP_STATE: i64 = 7;
/// Highest health a `health_below` sense may name.
pub const MAX_HEALTH: i64 = 20;

/// Every node kind in version 1; one outside it is refused (the list grows only with code).
const KINDS: &[&str] = &[
    "sequence", "selector", "parallel", "random", "utility", "invert", "succeed", "repeat",
    "cooldown", "timeout", "guard", "player_near", "player_in_sight", "at", "time_of_day",
    "blackboard", "chance", "prop_state", "health_below", "stuck", "move_to", "wander", "patrol",
    "follow", "flee", "return_home", "face", "wait", "animate", "emote", "say", "set", "use_prop",
    "subtree", "strike", "place",
];

/// The kinds that are senses: usable as a node, and as keys of a condition.
const SENSE_KINDS: &[&str] = &[
    "player_near", "player_in_sight", "at", "time_of_day", "blackboard", "chance", "prop_state",
    "health_below", "stuck",
];

/// The extra keys a kind allows beside its own key. Any other key is refused.
fn extras(kind: &str) -> &'static [&'static str] {
    match kind {
        "parallel" => &["need"],
        "random" => &["weights"],
        "repeat" => &["times"],
        "cooldown" | "timeout" | "guard" => &["do"],
        "at" => &["r"],
        "follow" | "flee" => &["distance"],
        _ => &[],
    }
}

/// A place a node aims at: a cell, a blackboard key that holds one (`"@key"`), or a place the
/// world names (a bare name, like a patrol's named route). Whether a named place exists is the
/// world's to say when the agent is placed, not this check's: the same pack runs in many worlds.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Cell([i32; 3]),
    Key(String),
    Place(String),
}

/// Who a node follows or flees from: the nearest player, or a blackboard key (`"@key"`).
#[derive(Clone, Debug, PartialEq)]
pub enum Who {
    NearestPlayer,
    Key(String),
}

/// What a face node turns to.
#[derive(Clone, Debug, PartialEq)]
pub enum Facing {
    Target(Target),
    NearestPlayer,
}

/// A patrol: a list of cells, or the name of a route a pack defines.
#[derive(Clone, Debug, PartialEq)]
pub enum Patrol {
    Cells(Vec<[i32; 3]>),
    Route(String),
}

/// A blackboard value: a boolean, a finite number, or a short string.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Num(f64),
    Str(String),
}

/// How a blackboard value is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// One sense: a question about the world or the agent, answered yes or no.
#[derive(Clone, Debug, PartialEq)]
pub enum Sense {
    PlayerNear(f64),
    PlayerInSight(f64),
    At { target: Target, r: f64 },
    TimeOfDay { from: f64, to: f64 },
    Blackboard { key: String, op: Op, value: Value },
    Chance(f64),
    PropState { prop: u32, state: u8 },
    HealthBelow(u8),
    Stuck,
}

/// All of a guard's senses must hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Condition(pub Vec<Sense>);

/// A utility option: its node runs when its curves score best.
#[derive(Clone, Debug, PartialEq)]
pub struct UtilityOption {
    pub node: Box<Node>,
    pub score: Vec<Curve>,
}

/// One curve of a utility option: a blackboard value scaled from `lo` to `hi`. `lo` and `hi`
/// differ, so the curve has a slope.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub key: String,
    pub lo: f64,
    pub hi: f64,
}

/// A behaviour tree node, one variant per kind in the closed list.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Sequence(Vec<Node>),
    Selector(Vec<Node>),
    Parallel { children: Vec<Node>, need: Option<usize> },
    Random { children: Vec<Node>, weights: Option<Vec<f64>> },
    Utility(Vec<UtilityOption>),
    Invert(Box<Node>),
    Succeed(Box<Node>),
    /// Runs its child `times` times, 1 to [`MAX_REPEAT`]; `times` 0 (the key left out) runs it
    /// until it fails.
    Repeat { times: u32, node: Box<Node> },
    Cooldown { seconds: f64, node: Box<Node> },
    Timeout { seconds: f64, node: Box<Node> },
    Guard { condition: Condition, node: Box<Node> },
    Sense(Sense),
    MoveTo(Target),
    Wander(f64),
    Patrol(Patrol),
    Follow { who: Who, distance: f64 },
    Flee { who: Who, distance: f64 },
    ReturnHome,
    Face(Facing),
    Wait(f64),
    Animate(String),
    Emote(String),
    Say(String),
    Strike(f64), // blocks of reach: the world lands it, if its laws let this agent
    /// put the named block at a place in reach, if the world's laws let this agent build there
    Place { at: Target, block: String },
    Set { key: String, value: Value },
    UseProp(u32),
    Subtree(String),
}

/// One tree file: `{ "brain": id, "version": 1, "root": node }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub id: String,
    pub version: u16,
    pub root: Node,
}

impl Tree {
    /// The only version of the tree format.
    pub const VERSION: u16 = 1;

    /// Reads one tree file. Every refusal names the path of the part that broke the grammar.
    pub fn parse(text: &str) -> Result<Tree, String> {
        if text.len() > MAX_TREE_BYTES {
            return Err(format!("a tree is at most {MAX_TREE_BYTES} bytes"));
        }
        let json: Json = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        let map = json.as_object().ok_or_else(|| "a tree is a JSON object".to_string())?;
        if let Some(k) = map.keys().find(|k| !matches!(k.as_str(), "brain" | "version" | "root")) {
            return Err(format!("tree: unknown key {k:?}"));
        }
        let id = name(field(map, "brain", "tree")?, "brain")?;
        let version = field(map, "version", "tree")?;
        if version.as_u64() != Some(u64::from(Self::VERSION)) {
            return Err(format!("version: expected {}", Self::VERSION));
        }
        let mut count = 0;
        let root = node(field(map, "root", "tree")?, "root", 1, &mut count)?;
        Ok(Tree { id, version: Self::VERSION, root })
    }
}

/// A set of trees, one pack's brains. Ids are unique; the order is by id, so errors are
/// deterministic.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brains {
    trees: BTreeMap<String, Tree>,
}

impl Brains {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a tree. Refuses a duplicate id and a set that already holds [`MAX_TREES`].
    pub fn insert(&mut self, tree: Tree) -> Result<(), String> {
        if self.trees.len() >= MAX_TREES {
            return Err(format!("a set holds at most {MAX_TREES} trees"));
        }
        if self.trees.contains_key(&tree.id) {
            return Err(format!("brain {:?} is already in the set", tree.id));
        }
        self.trees.insert(tree.id.clone(), tree);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Tree> {
        self.trees.get(id)
    }

    /// Checks the set as a whole: every `subtree` names a tree in it, no subtree cycles, and no
    /// tree nests deeper than [`MAX_DEPTH`] * 4 once its subtrees are inlined (they run inline).
    /// That bound is on the interpreter's walk from the root to the running leaf, which recurses.
    /// The count of nodes once inlined is not bounded (a diamond of shared subtrees doubles at each
    /// level); it need not be, as a tick is charged per node visited, not per node held.
    pub fn validate(&self) -> Result<(), String> {
        let mut done = BTreeSet::new();
        for id in self.trees.keys() {
            self.check_cycles(id, &mut BTreeSet::new(), &mut done)?;
        }
        let mut memo = BTreeMap::new();
        for id in self.trees.keys() {
            let depth = self.tree_depth(id, &mut memo)?;
            if depth > MAX_DEPTH * 4 {
                return Err(format!(
                    "brain {id:?}: nests {depth} levels through its subtrees, more than {}",
                    MAX_DEPTH * 4
                ));
            }
        }
        Ok(())
    }

    fn check_cycles(
        &self,
        id: &str,
        visiting: &mut BTreeSet<String>,
        done: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        if done.contains(id) {
            return Ok(());
        }
        if !visiting.insert(id.to_string()) {
            return Err(format!("brain {id:?}: subtree cycle"));
        }
        let tree = self.trees.get(id).ok_or_else(|| format!("brain {id:?} is not in the set"))?;
        let mut refs = Vec::new();
        subtrees(&tree.root, &mut refs);
        for sub in refs {
            if !self.trees.contains_key(sub) {
                return Err(format!("brain {id:?}: subtree {sub:?} is not in the set"));
            }
            self.check_cycles(sub, visiting, done)?;
        }
        visiting.remove(id);
        done.insert(id.to_string());
        Ok(())
    }

    fn tree_depth(&self, id: &str, memo: &mut BTreeMap<String, usize>) -> Result<usize, String> {
        if let Some(d) = memo.get(id) {
            return Ok(*d);
        }
        let tree = self.trees.get(id).ok_or_else(|| format!("brain {id:?} is not in the set"))?;
        let d = self.node_depth(&tree.root, memo)?;
        memo.insert(id.to_string(), d);
        Ok(d)
    }

    fn node_depth(&self, node: &Node, memo: &mut BTreeMap<String, usize>) -> Result<usize, String> {
        let below = match node {
            Node::Subtree(id) => self.tree_depth(id, memo)?,
            _ => {
                let mut deepest = 0;
                for kid in kids(node) {
                    deepest = deepest.max(self.node_depth(kid, memo)?);
                }
                deepest
            }
        };
        Ok(1 + below)
    }
}

/// The nodes directly under a node.
fn kids(node: &Node) -> Vec<&Node> {
    match node {
        Node::Sequence(c) | Node::Selector(c) | Node::Parallel { children: c, .. } | Node::Random { children: c, .. } => {
            c.iter().collect()
        }
        Node::Utility(options) => options.iter().map(|o| o.node.as_ref()).collect(),
        Node::Invert(inner) | Node::Succeed(inner) => vec![inner.as_ref()],
        Node::Repeat { node: inner, .. }
        | Node::Cooldown { node: inner, .. }
        | Node::Timeout { node: inner, .. }
        | Node::Guard { node: inner, .. } => vec![inner.as_ref()],
        _ => Vec::new(),
    }
}

/// The subtree ids a node names, below it.
fn subtrees<'a>(node: &'a Node, out: &mut Vec<&'a str>) {
    if let Node::Subtree(id) = node {
        out.push(id);
    }
    for kid in kids(node) {
        subtrees(kid, out);
    }
}

/// Reads one node. `depth` is this node's level (the root is 1); `count` counts the nodes read
/// so far in the tree.
fn node(v: &Json, path: &str, depth: usize, count: &mut usize) -> Result<Node, String> {
    if depth > MAX_DEPTH {
        return Err(format!("{path}: nests deeper than {MAX_DEPTH} levels"));
    }
    *count += 1;
    if *count > MAX_NODES {
        return Err(format!("{path}: more than {MAX_NODES} nodes in one tree"));
    }
    let map = v.as_object().ok_or_else(|| format!("{path}: a node is a JSON object"))?;
    // no extra key shares a name with a kind (parallel's count is "need", not "succeed"), so
    // every kind key in the object is a kind
    let kinds: Vec<&str> = map.keys().map(String::as_str).filter(|k| KINDS.contains(k)).collect();
    let kind = match kinds.as_slice() {
        [] => return Err(format!("{path}: no known node kind")),
        [only] => *only,
        [a, b, ..] => return Err(format!("{path}: two kind keys, {a:?} and {b:?}")),
    };
    for k in map.keys() {
        if k.as_str() != kind && !extras(kind).contains(&k.as_str()) {
            return Err(format!("{path}: unknown key {k:?} for {kind:?}"));
        }
    }
    let value = field(map, kind, path)?;
    if SENSE_KINDS.contains(&kind) {
        return Ok(Node::Sense(sense(kind, value, map, path)?));
    }
    body(kind, value, map, path, depth, count)
}

/// Reads the part of a node that depends on its kind.
fn body(
    kind: &str,
    v: &Json,
    map: &Map<String, Json>,
    path: &str,
    depth: usize,
    count: &mut usize,
) -> Result<Node, String> {
    Ok(match kind {
        "sequence" => Node::Sequence(child_list(v, path, kind, depth, count, 1, MAX_CHILDREN)?),
        "selector" => Node::Selector(child_list(v, path, kind, depth, count, 1, MAX_CHILDREN)?),
        "parallel" => {
            let kids = child_list(v, path, kind, depth, count, 1, MAX_PARALLEL)?;
            let need = match map.get("need") {
                None => None,
                Some(s) => Some(int_in::<usize>(s, path, 1, kids.len() as i64)?),
            };
            Node::Parallel { children: kids, need }
        }
        "random" => {
            let kids = child_list(v, path, kind, depth, count, 1, MAX_CHILDREN)?;
            let weights = match map.get("weights") {
                None => None,
                Some(w) => {
                    let items = list(w, kids.len(), kids.len(), path)?;
                    Some(items.iter().map(|x| positive_to(x, path, MAX_WEIGHT)).collect::<Result<Vec<f64>, String>>()?)
                }
            };
            Node::Random { children: kids, weights }
        }
        "utility" => {
            let mut options = Vec::new();
            for (i, o) in list(v, 1, MAX_UTILITY, path)?.iter().enumerate() {
                options.push(option(o, &format!("{path}.utility[{i}]"), depth, count)?);
            }
            Node::Utility(options)
        }
        "invert" => Node::Invert(child(v, &format!("{path}.invert"), depth, count)?),
        "succeed" => Node::Succeed(child(v, &format!("{path}.succeed"), depth, count)?),
        "repeat" => {
            let times = match map.get("times") {
                None => 0,
                // 0 is how "until failure" is held, so it is refused when written.
                Some(t) => int_in::<u32>(t, path, 1, MAX_REPEAT)?,
            };
            Node::Repeat { times, node: child(v, &format!("{path}.repeat"), depth, count)? }
        }
        "cooldown" => Node::Cooldown {
            seconds: in_range(v, path, 0.0, MAX_SECONDS)?,
            node: child(field(map, "do", path)?, &format!("{path}.do"), depth, count)?,
        },
        "timeout" => Node::Timeout {
            seconds: in_range(v, path, 0.0, MAX_SECONDS)?,
            node: child(field(map, "do", path)?, &format!("{path}.do"), depth, count)?,
        },
        "guard" => Node::Guard {
            condition: condition(v, path)?,
            node: child(field(map, "do", path)?, &format!("{path}.do"), depth, count)?,
        },
        "move_to" => Node::MoveTo(target(v, path)?),
        "wander" => Node::Wander(positive_to(v, path, MAX_RADIUS_M)?),
        "patrol" => Node::Patrol(match v.as_str() {
            Some(_) => Patrol::Route(name(v, path)?),
            None => {
                let cells = list(v, 1, MAX_PATROL, path)?;
                Patrol::Cells(cells.iter().map(|c| cell(c, path)).collect::<Result<Vec<[i32; 3]>, String>>()?)
            }
        }),
        "follow" => Node::Follow { who: who(v, path)?, distance: distance(map, 2.0, path)? },
        "flee" => Node::Flee { who: who(v, path)?, distance: distance(map, 16.0, path)? },
        "return_home" => {
            if v != &Json::Bool(true) {
                return Err(format!("{path}: return_home is true"));
            }
            Node::ReturnHome
        }
        "face" => Node::Face(facing(v, path)?),
        "wait" => Node::Wait(in_range(v, path, 0.0, MAX_SECONDS)?),
        "animate" => Node::Animate(name(v, path)?),
        "emote" => Node::Emote(name(v, path)?),
        "say" => Node::Say(name(v, path)?),
        "strike" => Node::Strike(in_range(v, path, 0.5, 6.0)?),
        "place" => {
            let pair = list(v, 2, 2, path)?;
            Node::Place { at: target(&pair[0], path)?, block: name(&pair[1], path)? }
        }
        "set" => {
            let pair = list(v, 2, 2, path)?;
            Node::Set { key: key_of(&pair[0], path)?, value: bb_value(&pair[1], path)? }
        }
        "use_prop" => Node::UseProp(int_in::<u32>(v, path, 0, i64::from(u32::MAX))?),
        "subtree" => Node::Subtree(name(v, path)?),
        _ => return Err(format!("{path}: unknown node kind {kind:?}")),
    })
}

/// Reads a node that sits under `path`, one level down.
fn child(v: &Json, path: &str, depth: usize, count: &mut usize) -> Result<Box<Node>, String> {
    Ok(Box::new(node(v, path, depth + 1, count)?))
}

/// Reads the children of a composite node, between `lo` and `hi` of them.
fn child_list(
    v: &Json,
    path: &str,
    kind: &str,
    depth: usize,
    count: &mut usize,
    lo: usize,
    hi: usize,
) -> Result<Vec<Node>, String> {
    let mut out = Vec::new();
    for (i, c) in list(v, lo, hi, path)?.iter().enumerate() {
        out.push(node(c, &format!("{path}.{kind}[{i}]"), depth + 1, count)?);
    }
    Ok(out)
}

/// Reads one utility option: exactly `{ "do": node, "score": [curve, ...] }`.
fn option(v: &Json, path: &str, depth: usize, count: &mut usize) -> Result<UtilityOption, String> {
    let m = v
        .as_object()
        .filter(|m| m.len() == 2)
        .ok_or_else(|| format!("{path}: an option is {{do, score}}"))?;
    let node = child(field(m, "do", path)?, &format!("{path}.do"), depth, count)?;
    let mut score = Vec::new();
    for (i, c) in list(field(m, "score", path)?, 1, MAX_CURVES, path)?.iter().enumerate() {
        score.push(curve(c, &format!("{path}.score[{i}]"))?);
    }
    Ok(UtilityOption { node, score })
}

/// Reads one curve: exactly `{ "key", "lo", "hi" }`, with `lo` and `hi` finite and different.
fn curve(v: &Json, path: &str) -> Result<Curve, String> {
    let m = v
        .as_object()
        .filter(|m| m.len() == 3)
        .ok_or_else(|| format!("{path}: a curve is {{key, lo, hi}}"))?;
    let key = key_of(field(m, "key", path)?, path)?;
    let lo = finite(field(m, "lo", path)?, path)?;
    let hi = finite(field(m, "hi", path)?, path)?;
    if lo == hi {
        return Err(format!("{path}: lo and hi must differ"));
    }
    Ok(Curve { key, lo, hi })
}

/// Reads a guard's condition: an object of 1 to [`MAX_SENSES`] sense keys. The `r` of an `at`
/// sits beside it, so it is allowed only when `at` is there.
fn condition(v: &Json, path: &str) -> Result<Condition, String> {
    let map = v
        .as_object()
        .ok_or_else(|| format!("{path}: a condition is an object of sense keys"))?;
    let mut senses = Vec::new();
    for (k, val) in map {
        if SENSE_KINDS.contains(&k.as_str()) {
            senses.push(sense(k, val, map, path)?);
        } else if k != "r" || !map.contains_key("at") {
            return Err(format!("{path}: unknown key {k:?} in a condition"));
        }
    }
    if senses.is_empty() || senses.len() > MAX_SENSES {
        return Err(format!("{path}: a condition holds 1 to {MAX_SENSES} senses"));
    }
    Ok(Condition(senses))
}

/// Reads one sense. `map` is the object the sense sits in, which holds its extra keys.
fn sense(kind: &str, v: &Json, map: &Map<String, Json>, path: &str) -> Result<Sense, String> {
    Ok(match kind {
        "player_near" => Sense::PlayerNear(positive_to(v, path, MAX_RADIUS_M)?),
        "player_in_sight" => Sense::PlayerInSight(positive_to(v, path, MAX_RADIUS_M)?),
        "at" => {
            let r = match map.get("r") {
                None => 1.0,
                Some(r) => positive_to(r, path, MAX_RADIUS_M)?,
            };
            Sense::At { target: target(v, path)?, r }
        }
        "time_of_day" => {
            let hours = list(v, 2, 2, path)?;
            // An hour is 0 to under 24, so midnight has one spelling; from > to wraps past it.
            let hour = |h: &Json| match in_range(h, path, 0.0, 24.0)? {
                x if x < 24.0 => Ok(x),
                _ => Err(format!("{path}: an hour is 0 to under 24")),
            };
            Sense::TimeOfDay { from: hour(&hours[0])?, to: hour(&hours[1])? }
        }
        "blackboard" => {
            let parts = list(v, 3, 3, path)?;
            let op = match parts[1].as_str() {
                Some("==") => Op::Eq,
                Some("!=") => Op::Ne,
                Some("<") => Op::Lt,
                Some("<=") => Op::Le,
                Some(">") => Op::Gt,
                Some(">=") => Op::Ge,
                _ => return Err(format!("{path}: op must be ==, !=, <, <=, > or >=")),
            };
            let value = bb_value(&parts[2], path)?;
            if !matches!(op, Op::Eq | Op::Ne) && !matches!(value, Value::Num(_)) {
                return Err(format!("{path}: {op:?} compares numbers only"));
            }
            Sense::Blackboard { key: key_of(&parts[0], path)?, op, value }
        }
        "chance" => Sense::Chance(in_range(v, path, 0.0, 1.0)?),
        "prop_state" => {
            let m = v
                .as_object()
                .filter(|m| m.len() == 2)
                .ok_or_else(|| format!("{path}: prop_state is {{prop, state}}"))?;
            Sense::PropState {
                prop: int_in::<u32>(field(m, "prop", path)?, path, 0, i64::from(u32::MAX))?,
                state: int_in::<u8>(field(m, "state", path)?, path, 0, MAX_PROP_STATE)?,
            }
        }
        "health_below" => Sense::HealthBelow(int_in::<u8>(v, path, 1, MAX_HEALTH)?),
        "stuck" => {
            if v != &Json::Bool(true) {
                return Err(format!("{path}: stuck is true"));
            }
            Sense::Stuck
        }
        _ => return Err(format!("{path}: unknown sense {kind:?}")),
    })
}

/// Reads a target: a cell, or `"@key"`.
fn target(v: &Json, path: &str) -> Result<Target, String> {
    if let Some(s) = v.as_str() {
        return Ok(match s.strip_prefix('@') {
            Some(k) => Target::Key(key_str(k, path)?),
            None => Target::Place(name(v, path)?),
        });
    }
    Ok(Target::Cell(cell(v, path)?))
}

/// Reads `"nearest_player"` or `"@key"`.
fn who(v: &Json, path: &str) -> Result<Who, String> {
    if v.as_str() == Some("nearest_player") {
        return Ok(Who::NearestPlayer);
    }
    match v.as_str().and_then(|s| s.strip_prefix('@')) {
        Some(k) => Ok(Who::Key(key_str(k, path)?)),
        None => Err(format!("{path}: expected \"nearest_player\" or \"@key\"")),
    }
}

/// Reads what a face node turns to: `"nearest_player"`, or a target.
fn facing(v: &Json, path: &str) -> Result<Facing, String> {
    if v.as_str() == Some("nearest_player") {
        Ok(Facing::NearestPlayer)
    } else {
        Ok(Facing::Target(target(v, path)?))
    }
}

/// Reads a cell: three integers, each within [`MAX_TRIGGER_COORD`] of the origin.
fn cell(v: &Json, path: &str) -> Result<[i32; 3], String> {
    let parts = list(v, 3, 3, path)?;
    let mut out = [0i32; 3];
    for (o, c) in out.iter_mut().zip(parts) {
        *o = c
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .filter(|n| (-MAX_TRIGGER_COORD..=MAX_TRIGGER_COORD).contains(n))
            .ok_or_else(|| format!("{path}: a cell coordinate is an integer within {MAX_TRIGGER_COORD}"))?;
    }
    Ok(out)
}

/// Reads a distance in metres from the object's `distance` key, or `default` when absent.
fn distance(map: &Map<String, Json>, default: f64, path: &str) -> Result<f64, String> {
    match map.get("distance") {
        None => Ok(default),
        Some(d) => in_range(d, path, 0.0, MAX_DISTANCE_M),
    }
}

/// Reads a blackboard value: a boolean, a finite number, or a string of at most
/// [`MAX_STATE_STR`] bytes.
fn bb_value(v: &Json, path: &str) -> Result<Value, String> {
    match v {
        Json::Bool(b) => Ok(Value::Bool(*b)),
        Json::Number(_) => Ok(Value::Num(finite(v, path)?)),
        Json::String(s) if s.len() <= MAX_STATE_STR => Ok(Value::Str(s.clone())),
        Json::String(_) => Err(format!("{path}: a string of at most {MAX_STATE_STR} bytes")),
        _ => Err(format!("{path}: expected a boolean, a number or a string")),
    }
}

/// A name a pack gives (a brain, line, animation, emote or route): `[a-z0-9_]`, 1 to
/// [`MAX_NAME`] bytes.
fn name(v: &Json, path: &str) -> Result<String, String> {
    name_str(v.as_str().ok_or_else(|| format!("{path}: expected a name"))?, path)
}

fn name_str(s: &str, path: &str) -> Result<String, String> {
    if (1..=MAX_NAME).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') {
        Ok(s.to_string())
    } else {
        Err(format!("{path}: a name is 1 to {MAX_NAME} of a-z, 0-9 and _"))
    }
}

/// A blackboard key: a Luau identifier of at most [`MAX_FUNC`] characters.
fn key_of(v: &Json, path: &str) -> Result<String, String> {
    key_str(v.as_str().ok_or_else(|| format!("{path}: expected a blackboard key"))?, path)
}

fn key_str(s: &str, path: &str) -> Result<String, String> {
    if s.len() <= MAX_FUNC && is_key(s) {
        Ok(s.to_string())
    } else {
        Err(format!("{path}: a blackboard key is a Luau identifier of at most {MAX_FUNC} characters"))
    }
}

/// The Luau identifier rule: a letter or underscore, then letters, digits or underscores. Copied
/// from `trigger::is_func` (private there) so the two rules cannot drift apart unnoticed.
pub(crate) fn is_key(s: &str) -> bool {
    let mut b = s.bytes();
    matches!(b.next(), Some(c) if c.is_ascii_alphabetic() || c == b'_') && b.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// The field `k` of an object, or an error naming the path.
fn field<'a>(m: &'a Map<String, Json>, k: &str, path: &str) -> Result<&'a Json, String> {
    m.get(k).ok_or_else(|| format!("{path}: missing {k:?}"))
}

/// A JSON list of between `lo` and `hi` items.
fn list<'a>(v: &'a Json, lo: usize, hi: usize, path: &str) -> Result<&'a [Json], String> {
    let items = v.as_array().map(Vec::as_slice).ok_or_else(|| format!("{path}: expected a list"))?;
    if (lo..=hi).contains(&items.len()) {
        Ok(items)
    } else {
        Err(format!("{path}: a list of {lo} to {hi} items"))
    }
}

/// A finite JSON number. serde_json already refuses numbers out of `f64` range, but a NaN can
/// never come from JSON, so this is the one place the finite rule is checked.
fn finite(v: &Json, path: &str) -> Result<f64, String> {
    v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| format!("{path}: expected a finite number"))
}

/// A finite number from `lo` to `hi`, both included.
fn in_range(v: &Json, path: &str, lo: f64, hi: f64) -> Result<f64, String> {
    let x = finite(v, path)?;
    if (lo..=hi).contains(&x) {
        Ok(x)
    } else {
        Err(format!("{path}: must be from {lo} to {hi}"))
    }
}

/// A finite number above zero and at most `hi`.
fn positive_to(v: &Json, path: &str, hi: f64) -> Result<f64, String> {
    let x = finite(v, path)?;
    if x > 0.0 && x <= hi {
        Ok(x)
    } else {
        Err(format!("{path}: must be above 0 and at most {hi}"))
    }
}

/// An integer from `lo` to `hi`, both included, as the type `T`.
fn int_in<T: TryFrom<i64>>(v: &Json, path: &str, lo: i64, hi: i64) -> Result<T, String> {
    let n = v
        .as_i64()
        .filter(|n| (lo..=hi).contains(n))
        .ok_or_else(|| format!("{path}: expected an integer from {lo} to {hi}"))?;
    T::try_from(n).map_err(|_| format!("{path}: integer out of range"))
}

// ---- The interpreter -------------------------------------------------------------------------

/// A player, as the world numbers them.
pub type PlayerId = u32;

/// Ticks per second: a tick is 100 ms.
const TICKS_PER_SECOND: f64 = 10.0;
/// Deepest a walk goes, in nodes: the bound `validate` holds a set to.
const MAX_PATH: usize = MAX_DEPTH * 4;

/// How a node ended this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Success,
    Failure,
    Running,
}

/// The world as the brain sees it. The caller answers; the interpreter never reads the world
/// itself, so a tree runs the same in a test as in a world.
pub trait Senses {
    /// The nearest player within `r_m` metres.
    fn player_near(&self, r_m: f64) -> Option<PlayerId>;
    /// The nearest player within `r_m` metres whom the agent can see.
    fn player_in_sight(&self, r_m: f64) -> Option<PlayerId>;
    /// Where a player stands, if the player is in the world.
    fn player_cell(&self, p: PlayerId) -> Option<Cell>;
    /// The agent's feet.
    fn here(&self) -> Cell;
    /// A named place of the world.
    fn place(&self, name: &str) -> Option<Cell>;
    /// A named patrol route of the world.
    fn route(&self, name: &str) -> Option<Vec<Cell>>;
    /// The hour of the day, 0 to under 24.
    fn time_of_day(&self) -> f64;
    /// The state of a prop, if the world has it.
    fn prop_state(&self, prop: u32) -> Option<u8>;
    /// The agent's health, or None while health does not exist.
    fn health(&self) -> Option<u8>;
    /// Whether the agent is stuck (section 1, step 4).
    fn stuck(&self) -> bool;
    /// The movement layer's answer for the last goal intent: None still going, Some(true)
    /// reached, Some(false) given up.
    fn goal_done(&self) -> Option<bool>;
}

/// What a tick asks the agent to do. The movement layer carries out goals; the rest are the
/// world's to show.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    Goal(Cell),
    Follow { player: PlayerId, distance: f64 },
    Flee { from: PlayerId, distance: f64 },
    Wander { radius: f64 },
    Home,
    Stop,
    Face(Cell),
    Say(String),
    Strike(f64), // blocks of reach; the server decides if it lands
    Place { cell: Cell, block: String }, // the server decides if it is in reach and the laws allow it
    Animate(String),
    Emote(String),
    UseProp(u32),
    Wait,
}

/// An agent's memory of its brain: the blackboard, and the state of each node that is part way
/// through (keyed by the node's path, the child indices from the root). A node that finishes
/// drops its state, so the next entry starts fresh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mind {
    pub blackboard: BTreeMap<String, Value>,
    states: BTreeMap<Vec<u16>, NodeState>,
}

/// What a node keeps between ticks.
#[derive(Clone, Debug, PartialEq)]
enum NodeState {
    /// A sequence, selector or utility node: the child that is running. A random node: its pick.
    Child(usize),
    /// A parallel node: each child's result so far (true for success).
    Parallel(Vec<Option<bool>>),
    /// A repeat node: how many times its child has succeeded.
    Count(u32),
    /// A cooldown: the tick it is ready again. Kept when a node finishes (see `Walker::clear`).
    Ready(u64),
    /// A timeout or a wait: the tick it began.
    Started(u64),
    /// A goal action: its goal is out, and `goal_done` decides it.
    Goal,
    /// A patrol: the leg it is on, and whether that leg's goal has been issued.
    Patrol { leg: usize, issued: bool },
}

/// Most node states a saved mind may hold. A walk keeps one state a node on its running path
/// ([`MAX_DEPTH`] * 4) for each branch a parallel node runs, plus the cooldowns that rest.
pub const MAX_SAVED_STATES: usize = 256;
/// Most bytes of a saved mind's text.
pub const MAX_MIND_BYTES: usize = 32 * 1024;

impl Mind {
    /// The mind as JSON text for the server to keep: `{"bb": {key: value}, "s": [[path, state],
    /// ...]}`. A state's ticks are on the caller's clock (`tick`'s `now_tick`), so a caller that
    /// keeps a mind keeps that clock with it.
    pub fn to_json(&self) -> String {
        let bb = bb_json(&self.blackboard);
        let states: Vec<Json> = self
            .states
            .iter()
            .map(|(path, state)| {
                let state = match state {
                    NodeState::Child(k) => serde_json::json!({ "child": k }),
                    NodeState::Parallel(done) => serde_json::json!({ "parallel": done }),
                    NodeState::Count(n) => serde_json::json!({ "count": n }),
                    NodeState::Ready(t) => serde_json::json!({ "ready": t }),
                    NodeState::Started(t) => serde_json::json!({ "started": t }),
                    NodeState::Goal => serde_json::json!({ "goal": true }),
                    NodeState::Patrol { leg, issued } => serde_json::json!({ "patrol": [leg, issued] }),
                };
                serde_json::json!([path, state])
            })
            .collect();
        serde_json::json!({ "bb": bb, "s": states }).to_string()
    }

    /// A mind saved by [`Mind::to_json`], read as untrusted input. `now` is the caller's clock as
    /// it stands. Refused: text over [`MAX_MIND_BYTES`]; a blackboard that breaks the trigger
    /// state rule (`trigger::check_state_json`); more than [`MAX_SAVED_STATES`] states; a path
    /// longer than a walk nests or with an index of [`MAX_CHILDREN`] or more; a state of an
    /// unknown kind or out of range. The walker reads a state that does not fit its node as no
    /// state, so a valid mind run on a changed tree does no harm, but the caller should
    /// [`Mind::forget_running`] then all the same.
    ///
    /// Two states are not kept as they were. A goal that was out is dropped, so its node issues
    /// the goal again (the movement layer's goal is not part of the mind), and a patrol issues
    /// its leg again for the same reason. A tick ahead of `now` is brought back: a start to `now`,
    /// a cooldown's ready tick to `now` plus [`MAX_SECONDS`].
    pub fn from_json(text: &str, now: u64) -> Result<Mind, String> {
        if text.len() > MAX_MIND_BYTES {
            return Err(format!("a saved mind is at most {MAX_MIND_BYTES} bytes"));
        }
        let json: Json = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        let top = json.as_object().ok_or("a saved mind is an object")?;
        let bb = top.get("bb").ok_or("missing \"bb\"")?;
        crate::trigger::check_state_json(&bb.to_string()).map_err(|why| format!("bb: {why:?}"))?;
        let mut blackboard = BTreeMap::new();
        for (k, v) in bb.as_object().ok_or("bb: not an object")? {
            let v = match v {
                Json::Bool(b) => Value::Bool(*b),
                Json::Number(n) => Value::Num(n.as_f64().filter(|x| x.is_finite()).ok_or("bb: a number out of range")?),
                Json::String(s) => Value::Str(s.clone()),
                _ => return Err(format!("bb.{k}: not a boolean, number or string")),
            };
            blackboard.insert(k.clone(), v);
        }
        let saved = top.get("s").and_then(Json::as_array).ok_or("s: not a list")?;
        if saved.len() > MAX_SAVED_STATES {
            return Err(format!("s: at most {MAX_SAVED_STATES} states"));
        }
        let mut states = BTreeMap::new();
        for (i, item) in saved.iter().enumerate() {
            let pair = item.as_array().filter(|p| p.len() == 2).ok_or_else(|| format!("s[{i}]: not [path, state]"))?;
            let path = saved_path(&pair[0]).ok_or_else(|| format!("s[{i}]: a bad path"))?;
            let state = saved_state(&pair[1], now).ok_or_else(|| format!("s[{i}]: a bad state"))?;
            if let Some(state) = state {
                states.insert(path, state);
            }
        }
        Ok(Mind { blackboard, states })
    }

    /// Forgets which nodes were part way through, and the cooldowns' ready ticks, keeping the
    /// blackboard: for a mind saved under another version of its tree, whose paths may name other
    /// nodes now.
    pub fn forget_running(&mut self) {
        self.states.clear();
    }
}

/// A blackboard as a JSON object, as a mind is saved and the trigger state rule reads it.
fn bb_json(blackboard: &BTreeMap<String, Value>) -> Json {
    Json::Object(
        blackboard
            .iter()
            .map(|(k, v)| {
                let v = match v {
                    Value::Bool(b) => Json::Bool(*b),
                    // a number that is not finite never reaches the blackboard; null if one did
                    Value::Num(x) => serde_json::Number::from_f64(*x).map_or(Json::Null, Json::Number),
                    Value::Str(s) => Json::String(s.clone()),
                };
                (k.clone(), v)
            })
            .collect(),
    )
}

/// A saved path: at most [`MAX_PATH`] child indices, each below [`MAX_CHILDREN`].
fn saved_path(v: &Json) -> Option<Vec<u16>> {
    let items = v.as_array().filter(|p| p.len() <= MAX_PATH)?;
    items
        .iter()
        .map(|x| x.as_u64().filter(|k| *k < MAX_CHILDREN as u64).map(|k| k as u16))
        .collect()
}

/// A saved state, checked and brought up to `now` (see [`Mind::from_json`]). `Some(None)` is a
/// good state that is not kept.
fn saved_state(v: &Json, now: u64) -> Option<Option<NodeState>> {
    let m = v.as_object().filter(|m| m.len() == 1)?;
    let (kind, x) = m.iter().next()?;
    let index = |x: &Json| x.as_u64().filter(|k| *k < MAX_CHILDREN as u64).map(|k| k as usize);
    let state = match kind.as_str() {
        "child" => NodeState::Child(index(x)?),
        "parallel" => {
            let done = x.as_array().filter(|d| !d.is_empty() && d.len() <= MAX_PARALLEL)?;
            NodeState::Parallel(
                done.iter()
                    .map(|d| match d {
                        Json::Null => Some(None),
                        Json::Bool(b) => Some(Some(*b)),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?,
            )
        }
        // a repeat with no count runs until it fails, so its count may be any u32
        "count" => NodeState::Count(u32::try_from(x.as_u64()?).ok()?),
        "ready" => NodeState::Ready(x.as_u64()?.min(now.saturating_add(ticks(MAX_SECONDS)))),
        "started" => NodeState::Started(x.as_u64()?.min(now)),
        "goal" => {
            x.as_bool().filter(|b| *b)?;
            return Some(None);
        }
        "patrol" => {
            let p = x.as_array().filter(|p| p.len() == 2)?;
            // a route the world names may be longer than a tree's own list; a leg past its end
            // finishes the patrol
            let leg = usize::try_from(u32::try_from(p[0].as_u64()?).ok()?).ok()?;
            p[1].as_bool()?;
            NodeState::Patrol { leg, issued: false }
        }
        _ => return None,
    };
    Some(Some(state))
}

/// Runs the tree `tree` for one tick. `now_tick` counts ticks from the world's start; `budget`
/// is the nodes this tick may visit, shared by every brain the caller runs this tick. Returns the
/// tree's status and the intents it gave, in order.
///
/// Rules, where they are not obvious from the code:
/// - A tree that is not in `brains` fails.
/// - Every node visit takes one unit of `budget` first. With none left the visit is `Running`
///   and changes no state, so the next tick walks from the root to the same place.
/// - A node that finishes (success or failure) drops its own state and that of every node below
///   it, except a cooldown's ready tick.
/// - A walk nests at most [`MAX_DEPTH`] * 4 nodes, subtrees included. Past that a visit fails,
///   which also stops a subtree cycle in a set that was not validated.
pub fn tick(
    brains: &Brains,
    tree: &str,
    mind: &mut Mind,
    senses: &impl Senses,
    rng: &mut vox_art::Rng,
    now_tick: u64,
    budget: &mut u32,
) -> (Status, Vec<Intent>) {
    let Some(root) = brains.get(tree) else {
        return (Status::Failure, Vec::new());
    };
    let mut walker = Walker {
        brains,
        mind,
        senses,
        rng,
        now: now_tick,
        budget,
        frames: 0,
        intents: Vec::new(),
    };
    let mut path = Vec::new();
    let status = walker.visit(&root.root, &mut path);
    (status, walker.intents)
}

/// The generator for one agent's choices on one tick: the same world seed, agent and tick give
/// the same numbers, on every target.
pub fn seed(world_seed: u64, agent: u32, tick: u64) -> vox_art::Rng {
    let mut z = world_seed
        ^ u64::from(agent).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ tick.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    vox_art::Rng::new(z ^ (z >> 31))
}

/// Seconds as whole ticks. Seconds are checked to 0..=3600 by the parser.
fn ticks(seconds: f64) -> u64 {
    (seconds * TICKS_PER_SECOND).round() as u64
}

/// One tick's walk over a tree.
struct Walker<'a, S: Senses> {
    brains: &'a Brains,
    mind: &'a mut Mind,
    senses: &'a S,
    rng: &'a mut vox_art::Rng,
    now: u64,
    budget: &'a mut u32,
    /// Nodes on the walk's stack, subtrees included.
    frames: usize,
    intents: Vec<Intent>,
}

impl<'a, S: Senses> Walker<'a, S> {
    /// Takes one unit of budget. False when none is left.
    fn take(&mut self) -> bool {
        if *self.budget == 0 {
            return false;
        }
        *self.budget -= 1;
        true
    }

    /// One node visit: the budget unit, the node's step, and the drop of its state on a finish.
    fn visit(&mut self, node: &'a Node, path: &mut Vec<u16>) -> Status {
        if !self.take() {
            return Status::Running;
        }
        let status = if path.len() > MAX_PATH || self.frames >= MAX_PATH {
            Status::Failure
        } else {
            self.frames += 1;
            let status = self.step(node, path);
            self.frames -= 1;
            status
        };
        if status != Status::Running {
            self.clear(path);
        }
        status
    }

    fn step(&mut self, node: &'a Node, path: &mut Vec<u16>) -> Status {
        match node {
            Node::Sequence(kids) => self.sequence(kids, path),
            Node::Selector(kids) => self.selector(kids, path),
            Node::Parallel { children, need } => self.parallel(children, *need, path),
            Node::Random { children, weights } => self.random(children, weights.as_deref(), path),
            Node::Utility(options) => self.utility(options, path),
            Node::Invert(inner) => match self.run_child(inner, path, 0) {
                Status::Success => Status::Failure,
                Status::Failure => Status::Success,
                Status::Running => Status::Running,
            },
            Node::Succeed(inner) => match self.run_child(inner, path, 0) {
                Status::Failure => Status::Success,
                other => other,
            },
            Node::Repeat { times, node: inner } => self.repeat(*times, inner, path),
            Node::Cooldown { seconds, node: inner } => self.cooldown(*seconds, inner, path),
            Node::Timeout { seconds, node: inner } => self.timeout(*seconds, inner, path),
            Node::Guard { condition, node: inner } => {
                if self.cond_holds(condition) {
                    self.run_child(inner, path, 0)
                } else {
                    Status::Failure
                }
            }
            Node::Sense(sense) => {
                if self.sense_holds(sense) {
                    Status::Success
                } else {
                    Status::Failure
                }
            }
            Node::MoveTo(target) => {
                let first = self.target_cell(target).map(Intent::Goal);
                self.goal(path, first)
            }
            Node::Wander(radius) => self.goal(path, Some(Intent::Wander { radius: *radius })),
            Node::ReturnHome => self.goal(path, Some(Intent::Home)),
            Node::Flee { who, distance } => {
                let first = self.who_player(who).map(|from| Intent::Flee { from, distance: *distance });
                self.goal(path, first)
            }
            Node::Patrol(patrol) => self.patrol(patrol, path),
            Node::Follow { who, distance } => match self.who_player(who) {
                // Follow is never done on its own: it runs while the player is there.
                Some(player) => {
                    self.intents.push(Intent::Follow { player, distance: *distance });
                    Status::Running
                }
                None => Status::Failure,
            },
            Node::Face(facing) => {
                let cell = match facing {
                    Facing::NearestPlayer => {
                        self.senses.player_near(MAX_RADIUS_M).and_then(|p| self.senses.player_cell(p))
                    }
                    Facing::Target(target) => self.target_cell(target),
                };
                match cell {
                    Some(c) => self.fire(Intent::Face(c)),
                    None => Status::Failure,
                }
            }
            Node::Wait(seconds) => self.wait(*seconds, path),
            Node::Animate(name) => self.fire(Intent::Animate(name.clone())),
            Node::Emote(name) => self.fire(Intent::Emote(name.clone())),
            Node::Say(line) => self.fire(Intent::Say(line.clone())),
            Node::Strike(reach) => self.fire(Intent::Strike(*reach)),
            Node::Place { at, block } => match self.target_cell(at) {
                Some(cell) => self.fire(Intent::Place { cell, block: block.clone() }),
                None => Status::Failure,
            },
            Node::UseProp(prop) => self.fire(Intent::UseProp(*prop)),
            Node::Set { key, value } => self.write_key(key, value),
            Node::Subtree(id) => {
                // The tree's root runs under this node's own path, so the same tree used in two
                // places keeps two states.
                let brains = self.brains;
                match brains.get(id) {
                    Some(tree) => self.visit(&tree.root, path),
                    None => Status::Failure,
                }
            }
        }
    }

    /// Runs the children in order, from the one that was running. Success needs them all.
    fn sequence(&mut self, kids: &'a [Node], path: &mut Vec<u16>) -> Status {
        let start = self.child_at(path).unwrap_or(0);
        for (k, kid) in kids.iter().enumerate().skip(start) {
            match self.run_child(kid, path, k) {
                Status::Success => {}
                Status::Failure => return Status::Failure,
                Status::Running => {
                    self.set(path, NodeState::Child(k));
                    return Status::Running;
                }
            }
        }
        Status::Success
    }

    /// Runs the first child that succeeds. While a child runs, the guards before it are run
    /// every tick, so a selector reacts to what it was guarding against. A guard takes over only
    /// if it does not fail (its condition held and its child did not fail at once); only then is
    /// the running child aborted. Running the guard itself, rather than checking its condition
    /// and running it after, reads the condition once, so a `chance` draws once.
    fn selector(&mut self, kids: &'a [Node], path: &mut Vec<u16>) -> Status {
        let mut start = 0;
        if let Some(running) = self.child_at(path) {
            start = running;
            for (j, kid) in kids.iter().enumerate().take(running) {
                if !matches!(kid, Node::Guard { .. }) {
                    continue;
                }
                // With no budget the guard's visit would say Running without looking: that must
                // not count as taking over.
                if *self.budget == 0 {
                    return Status::Running;
                }
                match self.run_child(kid, path, j) {
                    Status::Failure => {}
                    status => {
                        self.clear_child(path, running);
                        if status == Status::Running {
                            self.set(path, NodeState::Child(j));
                        }
                        return status;
                    }
                }
            }
        }
        for (k, kid) in kids.iter().enumerate().skip(start) {
            match self.run_child(kid, path, k) {
                Status::Failure => {}
                Status::Success => return Status::Success,
                Status::Running => {
                    self.set(path, NodeState::Child(k));
                    return Status::Running;
                }
            }
        }
        Status::Failure
    }

    /// Ticks every child not yet finished, each tick. Success once `need` have succeeded; failure
    /// once `need` can no longer be reached.
    fn parallel(&mut self, kids: &'a [Node], need: Option<usize>, path: &mut Vec<u16>) -> Status {
        let n = kids.len();
        let mut done = self
            .done_at(path)
            .filter(|d| d.len() == n)
            .unwrap_or_else(|| vec![None; n]);
        for (k, kid) in kids.iter().enumerate() {
            if done[k].is_none() {
                match self.run_child(kid, path, k) {
                    Status::Success => done[k] = Some(true),
                    Status::Failure => done[k] = Some(false),
                    Status::Running => {}
                }
            }
        }
        let need = need.unwrap_or(n);
        let ok = done.iter().filter(|d| **d == Some(true)).count();
        let bad = done.iter().filter(|d| **d == Some(false)).count();
        if ok >= need {
            Status::Success
        } else if n - bad < need {
            Status::Failure
        } else {
            self.set(path, NodeState::Parallel(done));
            Status::Running
        }
    }

    /// Picks one child on entry (weighted, or equally) and keeps the pick until it finishes.
    fn random(&mut self, kids: &'a [Node], weights: Option<&[f64]>, path: &mut Vec<u16>) -> Status {
        let pick = match self.child_at(path) {
            Some(pick) => pick,
            None => self.draw(kids.len(), weights),
        };
        let Some(kid) = kids.get(pick) else {
            return Status::Failure;
        };
        let status = self.run_child(kid, path, pick);
        if status == Status::Running {
            self.set(path, NodeState::Child(pick));
        }
        status
    }

    /// A weighted pick: a point along the running sum of the weights, from the generator.
    fn draw(&mut self, n: usize, weights: Option<&[f64]>) -> usize {
        let weight = |i: usize| weights.map_or(1.0, |w| w.get(i).copied().unwrap_or(1.0));
        let total: f64 = (0..n).map(weight).sum();
        let x = f64::from(self.rng.unit()) * total;
        let mut acc = 0.0;
        for i in 0..n {
            acc += weight(i);
            if x < acc {
                return i;
            }
        }
        n.saturating_sub(1)
    }

    /// Scores every option each tick and runs the best. The running option is kept unless
    /// another scores more than 1.1 times its score (hysteresis); ties go to the lower index.
    fn utility(&mut self, options: &'a [UtilityOption], path: &mut Vec<u16>) -> Status {
        if options.is_empty() {
            return Status::Failure;
        }
        let scores: Vec<f64> = options.iter().map(|o| self.score(o)).collect();
        let mut best = 0;
        for (i, s) in scores.iter().enumerate() {
            if *s > scores[best] {
                best = i;
            }
        }
        let previous = self.child_at(path);
        let chosen = match previous {
            Some(cur) if cur < options.len() && scores[best] <= scores[cur] * 1.1 => cur,
            _ => best,
        };
        if let Some(cur) = previous.filter(|cur| *cur != chosen) {
            self.clear_child(path, cur);
        }
        let status = self.run_child(options[chosen].node.as_ref(), path, chosen);
        if status == Status::Running {
            self.set(path, NodeState::Child(chosen));
        }
        status
    }

    /// The mean over the option's curves of its blackboard value scaled to 0..1. A missing or
    /// non-number value scores 0 on its curve.
    fn score(&self, option: &UtilityOption) -> f64 {
        if option.score.is_empty() {
            return 0.0;
        }
        let sum: f64 = option
            .score
            .iter()
            .map(|c| match self.mind.blackboard.get(&c.key) {
                Some(Value::Num(x)) => ((x - c.lo) / (c.hi - c.lo)).clamp(0.0, 1.0),
                _ => 0.0,
            })
            .sum();
        sum / option.score.len() as f64
    }

    /// Runs the child `inner` up to `times` times (0: until it fails). The count is kept between
    /// ticks; the next run starts on the next tick, never within this one.
    fn repeat(&mut self, times: u32, inner: &'a Node, path: &mut Vec<u16>) -> Status {
        let count = self.count_at(path);
        match self.run_child(inner, path, 0) {
            Status::Success => {
                let count = count.saturating_add(1);
                if times > 0 && count == times {
                    Status::Success
                } else {
                    self.set(path, NodeState::Count(count));
                    Status::Running
                }
            }
            Status::Failure => {
                if times == 0 {
                    Status::Success
                } else {
                    Status::Failure
                }
            }
            Status::Running => {
                self.set(path, NodeState::Count(count));
                Status::Running
            }
        }
    }

    /// Fails without visiting the child while cooling down; when the child finishes, the cooldown
    /// starts. The ready tick is kept when the node finishes (see `clear`).
    fn cooldown(&mut self, seconds: f64, inner: &'a Node, path: &mut Vec<u16>) -> Status {
        if self.ready_at(path).is_some_and(|ready| self.now < ready) {
            return Status::Failure;
        }
        let status = self.run_child(inner, path, 0);
        if status != Status::Running {
            let ready = self.now.saturating_add(ticks(seconds));
            self.set(path, NodeState::Ready(ready));
        }
        status
    }

    /// Fails once `seconds` have passed since the node began, aborting the child.
    fn timeout(&mut self, seconds: f64, inner: &'a Node, path: &mut Vec<u16>) -> Status {
        let start = match self.started_at(path) {
            Some(start) => start,
            None => {
                let now = self.now;
                self.set(path, NodeState::Started(now));
                now
            }
        };
        if self.now.saturating_sub(start) >= ticks(seconds) {
            // Failure clears the node and everything below, which aborts the child.
            return Status::Failure;
        }
        self.run_child(inner, path, 0)
    }

    /// Walks the patrol's cells in order, one goal each. A route the world does not know, or an
    /// empty one, fails.
    fn patrol(&mut self, patrol: &'a Patrol, path: &[u16]) -> Status {
        let cells: Cow<'a, [Cell]> = match patrol {
            Patrol::Cells(cells) => Cow::Borrowed(cells.as_slice()),
            Patrol::Route(name) => match self.senses.route(name) {
                Some(route) if !route.is_empty() => Cow::Owned(route),
                _ => return Status::Failure,
            },
        };
        let (mut leg, mut issued) = self.patrol_at(path).unwrap_or((0, false));
        loop {
            if leg >= cells.len() {
                return Status::Success;
            }
            if !issued {
                self.intents.push(Intent::Goal(cells[leg]));
                self.set(path, NodeState::Patrol { leg, issued: true });
                return Status::Running;
            }
            match self.senses.goal_done() {
                None => return Status::Running,
                Some(false) => return Status::Failure,
                Some(true) => {
                    leg += 1;
                    issued = false;
                }
            }
        }
    }

    /// A goal action. On its first tick it issues `first` (None: the goal cannot be named, so it
    /// fails) and runs; after that it reads the movement layer's answer.
    fn goal(&mut self, path: &[u16], first: Option<Intent>) -> Status {
        if self.has_goal(path) {
            return match self.senses.goal_done() {
                None => Status::Running,
                Some(true) => Status::Success,
                Some(false) => Status::Failure,
            };
        }
        match first {
            Some(intent) => {
                self.intents.push(intent);
                self.set(path, NodeState::Goal);
                Status::Running
            }
            None => Status::Failure,
        }
    }

    /// Runs for `seconds`: the intent on entry, then success once the time has passed.
    fn wait(&mut self, seconds: f64, path: &[u16]) -> Status {
        let start = match self.started_at(path) {
            Some(start) => start,
            None => {
                self.intents.push(Intent::Wait);
                let now = self.now;
                self.set(path, NodeState::Started(now));
                now
            }
        };
        if self.now.saturating_sub(start) >= ticks(seconds) {
            Status::Success
        } else {
            Status::Running
        }
    }

    /// Writes the blackboard. A new key past the cap fails, and so does a write that would take
    /// the blackboard past the trigger state rule's [`MAX_STATE`] bytes, so every blackboard a
    /// brain makes can be saved and read back ([`Mind::from_json`]).
    fn write_key(&mut self, key: &str, value: &Value) -> Status {
        if !self.mind.blackboard.contains_key(key) && self.mind.blackboard.len() >= MAX_STATE_KEYS {
            return Status::Failure;
        }
        let old = self.mind.blackboard.insert(key.to_string(), value.clone());
        if bb_json(&self.mind.blackboard).to_string().len() > MAX_STATE {
            match old {
                Some(v) => self.mind.blackboard.insert(key.to_string(), v),
                None => self.mind.blackboard.remove(key),
            };
            return Status::Failure;
        }
        Status::Success
    }

    /// An action that only shows its intent.
    fn fire(&mut self, intent: Intent) -> Status {
        self.intents.push(intent);
        Status::Success
    }

    /// Runs the child at `index` of the node at `path`.
    fn run_child(&mut self, node: &'a Node, path: &mut Vec<u16>, index: usize) -> Status {
        // A node has at most 16 children, so the index fits in a u16.
        path.push(index as u16);
        let status = self.visit(node, path);
        path.pop();
        status
    }

    /// Drops the state of the node at `path` and of every node below it. The one state kept is a
    /// cooldown's ready tick: how long the agent has been resting, which a parent finishing must
    /// not reset.
    fn clear(&mut self, path: &[u16]) {
        self.mind
            .states
            .retain(|key, state| !key.starts_with(path) || matches!(state, NodeState::Ready(_)));
    }

    fn clear_child(&mut self, path: &[u16], index: usize) {
        let mut child = path.to_vec();
        child.push(index as u16);
        self.clear(&child);
    }

    fn set(&mut self, path: &[u16], state: NodeState) {
        self.mind.states.insert(path.to_vec(), state);
    }

    fn child_at(&self, path: &[u16]) -> Option<usize> {
        match self.mind.states.get(path) {
            Some(NodeState::Child(k)) => Some(*k),
            _ => None,
        }
    }

    fn done_at(&self, path: &[u16]) -> Option<Vec<Option<bool>>> {
        match self.mind.states.get(path) {
            Some(NodeState::Parallel(done)) => Some(done.clone()),
            _ => None,
        }
    }

    fn count_at(&self, path: &[u16]) -> u32 {
        match self.mind.states.get(path) {
            Some(NodeState::Count(c)) => *c,
            _ => 0,
        }
    }

    fn ready_at(&self, path: &[u16]) -> Option<u64> {
        match self.mind.states.get(path) {
            Some(NodeState::Ready(t)) => Some(*t),
            _ => None,
        }
    }

    fn started_at(&self, path: &[u16]) -> Option<u64> {
        match self.mind.states.get(path) {
            Some(NodeState::Started(t)) => Some(*t),
            _ => None,
        }
    }

    fn patrol_at(&self, path: &[u16]) -> Option<(usize, bool)> {
        match self.mind.states.get(path) {
            Some(NodeState::Patrol { leg, issued }) => Some((*leg, *issued)),
            _ => None,
        }
    }

    fn has_goal(&self, path: &[u16]) -> bool {
        matches!(self.mind.states.get(path), Some(NodeState::Goal))
    }

    /// Every sense of the condition holds.
    fn cond_holds(&mut self, cond: &Condition) -> bool {
        cond.0.iter().all(|sense| self.sense_holds(sense))
    }

    fn sense_holds(&mut self, sense: &Sense) -> bool {
        match sense {
            Sense::PlayerNear(r) => self.senses.player_near(*r).is_some(),
            Sense::PlayerInSight(r) => self.senses.player_in_sight(*r).is_some(),
            Sense::At { target, r } => match self.target_cell(target) {
                Some(cell) => {
                    // The largest axis distance, in cells (blocks), against the radius in metres.
                    let here = self.senses.here();
                    let d = (0..3)
                        .map(|a| (i64::from(cell[a]) - i64::from(here[a])).abs())
                        .max()
                        .unwrap_or(0);
                    d as f32 <= crate::in_blocks(*r as f32)
                }
                None => false,
            },
            Sense::TimeOfDay { from, to } => {
                let t = self.senses.time_of_day();
                // From a later hour than to, the window wraps past midnight.
                if from <= to {
                    *from <= t && t < *to
                } else {
                    t >= *from || t < *to
                }
            }
            Sense::Blackboard { key, op, value } => compare(self.mind.blackboard.get(key), *op, value),
            // One draw per check, from the generator.
            Sense::Chance(p) => f64::from(self.rng.unit()) < *p,
            Sense::PropState { prop, state } => self.senses.prop_state(*prop) == Some(*state),
            Sense::HealthBelow(n) => self.senses.health().is_some_and(|h| h < *n),
            Sense::Stuck => self.senses.stuck(),
        }
    }

    /// A cell for a target: a cell as it is, a named place, or the place a blackboard key names.
    fn target_cell(&self, target: &Target) -> Option<Cell> {
        match target {
            Target::Cell(c) => Some(*c),
            Target::Place(name) => self.senses.place(name),
            Target::Key(key) => match self.mind.blackboard.get(key) {
                Some(Value::Str(name)) => self.senses.place(name).or_else(|| crate::nav::cell_text(name)),
                _ => None,
            },
        }
    }

    /// The player a `who` names, if that player is in the world with a cell. A blackboard key
    /// must hold a whole number from 0 to u32::MAX.
    fn who_player(&self, who: &Who) -> Option<PlayerId> {
        let p = match who {
            Who::NearestPlayer => self.senses.player_near(MAX_RADIUS_M)?,
            Who::Key(key) => match self.mind.blackboard.get(key) {
                Some(&Value::Num(x)) if x.fract() == 0.0 && x >= 0.0 && x <= f64::from(u32::MAX) => x as u32,
                _ => return None,
            },
        };
        self.senses.player_cell(p).map(|_| p)
    }
}

/// A blackboard comparison. A missing key is false. Numbers compare with every op; booleans and
/// strings only with == and !=; values of different types are not equal.
fn compare(have: Option<&Value>, op: Op, want: &Value) -> bool {
    let Some(have) = have else {
        return false;
    };
    let eq = |same: bool| match op {
        Op::Eq => same,
        Op::Ne => !same,
        _ => false,
    };
    match (have, want) {
        (Value::Num(a), Value::Num(b)) => match op {
            Op::Eq => a == b,
            Op::Ne => a != b,
            Op::Lt => a < b,
            Op::Le => a <= b,
            Op::Gt => a > b,
            Op::Ge => a >= b,
        },
        (Value::Bool(a), Value::Bool(b)) => eq(a == b),
        (Value::Str(a), Value::Str(b)) => eq(a == b),
        _ => eq(false),
    }
}

#[cfg(test)]
mod tests;
