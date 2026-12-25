//! The abilities, read from `data/abilities.json` (combat.md §2): what a swing or a shot costs,
//! how long it takes, the shape it covers and what it does to what it hits, plus the kits that
//! bundle abilities into a bar. The file is data a person or a pack may write, so it is read as
//! untrusted: capped, every key known, every number finite and inside a range, ids unique.
//!
//! M1 has stamina costs, physical damage, knock-back and a slow, and nothing else: a `mana` cost
//! or a `kind` other than `"physical"` is refused, so magic cannot arrive by a side door.

use std::sync::OnceLock;

use serde_json::{Map, Value};

/// Largest `abilities.json`, in bytes.
pub const MAX_JSON: usize = 256 * 1024;
/// Most abilities a file may list.
pub const MAX_ABILITIES: usize = 256;
/// Most kits a file may list.
pub const MAX_KITS: usize = 32;
/// Most abilities in one kit: the bar's slots.
pub const MAX_KIT: usize = 12;
/// Most effects on one ability.
pub const MAX_EFFECTS: usize = 4;
/// Longest id, in bytes (the rule `agent.rs` uses for the ability ids in an agent's def).
pub const MAX_ID: usize = crate::item::MAX_ID;
/// Longest name, in characters.
pub const MAX_NAME: usize = 40;
/// The farthest one knock-back effect may push, metres. The server holds what a player is pushed,
/// by any number of blows at once, to this too.
pub const KNOCK_MAX_M: f32 = 4.0;

/// How an ability is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// close in: an arc or a target
    Melee,
    /// from a distance: a projectile
    Ranged,
}

/// What using an ability costs. Only stamina in M1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cost {
    pub stamina: f32,
}

/// Seconds, for real-time combat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// wind-up before the effect lands, 0 to 3
    pub cast: f32,
    /// the lock after it, 0 to 5
    pub recover: f32,
    /// before it may be used again, 0 to 600
    pub cooldown: f32,
}

/// The space an ability covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// a fan in front of the user
    Arc { deg: f32, reach_m: f32 },
    /// a thing that flies
    Projectile { speed_mps: f32, radius_m: f32, range_m: f32, gravity_mps2: f32 },
    /// one thing within reach
    Target { reach_m: f32 },
    /// the user alone
    SelfOnly,
}

/// What an ability does to what it covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// half-hearts, `min` to `max` (both 1 to 20 in the file), always physical
    Damage { min: u8, max: u8 },
    /// pushed away, in metres
    Knockback { metres: f32 },
    /// slower by `factor` (the share of speed kept) for `secs`
    Slow { factor: f32, secs: f32 },
}

/// One ability.
#[derive(Clone, Debug, PartialEq)]
pub struct AbilityDef {
    pub id: String,
    pub name: String,
    pub style: Style,
    pub cost: Cost,
    pub time: Timing,
    pub shape: Shape,
    pub effects: Vec<Effect>,
    /// the action points a turn-based use would cost; kept so the file keeps combat.md's shape,
    /// and unused in M1
    pub turn_ap: Option<u8>,
}

/// A named bundle of abilities: a bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kit {
    pub id: String,
    pub name: String,
    /// ids of abilities in the same file
    pub abilities: Vec<String>,
}

/// Every ability and kit, in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Abilities {
    abilities: Vec<AbilityDef>,
    kits: Vec<Kit>,
}

impl Abilities {
    /// Reads and checks an abilities file; the first problem is the error, naming its path.
    pub fn parse(text: &str) -> Result<Abilities, String> {
        if text.len() > MAX_JSON {
            return Err(format!("abilities.json is over {MAX_JSON} bytes"));
        }
        let v: Value = serde_json::from_str(text).map_err(|e| format!("abilities.json: {e}"))?;
        let obj = v.as_object().ok_or("abilities.json: expected an object")?;
        only_keys(obj, &["version", "abilities", "kits"], "abilities.json")?;
        if obj.get("version").and_then(Value::as_u64) != Some(1) {
            return Err("abilities.json.version: must be 1".into());
        }
        let list = array(obj, "abilities", "abilities.json", MAX_ABILITIES)?;
        let mut abilities: Vec<AbilityDef> = Vec::with_capacity(list.len());
        for (i, a) in list.iter().enumerate() {
            let def = parse_ability(a, &format!("abilities[{i}]"))?;
            if abilities.iter().any(|d| d.id == def.id) {
                return Err(format!("abilities[{i}].id: {:?} is listed twice", def.id));
            }
            abilities.push(def);
        }
        let list = array(obj, "kits", "abilities.json", MAX_KITS)?;
        let mut kits: Vec<Kit> = Vec::with_capacity(list.len());
        for (i, k) in list.iter().enumerate() {
            let kit = parse_kit(k, &format!("kits[{i}]"), &abilities)?;
            if kits.iter().any(|d| d.id == kit.id) {
                return Err(format!("kits[{i}].id: {:?} is listed twice", kit.id));
            }
            kits.push(kit);
        }
        Ok(Abilities { abilities, kits })
    }

    /// The ability with this id.
    pub fn get(&self, id: &str) -> Option<&AbilityDef> {
        self.abilities.iter().find(|a| a.id == id)
    }

    /// The kit with this id.
    pub fn kit(&self, id: &str) -> Option<&Kit> {
        self.kits.iter().find(|k| k.id == id)
    }

    /// Every ability, in file order.
    pub fn iter(&self) -> impl Iterator<Item = &AbilityDef> {
        self.abilities.iter()
    }

    pub fn len(&self) -> usize {
        self.abilities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.abilities.is_empty()
    }
}

/// The abilities in `data/abilities.json` (compiled in). A file that does not parse gives the
/// empty set: this crate logs nothing, and the tests below fail on such a file.
pub fn builtin() -> &'static Abilities {
    static BUILTIN: OnceLock<Abilities> = OnceLock::new();
    BUILTIN.get_or_init(|| Abilities::parse(include_str!("../../../../data/abilities.json")).unwrap_or_default())
}

type Obj = Map<String, Value>;

fn only_keys(obj: &Obj, allowed: &[&str], path: &str) -> Result<(), String> {
    match obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("{path}: unknown key {k:?}")),
        None => Ok(()),
    }
}

fn object<'a>(v: &'a Value, path: &str) -> Result<&'a Obj, String> {
    v.as_object().ok_or_else(|| format!("{path}: expected an object"))
}

fn field<'a>(obj: &'a Obj, key: &str, path: &str) -> Result<&'a Value, String> {
    obj.get(key).ok_or_else(|| format!("{path}: missing {key}"))
}

fn array<'a>(obj: &'a Obj, key: &str, path: &str, max: usize) -> Result<&'a Vec<Value>, String> {
    let list = field(obj, key, path)?.as_array().ok_or_else(|| format!("{path}.{key}: expected a list"))?;
    if list.len() > max {
        return Err(format!("{path}.{key}: at most {max} entries"));
    }
    Ok(list)
}

fn string(obj: &Obj, key: &str, path: &str) -> Result<String, String> {
    field(obj, key, path)?.as_str().map(str::to_string).ok_or_else(|| format!("{path}.{key}: expected a string"))
}

fn is_id(s: &str) -> bool {
    // the same rule the wire's ability check uses, so a loaded ability is never refused on the wire
    crate::item::id_ok(s)
}

fn id(obj: &Obj, path: &str) -> Result<String, String> {
    let s = string(obj, "id", path)?;
    if !is_id(&s) {
        return Err(format!("{path}.id: an id is 1 to {MAX_ID} of a-z, 0-9 and _"));
    }
    Ok(s)
}

fn name(obj: &Obj, path: &str) -> Result<String, String> {
    let s = string(obj, "name", path)?;
    if !(1..=MAX_NAME).contains(&s.chars().count()) || s.chars().any(char::is_control) {
        return Err(format!("{path}.name: 1 to {MAX_NAME} characters, no control characters"));
    }
    Ok(s)
}

/// A finite number in `lo..=hi`. A string such as `"1e999"` is not a number and is refused.
fn num(obj: &Obj, key: &str, path: &str, lo: f32, hi: f32) -> Result<f32, String> {
    let n = field(obj, key, path)?.as_f64().ok_or_else(|| format!("{path}.{key}: expected a number"))?;
    let n = n as f32;
    if !n.is_finite() || !(lo..=hi).contains(&n) {
        return Err(format!("{path}.{key}: {lo} to {hi}"));
    }
    Ok(n)
}

/// A whole number in `lo..=hi`.
fn whole(obj: &Obj, key: &str, path: &str, lo: u8, hi: u8) -> Result<u8, String> {
    match field(obj, key, path)?.as_u64() {
        Some(n) if (u64::from(lo)..=u64::from(hi)).contains(&n) => Ok(n as u8),
        _ => Err(format!("{path}.{key}: a whole number, {lo} to {hi}")),
    }
}

fn parse_ability(v: &Value, path: &str) -> Result<AbilityDef, String> {
    let obj = object(v, path)?;
    only_keys(obj, &["id", "name", "style", "cost", "time", "shape", "effects", "turn"], path)?;
    let (id, name) = (id(obj, path)?, name(obj, path)?);
    let style = match string(obj, "style", path)?.as_str() {
        "melee" => Style::Melee,
        "ranged" => Style::Ranged,
        _ => return Err(format!("{path}.style: \"melee\" or \"ranged\"")),
    };
    let cost = parse_cost(field(obj, "cost", path)?, &format!("{path}.cost"))?;
    let time = parse_time(field(obj, "time", path)?, &format!("{path}.time"))?;
    let shape = parse_shape(field(obj, "shape", path)?, &format!("{path}.shape"))?;
    let fits = match style {
        Style::Ranged => matches!(shape, Shape::Projectile { .. }),
        Style::Melee => matches!(shape, Shape::Arc { .. } | Shape::Target { .. }),
    };
    if !fits {
        let want = if style == Style::Ranged { "a projectile shape" } else { "an arc or target shape" };
        return Err(format!("{path}.shape: a {} ability needs {want}", if style == Style::Ranged { "ranged" } else { "melee" }));
    }
    let effects = array(obj, "effects", path, MAX_EFFECTS)?
        .iter()
        .enumerate()
        .map(|(i, e)| parse_effect(e, &format!("{path}.effects[{i}]")))
        .collect::<Result<Vec<_>, _>>()?;
    let turn_ap = match obj.get("turn") {
        None => None,
        Some(t) => {
            let tp = format!("{path}.turn");
            let t = object(t, &tp)?;
            only_keys(t, &["ap"], &tp)?;
            Some(whole(t, "ap", &tp, 0, u8::MAX)?)
        }
    };
    Ok(AbilityDef { id, name, style, cost, time, shape, effects, turn_ap })
}

fn parse_cost(v: &Value, path: &str) -> Result<Cost, String> {
    let obj = object(v, path)?;
    // Only stamina: `mana` and every other key is refused as unknown.
    only_keys(obj, &["stamina"], path)?;
    Ok(Cost { stamina: num(obj, "stamina", path, 0.0, super::STAMINA_MAX)? })
}

fn parse_time(v: &Value, path: &str) -> Result<Timing, String> {
    let obj = object(v, path)?;
    only_keys(obj, &["cast", "recover", "cooldown"], path)?;
    Ok(Timing {
        cast: num(obj, "cast", path, 0.0, 3.0)?,
        recover: num(obj, "recover", path, 0.0, 5.0)?,
        cooldown: num(obj, "cooldown", path, 0.0, 600.0)?,
    })
}

/// A shape is an object with one key: `{ "arc": { .. } }`, `{ "projectile": { .. } }`,
/// `{ "target": { .. } }` or `{ "self": {} }`.
fn parse_shape(v: &Value, path: &str) -> Result<Shape, String> {
    let obj = object(v, path)?;
    let mut keys = obj.keys();
    let (Some(kind), None) = (keys.next(), keys.next()) else {
        return Err(format!("{path}: exactly one of arc, projectile, target, self"));
    };
    let p = format!("{path}.{kind}");
    let body = object(&obj[kind], &p)?;
    match kind.as_str() {
        "arc" => {
            only_keys(body, &["deg", "reach_m"], &p)?;
            Ok(Shape::Arc { deg: num(body, "deg", &p, 10.0, 360.0)?, reach_m: num(body, "reach_m", &p, 0.5, 16.0)? })
        }
        "projectile" => {
            only_keys(body, &["speed_mps", "radius_m", "range_m", "gravity_mps2"], &p)?;
            // Gravity is optional (a straight shot) and capped near the body's own fall.
            let gravity_mps2 = if body.contains_key("gravity_mps2") { num(body, "gravity_mps2", &p, 0.0, 40.0)? } else { 0.0 };
            Ok(Shape::Projectile {
                speed_mps: num(body, "speed_mps", &p, 5.0, 60.0)?,
                radius_m: num(body, "radius_m", &p, 0.05, 1.0)?,
                range_m: num(body, "range_m", &p, 1.0, 64.0)?,
                gravity_mps2,
            })
        }
        "target" => {
            only_keys(body, &["reach_m"], &p)?;
            Ok(Shape::Target { reach_m: num(body, "reach_m", &p, 0.5, 16.0)? })
        }
        "self" => {
            only_keys(body, &[], &p)?;
            Ok(Shape::SelfOnly)
        }
        _ => Err(format!("{path}: unknown key {kind:?}")),
    }
}

/// An effect is an object with one key, like a shape.
fn parse_effect(v: &Value, path: &str) -> Result<Effect, String> {
    let obj = object(v, path)?;
    let mut keys = obj.keys();
    let (Some(kind), None) = (keys.next(), keys.next()) else {
        return Err(format!("{path}: exactly one of damage, knockback, slow"));
    };
    let p = format!("{path}.{kind}");
    let body = object(&obj[kind], &p)?;
    match kind.as_str() {
        "damage" => {
            only_keys(body, &["min", "max", "kind"], &p)?;
            if let Some(k) = body.get("kind")
                && k.as_str() != Some("physical")
            {
                return Err(format!("{p}.kind: only \"physical\""));
            }
            let (min, max) = (whole(body, "min", &p, 1, 20)?, whole(body, "max", &p, 1, 20)?);
            if min > max {
                return Err(format!("{p}.min: at most max ({max})"));
            }
            Ok(Effect::Damage { min, max })
        }
        "knockback" => {
            only_keys(body, &["metres"], &p)?;
            Ok(Effect::Knockback { metres: num(body, "metres", &p, 0.0, KNOCK_MAX_M)? })
        }
        "slow" => {
            only_keys(body, &["factor", "secs"], &p)?;
            Ok(Effect::Slow { factor: num(body, "factor", &p, 0.1, 0.95)?, secs: num(body, "secs", &p, 0.1, 10.0)? })
        }
        _ => Err(format!("{path}: unknown key {kind:?}")),
    }
}

fn parse_kit(v: &Value, path: &str, known: &[AbilityDef]) -> Result<Kit, String> {
    let obj = object(v, path)?;
    only_keys(obj, &["id", "name", "abilities"], path)?;
    let (id, name) = (id(obj, path)?, name(obj, path)?);
    let list = array(obj, "abilities", path, MAX_KIT)?;
    let mut abilities: Vec<String> = Vec::with_capacity(list.len());
    for (i, a) in list.iter().enumerate() {
        let p = format!("{path}.abilities[{i}]");
        let a = a.as_str().ok_or_else(|| format!("{p}: expected a string"))?;
        if !known.iter().any(|d| d.id == a) {
            return Err(format!("{p}: {a:?} is not an ability in this file"));
        }
        if abilities.iter().any(|x| x == a) {
            return Err(format!("{p}: {a:?} is in the kit twice"));
        }
        abilities.push(a.to_string());
    }
    Ok(Kit { id, name, abilities })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{
        "version": 1,
        "abilities": [
            { "id": "cleave", "name": "Cleave", "style": "melee", "cost": {"stamina": 20},
              "time": {"cast": 0, "recover": 0.6, "cooldown": 4}, "turn": {"ap": 2},
              "shape": {"arc": {"deg": 90, "reach_m": 2.5}},
              "effects": [{"damage": {"min": 3, "max": 4, "kind": "physical"}}, {"knockback": {"metres": 1}}] },
            { "id": "shoot", "name": "Shoot", "style": "ranged", "cost": {"stamina": 10},
              "time": {"cast": 0.4, "recover": 0.3, "cooldown": 1},
              "shape": {"projectile": {"speed_mps": 18, "radius_m": 0.3, "range_m": 30, "gravity_mps2": 9}},
              "effects": [{"damage": {"min": 2, "max": 2}}, {"slow": {"factor": 0.5, "secs": 2}}] }
        ],
        "kits": [ { "id": "warrior", "name": "Warrior", "abilities": ["cleave", "shoot"] } ]
    }"#;

    /// `GOOD` with one piece of text swapped, for the refusal tests.
    fn with(from: &str, to: &str) -> Result<Abilities, String> {
        assert!(GOOD.contains(from), "{from} is in GOOD");
        Abilities::parse(&GOOD.replacen(from, to, 1))
    }

    fn refused(r: Result<Abilities, String>, needle: &str) {
        let e = r.expect_err("should be refused");
        assert!(e.contains(needle), "{e:?} should contain {needle:?}");
    }

    #[test]
    fn a_minimal_good_file_reads() {
        let a = Abilities::parse(GOOD).expect("good");
        assert_eq!(a.len(), 2);
        let c = a.get("cleave").expect("cleave");
        assert_eq!(c.style, Style::Melee);
        assert_eq!(c.cost, Cost { stamina: 20.0 });
        assert_eq!(c.time, Timing { cast: 0.0, recover: 0.6, cooldown: 4.0 });
        assert_eq!(c.shape, Shape::Arc { deg: 90.0, reach_m: 2.5 });
        assert_eq!(c.effects, vec![Effect::Damage { min: 3, max: 4 }, Effect::Knockback { metres: 1.0 }]);
        assert_eq!(c.turn_ap, Some(2));
        let s = a.get("shoot").expect("shoot");
        assert_eq!(s.turn_ap, None);
        assert_eq!(s.shape, Shape::Projectile { speed_mps: 18.0, radius_m: 0.3, range_m: 30.0, gravity_mps2: 9.0 });
        assert_eq!(a.kit("warrior").expect("kit").abilities, ["cleave", "shoot"]);
        assert_eq!(a.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["cleave", "shoot"]);
        assert!(a.get("nope").is_none() && a.kit("nope").is_none());
    }

    #[test]
    fn the_empty_file_reads() {
        let a = Abilities::parse(r#"{"version":1,"abilities":[],"kits":[]}"#).expect("empty");
        assert!(a.is_empty());
    }

    #[test]
    fn the_embedded_file_reads() {
        // `builtin` hides a failure as the empty set, so check the text itself.
        Abilities::parse(include_str!("../../../../data/abilities.json")).expect("data/abilities.json parses");
        let _ = builtin();
    }

    #[test]
    fn an_unknown_key_is_refused() {
        refused(with(r#""name": "Cleave","#, r#""name": "Cleave", "loot": 1,"#), "abilities[0]: unknown key \"loot\"");
        refused(with(r#""recover": 0.6,"#, r#""recover": 0.6, "haste": 1,"#), "abilities[0].time: unknown key");
        refused(Abilities::parse(r#"{"version":1,"abilities":[],"kits":[],"x":1}"#), "unknown key");
        refused(with(r#""deg": 90,"#, r#""deg": 90, "width": 1,"#), "abilities[0].shape.arc: unknown key");
    }

    #[test]
    fn a_mana_cost_or_a_magic_kind_is_refused() {
        refused(with(r#""cost": {"stamina": 20}"#, r#""cost": {"stamina": 20, "mana": 5}"#), "abilities[0].cost: unknown key \"mana\"");
        refused(with(r#""cost": {"stamina": 20}"#, r#""cost": {"mana": 5}"#), "unknown key \"mana\"");
        refused(with(r#""kind": "physical""#, r#""kind": "fire""#), "only \"physical\"");
    }

    #[test]
    fn a_duplicate_id_is_refused() {
        refused(with(r#""id": "shoot""#, r#""id": "cleave""#), "abilities[1].id: \"cleave\" is listed twice");
        let two = GOOD.replace(r#"{ "id": "warrior", "name": "Warrior", "abilities": ["cleave", "shoot"] }"#, r#"{ "id": "w", "name": "W", "abilities": [] }, { "id": "w", "name": "V", "abilities": [] }"#);
        refused(Abilities::parse(&two), "kits[1].id: \"w\" is listed twice");
    }

    #[test]
    fn a_bad_id_is_refused() {
        refused(with(r#""id": "cleave""#, r#""id": "Cleave""#), "abilities[0].id");
        refused(with(r#""id": "cleave""#, r#""id": "a-b""#), "abilities[0].id");
        refused(with(r#""id": "cleave""#, r#""id": """#), "abilities[0].id");
        let long = format!(r#""id": "{}""#, "a".repeat(33));
        refused(with(r#""id": "cleave""#, &long), "abilities[0].id");
        let ok = format!(r#""id": "{}""#, "a".repeat(32));
        // The kit still names "cleave", so only the id check is under test: it must not be the error.
        let e = with(r#""id": "cleave""#, &ok).expect_err("the kit names cleave");
        assert!(e.starts_with("kits[0]"), "{e}");
    }

    #[test]
    fn a_kit_naming_a_missing_ability_is_refused() {
        refused(with(r#"["cleave", "shoot"]"#, r#"["cleave", "fireball"]"#), "kits[0].abilities[1]: \"fireball\"");
        refused(with(r#"["cleave", "shoot"]"#, r#"["cleave", "cleave"]"#), "in the kit twice");
    }

    #[test]
    fn a_non_finite_number_is_refused() {
        refused(with(r#""deg": 90"#, r#""deg": "1e999""#), "abilities[0].shape.arc.deg: expected a number");
        refused(with(r#""stamina": 20"#, r#""stamina": "inf""#), "abilities[0].cost.stamina");
        // A number written out of f64's range is a parse error, not an infinity.
        assert!(with(r#""deg": 90"#, r#""deg": 1e999"#).is_err());
    }

    #[test]
    fn a_number_over_its_cap_is_refused() {
        refused(with(r#""deg": 90"#, r#""deg": 361"#), "abilities[0].shape.arc.deg");
        refused(with(r#""deg": 90"#, r#""deg": 9"#), "abilities[0].shape.arc.deg");
        refused(with(r#""reach_m": 2.5"#, r#""reach_m": 16.5"#), "abilities[0].shape.arc.reach_m");
        refused(with(r#""cast": 0,"#, r#""cast": 3.1,"#), "abilities[0].time.cast");
        refused(with(r#""cooldown": 4"#, r#""cooldown": 601"#), "abilities[0].time.cooldown");
        refused(with(r#""max": 4"#, r#""max": 21"#), "abilities[0].effects[0].damage.max");
        refused(with(r#""min": 3, "max": 4"#, r#""min": 5, "max": 4"#), "abilities[0].effects[0].damage.min");
        refused(with(r#""min": 3"#, r#""min": 0"#), "abilities[0].effects[0].damage.min");
        refused(with(r#""metres": 1"#, r#""metres": 4.5"#), "knockback.metres");
        refused(with(r#""factor": 0.5"#, r#""factor": 0.99"#), "slow.factor");
        refused(with(r#""secs": 2"#, r#""secs": 11"#), "slow.secs");
        refused(with(r#""speed_mps": 18"#, r#""speed_mps": 4"#), "projectile.speed_mps");
        refused(with(r#""range_m": 30"#, r#""range_m": 65"#), "projectile.range_m");
        refused(with(r#""radius_m": 0.3"#, r#""radius_m": 1.5"#), "projectile.radius_m");
        refused(with(r#""stamina": 20"#, r#""stamina": 101"#), "cost.stamina");
        refused(Abilities::parse(&" ".repeat(MAX_JSON + 1)), "is over");
    }

    #[test]
    fn a_list_over_its_cap_is_refused() {
        let one = |i: usize| format!(r#"{{"id":"a{i}","name":"A","style":"melee","cost":{{"stamina":1}},"time":{{"cast":0,"recover":0,"cooldown":0}},"shape":{{"target":{{"reach_m":2}}}},"effects":[]}}"#);
        let many = |n: usize| (0..n).map(one).collect::<Vec<_>>().join(",");
        let file = |n: usize, kits: &str| format!(r#"{{"version":1,"abilities":[{}],"kits":[{kits}]}}"#, many(n));
        assert!(Abilities::parse(&file(MAX_ABILITIES, "")).is_ok());
        refused(Abilities::parse(&file(MAX_ABILITIES + 1, "")), "abilities.json.abilities: at most 256");
        let kit = |n: usize| {
            let names = (0..n).map(|i| format!("\"a{i}\"")).collect::<Vec<_>>().join(",");
            format!(r#"{{"id":"k","name":"K","abilities":[{names}]}}"#)
        };
        assert!(Abilities::parse(&file(MAX_KIT + 1, &kit(MAX_KIT))).is_ok());
        refused(Abilities::parse(&file(MAX_KIT + 1, &kit(MAX_KIT + 1))), "kits[0].abilities: at most 12");
        let kits = (0..=MAX_KITS).map(|i| format!(r#"{{"id":"k{i}","name":"K","abilities":[]}}"#)).collect::<Vec<_>>().join(",");
        refused(Abilities::parse(&file(0, &kits)), "abilities.json.kits: at most 32");
        let five = r#"[{"damage":{"min":1,"max":1}},{"damage":{"min":1,"max":1}},{"damage":{"min":1,"max":1}},{"damage":{"min":1,"max":1}},{"damage":{"min":1,"max":1}}]"#;
        refused(with(r#""effects": [{"damage": {"min": 3, "max": 4, "kind": "physical"}}, {"knockback": {"metres": 1}}]"#, &format!(r#""effects": {five}"#)), "abilities[0].effects: at most 4");
    }

    #[test]
    fn a_ranged_ability_needs_a_projectile_and_a_melee_one_an_arc_or_target() {
        refused(with(r#""style": "ranged""#, r#""style": "melee""#), "abilities[1].shape: a melee ability needs an arc or target shape");
        refused(with(r#""style": "melee""#, r#""style": "ranged""#), "abilities[0].shape: a ranged ability needs a projectile shape");
        refused(with(r#""shape": {"arc": {"deg": 90, "reach_m": 2.5}}"#, r#""shape": {"self": {}}"#), "needs an arc or target shape");
        assert!(with(r#""shape": {"arc": {"deg": 90, "reach_m": 2.5}}"#, r#""shape": {"target": {"reach_m": 3}}"#).is_ok());
    }

    #[test]
    fn a_wrong_type_or_shape_is_refused() {
        refused(Abilities::parse("[]"), "expected an object");
        refused(Abilities::parse("not json"), "abilities.json:");
        refused(Abilities::parse(r#"{"version":2,"abilities":[],"kits":[]}"#), "version");
        refused(with(r#""style": "melee""#, r#""style": "spell""#), "abilities[0].style");
        refused(with(r#""shape": {"arc": {"deg": 90, "reach_m": 2.5}}"#, r#""shape": {"cone": {}}"#), "unknown key \"cone\"");
        refused(with(r#""name": "Cleave""#, r#""name": "Cle\u0007ave""#), "abilities[0].name");
        refused(with(r#""turn": {"ap": 2}"#, r#""turn": {"ap": 300}"#), "abilities[0].turn.ap");
        refused(with(r#""turn": {"ap": 2}"#, r#""turn": {"ap": 2, "x": 1}"#), "abilities[0].turn: unknown key");
    }
}
