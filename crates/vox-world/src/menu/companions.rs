//! The Companions screen: the tame animals you can order, with what each is doing now and a button
//! for each order (come, stay, lead you to shrines). The rows are plain data (`rows`), so they are
//! tested without Bevy; the server checks every order (it must be your animal, within reach).

use vox_core::wire::{Companion, ORDER_FOLLOW, ORDER_REACH_M, ORDER_SCOUT, ORDER_STAY};

use super::{Choice, rows::Row};

/// The line over the list: how orders work, or how to get a companion.
pub(super) fn line(none: bool) -> String {
    if none {
        "No companions yet. Sit still near an animal until it trusts you, then talk to it.".to_string()
    } else {
        format!("Orders reach animals within {ORDER_REACH_M:.0} m of you.")
    }
}

/// One row per animal: its name, what it does now, and the orders it can take.
pub(super) fn rows(list: &[Companion]) -> Vec<Row> {
    list.iter()
        .map(|c| {
            let state = if c.scout {
                "Leading you to shrines"
            } else if c.follow {
                "Following you"
            } else {
                "Staying put"
            };
            let name = if c.name.is_empty() { "Animal".to_string() } else { c.name.clone() };
            let mut buttons = vec![(Choice::Order(c.agent, ORDER_FOLLOW), "Come".to_string()), (Choice::Order(c.agent, ORDER_STAY), "Stay".to_string())];
            if c.can_scout {
                buttons.push((Choice::Order(c.agent, ORDER_SCOUT), "Lead to shrines".to_string()));
            }
            (name, state.to_string(), buttons)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pet(agent: u32, follow: bool, scout: bool, can_scout: bool) -> Companion {
        Companion { agent, name: "Hen".into(), follow, scout, can_scout }
    }

    #[test]
    fn each_animal_shows_its_state_and_only_the_orders_it_can_take() {
        let r = rows(&[pet(1, true, false, false), pet(2, false, false, true), pet(3, true, true, true)]);
        assert_eq!(r[0].1, "Following you");
        assert_eq!(r[0].2.len(), 2, "no scout order for an animal that cannot find");
        assert_eq!(r[1].1, "Staying put");
        assert_eq!(r[1].2[2], (Choice::Order(2, ORDER_SCOUT), "Lead to shrines".to_string()));
        assert_eq!(r[2].1, "Leading you to shrines");
    }

    #[test]
    fn an_unnamed_animal_is_still_listed_and_no_animals_says_how_to_get_one() {
        assert_eq!(rows(&[Companion { agent: 9, name: String::new(), follow: false, scout: false, can_scout: false }])[0].0, "Animal");
        assert!(line(true).starts_with("No companions"));
        assert!(line(false).contains("48 m"));
    }
}
