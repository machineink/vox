//! What a world remembers about an actor's breaches (`Effect::Fine` and `Effect::Flag`): the
//! fines owed, the flags raised (a count each, `"theft"`, `"assault"`) and a reputation that falls
//! with each. A small per-player record the server keeps beside the blocks; guards and scripts
//! read it ([`Standing::wanted`]). Nothing here charges a currency: the directory owns the world
//! currencies, so a fine is recorded as owed until something collects it.

use super::{Actor, Effect};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The most distinct flags or currencies one record holds, so a record stays small.
const MAX_ENTRIES: usize = 32;
/// Reputation is kept between these.
const REP_LIMIT: i32 = 1000;

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Standing {
    /// How many times each flag was raised.
    #[serde(default)]
    pub flags: BTreeMap<String, u32>,
    /// What is owed, by currency.
    #[serde(default)]
    pub owed: BTreeMap<String, u64>,
    /// Starts at 0; a flag costs 5, a fine 1 (down to -1000); [`Standing::pardon`] resets it.
    #[serde(default)]
    pub reputation: i32,
}

impl Standing {
    /// Records the effect of a breach: a flag is counted, a fine is owed; other effects leave no
    /// record. Returns whether anything changed.
    pub fn record(&mut self, effect: &Effect) -> bool {
        match effect {
            Effect::Flag(name)
                if self.flags.contains_key(name) || self.flags.len() < MAX_ENTRIES =>
            {
                *self.flags.entry(name.clone()).or_insert(0) += 1;
                self.reputation = (self.reputation - 5).max(-REP_LIMIT);
                true
            }
            Effect::Fine { currency, amount }
                if self.owed.contains_key(currency) || self.owed.len() < MAX_ENTRIES =>
            {
                let owed = self.owed.entry(currency.clone()).or_insert(0);
                *owed = owed.saturating_add(u64::from(*amount));
                self.reputation = (self.reputation - 1).max(-REP_LIMIT);
                true
            }
            _ => false,
        }
    }

    /// Whether any flag is raised: guards treat such an actor as hostile.
    pub fn wanted(&self) -> bool {
        !self.flags.is_empty()
    }

    /// Clears flags and debts (a pardon), keeping the reputation it cost.
    pub fn pardon(&mut self) {
        self.flags.clear();
        self.owed.clear();
    }

    /// Pays down what is owed in `currency` by up to `amount`; the debt is dropped when it reaches
    /// zero. Returns how much was settled (never more than was owed), so a shop charges only that.
    pub fn pay(&mut self, currency: &str, amount: u64) -> u64 {
        let Some(owed) = self.owed.get_mut(currency) else {
            return 0;
        };
        let paid = amount.min(*owed);
        *owed -= paid;
        if *owed == 0 {
            self.owed.remove(currency);
        }
        paid
    }

    pub fn is_clear(&self) -> bool {
        self.flags.is_empty() && self.owed.is_empty() && self.reputation == 0
    }
}

impl Actor {
    /// An actor for a non-player: `roles` and `factions` as an agent's `params` JSON lists them
    /// (`{"roles": ["guard"], "factions": ["town"]}`); anything else in it is ignored. Bad JSON, or
    /// entries that are not short strings, give an actor with none.
    pub fn from_params(params: &str) -> Actor {
        let list = |v: &serde_json::Value, key: &str| -> Vec<String> {
            v.get(key)
                .and_then(|a| a.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str())
                        .filter(|s| !s.is_empty() && s.len() <= 32)
                        .take(8)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        let v: serde_json::Value = serde_json::from_str(params).unwrap_or_default();
        Actor {
            roles: list(&v, "roles"),
            factions: list(&v, "factions"),
            items: list(&v, "items"),
            ..Default::default()
        }
    }
}
