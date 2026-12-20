//! A mind saved and loaded as untrusted JSON, and the blackboard comparison the walker uses. Moved
//! out of `brain.rs` unchanged to keep it under its line budget.

use super::*;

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
pub(super) fn bb_json(blackboard: &BTreeMap<String, Value>) -> Json {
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

/// A blackboard comparison. A missing key is false. Numbers compare with every op; booleans and
/// strings only with == and !=; values of different types are not equal.
pub(super) fn compare(have: Option<&Value>, op: Op, want: &Value) -> bool {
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
