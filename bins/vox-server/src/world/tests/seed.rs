use crate::world::*;

#[test]
fn a_stored_objective_that_does_not_seed_leaves_the_rest() {
    // no radius: the objective can't be read, so it is left out and the settings are kept
    let list = seed_from_settings(r#"{"sky":"earth","objective":{"name":"altar","at":[0,0,0]}}"#);
    assert!(list.iter().any(|c| matches!(c, Component::Settings(s) if s.json.contains("earth"))));
    assert!(!list.iter().any(|c| matches!(c, Component::Objective(_))));
}

#[test]
fn a_stored_portal_that_does_not_seed_leaves_the_settings() {
    // a name past MAX_NAME: the portals are left out, the settings are not
    let long = "p".repeat(vox_core::entity::MAX_NAME + 1);
    let s = format!(r#"{{"sky":"earth","portals":[{{"name":"{long}","at":[0,0,5],"level":"x","url":":7781","arrive":[0,0,0]}}]}}"#);
    let list = seed_from_settings(&s);
    assert!(list.iter().any(|c| matches!(c, Component::Settings(_))));
    assert!(!list.iter().any(|c| matches!(c, Component::Portal(_))));
}
