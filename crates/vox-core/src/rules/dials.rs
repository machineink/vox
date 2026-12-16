//! The dials a rules preset is made of, and the named presets worlds and generators use. A dial
//! setting expands to laws ([`Dials::laws`]), so an author says what kind of place it is and the
//! laws follow; the zone's own laws, tried first, are for what the dials cannot say.

use super::{Effect, Law, Verb, Who};
use serde::{Deserialize, Serialize};

/// How deadly harm is.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lethality {
    /// No one is hurt.
    None,
    /// Hurt, but not killed: warned.
    Knockout,
    #[default]
    Deadly,
}

/// How much magic there is.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Magic {
    /// None: no casting, no summoning.
    None,
    /// Casting is allowed; summoning is not.
    Rare,
    #[default]
    Common,
}

/// How goods change hands.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Economy {
    /// No trade.
    None,
    /// Trade is left to the world's other rules (barter, or coin by script).
    #[default]
    Open,
    /// Trade is explicitly allowed here, even where an outer zone refuses it: a marketplace.
    Market,
}

/// How hard the law comes down.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lawfulness {
    /// Nothing is recorded or charged.
    #[default]
    Anarchy,
    /// Theft is noted.
    Normal,
    /// Theft is fined and assault is noted.
    Strict,
}

/// Who may change the blocks.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Building {
    /// Anyone, as the world's own settings allow.
    #[default]
    Open,
    /// Only the zone's owners and editors place and break blocks.
    Owners,
}

/// Five dials that describe a kind of place.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dials {
    pub lethality: Lethality,
    pub magic: Magic,
    pub economy: Economy,
    pub lawfulness: Lawfulness,
    pub building: Building,
}

impl Dials {
    /// The laws these settings mean, in the order they are tried.
    pub fn laws(&self) -> Vec<Law> {
        let mut laws = Vec::new();
        match self.lethality {
            // a guard may hurt a wanted player here: the server adds that condition (the law cannot say
            // "wanted"), and the exception is what makes the verb's gate open for a guard at all
            Lethality::None => laws.push(Law::new(Verb::Harm, Effect::Refuse).except([Who::Role("guard".into())])),
            Lethality::Knockout => laws.push(Law::new(
                Verb::Harm,
                Effect::Warn("blows here knock out, they do not kill".into()),
            )),
            Lethality::Deadly => {}
        }
        match self.magic {
            Magic::None => {
                laws.push(Law::new(Verb::Cast, Effect::Refuse));
                laws.push(Law::new(Verb::Summon, Effect::Refuse));
            }
            Magic::Rare => laws.push(Law::new(Verb::Summon, Effect::Refuse)),
            Magic::Common => {}
        }
        match self.economy {
            Economy::None => laws.push(Law::new(Verb::Trade, Effect::Refuse)),
            Economy::Market => laws.push(Law::new(Verb::Trade, Effect::Allow)),
            Economy::Open => {}
        }
        match self.lawfulness {
            Lawfulness::Anarchy => {}
            Lawfulness::Normal => laws.push(Law::new(Verb::Take, Effect::Flag("theft".into()))),
            Lawfulness::Strict => {
                laws.push(Law::new(
                    Verb::Take,
                    Effect::Fine {
                        currency: "gold".into(),
                        amount: 10,
                    },
                ));
                laws.push(Law::new(Verb::Harm, Effect::Flag("assault".into())));
            }
        }
        if self.building == Building::Owners {
            let owners = [Who::Owner, Who::Editor];
            laws.push(Law::new(Verb::Build, Effect::Refuse).except(owners.clone()));
            laws.push(Law::new(Verb::Break, Effect::Refuse).except(owners));
        }
        laws
    }
}

/// The named presets: `"sanctuary"` (nothing is hurt, no magic), `"city"` (peaceful, trade only
/// in a market, the town's blocks kept), `"market"` (a city's trading square), `"crypt"` (deadly,
/// magic, nothing to trade, its walls kept), `"wild"` (no rules at all).
pub fn preset(name: &str) -> Option<Dials> {
    Some(match name {
        "sanctuary" => Dials {
            lethality: Lethality::None,
            magic: Magic::None,
            economy: Economy::None,
            lawfulness: Lawfulness::Anarchy,
            building: Building::Open,
        },
        "city" => Dials {
            lethality: Lethality::None,
            magic: Magic::Rare,
            economy: Economy::None,
            lawfulness: Lawfulness::Normal,
            building: Building::Owners,
        },
        "market" => Dials {
            lethality: Lethality::None,
            magic: Magic::Rare,
            economy: Economy::Market,
            lawfulness: Lawfulness::Strict,
            building: Building::Owners,
        },
        "crypt" => Dials {
            lethality: Lethality::Deadly,
            magic: Magic::Common,
            economy: Economy::None,
            lawfulness: Lawfulness::Anarchy,
            building: Building::Owners,
        },
        "wild" => Dials::default(),
        _ => return None,
    })
}
