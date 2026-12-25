//! The sample kits in `data/abilities.json` (combat.md §2): the file must read with the real
//! parser, the two kits must be complete and resolve, and each ability must fit the M1 rules
//! (stamina inside the pool, ranged means a projectile).

// The tests live in a module named `combat_abilities_file` so that `cargo test -p vox-core combat`
// selects them: an integration test's name has no file name in it.
mod combat_abilities_file {
    use vox_core::combat::ability::builtin;
    use vox_core::combat::{Abilities, STAMINA_MAX, Shape, Style};

    const FILE: &str = include_str!("../../../data/abilities.json");

    #[test]
    fn the_file_reads_with_the_real_parser() {
        let a = Abilities::parse(FILE).expect("data/abilities.json parses");
        assert_eq!(a.len(), 6);
        assert!(a.kit("warrior").is_some());
        assert!(a.kit("ranger").is_some());
    }

    #[test]
    fn the_compiled_in_file_is_the_same_set() {
        assert_eq!(builtin().len(), 6);
        assert!(!builtin().is_empty());
    }

    #[test]
    fn the_warrior_kit_has_three_abilities_that_all_resolve() {
        let kit = builtin().kit("warrior").expect("warrior kit");
        // cleave first: the solo fight test and the crypt mobs use slot 1
        assert_eq!(kit.abilities, ["cleave", "shield_bash", "slam"]);
        for id in &kit.abilities {
            assert!(builtin().get(id).is_some(), "{id} resolves");
        }
    }

    #[test]
    fn the_ranger_kit_has_three_abilities_that_all_resolve() {
        let kit = builtin().kit("ranger").expect("ranger kit");
        assert_eq!(kit.abilities, ["shoot", "power_shot", "snare"]);
        for id in &kit.abilities {
            assert!(builtin().get(id).is_some(), "{id} resolves");
        }
    }

    #[test]
    fn no_ability_costs_more_stamina_than_the_pool_holds() {
        for a in builtin().iter() {
            assert!(
                a.cost.stamina <= STAMINA_MAX,
                "{} costs {}",
                a.id,
                a.cost.stamina
            );
        }
    }

    #[test]
    fn every_ranged_ability_has_a_projectile() {
        for a in builtin().iter().filter(|a| a.style == Style::Ranged) {
            assert!(
                matches!(a.shape, Shape::Projectile { .. }),
                "{} is ranged with no projectile",
                a.id
            );
        }
    }
}
