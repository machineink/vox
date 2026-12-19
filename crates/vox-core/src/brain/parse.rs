//! The small readers a tree file's parser shares: targets, cells, names, keys, ranges. Moved out of
//! `brain.rs` unchanged to keep it under its line budget.

use super::*;

/// Reads a target: a cell, or `"@key"`.
pub(super) fn target(v: &Json, path: &str) -> Result<Target, String> {
    if let Some(s) = v.as_str() {
        return Ok(match s.strip_prefix('@') {
            Some(k) => Target::Key(key_str(k, path)?),
            None => Target::Place(name(v, path)?),
        });
    }
    Ok(Target::Cell(cell(v, path)?))
}

/// Reads `"nearest_player"` or `"@key"`.
pub(super) fn who(v: &Json, path: &str) -> Result<Who, String> {
    if v.as_str() == Some("nearest_player") {
        return Ok(Who::NearestPlayer);
    }
    match v.as_str().and_then(|s| s.strip_prefix('@')) {
        Some(k) => Ok(Who::Key(key_str(k, path)?)),
        None => Err(format!("{path}: expected \"nearest_player\" or \"@key\"")),
    }
}

/// Reads what a face node turns to: `"nearest_player"`, or a target.
pub(super) fn facing(v: &Json, path: &str) -> Result<Facing, String> {
    if v.as_str() == Some("nearest_player") {
        Ok(Facing::NearestPlayer)
    } else {
        Ok(Facing::Target(target(v, path)?))
    }
}

/// Reads a cell: three integers, each within [`MAX_TRIGGER_COORD`] of the origin.
pub(super) fn cell(v: &Json, path: &str) -> Result<[i32; 3], String> {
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
pub(super) fn distance(map: &Map<String, Json>, default: f64, path: &str) -> Result<f64, String> {
    match map.get("distance") {
        None => Ok(default),
        Some(d) => in_range(d, path, 0.0, MAX_DISTANCE_M),
    }
}

/// Reads a blackboard value: a boolean, a finite number, or a string of at most
/// [`MAX_STATE_STR`] bytes.
pub(super) fn bb_value(v: &Json, path: &str) -> Result<Value, String> {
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
pub(super) fn name(v: &Json, path: &str) -> Result<String, String> {
    name_str(v.as_str().ok_or_else(|| format!("{path}: expected a name"))?, path)
}

pub(super) fn name_str(s: &str, path: &str) -> Result<String, String> {
    if (1..=MAX_NAME).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') {
        Ok(s.to_string())
    } else {
        Err(format!("{path}: a name is 1 to {MAX_NAME} of a-z, 0-9 and _"))
    }
}

/// A blackboard key: a Luau identifier of at most [`MAX_FUNC`] characters.
pub(super) fn key_of(v: &Json, path: &str) -> Result<String, String> {
    key_str(v.as_str().ok_or_else(|| format!("{path}: expected a blackboard key"))?, path)
}

pub(super) fn key_str(s: &str, path: &str) -> Result<String, String> {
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
pub(super) fn field<'a>(m: &'a Map<String, Json>, k: &str, path: &str) -> Result<&'a Json, String> {
    m.get(k).ok_or_else(|| format!("{path}: missing {k:?}"))
}

/// A JSON list of between `lo` and `hi` items.
pub(super) fn list<'a>(v: &'a Json, lo: usize, hi: usize, path: &str) -> Result<&'a [Json], String> {
    let items = v.as_array().map(Vec::as_slice).ok_or_else(|| format!("{path}: expected a list"))?;
    if (lo..=hi).contains(&items.len()) {
        Ok(items)
    } else {
        Err(format!("{path}: a list of {lo} to {hi} items"))
    }
}

/// A finite JSON number. serde_json already refuses numbers out of `f64` range, but a NaN can
/// never come from JSON, so this is the one place the finite rule is checked.
pub(super) fn finite(v: &Json, path: &str) -> Result<f64, String> {
    v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| format!("{path}: expected a finite number"))
}

/// A finite number from `lo` to `hi`, both included.
pub(super) fn in_range(v: &Json, path: &str, lo: f64, hi: f64) -> Result<f64, String> {
    let x = finite(v, path)?;
    if (lo..=hi).contains(&x) {
        Ok(x)
    } else {
        Err(format!("{path}: must be from {lo} to {hi}"))
    }
}

/// A finite number above zero and at most `hi`.
pub(super) fn positive_to(v: &Json, path: &str, hi: f64) -> Result<f64, String> {
    let x = finite(v, path)?;
    if x > 0.0 && x <= hi {
        Ok(x)
    } else {
        Err(format!("{path}: must be above 0 and at most {hi}"))
    }
}

/// An integer from `lo` to `hi`, both included, as the type `T`.
pub(super) fn int_in<T: TryFrom<i64>>(v: &Json, path: &str, lo: i64, hi: i64) -> Result<T, String> {
    let n = v
        .as_i64()
        .filter(|n| (lo..=hi).contains(n))
        .ok_or_else(|| format!("{path}: expected an integer from {lo} to {hi}"))?;
    T::try_from(n).map_err(|_| format!("{path}: integer out of range"))
}

// ---- The interpreter -------------------------------------------------------------------------
