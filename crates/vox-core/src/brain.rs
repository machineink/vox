//! Behaviour trees as data (docs/design/ai-navigation.md, section 2). A brain is a tree of nodes
//! that each return success, failure or running. This module reads a tree file's JSON into typed
//! values, refusing anything outside the grammar, and checks a set of trees together: every
//! subtree resolves, no subtree cycles, and the depth counted through subtrees stays bounded.
//! Running a tree is the interpreter's job. The checks here are the same wherever a pack is
//! loaded (the server, `vox-pack`, the directory), so they live in one place.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json};

use crate::trigger::{MAX_FUNC, MAX_STATE_STR, MAX_TRIGGER_COORD};

/// Most bytes in a tree file's text. Refused before it is parsed.
pub const MAX_TREE_BYTES: usize = 64 * 1024;
/// Deepest a tree may nest, the root being level 1. Refused while walking, so a deep file
/// cannot overflow the stack.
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
/// Largest radius, in metres.
pub const MAX_RADIUS_M: f64 = 64.0;
/// Largest follow or flee distance, in metres.
pub const MAX_DISTANCE_M: f64 = 64.0;
/// Longest a timed node may name, in seconds.
pub const MAX_SECONDS: f64 = 3600.0;
/// Most characters in a brain, line, animation, emote or route name.
pub const MAX_NAME: usize = 32;
/// Highest state a `prop_state` sense may name.
pub const MAX_PROP_STATE: i64 = 7;
/// Highest health a `health_below` sense may name.
pub const MAX_HEALTH: i64 = 20;

/// Every node kind in version 1. A kind outside this list is refused, so a pack cannot fake
/// one with `script` (the list grows only with code).
const KINDS: &[&str] = &[
    "sequence", "selector", "parallel", "random", "utility", "invert", "succeed", "repeat",
    "cooldown", "timeout", "guard", "player_near", "player_in_sight", "at", "time_of_day",
    "blackboard", "chance", "prop_state", "health_below", "stuck", "move_to", "wander", "patrol",
    "follow", "flee", "return_home", "face", "wait", "animate", "emote", "say", "set", "use_prop",
    "subtree",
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
fn is_key(s: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_text(id: &str, root: &str) -> String {
        format!(r#"{{"brain":"{id}","version":1,"root":{root}}}"#)
    }

    fn parse_root(root: &str) -> Result<Tree, String> {
        Tree::parse(&tree_text("t", root))
    }

    /// `inner` wrapped in `n` invert nodes.
    fn wrap_n(n: usize, inner: &str) -> String {
        let mut s = inner.to_string();
        for _ in 0..n {
            s = format!(r#"{{"invert":{s}}}"#);
        }
        s
    }

    /// Trees t0..t(n-1), each 15 inverts deep. Each names the next as a subtree, so the chain
    /// nests 16 levels per tree when inlined.
    fn chain(n: usize) -> Brains {
        let mut b = Brains::new();
        for i in 0..n {
            let leaf = if i + 1 < n { format!(r#"{{"subtree":"t{}"}}"#, i + 1) } else { r#"{"wait":1}"#.to_string() };
            let root = wrap_n(15, &leaf);
            b.insert(Tree::parse(&tree_text(&format!("t{i}"), &root)).unwrap()).unwrap();
        }
        b
    }

    const GUARD_TREE: &str = r#"{ "brain": "guard", "version": 1,
      "root": { "selector": [
        { "guard": { "player_near": 6, "blackboard": ["hostile", "==", true] },
          "do": { "sequence": [ { "say": "halt" }, { "follow": "nearest_player", "distance": 2 } ] } },
        { "sequence": [ { "time_of_day": [20, 6] }, { "move_to": "@post" }, { "wait": 30 } ] },
        { "patrol": "market_round" } ] } }"#;

    #[test]
    fn guard_tree_parses_to_its_shape() {
        let tree = Tree::parse(GUARD_TREE).unwrap();
        assert_eq!(tree.id, "guard");
        assert_eq!(tree.version, 1);
        let Node::Selector(kids) = &tree.root else { panic!("the root is a selector") };
        assert_eq!(kids.len(), 3);
        let Node::Guard { condition, node } = &kids[0] else { panic!("the first child is a guard") };
        assert_eq!(condition.0.len(), 2);
        assert!(condition.0.contains(&Sense::PlayerNear(6.0)));
        assert!(condition.0.contains(&Sense::Blackboard { key: "hostile".into(), op: Op::Eq, value: Value::Bool(true) }));
        assert_eq!(
            **node,
            Node::Sequence(vec![Node::Say("halt".into()), Node::Follow { who: Who::NearestPlayer, distance: 2.0 }])
        );
        assert_eq!(
            kids[1],
            Node::Sequence(vec![
                Node::Sense(Sense::TimeOfDay { from: 20.0, to: 6.0 }),
                Node::MoveTo(Target::Key("post".into())),
                Node::Wait(30.0),
            ])
        );
        assert_eq!(kids[2], Node::Patrol(Patrol::Route("market_round".into())));
    }

    #[test]
    fn guard_tree_validates_in_a_set() {
        let mut b = Brains::new();
        b.insert(Tree::parse(GUARD_TREE).unwrap()).unwrap();
        assert!(b.validate().is_ok());
        assert!(b.get("guard").is_some());
    }

    #[test]
    fn composites_and_actions_parse() {
        let texts = [
            r#"{"parallel":[{"wait":1},{"wait":2}],"need":1}"#,
            r#"{"random":[{"wait":1},{"wait":2}],"weights":[1,3]}"#,
            r#"{"utility":[{"do":{"wait":1},"score":[{"key":"hunger","lo":0,"hi":10}]}]}"#,
            r#"{"repeat":{"wait":1},"times":3}"#,
            r#"{"cooldown":5,"do":{"wait":1}}"#,
            r#"{"at":"@post","r":2}"#,
            r#"{"prop_state":{"prop":4294967295,"state":7}}"#,
            r#"{"health_below":20}"#,
            r#"{"set":["hostile",true]}"#,
            r#"{"patrol":[[1,2,3],[4,5,6]]}"#,
            r#"{"follow":"@leader","distance":0}"#,
            r#"{"face":"nearest_player"}"#,
            r#"{"stuck":true}"#,
            r#"{"return_home":true}"#,
            r#"{"use_prop":12}"#,
            r#"{"subtree":"guard"}"#,
        ];
        for text in texts {
            assert!(parse_root(text).is_ok(), "should parse: {text}");
        }
    }

    #[test]
    fn unknown_kind_is_refused() {
        let err = parse_root(r#"{"memory":{"flag":"x"}}"#).unwrap_err();
        assert!(err.contains("no known node kind"), "{err}");
        assert!(parse_root(r#"{"script":"f"}"#).is_err());
        assert!(parse_root(r#"{"attack":1}"#).is_err());
    }

    #[test]
    fn unknown_extra_key_is_refused() {
        let err = parse_root(r#"{"wander":3,"speed":2}"#).unwrap_err();
        assert!(err.contains("unknown key"), "{err}");
    }

    #[test]
    fn two_kind_keys_are_refused() {
        let err = parse_root(r#"{"wait":1,"say":"a"}"#).unwrap_err();
        assert!(err.contains("two kind keys"), "{err}");
    }

    #[test]
    fn too_many_children_are_refused() {
        let kids = vec![r#"{"wait":1}"#; 17].join(",");
        assert!(parse_root(&format!(r#"{{"sequence":[{kids}]}}"#)).is_err());
    }

    #[test]
    fn radius_of_zero_or_65_is_refused() {
        assert!(parse_root(r#"{"wander":0}"#).is_err());
        assert!(parse_root(r#"{"wander":65}"#).is_err());
        assert!(parse_root(r#"{"wander":64}"#).is_ok());
    }

    #[test]
    fn infinite_number_is_refused() {
        // serde_json reads 1e400 as out of range, so it never reaches the finite check.
        assert!(parse_root(r#"{"wait":1e400}"#).is_err());
    }

    #[test]
    fn seconds_over_an_hour_are_refused() {
        assert!(parse_root(r#"{"wait":3601}"#).is_err());
        assert!(parse_root(r#"{"wait":3600}"#).is_ok());
    }

    #[test]
    fn cell_past_the_world_limit_is_refused() {
        let past = MAX_TRIGGER_COORD + 1;
        assert!(parse_root(&format!(r#"{{"move_to":[{past},0,0]}}"#)).is_err());
    }

    #[test]
    fn bad_key_name_is_refused() {
        assert!(parse_root(r#"{"set":["Bad-Key",1]}"#).is_err());
        assert!(parse_root(r#"{"set":["1st",1]}"#).is_err());
    }

    #[test]
    fn less_than_with_a_string_is_refused() {
        let err = parse_root(r#"{"guard":{"blackboard":["x","<","s"]},"do":{"wait":1}}"#).unwrap_err();
        assert!(err.contains("numbers only"), "{err}");
    }

    #[test]
    fn depth_is_capped_at_sixteen() {
        // The root is level 1: 15 inverts over a wait put the wait at level 16, which is fine.
        assert!(parse_root(&wrap_n(15, r#"{"wait":1}"#)).is_ok());
        assert!(parse_root(&wrap_n(16, r#"{"wait":1}"#)).is_err());
    }

    #[test]
    fn more_than_256_nodes_are_refused() {
        // 1 root, 16 sequences of 16 waits: 273 nodes, and a sequence takes at most 16 children.
        let leaves = vec![r#"{"wait":1}"#; 16].join(",");
        let seq = format!(r#"{{"sequence":[{leaves}]}}"#);
        let root = format!(r#"{{"sequence":[{}]}}"#, vec![seq; 16].join(","));
        let err = parse_root(&root).unwrap_err();
        assert!(err.contains("nodes"), "{err}");
    }

    #[test]
    fn text_over_64_kib_is_refused_before_parsing() {
        let text = format!(r#"{{"brain":"t","version":1,"root":{{"wait":1}},"pad":"{}"}}"#, "x".repeat(MAX_TREE_BYTES));
        let err = Tree::parse(&text).unwrap_err();
        assert!(err.contains("65536"), "{err}");
    }

    #[test]
    fn guard_without_do_is_refused() {
        let err = parse_root(r#"{"guard":{"stuck":true}}"#).unwrap_err();
        assert!(err.contains("\"do\""), "{err}");
    }

    #[test]
    fn subtree_to_a_missing_tree_is_refused() {
        let mut b = Brains::new();
        b.insert(Tree::parse(&tree_text("a", r#"{"subtree":"ghost"}"#)).unwrap()).unwrap();
        let err = b.validate().unwrap_err();
        assert!(err.contains("ghost"), "{err}");
    }

    #[test]
    fn subtree_cycle_is_refused() {
        let mut b = Brains::new();
        b.insert(Tree::parse(&tree_text("a", r#"{"subtree":"b"}"#)).unwrap()).unwrap();
        b.insert(Tree::parse(&tree_text("b", r#"{"subtree":"a"}"#)).unwrap()).unwrap();
        let err = b.validate().unwrap_err();
        assert!(err.contains("cycle"), "{err}");
    }

    #[test]
    fn subtrees_count_toward_depth() {
        // Four trees of 16 levels each, inlined, make 64 levels: the most allowed.
        assert!(chain(4).validate().is_ok());
        let err = chain(5).validate().unwrap_err();
        assert!(err.contains("levels"), "{err}");
    }

    #[test]
    fn sixty_fifth_tree_is_refused() {
        let mut b = Brains::new();
        for i in 0..MAX_TREES {
            b.insert(Tree::parse(&tree_text(&format!("t{i}"), r#"{"wait":1}"#)).unwrap()).unwrap();
        }
        let extra = Tree::parse(&tree_text("extra", r#"{"wait":1}"#)).unwrap();
        assert!(b.insert(extra).is_err());
    }

    #[test]
    fn duplicate_tree_id_is_refused() {
        let mut b = Brains::new();
        b.insert(Tree::parse(&tree_text("a", r#"{"wait":1}"#)).unwrap()).unwrap();
        assert!(b.insert(Tree::parse(&tree_text("a", r#"{"wait":2}"#)).unwrap()).is_err());
    }

    #[test]
    fn random_weights_are_checked() {
        let with = |w: &str| parse_root(&format!(r#"{{"random":[{{"wait":1}},{{"wait":2}}],"weights":{w}}}"#));
        assert!(with("[1, 3]").is_ok());
        assert!(with("[1]").is_err(), "one weight for two children");
        assert!(with("[0, 1]").is_err(), "a weight of 0");
        assert!(with("[1, 1001]").is_err(), "a weight over the cap");
    }

    #[test]
    fn parallel_need_is_checked_and_succeed_stays_a_decorator() {
        let with = |n: &str| parse_root(&format!(r#"{{"parallel":[{{"wait":1}},{{"wait":2}}],"need":{n}}}"#));
        assert!(with("2").is_ok());
        assert!(with("0").is_err());
        assert!(with("3").is_err(), "more than its children");
        assert!(matches!(parse_root(r#"{"succeed":{"wait":1}}"#).unwrap().root, Node::Succeed(_)));
        assert!(parse_root(r#"{"parallel":[{"wait":1}],"succeed":1}"#).is_err(), "succeed is a kind, not parallel's key");
    }

    /// Trees d0..d(n-1), each a selector naming the next tree twice: inlined, the tree doubles at
    /// every level, so a check without a memo would take 2^n steps.
    fn diamond(n: usize) -> Brains {
        let mut b = Brains::new();
        for i in 0..n {
            let root = if i + 1 < n {
                format!(r#"{{"selector":[{{"subtree":"d{0}"}},{{"subtree":"d{0}"}}]}}"#, i + 1)
            } else {
                r#"{"wait":1}"#.to_string()
            };
            b.insert(Tree::parse(&tree_text(&format!("d{i}"), &root)).unwrap()).unwrap();
        }
        b
    }

    #[test]
    fn move_to_takes_a_named_place() {
        assert_eq!(parse_root(r#"{"move_to":"market"}"#).unwrap().root, Node::MoveTo(Target::Place("market".into())));
        assert!(parse_root(r#"{"move_to":"Market"}"#).is_err(), "names are lower case");
        assert!(parse_root(r#"{"move_to":"@"}"#).is_err(), "an empty key");
    }

    #[test]
    fn repeat_times_and_hours_are_checked() {
        assert!(parse_root(r#"{"repeat":{"wait":1}}"#).is_ok(), "until failure");
        assert!(parse_root(r#"{"repeat":{"wait":1},"times":0}"#).is_err());
        assert!(parse_root(r#"{"repeat":{"wait":1},"times":1001}"#).is_err());
        let hours = |h: &str| parse_root(&format!(r#"{{"guard":{{"time_of_day":{h}}},"do":{{"wait":1}}}}"#));
        assert!(hours("[20, 6]").is_ok());
        assert!(hours("[0, 23.5]").is_ok());
        assert!(hours("[20, 24]").is_err());
        assert!(hours("[-1, 6]").is_err());
    }

    #[test]
    fn more_refusals() {
        let refused = [
            r#"{"patrol":[]}"#,
            r#"{"utility":[{"do":{"wait":1},"score":[{"key":"hunger","lo":5,"hi":5}]}]}"#,
            r#"{"utility":[{"do":{"wait":1},"score":[{"key":"hunger","lo":0,"hi":1,"x":2}]}]}"#,
            r#"{"guard":{"chance":1.5},"do":{"wait":1}}"#,
            r#"{"guard":{"player_near":4,"r":2},"do":{"wait":1}}"#,
            r#"{"guard":{"health_below":0},"do":{"wait":1}}"#,
        ];
        for text in refused {
            assert!(parse_root(text).is_err(), "{text}");
        }
        let long_patrol = format!(r#"{{"patrol":[{}]}}"#, vec!["[0,0,0]"; MAX_PATROL + 1].join(","));
        assert!(parse_root(&long_patrol).is_err());
        let full_patrol = format!(r#"{{"patrol":[{}]}}"#, vec!["[0,0,0]"; MAX_PATROL].join(","));
        assert!(parse_root(&full_patrol).is_ok());
    }

    #[test]
    fn shared_subtrees_are_checked_once() {
        assert!(diamond(20).validate().is_ok());
        let err = diamond(60).validate().unwrap_err();
        assert!(err.contains("levels"), "{err}");
    }
}
