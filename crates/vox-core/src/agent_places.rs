//! The named places and routes of a world's agents (`agents/places.json`): where a brain's
//! `{"move_to": "well"}` goes. A place may list several spots, and an agent takes one by a salt
//! (its id and the hour), so a village does not queue at one cell and one villager's days differ.
//! Cells are blocks, as a brain's cells are. Moving there is the server's job.

use std::collections::BTreeMap;

use crate::world::Cell;

/// Most bytes of a places file's text, refused before it is parsed.
pub const MAX_PLACES_TEXT: usize = 64 * 1024;
/// Most places, and most routes, one file may name.
pub const MAX_PLACES: usize = 64;
/// Most spots one place may list.
pub const MAX_SPOTS: usize = 8;
/// Most legs one route may have.
pub const MAX_LEGS: usize = 32;
/// Largest cell coordinate: far past any world, small enough that nothing overflows.
const COORD: i64 = 1 << 24;

/// Places and routes by name.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Places {
    spots: BTreeMap<String, Vec<Cell>>,
    routes: BTreeMap<String, Vec<Cell>>,
}

impl Places {
    /// Reads `{ "version": 1, "places": { "<name>": <cell or [cells]> }, "routes": { "<name>": [cells] } }`.
    /// Names are lower case a-z, 0-9 and `_`; each kind is capped (above); a cell is three whole
    /// numbers within 2^24 of zero.
    pub fn parse(text: &str) -> Result<Places, String> {
        const F: &str = "agents/places.json";
        if text.len() > MAX_PLACES_TEXT {
            return Err(format!("{F} is over {MAX_PLACES_TEXT} bytes"));
        }
        let root: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("{F}: {e}"))?;
        let obj = root.as_object().ok_or_else(|| format!("{F}: expected an object"))?;
        if let Some(k) = obj.keys().find(|k| !["version", "places", "routes"].contains(&k.as_str())) {
            return Err(format!("{F}: unknown key \"{k}\""));
        }
        if obj.get("version").and_then(serde_json::Value::as_u64) != Some(1) {
            return Err(format!("{F}: version must be 1"));
        }
        let kind = |key: &str, max_each: usize, one_ok: bool| -> Result<BTreeMap<String, Vec<Cell>>, String> {
            let Some(v) = obj.get(key) else { return Ok(BTreeMap::new()) };
            let map = v.as_object().ok_or_else(|| format!("{F}: {key} must be an object"))?;
            if map.len() > MAX_PLACES {
                return Err(format!("{F}: at most {MAX_PLACES} {key}"));
            }
            let mut out = BTreeMap::new();
            for (name, v) in map {
                if name.is_empty() || name.len() > crate::brain::MAX_NAME || !name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
                    return Err(format!("{F}: {key} name {name:?}: 1 to {} of a-z, 0-9 and _", crate::brain::MAX_NAME));
                }
                let arr = v.as_array().ok_or_else(|| format!("{F}: {key} {name:?}: expected a cell or a list of cells"))?;
                // one cell is a list of three numbers; a list of cells is a list of lists
                let cells: Vec<&serde_json::Value> = if one_ok && arr.first().is_some_and(serde_json::Value::is_number) { vec![v] } else { arr.iter().collect() };
                if cells.is_empty() || cells.len() > max_each {
                    return Err(format!("{F}: {key} {name:?}: 1 to {max_each} cells"));
                }
                let cells = cells.into_iter().map(|c| cell(c).ok_or_else(|| format!("{F}: {key} {name:?}: a cell is three whole numbers"))).collect::<Result<Vec<_>, _>>()?;
                out.insert(name.clone(), cells);
            }
            Ok(out)
        };
        Ok(Places { spots: kind("places", MAX_SPOTS, true)?, routes: kind("routes", MAX_LEGS, false)? })
    }

    /// The spot of place `name` that `salt` picks; the same salt gives the same spot.
    pub fn spot(&self, name: &str, salt: u64) -> Option<Cell> {
        let s = self.spots.get(name)?;
        // a multiply spreads the salt's low bits (an id, an hour) over the pick
        s.get((salt.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33) as usize % s.len()).copied()
    }

    /// The legs of route `name`.
    pub fn route(&self, name: &str) -> Option<Vec<Cell>> {
        self.routes.get(name).cloned()
    }

    /// Whether the file names nothing.
    pub fn is_empty(&self) -> bool {
        self.spots.is_empty() && self.routes.is_empty()
    }
}

/// A cell from three whole JSON numbers.
fn cell(v: &serde_json::Value) -> Option<Cell> {
    let a = v.as_array().filter(|a| a.len() == 3)?;
    let mut c = [0i32; 3];
    for (o, n) in c.iter_mut().zip(a) {
        let n = n.as_i64().filter(|n| n.abs() <= COORD)?;
        *o = n as i32;
    }
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{ "version": 1,
      "places": { "well": [3, 0, 4], "bench": [[1, 0, 1], [2, 0, 1], [3, 0, 1]] },
      "routes": { "round": [[0, 0, 0], [5, 0, 0]] } }"#;

    #[test]
    fn a_place_is_a_cell_or_a_list_and_a_salt_picks_a_spot() {
        let p = Places::parse(FILE).unwrap();
        assert_eq!(p.spot("well", 7), Some([3, 0, 4]));
        assert_eq!(p.spot("bench", 7), p.spot("bench", 7), "the same salt, the same spot");
        let seen: std::collections::BTreeSet<_> = (0..64).filter_map(|s| p.spot("bench", s)).collect();
        assert_eq!(seen.len(), 3, "the salts reach every spot");
        assert_eq!(p.spot("market", 0), None);
        assert_eq!(p.route("round"), Some(vec![[0, 0, 0], [5, 0, 0]]));
    }

    #[test]
    fn bad_files_are_refused() {
        let bad = |t: &str| assert!(Places::parse(t).is_err(), "{t}");
        bad("[]");
        bad(r#"{"version":2}"#);
        bad(r#"{"version":1,"extra":1}"#);
        bad(r#"{"version":1,"places":{"Well":[0,0,0]}}"#);
        bad(r#"{"version":1,"places":{"w":[0,0]}}"#);
        bad(r#"{"version":1,"places":{"w":[0,0,1.5]}}"#);
        bad(r#"{"version":1,"places":{"w":[0,0,99999999999]}}"#);
        bad(r#"{"version":1,"places":{"w":[]}}"#);
        bad(r#"{"version":1,"routes":{"r":[0,0,0]}}"#);
        let nine = format!(r#"{{"version":1,"places":{{"w":[{}]}}}}"#, ["[0,0,0]"; 9].join(","));
        bad(&nine);
        assert!(Places::parse(r#"{"version":1}"#).unwrap().is_empty());
    }
}
