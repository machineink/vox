//! Encounter plans: what stands in a dungeon room for a party of a given size, as plain data.
//!
//! A dungeon's plan leaves `Mob` and `Loot` markers (`marker.rs`) in its rooms. This module turns
//! them into agents and chests, with no engine, no clock and no I/O: the same markers, party size
//! and seed give the same [`RoomPlan`] on every machine. What a pool of mobs is, and how a party
//! changes it, is data (`data/encounters.json`, read by [`Encounters::from_json`]).
//!
//! Units: the file's `leash_m` and `activate_m` are **metres**, as `Agent.leash_m` is. Marker cells
//! and [`RoomPlan::cells`] are in **blocks**; whoever decides activation converts `activate_m` with
//! the world's scale (`cfg.scale().blocks(activate_m)`) before comparing it with a distance to
//! the cells. An agent's `home` is in blocks, the middle of its marker's cell.
//!
//! The rules, per room, for a party of `n` (a party of 0 is read as 1):
//! - Each `Mob` marker gives one mob, and `per_extra_player * (n - 1)` more of them, rounded by a
//!   hash of the marker (so a larger party never has fewer), at most `max_per_room` in all.
//! - The goal room (the room of the `Goal` marker) has a boss in place of its first `Mob` marker. A
//!   party of 2 or more also gets the boss's minions on that room's other `Mob` markers; a party of
//!   1 gets none, and nothing else stands in that room, so a lone player can win.
//! - Each `Loot` marker is a chest at its cell.
//! - Every agent's params say `{"roles": [..], "factions": [pool], "scale": hp scale}`; the agent
//!   brain decides what the scale means.

use super::marker::{Marker, MarkerKind};
use crate::agent::{Agent, MAX_LEASH_M};
use crate::terrain::mix;
use serde::Deserialize;
use std::collections::BTreeMap;

/// Most pools a file may hold (a bound on untrusted text).
const MAX_POOLS: usize = 32;
/// Most mob kinds in a pool.
const MAX_KINDS: usize = 16;
/// Most minions a boss may bring.
const MAX_MINIONS: usize = 16;
/// The file's text is at most this long.
pub const MAX_ENCOUNTERS_TEXT: usize = 64 * 1024;

/// One kind of mob and how often a pick lands on it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobKind {
    /// An agent def's id.
    pub def: String,
    /// 1 to 1000.
    pub weight: u32,
}

/// The boss of the goal room.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boss {
    pub def: String,
    /// Agent def ids for the goal room's other `Mob` markers, in turn; used when the party is 2 or
    /// more.
    #[serde(default)]
    pub minions: Vec<String>,
}

/// One pool's numbers (a pool is a dungeon's `pool` tag: `"crypt"`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pool {
    pub mobs: Vec<MobKind>,
    pub boss: Boss,
    /// The name of a catalogue prop (`data/props/catalogue.json`) a chest is drawn as.
    pub chest_prop: String,
    /// Mobs added per player past the first, per `Mob` marker; 0 to 4.
    pub per_extra_player: f32,
    /// At most this many mobs (the boss and its minions not counted) in a room, 1 to 32.
    pub max_per_room: u32,
    /// Hit points scale added per player past the first; 0 to 4. A party of `n` has scale
    /// `1 + hp_scale_per_extra * (n - 1)`, rounded to hundredths (so 0.1 * 3 is written 1.3).
    pub hp_scale_per_extra: f64,
    /// How near (metres) a player must come to a room's markers to wake it, 1 to [`MAX_LEASH_M`].
    pub activate_m: f32,
    /// A mob's leash in metres, 1 to half of [`MAX_LEASH_M`]; the boss has twice this.
    pub leash_m: f32,
}

/// The checked rows of `data/encounters.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Encounters {
    pools: BTreeMap<String, Pool>,
}

/// A chest the plan puts at a `Loot` marker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChestSpot {
    /// The marker's block, tile-local.
    pub at: [i32; 3],
    /// The Loot marker's tag (`crypt_room`): `Loot::for_chest` (`data/loot.json`'s `chests`) turns
    /// it into the loot table, so the file of loot tables stays the one place that says which.
    pub table: String,
}

/// What stands in one room.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomPlan {
    pub room: u16,
    /// The cells (blocks, tile-local) of every marker in the room: activation is by distance to
    /// any of them.
    pub cells: Vec<[i32; 3]>,
    pub mobs: Vec<Agent>,
    pub chests: Vec<ChestSpot>,
    pub boss: Option<Agent>,
}

fn check_def(def: &str, path: &str) -> Result<(), String> {
    if crate::agent::is_id(def) { Ok(()) } else { Err(format!("{path}: not an agent id: {def:?}")) }
}

fn in_range(v: f64, lo: f64, hi: f64) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}

impl Pool {
    fn check(&self, tag: &str) -> Result<(), String> {
        if !(1..=MAX_KINDS).contains(&self.mobs.len()) {
            return Err(format!("{tag}.mobs: 1 to {MAX_KINDS} kinds"));
        }
        for (i, m) in self.mobs.iter().enumerate() {
            check_def(&m.def, &format!("{tag}.mobs[{i}].def"))?;
            if !(1..=1000).contains(&m.weight) {
                return Err(format!("{tag}.mobs[{i}].weight: 1 to 1000"));
            }
        }
        check_def(&self.boss.def, &format!("{tag}.boss.def"))?;
        if self.boss.minions.len() > MAX_MINIONS {
            return Err(format!("{tag}.boss.minions: at most {MAX_MINIONS}"));
        }
        for (i, m) in self.boss.minions.iter().enumerate() {
            check_def(m, &format!("{tag}.boss.minions[{i}]"))?;
        }
        let prop = &self.chest_prop;
        if prop.is_empty() || prop.len() > 64 || !prop.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-') {
            return Err(format!("{tag}.chest_prop: 1 to 64 of a-z, 0-9, _ and -"));
        }
        if !in_range(f64::from(self.per_extra_player), 0.0, 4.0) {
            return Err(format!("{tag}.per_extra_player: 0 to 4"));
        }
        if !(1..=32).contains(&self.max_per_room) {
            return Err(format!("{tag}.max_per_room: 1 to 32"));
        }
        if !in_range(self.hp_scale_per_extra, 0.0, 4.0) {
            return Err(format!("{tag}.hp_scale_per_extra: 0 to 4"));
        }
        if !in_range(f64::from(self.activate_m), 1.0, f64::from(MAX_LEASH_M)) {
            return Err(format!("{tag}.activate_m: 1 to {MAX_LEASH_M}"));
        }
        // the boss's leash is twice this, and Agent::validate allows at most MAX_LEASH_M
        if !in_range(f64::from(self.leash_m), 1.0, f64::from(MAX_LEASH_M / 2.0)) {
            return Err(format!("{tag}.leash_m: 1 to {}", MAX_LEASH_M / 2.0));
        }
        Ok(())
    }
}

impl Encounters {
    /// Reads and checks the file: a JSON object of pools by tag (and an optional `"_doc"` text,
    /// ignored). Unknown keys, bad ids and out-of-range numbers are errors.
    pub fn from_json(text: &str) -> Result<Encounters, String> {
        if text.len() > MAX_ENCOUNTERS_TEXT {
            return Err(format!("encounters: more than {MAX_ENCOUNTERS_TEXT} bytes"));
        }
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("encounters: {e}"))?;
        let serde_json::Value::Object(obj) = v else {
            return Err("encounters: expected an object".into());
        };
        let mut pools = BTreeMap::new();
        for (tag, row) in obj {
            if tag == "_doc" {
                if !row.is_string() {
                    return Err("encounters: \"_doc\" is text".into());
                }
                continue;
            }
            if pools.len() >= MAX_POOLS {
                return Err(format!("encounters: at most {MAX_POOLS} pools"));
            }
            if tag.is_empty() || tag.len() > 32 || !tag.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') {
                return Err(format!("encounters: pool tag {tag:?}: 1 to 32 of a-z, 0-9 and _"));
            }
            let pool: Pool = serde_json::from_value(row).map_err(|e| format!("{tag}: {e}"))?;
            pool.check(&tag)?;
            pools.insert(tag, pool);
        }
        Ok(Encounters { pools })
    }

    /// The numbers of the pool tagged `tag`.
    pub fn pool(&self, tag: &str) -> Option<&Pool> {
        self.pools.get(tag)
    }

    /// The plan for every room with markers except an entrance (a room with a `Spawn`), in room
    /// order; each room's seed is mixed from `seed` and its id. Empty for a pool the file lacks.
    pub fn plan_all(&self, pool: &str, markers: &[Marker], party: u8, seed: u64) -> Vec<RoomPlan> {
        let mut rooms: Vec<u32> = markers.iter().filter(|m| m.kind != MarkerKind::Spawn).map(|m| m.room).collect();
        rooms.sort_unstable();
        rooms.dedup();
        rooms
            .into_iter()
            .filter(|r| !markers.iter().any(|m| m.room == *r && m.kind == MarkerKind::Spawn))
            .filter_map(|r| self.plan_room(pool, r, markers, party, seed))
            .collect()
    }

    /// The plan for `room`, from the dungeon's markers (all of them; this picks the room's own).
    /// `pool` is the dungeon's pool tag. `None` for a pool the file lacks, or a room with no
    /// markers or a room id past `u16`.
    pub fn plan_room(&self, pool: &str, room: u32, markers: &[Marker], party: u8, seed: u64) -> Option<RoomPlan> {
        let cfg = self.pools.get(pool)?;
        let room16 = u16::try_from(room).ok()?;
        let mine: Vec<&Marker> = markers.iter().filter(|m| m.room == room).collect();
        if mine.is_empty() {
            return None;
        }
        let party = u32::from(party.max(1));
        let extra = (party - 1) as f32;
        let seed = mix(seed ^ mix(u64::from(room) ^ 0x656e_636f_756e_7465));
        // f64 all the way, so 1.3 is written as 1.3 and not as a widened f32
        let scale = ((1.0 + cfg.hp_scale_per_extra * f64::from(party - 1)) * 100.0).round() / 100.0;
        let agent = |def: &str, at: [i64; 3], role: &str, leash_m: f32| Agent {
            def: def.to_string(),
            home: [at[0] as f32 + 0.5, at[1] as f32, at[2] as f32 + 0.5],
            leash_m,
            params: serde_json::json!({"roles": [role], "factions": [pool], "scale": scale}).to_string(),
        };

        let goal_room = mine.iter().any(|m| m.kind == MarkerKind::Goal);
        let mob_markers: Vec<&Marker> = mine.iter().copied().filter(|m| m.kind == MarkerKind::Mob).collect();
        let mut boss = None;
        let mut minions = Vec::new();
        let mut standing: Vec<(usize, &Marker)> = Vec::new();
        if goal_room {
            // the boss takes the first Mob marker, or the altar when the room has none
            let spot = mob_markers.first().copied().or_else(|| mine.iter().copied().find(|m| m.kind == MarkerKind::Goal));
            boss = spot.map(|m| agent(&cfg.boss.def, m.at, "boss", cfg.leash_m * 2.0));
            if party >= 2 && !cfg.boss.minions.is_empty() {
                for (i, m) in mob_markers.iter().skip(1).enumerate() {
                    let def = &cfg.boss.minions[i % cfg.boss.minions.len()];
                    minions.push(agent(def, m.at, "mob", cfg.leash_m));
                }
            }
        } else {
            standing = mob_markers.iter().copied().enumerate().collect();
        }

        // Mobs go round by round: every marker's first mob, then the second of those that have
        // one, and so on, so a cap cuts the spread evenly. The hash of a marker does not depend on
        // the party, so a bigger party only adds mobs.
        let mut mobs = Vec::new();
        let counts: Vec<u32> = standing
            .iter()
            .map(|(i, _)| {
                let frac = (mix(seed ^ (*i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 40) as f32 / (1u64 << 24) as f32;
                1 + (cfg.per_extra_player * extra + frac).floor() as u32
            })
            .collect();
        let rounds = counts.iter().copied().max().unwrap_or(0);
        'rounds: for round in 0..rounds {
            for ((i, m), n) in standing.iter().zip(&counts) {
                if round >= *n {
                    continue;
                }
                if mobs.len() as u32 >= cfg.max_per_room {
                    break 'rounds;
                }
                let pick = mix(seed ^ 0x006d_6f62 ^ ((*i as u64) << 8) ^ (u64::from(round) << 32));
                mobs.push(agent(pick_def(cfg, pick), m.at, "mob", cfg.leash_m));
            }
        }
        mobs.extend(minions);

        let chests = mine
            .iter()
            .filter(|m| m.kind == MarkerKind::Loot)
            .filter_map(|m| Some(ChestSpot { at: cell(m.at)?, table: m.tag.clone() }))
            .collect();
        let cells = mine.iter().filter_map(|m| cell(m.at)).collect();
        Some(RoomPlan { room: room16, cells, mobs, chests, boss })
    }
}

/// A marker's block as `i32`, or none when it does not fit (a marker from a bad plan).
fn cell(at: [i64; 3]) -> Option<[i32; 3]> {
    Some([i32::try_from(at[0]).ok()?, i32::try_from(at[1]).ok()?, i32::try_from(at[2]).ok()?])
}

/// The mob kind a hash lands on, by weight.
fn pick_def(cfg: &Pool, hash: u64) -> &str {
    let total: u64 = cfg.mobs.iter().map(|m| u64::from(m.weight)).sum();
    let mut at = hash % total.max(1);
    for m in &cfg.mobs {
        if at < u64::from(m.weight) {
            return &m.def;
        }
        at -= u64::from(m.weight);
    }
    &cfg.mobs[0].def
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::{Args, DungeonParams, build};

    const FILE: &str = include_str!("../../../../data/encounters.json");

    fn encounters() -> Encounters {
        Encounters::from_json(FILE).expect("the shipped file is valid")
    }

    /// The markers of the sample world's dungeon (`data/worlds/dungeons/generated`) for a seed.
    fn markers(seed: u64) -> Vec<Marker> {
        let params = DungeonParams { seed, rules: "crypt".into(), ..DungeonParams::default() };
        let made = build("dungeon", &Args { dungeon: Some(params), ..Args::default() }).expect("builds");
        made.markers([0, 0])
    }

    fn rooms_of(ms: &[Marker]) -> Vec<u32> {
        let mut r: Vec<u32> = ms.iter().map(|m| m.room).collect();
        r.sort_unstable();
        r.dedup();
        r
    }

    #[test]
    fn encounter_file_reads_and_its_chest_prop_is_in_the_catalogue() {
        let e = encounters();
        let crypt = e.pool("crypt").expect("a crypt pool");
        let cat: serde_json::Value = serde_json::from_str(include_str!("../../../../data/props/catalogue.json")).unwrap();
        assert!(cat["props"].get(&crypt.chest_prop).is_some(), "{} is a catalogue prop", crypt.chest_prop);
    }

    #[test]
    fn encounter_file_refuses_bad_rows() {
        let good = r#"{"p":{"mobs":[{"def":"a","weight":1}],"boss":{"def":"b"},"chest_prop":"crate","per_extra_player":0.5,"max_per_room":6,"hp_scale_per_extra":0.5,"activate_m":24,"leash_m":12}}"#;
        assert!(Encounters::from_json(good).is_ok());
        for bad in [
            good.replace("\"leash_m\":12", "\"leash_m\":200"),
            good.replace("\"leash_m\":12", "\"leash_m\":0"),
            good.replace("\"weight\":1", "\"weight\":0"),
            good.replace("\"def\":\"a\"", "\"def\":\"A B\""),
            good.replace("\"max_per_room\":6", "\"max_per_room\":0"),
            format!("{{\"_doc\":[],{}", &good[1..]),
            good.replace("\"hp_scale_per_extra\":0.5", "\"hp_scale_per_extra\":1e400"),
            good.replace("\"activate_m\":24", "\"activate_m\":1e40"),
            good.replace("\"per_extra_player\":0.5", "\"per_extra_player\":-1"),
            good.replace("\"max_per_room\":6", "\"max_per_room\":6,\"extra\":1"),
            "[]".to_string(),
            "not json".to_string(),
        ] {
            assert!(Encounters::from_json(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn encounter_every_room_but_the_entrance_has_something_and_one_boss_stands_in_the_goal_room() {
        let e = encounters();
        for seed in [1, 2, 3, 7, 99] {
            let ms = markers(seed);
            let goal_room = ms.iter().find(|m| m.kind == MarkerKind::Goal).expect("a goal").room;
            let entrance = ms.iter().find(|m| m.kind == MarkerKind::Spawn).expect("a spawn").room;
            for party in [1u8, 2, 4] {
                let plans = e.plan_all("crypt", &ms, party, seed);
                let planned: Vec<u32> = plans.iter().map(|p| u32::from(p.room)).collect();
                let want: Vec<u32> = rooms_of(&ms).into_iter().filter(|r| *r != entrance).collect();
                assert_eq!(planned, want, "seed {seed}: a plan for each room but the entrance");
                for p in &plans {
                    assert!(!p.mobs.is_empty() || !p.chests.is_empty() || p.boss.is_some(), "seed {seed} room {}", p.room);
                    assert!(!p.cells.is_empty());
                }
                let bosses: Vec<u16> = plans.iter().filter(|p| p.boss.is_some()).map(|p| p.room).collect();
                assert_eq!(bosses, vec![goal_room as u16], "seed {seed}: one boss, in the goal room");
            }
        }
    }

    #[test]
    fn encounter_a_solo_player_gets_the_boss_alone_and_a_party_gets_minions() {
        let e = encounters();
        let crypt = e.pool("crypt").unwrap();
        for seed in [1, 2, 3, 7, 99] {
            let ms = markers(seed);
            let goal_room = ms.iter().find(|m| m.kind == MarkerKind::Goal).unwrap().room;
            let solo = e.plan_room("crypt", goal_room, &ms, 1, seed).unwrap();
            assert!(solo.boss.is_some());
            assert!(solo.mobs.is_empty(), "seed {seed}: no minions or other mobs for one player");
            let duo = e.plan_room("crypt", goal_room, &ms, 2, seed).unwrap();
            let other_mobs = ms.iter().filter(|m| m.room == goal_room && m.kind == MarkerKind::Mob).count().saturating_sub(1);
            assert_eq!(duo.mobs.len(), other_mobs, "seed {seed}: a minion on each other Mob marker");
            assert!(duo.mobs.iter().all(|a| crypt.boss.minions.contains(&a.def)));
            if other_mobs > 0 {
                assert!(!duo.mobs.is_empty());
            }
            let boss = duo.boss.unwrap();
            assert_eq!(boss.leash_m, crypt.leash_m * 2.0);
            assert_eq!(boss.def, crypt.boss.def);
        }
    }

    #[test]
    fn encounter_a_bigger_party_never_has_fewer_mobs_and_four_have_more_than_one() {
        let e = encounters();
        for seed in [1, 2, 3, 7, 99] {
            let ms = markers(seed);
            let count = |party: u8| -> (usize, Vec<usize>) {
                let plans = e.plan_all("crypt", &ms, party, seed);
                (plans.iter().map(|p| p.mobs.len()).sum(), plans.iter().map(|p| p.mobs.len()).collect())
            };
            let mut last: Vec<usize> = count(1).1;
            for party in 2..=8u8 {
                let (_, now) = count(party);
                assert!(now.iter().zip(&last).all(|(n, l)| n >= l), "seed {seed} party {party}: {now:?} vs {last:?}");
                last = now;
            }
            assert!(count(4).0 > count(1).0, "seed {seed}");
        }
    }

    #[test]
    fn encounter_caps_mobs_per_room_and_every_agent_is_valid() {
        let e = encounters();
        let cap = e.pool("crypt").unwrap().max_per_room as usize;
        for seed in [1, 2, 3, 7, 99] {
            let ms = markers(seed);
            for party in [1u8, 2, 4, 255] {
                for p in e.plan_all("crypt", &ms, party, seed) {
                    if p.boss.is_none() {
                        assert!(p.mobs.len() <= cap, "seed {seed} party {party}");
                    }
                    for a in p.mobs.iter().chain(p.boss.iter()) {
                        a.validate().expect("a valid agent");
                        let v: serde_json::Value = serde_json::from_str(&a.params).unwrap();
                        assert_eq!(v["factions"][0], "crypt");
                        assert!(v["scale"].as_f64().unwrap() >= 1.0);
                    }
                }
            }
        }
    }

    #[test]
    fn encounter_the_same_inputs_give_the_same_plan_and_loot_becomes_chests() {
        let e = encounters();
        let ms = markers(3);
        assert_eq!(e.plan_all("crypt", &ms, 3, 3), e.plan_all("crypt", &ms, 3, 3));
        let chests: usize = e.plan_all("crypt", &ms, 1, 3).iter().map(|p| p.chests.len()).sum();
        assert_eq!(chests, ms.iter().filter(|m| m.kind == MarkerKind::Loot).count());
        assert!(e.plan_all("nowhere", &ms, 1, 3).is_empty());
    }

    #[test]
    fn encounter_params_say_roles_factions_and_scale() {
        let e = encounters();
        let ms = markers(1);
        let goal_room = ms.iter().find(|m| m.kind == MarkerKind::Goal).unwrap().room;
        let p = e.plan_room("crypt", goal_room, &ms, 3, 1).unwrap();
        let v: serde_json::Value = serde_json::from_str(&p.boss.unwrap().params).unwrap();
        assert_eq!(v["roles"][0], "boss");
        // 1 + 0.5 * 2
        assert_eq!(v["scale"].as_f64(), Some(2.0));
    }

    #[test]
    fn encounter_scale_is_written_as_it_is_computed() {
        let text = FILE.replace("\"hp_scale_per_extra\": 0.5", "\"hp_scale_per_extra\": 0.3");
        let e = Encounters::from_json(&text).unwrap();
        let ms = markers(1);
        let goal_room = ms.iter().find(|m| m.kind == MarkerKind::Goal).unwrap().room;
        let boss = e.plan_room("crypt", goal_room, &ms, 2, 1).unwrap().boss.unwrap();
        assert!(boss.params.contains("\"scale\":1.3}"), "{}", boss.params);
    }

    #[test]
    fn encounter_every_chest_resolves_to_a_shipped_loot_table() {
        use crate::item::Items;
        use crate::loot::Loot;
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/");
        let items = Items::from_json(&std::fs::read_to_string(format!("{dir}items.json")).unwrap()).unwrap();
        let loot = Loot::from_json(&std::fs::read_to_string(format!("{dir}loot.json")).unwrap(), &items).unwrap();
        let e = encounters();
        let mut seen = 0;
        for seed in [1, 2, 3, 7, 99] {
            for p in e.plan_all("crypt", &markers(seed), 1, seed) {
                for c in &p.chests {
                    assert_eq!(c.table, "crypt_room");
                    assert!(loot.for_chest(&c.table).is_some(), "{}", c.table);
                    seen += 1;
                }
            }
        }
        assert!(seen > 0, "the sample dungeons have chests");
    }
}
