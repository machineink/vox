//! Professions (docs/design/ai-navigation.md, "As built: professions"): a profession is a named
//! bundle of what a kind of villager is, kept as data so a world or a pack can ship its own. A file
//! `agents/professions/<id>.json` holds a def's fields except `id`, `name` and `look`:
//!
//! ```json
//! { "profession": "gardener", "version": 1, "roles": ["gardener"], "profile": "walker",
//!   "brain": "villager_day", "dialogue": "gardener", "speed": 1.5, "needs": {...}, "moods": [...] }
//! ```
//!
//! A def that says `"profession": "gardener"` takes every field it does not set itself from it, so
//! a village of five gardeners is five lines. The merge is done on the JSON before the def is
//! read, so a merged def passes every check a hand-written one does, and a profession may not
//! name another (no chains, no cycles).

use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// Most professions one world's files may hold.
pub const MAX_PROFESSIONS: usize = 64;
/// Most bytes of one profession file, refused before it is parsed.
pub const MAX_PROFESSION_TEXT: usize = 16 * 1024;
/// The keys a profession may set: a def's, but not who it is or how it looks.
const KEYS: &[&str] = &["profession", "version", "profile", "brain", "dialogue", "speed", "herd", "needs", "moods", "blackboard", "roles", "factions", "combat"];

/// The professions of a world, by id: each one's fields as a JSON object, ready to merge.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Professions {
    by_id: BTreeMap<String, Map<String, Value>>,
}

impl Professions {
    /// Reads one profession file and adds it as `id` (the file's name): the `profession` key must
    /// say the same id, the version must be 1, and no key outside [`KEYS`] may appear.
    pub fn add(&mut self, id: &str, text: &str) -> Result<(), String> {
        if text.len() > MAX_PROFESSION_TEXT {
            return Err(format!("profession {id}: over {MAX_PROFESSION_TEXT} bytes"));
        }
        if self.by_id.len() >= MAX_PROFESSIONS {
            return Err(format!("at most {MAX_PROFESSIONS} professions"));
        }
        let v: Value = serde_json::from_str(text).map_err(|e| format!("profession {id}: {e}"))?;
        let obj = v.as_object().ok_or_else(|| format!("profession {id}: expected an object"))?;
        if let Some(k) = obj.keys().find(|k| !KEYS.contains(&k.as_str())) {
            return Err(format!("profession {id}: unknown key {k:?}"));
        }
        if obj.get("profession").and_then(Value::as_str) != Some(id) {
            return Err(format!("profession {id}: the file says it is another"));
        }
        if obj.get("version").and_then(Value::as_u64) != Some(1) {
            return Err(format!("profession {id}: version must be 1"));
        }
        let mut fields = obj.clone();
        fields.remove("profession");
        fields.remove("version");
        self.by_id.insert(id.to_string(), fields);
        Ok(())
    }

    /// Does a profession called `id` exist?
    pub fn has(&self, id: &str) -> bool {
        self.by_id.contains_key(id)
    }

    /// The def object with its profession's fields filled in under it: what the def sets wins.
    /// A def with no `profession` comes back as it is; an unknown one is an error.
    pub fn merge(&self, def: &Map<String, Value>, path: &str) -> Result<Map<String, Value>, String> {
        let Some(name) = def.get("profession") else { return Ok(def.clone()) };
        let name = name.as_str().ok_or_else(|| format!("{path}.profession: expected a string"))?;
        let base = self.by_id.get(name).ok_or_else(|| format!("{path}.profession: no profession called {name:?}"))?;
        let mut out = base.clone();
        for (k, v) in def {
            if k != "profession" {
                out.insert(k.clone(), v.clone());
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one() -> Professions {
        let mut p = Professions::default();
        p.add("gardener", r#"{"profession":"gardener","version":1,"profile":"walker","brain":"day","speed":1.5,"roles":["gardener"]}"#).unwrap();
        p
    }

    #[test]
    fn a_def_takes_what_it_does_not_set_and_keeps_what_it_does() {
        let def: Value = serde_json::from_str(r#"{"id":"rosa","name":"Rosa","look":"none","profession":"gardener","speed":2.0}"#).unwrap();
        let merged = one().merge(def.as_object().unwrap(), "agents[0]").unwrap();
        assert_eq!(merged["brain"], "day");
        assert_eq!(merged["speed"], 2.0, "the def's own speed wins");
        assert_eq!(merged["roles"][0], "gardener");
        assert!(!merged.contains_key("profession"));
    }

    #[test]
    fn bad_files_and_unknown_names_are_refused() {
        let mut p = Professions::default();
        assert!(p.add("a", r#"{"profession":"b","version":1}"#).is_err(), "the name must match");
        assert!(p.add("a", r#"{"profession":"a","version":2}"#).is_err(), "version");
        assert!(p.add("a", r#"{"profession":"a","version":1,"name":"X"}"#).is_err(), "a profession has no name");
        assert!(p.add("a", r#"{"profession":"a","version":1,"look":"none"}"#).is_err(), "nor a look");
        let def: Value = serde_json::from_str(r#"{"profession":"nobody"}"#).unwrap();
        assert!(one().merge(def.as_object().unwrap(), "x").is_err());
    }
}
