//! World rules: what the people and creatures of a world may do, and what follows when they do
//! it (docs/design/world-generators.md, "World rules"). Part of the world's spec, not of a
//! generator: a generator only says which preset its world starts from and where its special
//! places are.
//!
//! The pieces: a [`Verb`] names an action (harm, cast, trade, build, break, take, enter...); a
//! [`Law`] says what happens when someone does it ([`Effect`]), with exceptions by [`Who`]; a
//! [`Zone`] is an area with laws; a [`Dials`] preset ("no magic, no killing, a market in the
//! middle") expands to laws so an author turns five dials instead of writing thirty laws. A
//! world's [`Rules`] are a default preset and its zones, and [`Rules::check`] answers one
//! question: may this actor do this verb here, and what follows. NPCs and players are asked the
//! same way. A law may name a `hook` (a Luau handler for the odd case); the server does not run
//! hooks yet, the name is data kept for it.
//!
//! Integer-only and engine-free, so the server and tools agree and it builds for wasm.

use serde::{Deserialize, Serialize};

mod dials;
mod fly;
mod record;
pub use dials::{Building, Dials, Economy, Lawfulness, Lethality, Magic, preset};
pub use fly::{FLY_AFTER_S, FlyWatch};
pub use record::Standing;

#[cfg(test)]
mod tests;

/// Something an actor does that a world may allow, refuse or charge for.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Verb {
    /// Hurt another being.
    Harm,
    /// Use magic.
    Cast,
    /// Call a creature into being.
    Summon,
    /// Buy, sell or barter.
    Trade,
    /// Place a block.
    Build,
    /// Break a block.
    Break,
    /// Pick up what is not yours (theft).
    Take,
    /// Come in: a doorway, a zone.
    Enter,
    /// Leave the ground.
    Fly,
    /// Talk.
    Speak,
}

impl Verb {
    /// Every verb, for tools that list them.
    pub const ALL: [Verb; 10] = [Verb::Harm, Verb::Cast, Verb::Summon, Verb::Trade, Verb::Build, Verb::Break, Verb::Take, Verb::Enter, Verb::Fly, Verb::Speak];

    /// The verb a script or file names in lowercase (`"harm"`, `"break"`, ...).
    pub fn from_name(name: &str) -> Option<Verb> {
        Verb::ALL.into_iter().find(|v| format!("{v:?}").eq_ignore_ascii_case(name))
    }

    /// The verbs the server checks today: building and breaking at the edit. The rest are
    /// answered by [`Rules::check`] for whoever asks (agents, scripts), but no message of the
    /// wire protocol carries them yet.
    pub const ENFORCED: [Verb; 2] = [Verb::Build, Verb::Break];
}

/// Whom an exception names.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// An actor with this role (`"guard"`, `"shopkeeper"`).
    Role(String),
    /// A member of this faction.
    Faction(String),
    /// Someone carrying this item (a permit, a badge).
    Item(String),
    /// One of the zone's owners.
    Owner,
    /// A world editor.
    Editor,
}

/// What follows a verb.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Nothing is wrong. An explicit allow wins over an outer zone's refusal (a market inside a
    /// town that forbids trade).
    Allow,
    /// Not done.
    Refuse,
    /// Done, and the actor is told.
    Warn(String),
    /// Done, and it costs this much.
    Fine { currency: String, amount: u32 },
    /// Done, and recorded under this name for scripts and guards to see.
    Flag(String),
    /// Not done, and the actor is sent out of the zone.
    Eject,
}

impl Effect {
    /// Whether the action does not happen.
    pub fn blocks(&self) -> bool {
        matches!(self, Effect::Refuse | Effect::Eject)
    }
}

/// One rule: `verb` has `effect`, except for actors matching any of `except`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Law {
    pub verb: Verb,
    pub effect: Effect,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub except: Vec<Who>,
    /// A Luau handler for the odd case, named; kept as data until the server runs hooks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook: Option<String>,
}

impl Law {
    pub fn new(verb: Verb, effect: Effect) -> Law {
        Law { verb, effect, except: Vec::new(), hook: None }
    }

    /// This law with exceptions.
    pub fn except(mut self, who: impl IntoIterator<Item = Who>) -> Law {
        self.except.extend(who);
        self
    }
}

/// Where a zone is, in the world's blocks.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum Area {
    /// Everywhere.
    World,
    /// A rectangle on the ground plane: `min` and `max` are `[x, z]`, `max` exclusive, any height.
    Rect { min: [i64; 2], max: [i64; 2] },
    /// A box: `min` and `max` are `[x, y, z]`, `max` exclusive.
    Box { min: [i64; 3], max: [i64; 3] },
}

impl Area {
    pub fn contains(&self, at: [i64; 3]) -> bool {
        match self {
            Area::World => true,
            Area::Rect { min, max } => at[0] >= min[0] && at[0] < max[0] && at[2] >= min[1] && at[2] < max[1],
            Area::Box { min, max } => (0..3).all(|i| at[i] >= min[i] && at[i] < max[i]),
        }
    }

    /// How narrow the area is: a box beats a rectangle beats the world.
    fn rank(&self) -> u8 {
        match self {
            Area::World => 0,
            Area::Rect { .. } => 1,
            Area::Box { .. } => 2,
        }
    }
}

/// An area with laws: its own, then those its preset expands to.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub name: String,
    pub area: Area,
    /// The accounts [`Who::Owner`] means here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<u64>,
    /// A named preset ([`preset`]) whose laws follow this zone's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub laws: Vec<Law>,
}

impl Zone {
    /// The zone's laws in the order they are tried: its own, then its preset's.
    fn all_laws(&self) -> Vec<Law> {
        let mut laws = self.laws.clone();
        laws.extend(self.preset.as_deref().and_then(preset).map(|d| d.laws()).unwrap_or_default());
        laws
    }
}

/// Who is asking.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Actor {
    pub account: Option<u64>,
    pub editor: bool,
    pub roles: Vec<String>,
    pub factions: Vec<String>,
    pub items: Vec<String>,
}

impl Actor {
    fn matches(&self, who: &Who, zone: &Zone) -> bool {
        match who {
            Who::Role(r) => self.roles.contains(r),
            Who::Faction(f) => self.factions.contains(f),
            Who::Item(i) => self.items.contains(i),
            Who::Owner => self.account.is_some_and(|a| zone.owners.contains(&a)),
            Who::Editor => self.editor,
        }
    }
}

/// The answer to a check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub effect: Effect,
    /// The zone whose law decided (`""` when none did, or the world's own).
    pub zone: String,
    /// A sentence for the actor when the effect is not [`Effect::Allow`].
    pub reason: String,
    /// The deciding law's hook, if it names one: the server asks it before acting on the verdict.
    pub hook: Option<String>,
}

impl Verdict {
    /// This verdict with the effect a hook gave in place of the law's, and its own reason.
    pub fn with_effect(mut self, effect: Effect, reason: String) -> Verdict {
        self.effect = effect;
        self.reason = reason;
        self.hook = None;
        self
    }
}

impl Verdict {
    pub fn blocks(&self) -> bool {
        self.effect.blocks()
    }
}

/// A world's rules: a default preset and its zones.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// The preset that holds where no zone has a law (`"city"`, `"crypt"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<Zone>,
}

impl Rules {
    /// Whether there is nothing to check (every action is allowed).
    pub fn is_empty(&self) -> bool {
        self.preset.is_none() && self.zones.is_empty()
    }

    /// These rules with a default preset when none is set (a generator's `rules()` name).
    pub fn with_preset(mut self, name: &str) -> Rules {
        if self.preset.is_none() && !name.is_empty() {
            self.preset = Some(name.to_string());
        }
        self
    }

    /// These rules with more zones (a generator's special places), after the ones already here.
    pub fn with_zones(mut self, zones: impl IntoIterator<Item = Zone>) -> Rules {
        self.zones.extend(zones);
        self
    }

    /// An error naming a preset that does not exist, so a typo in `world.ron` is found at load.
    pub fn validate(&self) -> Result<(), String> {
        let names = self.preset.iter().chain(self.zones.iter().filter_map(|z| z.preset.as_ref()));
        for n in names {
            if preset(n).is_none() {
                return Err(format!("rules: no preset named {n:?}"));
            }
        }
        Ok(())
    }

    /// May `actor` do `verb` at block `at`, and what follows. The narrowest zone holding `at`
    /// that has a law for the verb (one the actor is not excepted from) decides; a later zone of
    /// equal width beats an earlier; the default preset decides where no zone does; with no law
    /// anywhere the verb is allowed.
    pub fn check(&self, actor: &Actor, verb: Verb, at: [i64; 3]) -> Verdict {
        let mut inside: Vec<(usize, &Zone)> = self.zones.iter().enumerate().filter(|(_, z)| z.area.contains(at)).collect();
        inside.sort_by_key(|(i, z)| std::cmp::Reverse((z.area.rank(), *i)));
        for (_, zone) in inside {
            if let Some(v) = decide(&zone.all_laws(), actor, verb, zone) {
                return v;
            }
        }
        if let Some(d) = self.preset.as_deref().and_then(preset) {
            let world = Zone { name: String::new(), area: Area::World, owners: Vec::new(), preset: None, laws: Vec::new() };
            if let Some(v) = decide(&d.laws(), actor, verb, &world) {
                return v;
            }
        }
        Verdict { effect: Effect::Allow, zone: String::new(), reason: String::new(), hook: None }
    }
}

impl Rules {
    /// May `actor` do `verb` anywhere in the box `min..=max` (corners inclusive, any order)? The
    /// first blocking verdict among the world's own (at the box's low corner) and every zone the box
    /// touches (asked at the corner of the overlap) is returned; otherwise the verdict at the low
    /// corner. A zone's laws are judged where the box meets it, so a fill that reaches into a
    /// no-build zone is refused although its corners are outside.
    pub fn check_box(&self, actor: &Actor, verb: Verb, a: [i64; 3], b: [i64; 3]) -> Verdict {
        let lo: [i64; 3] = std::array::from_fn(|i| a[i].min(b[i]));
        let hi: [i64; 3] = std::array::from_fn(|i| a[i].max(b[i]));
        let mut first = self.check(actor, verb, lo);
        if first.blocks() {
            return first;
        }
        for z in &self.zones {
            let at = match &z.area {
                Area::World => lo,
                Area::Rect { min, max } if (0..2).all(|i| lo[i * 2] < max[i] && hi[i * 2] >= min[i]) => [lo[0].max(min[0]), lo[1], lo[2].max(min[1])],
                Area::Box { min, max } if (0..3).all(|i| lo[i] < max[i] && hi[i] >= min[i]) => std::array::from_fn(|i| lo[i].max(min[i])),
                _ => continue,
            };
            let v = self.check(actor, verb, at);
            if v.blocks() {
                return v;
            }
            if first.zone.is_empty() && !v.zone.is_empty() && v.effect != Effect::Allow {
                first = v;
            }
        }
        first
    }
}

/// The first law for `verb` that does not except `actor`, as a verdict.
fn decide(laws: &[Law], actor: &Actor, verb: Verb, zone: &Zone) -> Option<Verdict> {
    let law = laws.iter().find(|l| l.verb == verb && !l.except.iter().any(|w| actor.matches(w, zone)))?;
    let place = if zone.name.is_empty() { "here".to_string() } else { zone.name.clone() };
    let reason = match &law.effect {
        Effect::Allow => String::new(),
        Effect::Refuse => format!("{} is not allowed in {place}", verb.noun()),
        Effect::Warn(w) => w.clone(),
        Effect::Fine { currency, amount } => format!("{} in {place} costs {amount} {currency}", verb.noun()),
        Effect::Flag(f) => format!("{} in {place} is noted as {f}", verb.noun()),
        Effect::Eject => format!("{} in {place} gets you thrown out", verb.noun()),
    };
    Some(Verdict { effect: law.effect.clone(), zone: zone.name.clone(), reason, hook: law.hook.clone() })
}

impl Verb {
    /// The verb as the subject of a sentence ("Building is not allowed in the crypt").
    pub fn noun(self) -> &'static str {
        match self {
            Verb::Harm => "Harming",
            Verb::Cast => "Magic",
            Verb::Summon => "Summoning",
            Verb::Trade => "Trading",
            Verb::Build => "Building",
            Verb::Break => "Breaking blocks",
            Verb::Take => "Taking",
            Verb::Enter => "Entering",
            Verb::Fly => "Flying",
            Verb::Speak => "Speaking",
        }
    }
}
