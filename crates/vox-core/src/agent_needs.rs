//! Needs and moods of an agent (a def's `needs` and `moods`): numbers that rise with the game's
//! hours (hunger, tiredness, loneliness), and a mood name read from them. They live on the agent's
//! blackboard, so a brain scores them with utility curves, tests them with a `blackboard` sense and
//! resets them with a `set` once the need is met, and they are saved with the agent's mind.

use std::collections::BTreeMap;

use crate::brain::Value;

/// Most needs, and most mood rules, one def may have.
pub const MAX_NEEDS: usize = 8;
/// The top of a need: a need runs from 0 (met) to this.
pub const NEED_MAX: f64 = 100.0;
/// The blackboard key that holds the mood's name.
pub const MOOD_KEY: &str = "mood";
/// The mood when no rule holds.
pub const CALM: &str = "calm";

/// One need: its blackboard key, how much it rises each game hour, and where it starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    pub key: String,
    pub rise: f64,
    pub start: f64,
}

/// A mood rule: the mood `name` holds while need `key` is over `over`.
#[derive(Clone, Debug, PartialEq)]
pub struct MoodRule {
    pub name: String,
    pub key: String,
    pub over: f64,
}

/// A def's needs and mood rules (none for most).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Needs {
    pub needs: Vec<Need>,
    pub moods: Vec<MoodRule>,
}

impl Needs {
    /// Reads a def's `needs` (`{ "<key>": { "rise": per hour, "start": 0..100 } }`) and `moods`
    /// (`[ { "mood": name, "key": need, "over": 0..100 } ]`, the first that holds wins). A mood
    /// names a need the def has. `needs` and `moods` are each optional.
    pub fn parse(needs: Option<&serde_json::Value>, moods: Option<&serde_json::Value>, path: &str) -> Result<Needs, String> {
        let mut out = Needs::default();
        if let Some(n) = needs {
            let map = n.as_object().filter(|m| m.len() <= MAX_NEEDS).ok_or_else(|| format!("{path}.needs: an object of at most {MAX_NEEDS} needs"))?;
            for (key, v) in map {
                if !crate::brain::is_key(key) || key == MOOD_KEY {
                    return Err(format!("{path}.needs.{key}: a need is a blackboard key (not \"{MOOD_KEY}\")"));
                }
                let o = v.as_object().ok_or_else(|| format!("{path}.needs.{key}: expected {{rise, start}}"))?;
                if let Some(k) = o.keys().find(|k| !["rise", "start"].contains(&k.as_str())) {
                    return Err(format!("{path}.needs.{key}: unknown key \"{k}\""));
                }
                let num = |k: &str, lo: f64, hi: f64| -> Result<f64, String> {
                    match o.get(k) {
                        None => Ok(0.0),
                        Some(x) => x.as_f64().filter(|x| x.is_finite() && (lo..=hi).contains(x)).ok_or_else(|| format!("{path}.needs.{key}.{k}: {lo} to {hi}")),
                    }
                };
                out.needs.push(Need { key: key.clone(), rise: num("rise", 0.0, NEED_MAX)?, start: num("start", 0.0, NEED_MAX)? });
            }
        }
        if let Some(m) = moods {
            let list = m.as_array().filter(|l| l.len() <= MAX_NEEDS).ok_or_else(|| format!("{path}.moods: a list of at most {MAX_NEEDS} rules"))?;
            for (i, r) in list.iter().enumerate() {
                let o = r.as_object().filter(|o| o.len() == 3).ok_or_else(|| format!("{path}.moods[{i}]: {{mood, key, over}}"))?;
                let text = |k: &str| o.get(k).and_then(serde_json::Value::as_str).map(str::to_string);
                let (Some(name), Some(key)) = (text("mood"), text("key")) else { return Err(format!("{path}.moods[{i}]: {{mood, key, over}}")) };
                if name.is_empty() || name.len() > 24 || !name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
                    return Err(format!("{path}.moods[{i}].mood: 1 to 24 of a-z, 0-9 and _"));
                }
                if !out.needs.iter().any(|n| n.key == key) {
                    return Err(format!("{path}.moods[{i}].key: \"{key}\" is not one of the def's needs"));
                }
                let over = o.get("over").and_then(serde_json::Value::as_f64).filter(|x| (0.0..=NEED_MAX).contains(x)).ok_or_else(|| format!("{path}.moods[{i}].over: 0 to {NEED_MAX}"))?;
                out.moods.push(MoodRule { name, key, over });
            }
        }
        Ok(out)
    }

    pub fn is_empty(&self) -> bool {
        self.needs.is_empty()
    }

    /// Lets `hours` of game time pass: each need rises (a missing one starts at `start`), is kept
    /// from 0 to [`NEED_MAX`], and [`MOOD_KEY`] is set to the first mood that holds, or [`CALM`].
    pub fn pass(&self, blackboard: &mut BTreeMap<String, Value>, hours: f64) {
        let hours = if hours.is_finite() { hours.max(0.0) } else { 0.0 };
        for n in &self.needs {
            let now = match blackboard.get(&n.key) {
                Some(Value::Num(x)) if x.is_finite() => *x,
                _ => n.start,
            };
            blackboard.insert(n.key.clone(), Value::Num((now + n.rise * hours).clamp(0.0, NEED_MAX)));
        }
        let level = |k: &str| match blackboard.get(k) {
            Some(Value::Num(x)) => *x,
            _ => 0.0,
        };
        let mood = self.moods.iter().find(|r| level(&r.key) > r.over).map_or(CALM, |r| r.name.as_str());
        blackboard.insert(MOOD_KEY.to_string(), Value::Str(mood.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn needs() -> Needs {
        Needs::parse(
            Some(&json!({ "hunger": { "rise": 10, "start": 20 }, "energy": { "rise": 5 } })),
            Some(&json!([ { "mood": "hungry", "key": "hunger", "over": 60 }, { "mood": "tired", "key": "energy", "over": 70 } ])),
            "d",
        )
        .unwrap()
    }

    #[test]
    fn needs_rise_with_the_hours_and_set_the_mood() {
        let n = needs();
        let mut bb = BTreeMap::new();
        n.pass(&mut bb, 0.0);
        assert_eq!((bb["hunger"].clone(), bb["energy"].clone(), bb["mood"].clone()), (Value::Num(20.0), Value::Num(0.0), Value::Str("calm".into())));
        n.pass(&mut bb, 5.0);
        assert_eq!(bb["hunger"], Value::Num(70.0));
        assert_eq!(bb["mood"], Value::Str("hungry".into()), "the first rule that holds");
        bb.insert("hunger".into(), Value::Num(0.0));
        n.pass(&mut bb, 20.0);
        assert_eq!(bb["energy"], Value::Num(100.0), "kept at the top");
        assert_eq!(bb["mood"], Value::Str("hungry".into()), "hunger rose again, and comes first");
        n.pass(&mut bb, f64::NAN);
        assert_eq!(bb["energy"], Value::Num(100.0), "a bad span passes no time");
    }

    #[test]
    fn bad_needs_and_moods_are_refused() {
        let p = |n: serde_json::Value, m: serde_json::Value| Needs::parse(Some(&n), Some(&m), "d").is_err();
        assert!(p(json!({ "mood": {} }), json!([])), "mood is the mood's key");
        assert!(p(json!({ "1x": {} }), json!([])));
        assert!(p(json!({ "a": { "rise": -1 } }), json!([])));
        assert!(p(json!({ "a": { "rise": 1, "x": 1 } }), json!([])));
        assert!(p(json!({ "a": {} }), json!([{ "mood": "x", "key": "b", "over": 5 }])), "an unknown need");
        assert!(p(json!({ "a": {} }), json!([{ "mood": "X", "key": "a", "over": 5 }])));
        assert!(p(json!({ "a": {} }), json!([{ "mood": "x", "key": "a", "over": 500 }])));
        assert!(Needs::parse(None, None, "d").unwrap().is_empty());
    }
}
