//! Reactions: the data-driven table of block changes that follow when a cell and its neighbours
//! meet a condition (magma meets water, fire goes out in wet). This module reads and checks
//! `data/reactions.json` and answers whether a predicate holds for a cell. It does not run the
//! reactions: the server does that in its sim tick, and maps each [`Outcome`] to its own change.
//! The design is docs/design/block-catalogue.md, section 9 and step P8.1.
//!
//! The file is untrusted input, so [`Table::parse`] refuses what it cannot check: unknown names,
//! salts that could collide with fire's or snow's rolls, and any action that would write
//! `Charged` (reactions read it; only the circuit solver writes it).

use std::collections::HashSet;

use serde::Deserialize;

use crate::state::Kind;

/// The most bytes a reactions file may hold ([`Table::parse`] reads no more). A signed pack's
/// `reactions` files take the same cap.
pub const MAX_JSON: usize = 64 * 1024;
/// Most rows a table may hold.
pub const MAX_ROWS: usize = 256;
/// The lowest salt a row may use. Salts below it belong to fire, snow, wet and decay: `sim.rs`
/// rolls with 1, 2, 3 to 12, 13 and 20 to 25, `snow.rs` with 40 to 42, `wet.rs` with 50 and 51,
/// and `decay.rs` with 60 and 61. A collision would correlate two rolls without any error.
pub const MIN_SALT: u8 = 100;
/// The longest a row's id may be.
const MAX_ID: usize = 64;
/// The rows fire reads its `wet` thresholds from (`sim.rs`: `WET_OUT_ROW`, `WET_NO_CATCH_ROW`). Their
/// `near` minimum must be 1 or more: a minimum of 0 would match every cell, so fire would put out
/// every fire, or refuse to catch anywhere.
const FIRE_WET_ROWS: [&str; 2] = ["water_puts_out_fire", "wet_blocks_fire"];

/// What a predicate names: one block by its name, or every block with a tag. In the file a tag
/// is written with the prefix `tag:` (`"block": "tag:burnable"`); a block name never has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Name {
    Block(String),
    Tag(String),
}

/// A state kind with the range its value must fall in. Both ends are inclusive. `min` defaults to
/// 1, so a missing state never matches; the file may say 0, and then a missing state (read as 0)
/// matches, so `min 0, max 0` means "dry". `max` defaults to the largest `u16`, which covers fire's
/// tick-valued `Burning`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateRange {
    pub kind: Kind,
    pub min: u16,
    pub max: u16,
}

/// A condition on one cell: its block (or tag), and optionally a state in a range. At least one of
/// the two is set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pred {
    pub block: Option<Name>,
    pub state: Option<StateRange>,
}

/// The places a neighbourhood check looks at, from the cell. `self` is the cell itself; `faces`
/// are its six face neighbours; `above` and `below` are the cells one up and one down; `ten` is
/// fire's ten cells (`REACH` in `sim.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    SelfCell,
    Faces,
    Above,
    Below,
    Ten,
}

impl Where {
    fn parse(s: &str) -> Option<Where> {
        Some(match s {
            "self" => Where::SelfCell,
            "faces" => Where::Faces,
            "above" => Where::Above,
            "below" => Where::Below,
            "ten" => Where::Ten,
            _ => return None,
        })
    }

    /// How many cells the place holds: the most a `count` may ask for.
    pub fn size(self) -> u8 {
        match self {
            Where::SelfCell | Where::Above | Where::Below => 1,
            Where::Faces => 6,
            Where::Ten => 10,
        }
    }
}

/// Where a neighbourhood check must find its predicate. `count` is the least number of matching
/// cells there must be; 0 means any (at least one match). It is never used with `self`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Near {
    pub at: Where,
    pub pred: Pred,
    pub count: u8,
}

/// Which cell an action changes: the cell the row was decided on, or the neighbours that matched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Cell,
    Near,
    /// the cell one below the cell the row was decided on (a snow block's ground)
    Below,
}

/// What an action does. Its own type, not the server's change: the server maps each outcome to
/// the edit or state change it makes. No outcome sets or clears `Charged`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// set the block to this named block
    SetBlock(String),
    /// set this state kind to this value (1 to 255)
    SetState(Kind, u16),
    /// remove this state kind
    Clear(Kind),
    /// light a fire there (fire's `ignite`)
    Ignite,
}

/// One action of a row: an outcome and the cell it applies to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub on: On,
    pub outcome: Outcome,
}

/// One reaction. Rows are tried in file order; the first match for a cell wins in a tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// a plain name, unique in the table (lowercase, digits and `_`)
    pub id: String,
    /// the salt for [`crate::reaction`]'s callers to roll with; unique, 100 to 255
    pub salt: u8,
    /// out of 256: the row fires when its roll (a byte, 0 to 255) is below this (1 to 255)
    pub chance: u8,
    /// the cell's own condition
    pub when: Pred,
    /// the neighbourhood condition
    pub near: Near,
    /// what happens, in order; never empty
    pub then: Vec<Action>,
}

/// The checked rows of `data/reactions.json`, in file order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub rows: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReactionsFile {
    version: u32,
    reactions: Vec<RowFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RowFile {
    id: String,
    salt: u8,
    chance: u8,
    when: PredFile,
    near: NearFile,
    then: Vec<ActionFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PredFile {
    block: Option<String>,
    state: Option<String>,
    min: Option<u16>,
    max: Option<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NearFile {
    #[serde(rename = "where")]
    at: String,
    count: Option<u8>,
    block: Option<String>,
    state: Option<String>,
    min: Option<u16>,
    max: Option<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionFile {
    set_block: Option<String>,
    set_state: Option<String>,
    value: Option<u16>,
    clear: Option<String>,
    ignite: Option<bool>,
    on: Option<String>,
}

/// The state kind with this file name, or `None`.
fn kind_named(s: &str) -> Option<Kind> {
    Some(match s {
        "burning" => Kind::Burning,
        "char" => Kind::Char,
        "snow" => Kind::Snow,
        "plant_char" => Kind::PlantChar,
        "wet" => Kind::Wet,
        "charged" => Kind::Charged,
        _ => return None,
    })
}

fn pred_from(p: PredFile, block_names: &[String], tags: &[String]) -> Result<Pred, String> {
    let PredFile { block, state, min, max } = p;
    if block.is_none() && state.is_none() {
        return Err("a condition needs a block, a tag or a state".to_string());
    }
    let block = match block {
        None => None,
        Some(b) => Some(match b.strip_prefix("tag:") {
            Some(t) => {
                if !tags.iter().any(|x| x == t) {
                    return Err(format!("unknown tag \"{t}\""));
                }
                Name::Tag(t.to_string())
            }
            None => {
                if !block_names.contains(&b) {
                    return Err(format!("unknown block \"{b}\""));
                }
                Name::Block(b)
            }
        }),
    };
    let state = match state {
        None => {
            if min.is_some() || max.is_some() {
                return Err("min and max need a state".to_string());
            }
            None
        }
        Some(s) => {
            let kind = kind_named(&s).ok_or_else(|| format!("unknown state \"{s}\""))?;
            let min = min.unwrap_or(1);
            let max = max.unwrap_or(u16::MAX);
            if min > max {
                return Err(format!("state \"{s}\": min {min} is more than max {max}"));
            }
            Some(StateRange { kind, min, max })
        }
    };
    Ok(Pred { block, state })
}

fn near_from(n: NearFile, block_names: &[String], tags: &[String]) -> Result<Near, String> {
    let NearFile { at, count, block, state, min, max } = n;
    let at = Where::parse(&at)
        .ok_or_else(|| format!("where must be self, faces, above, below or ten, not \"{at}\""))?;
    let count = count.unwrap_or(0);
    if at == Where::SelfCell && count != 0 {
        return Err("count is not used with where self".to_string());
    }
    if count > at.size() {
        return Err(format!("count {count} is more than the {} cells there are", at.size()));
    }
    let pred = pred_from(PredFile { block, state, min, max }, block_names, tags)?;
    Ok(Near { at, pred, count })
}

fn action_from(a: ActionFile, block_names: &[String]) -> Result<Action, String> {
    let ActionFile { set_block, set_state, value, clear, ignite, on } = a;
    let on = match on.as_deref() {
        None | Some("cell") => On::Cell,
        Some("near") => On::Near,
        Some("below") => On::Below,
        Some(o) => return Err(format!("on must be \"cell\", \"near\" or \"below\", not \"{o}\"")),
    };
    let chosen = [set_block.is_some(), set_state.is_some(), clear.is_some(), ignite.is_some()]
        .iter()
        .filter(|b| **b)
        .count();
    if chosen != 1 {
        return Err("an action sets exactly one of set_block, set_state, clear or ignite".to_string());
    }
    if value.is_some() && set_state.is_none() {
        return Err("value goes with set_state".to_string());
    }
    let outcome = if let Some(name) = set_block {
        if !block_names.contains(&name) {
            return Err(format!("unknown block \"{name}\""));
        }
        Outcome::SetBlock(name)
    } else if let Some(s) = set_state {
        let kind = kind_named(&s).ok_or_else(|| format!("unknown state \"{s}\""))?;
        // Charged is the solver's alone (block-catalogue.md section 8); burning is fire's, lit by
        // `ignite`, because its value is a tick and not a strength.
        match kind {
            Kind::Charged => return Err("no action sets charged: reactions read it and never write it".to_string()),
            Kind::Burning => return Err("set_state cannot set burning; use ignite".to_string()),
            _ => {}
        }
        let v = value.ok_or_else(|| format!("set_state \"{s}\" needs a value"))?;
        if v == 0 || v > 255 {
            return Err(format!("set_state \"{s}\": value {v} is not 1 to 255"));
        }
        Outcome::SetState(kind, v)
    } else if let Some(s) = clear {
        let kind = kind_named(&s).ok_or_else(|| format!("unknown state \"{s}\""))?;
        if kind == Kind::Charged {
            return Err("no action clears charged: reactions read it and never write it".to_string());
        }
        Outcome::Clear(kind)
    } else {
        if ignite != Some(true) {
            return Err("ignite is true when it is given".to_string());
        }
        Outcome::Ignite
    };
    Ok(Action { on, outcome })
}

fn row_from(r: RowFile, block_names: &[String], tags: &[String]) -> Result<Row, String> {
    let RowFile { id, salt, chance, when, near, then } = r;
    if id.is_empty() || id.len() > MAX_ID || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
        return Err(format!("id \"{id}\" is not a plain name (lowercase, digits and _, up to {MAX_ID})"));
    }
    if salt < MIN_SALT {
        return Err(format!("reaction \"{id}\": salt {salt} is below {MIN_SALT}"));
    }
    if chance == 0 {
        return Err(format!("reaction \"{id}\": chance 0 never fires (1 to 255)"));
    }
    if then.is_empty() {
        return Err(format!("reaction \"{id}\": then has no actions"));
    }
    let when = pred_from(when, block_names, tags).map_err(|e| format!("reaction \"{id}\" when: {e}"))?;
    // a state alone with min 0 matches a cell with no state too (it reads as 0): every cell
    if when.block.is_none() && when.state.is_some_and(|s| s.min == 0) {
        return Err(format!("reaction \"{id}\" when: a state alone needs min 1 or more; min 0 matches every cell"));
    }
    let near = near_from(near, block_names, tags).map_err(|e| format!("reaction \"{id}\" near: {e}"))?;
    if FIRE_WET_ROWS.contains(&id.as_str()) && near.pred.state.is_some_and(|s| s.min == 0) {
        return Err(format!("reaction \"{id}\": fire's wet minimum must be 1 or more; 0 matches every cell"));
    }
    let then = then
        .into_iter()
        .map(|a| action_from(a, block_names))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("reaction \"{id}\" then: {e}"))?;
    Ok(Row { id, salt, chance, when, near, then })
}

impl Table {
    /// Read `data/reactions.json`. `block_names` is the palette (every block name an action or a
    /// condition may use); `tags` is the list of known tags. Refused: a file over 64 KiB, a version
    /// other than 1, more than [`MAX_ROWS`] rows, a repeated id or salt, a salt under [`MIN_SALT`],
    /// a chance of 0, an empty `then`, an unknown name, tag or state, a count past the place's
    /// size, any action that writes or clears `Charged`, a state-only `when` with min 0, and a
    /// min 0 on fire's two wet rows ([`FIRE_WET_ROWS`]).
    pub fn parse(text: &str, block_names: &[String], tags: &[String]) -> Result<Table, String> {
        if text.len() > MAX_JSON {
            return Err(format!("reactions file is over {MAX_JSON} bytes"));
        }
        let file: ReactionsFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.version != 1 {
            return Err(format!("reactions version {} (this build reads 1)", file.version));
        }
        if file.reactions.len() > MAX_ROWS {
            return Err(format!("{} reactions (at most {MAX_ROWS})", file.reactions.len()));
        }
        let mut ids = HashSet::new();
        let mut salts = HashSet::new();
        let mut rows = Vec::with_capacity(file.reactions.len());
        for (i, r) in file.reactions.into_iter().enumerate() {
            let row = row_from(r, block_names, tags).map_err(|e| format!("reactions[{i}]: {e}"))?;
            if !ids.insert(row.id.clone()) {
                return Err(format!("reaction \"{}\" is listed twice", row.id));
            }
            // Salts are unique so no two rows roll the same dice for one cell and tick.
            if !salts.insert(row.salt) {
                return Err(format!("reaction \"{}\": salt {} is used by another row", row.id, row.salt));
            }
            rows.push(row);
        }
        Ok(Table { rows })
    }
}

/// Whether `pred` holds for a cell whose block is `block` with `tags`, and whose state of each kind
/// is `state(kind)` (0 when there is none). A block name must equal `block`; a tag must be among
/// `tags`; a state must lie in its range.
pub fn matches(pred: &Pred, block: &str, tags: &[String], state: impl Fn(Kind) -> u16) -> bool {
    let named = match &pred.block {
        None => true,
        Some(Name::Block(n)) => n == block,
        Some(Name::Tag(t)) => tags.iter().any(|x| x == t),
    };
    named
        && match pred.state {
            None => true,
            Some(s) => (s.min..=s.max).contains(&state(s.kind)),
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        ["magma", "water", "stone", "obsidian", "basalt"].iter().map(|s| s.to_string()).collect()
    }

    fn tags() -> Vec<String> {
        ["heat", "liquid", "burnable"].iter().map(|s| s.to_string()).collect()
    }

    fn parse(text: &str) -> Result<Table, String> {
        Table::parse(text, &names(), &tags())
    }

    const MAGMA: &str = r#"{"version":1,"reactions":[
        {"id":"magma_meets_water_above","salt":100,"chance":255,
         "when":{"block":"magma"},
         "near":{"where":"above","block":"water"},
         "then":[{"set_block":"obsidian"}]},
        {"id":"magma_meets_water_beside","salt":101,"chance":255,
         "when":{"block":"magma"},
         "near":{"where":"faces","block":"water","count":1},
         "then":[{"set_block":"basalt"}]}
    ]}"#;

    #[test]
    fn reaction_empty_table_loads() {
        let t = parse(r#"{"version":1,"reactions":[]}"#).unwrap();
        assert!(t.rows.is_empty());
        // the shipped file loads against the real palette (plus air) and holds its starting rows.
        // Checked by id, not by count, so adding a row does not break this test.
        let mut names = crate::palette_names(include_str!("../../../data/blocks.json")).unwrap();
        names.push("air".to_string());
        let tags: Vec<String> = ["heat", "burnable", "cold", "liquid"].iter().map(|s| s.to_string()).collect();
        let shipped = Table::parse(include_str!("../../../data/reactions.json"), &names, &tags).unwrap();
        let ids: Vec<&str> = shipped.rows.iter().map(|r| r.id.as_str()).collect();
        for expected in [
            "magma_meets_water_above",
            "magma_meets_water_beside",
            "snow_melts_by_heat",
            "snow_melts_by_flame",
            "ice_melts",
            "dense_ice_melts",
            "charge_ignites",
            "water_puts_out_fire",
            "wet_blocks_fire",
            "dirt_turns_to_mud",
            "mud_dries_to_dirt",
        ] {
            assert!(ids.contains(&expected), "shipped table is missing row {expected}: {ids:?}");
        }
    }

    #[test]
    fn reaction_duplicate_salt_refused() {
        let text = MAGMA.replace("\"salt\":101", "\"salt\":100");
        let err = parse(&text).unwrap_err();
        assert!(err.contains("salt 100"), "{err}");
    }

    #[test]
    fn reaction_salt_99_refused() {
        let text = MAGMA.replace("\"salt\":100", "\"salt\":99");
        let err = parse(&text).unwrap_err();
        assert!(err.contains("salt 99"), "{err}");
    }

    #[test]
    fn reaction_unknown_tag_refused() {
        let text = MAGMA.replace("\"block\":\"magma\"", "\"block\":\"tag:cold\"");
        let err = parse(&text).unwrap_err();
        assert!(err.contains("unknown tag \"cold\""), "{err}");
    }

    #[test]
    fn reaction_action_setting_charged_refused() {
        let text = MAGMA.replace(
            "\"then\":[{\"set_block\":\"basalt\"}]",
            "\"then\":[{\"set_state\":\"charged\",\"value\":5}]",
        );
        let err = parse(&text).unwrap_err();
        assert!(err.contains("charged"), "{err}");
        let cleared = MAGMA.replace("\"then\":[{\"set_block\":\"basalt\"}]", "\"then\":[{\"clear\":\"charged\"}]");
        assert!(parse(&cleared).unwrap_err().contains("charged"));
    }

    #[test]
    fn reaction_magma_and_water_row_parses() {
        let t = parse(MAGMA).unwrap();
        assert_eq!(t.rows.len(), 2);
        let above = &t.rows[0];
        assert_eq!(above.salt, 100);
        assert_eq!(above.when.block, Some(Name::Block("magma".to_string())));
        assert_eq!(above.near.at, Where::Above);
        assert_eq!(above.near.count, 0);
        assert_eq!(above.then, vec![Action { on: On::Cell, outcome: Outcome::SetBlock("obsidian".to_string()) }]);
        let beside = &t.rows[1];
        assert_eq!(beside.near.at, Where::Faces);
        assert_eq!(beside.near.count, 1);
        assert_eq!(beside.then[0].outcome, Outcome::SetBlock("basalt".to_string()));
    }

    #[test]
    fn reaction_matches_reads_blocks_tags_and_states() {
        let fire_out = r#"{"version":1,"reactions":[{"id":"water_puts_out_fire","salt":100,"chance":255,
            "when":{"state":"burning"},
            "near":{"where":"self","state":"wet","min":8},
            "then":[{"clear":"burning"},{"set_state":"char","value":128}]}]}"#;
        let t = parse(fire_out).unwrap();
        let row = &t.rows[0];
        // burning cell, wet at 8: matches; wet at 7: not
        assert!(matches(&row.when, "stone", &[], |k| if k == Kind::Burning { 1900 } else { 0 }));
        assert!(matches(&row.near.pred, "stone", &[], |k| if k == Kind::Wet { 8 } else { 0 }));
        assert!(!matches(&row.near.pred, "stone", &[], |k| if k == Kind::Wet { 7 } else { 0 }));
        // a missing state never matches
        assert!(!matches(&row.near.pred, "stone", &[], |_| 0));
        // a tag names every block with it
        let tag_pred = Pred { block: Some(Name::Tag("heat".to_string())), state: None };
        assert!(matches(&tag_pred, "magma", &["heat".to_string()], |_| 0));
        assert!(!matches(&tag_pred, "stone", &[], |_| 0));
        assert!(matches(&t.rows[0].when, "x", &[], |k| if k == Kind::Burning { 5 } else { 0 }));
    }

    #[test]
    fn reaction_counts_and_ranges_checked() {
        let too_many = MAGMA.replace("\"where\":\"above\"", "\"where\":\"above\",\"count\":2");
        assert!(parse(&too_many).unwrap_err().contains("count 2"));
        let self_count = MAGMA.replace("\"where\":\"above\"", "\"where\":\"self\",\"count\":1");
        assert!(parse(&self_count).unwrap_err().contains("where self"));
        let bad_range = r#"{"version":1,"reactions":[{"id":"r","salt":100,"chance":1,
            "when":{"block":"magma"},"near":{"where":"faces","state":"wet","min":9,"max":8},
            "then":[{"ignite":true}]}]}"#;
        assert!(parse(bad_range).is_err());
    }

    #[test]
    fn reaction_min_zero_means_dry() {
        // `min 0, max 0` is accepted and matches a missing state (read as 0) and a state of 0
        let dry = r#"{"version":1,"reactions":[{"id":"mud_dries_to_dirt","salt":109,"chance":16,
            "when":{"block":"magma"},"near":{"where":"self","state":"wet","min":0,"max":0},
            "then":[{"set_block":"basalt"}]}]}"#;
        let t = parse(dry).unwrap();
        let pred = &t.rows[0].near.pred;
        assert_eq!(pred.state, Some(StateRange { kind: Kind::Wet, min: 0, max: 0 }));
        assert!(matches(pred, "magma", &[], |_| 0), "a missing state is dry");
        assert!(!matches(pred, "magma", &[], |k| if k == Kind::Wet { 1 } else { 0 }), "wet 1 is not dry");
        // min above max is still refused
        let bad = dry.replace("\"min\":0,\"max\":0", "\"min\":1,\"max\":0");
        assert!(parse(&bad).unwrap_err().contains("min 1 is more than max 0"));
    }

    #[test]
    fn reaction_state_only_when_min_zero_refused() {
        // a missing state reads as 0, so `min 0` on its own would match every cell
        let text = MAGMA.replace("\"when\":{\"block\":\"magma\"}", "\"when\":{\"state\":\"charged\",\"min\":0}");
        let err = parse(&text).unwrap_err();
        assert!(err.contains("min 0 matches every cell"), "{err}");
        // with a block named, min 0 restricts nothing and is fine
        let named = MAGMA.replace("\"when\":{\"block\":\"magma\"}", "\"when\":{\"block\":\"magma\",\"state\":\"charged\",\"min\":0}");
        assert!(parse(&named).is_ok());
        // and a state alone at the default minimum (1) is fine
        let one = MAGMA.replace("\"when\":{\"block\":\"magma\"}", "\"when\":{\"state\":\"charged\"}");
        assert!(parse(&one).is_ok());
    }

    #[test]
    fn reaction_fire_wet_min_zero_refused() {
        for id in ["water_puts_out_fire", "wet_blocks_fire"] {
            let text = format!(
                r#"{{"version":1,"reactions":[{{"id":"{id}","salt":100,"chance":255,
                "when":{{"state":"burning"}},
                "near":{{"where":"self","state":"wet","min":0}},
                "then":[{{"clear":"burning"}}]}}]}}"#
            );
            let err = parse(&text).unwrap_err();
            assert!(err.contains(id) && err.contains("wet minimum"), "{err}");
        }
    }

    #[test]
    fn reaction_on_below_parses() {
        let text = MAGMA.replace("\"then\":[{\"set_block\":\"basalt\"}]", "\"then\":[{\"set_state\":\"wet\",\"value\":8,\"on\":\"below\"}]");
        let t = parse(&text).unwrap();
        assert_eq!(t.rows[1].then, vec![Action { on: On::Below, outcome: Outcome::SetState(Kind::Wet, 8) }]);
        let bad = MAGMA.replace("\"then\":[{\"set_block\":\"basalt\"}]", "\"then\":[{\"set_state\":\"wet\",\"value\":8,\"on\":\"up\"}]");
        assert!(parse(&bad).unwrap_err().contains("below"));
    }

    #[test]
    fn reaction_charred_dirt_is_not_dry_dirt() {
        // the shipped mud row reads a missing `Char` as 0, so clean dirt matches it; charred dirt does not
        let mut names = crate::palette_names(include_str!("../../../data/blocks.json")).unwrap();
        names.push("air".to_string());
        let tags: Vec<String> = ["heat", "burnable", "cold", "liquid"].iter().map(|s| s.to_string()).collect();
        let shipped = Table::parse(include_str!("../../../data/reactions.json"), &names, &tags).unwrap();
        let mud = shipped.rows.iter().find(|r| r.id == "dirt_turns_to_mud").unwrap();
        let char_of = |v: u16| move |k: Kind| if k == Kind::Char { v } else { 0 };
        assert!(matches(&mud.when, "dirt", &[], char_of(0)), "clean dirt did not match");
        assert!(!matches(&mud.when, "dirt", &[], char_of(1)), "dirt with Char 1 matched");
        assert!(!matches(&mud.when, "dirt", &[], char_of(255)), "scorched dirt matched");
    }
}
