//! `stamp_trigger_owner`: the owner a trigger keeps or takes on each kind of Put (scripting.md,
//! decision 8). The judge checks the owner that is stored, so this is what the rule rests on.

use crate::world::*;
use vox_core::trigger::{On, Trigger, Watch};

fn trigger(owner: Option<u64>, enabled: bool, name: &str) -> Trigger {
    Trigger {
        name: name.into(),
        watch: Watch::Box { min: [0, 0, 0], max: [1, 1, 1] },
        on: vec![On::Enter],
        script: [0; 16],
        func: "on_enter".into(),
        params: "{}".into(),
        owner,
        enabled,
        off: None,
    }
}

fn put(t: Trigger) -> Edit {
    Edit::Put { entity: Some(EntityId(1)), expect: None, component: Component::Trigger(t) }
}

/// The owner stored after `new` is put over `old` by an editor `judged`.
fn owner_after(old: &Trigger, new: Trigger, judged: Option<u64>) -> Option<u64> {
    match stamp_trigger_owner(put(new), judged, Some(&Component::Trigger(old.clone()))) {
        Edit::Put { component: Component::Trigger(t), .. } => t.owner,
        other => panic!("not a trigger put: {other:?}"),
    }
}

#[test]
fn stamp_trigger_owner_keeps_or_takes_the_owner_by_the_edit() {
    let old = trigger(Some(3), true, "door");
    // a new trigger is the editor's
    let fresh = match stamp_trigger_owner(put(trigger(Some(5), true, "door")), Some(9), None) {
        Edit::Put { component: Component::Trigger(t), .. } => t.owner,
        _ => unreachable!(),
    };
    assert_eq!(fresh, Some(9), "a new trigger kept the owner the client named");
    // a Put that changes nothing keeps the owner, whatever the client names
    assert_eq!(owner_after(&old, trigger(Some(5), true, "door"), Some(9)), Some(3), "a no-op took the owner");
    // a pause keeps the owner
    assert_eq!(owner_after(&old, trigger(Some(5), false, "door"), Some(9)), Some(3), "a pause took the owner");
    // a re-enable is a change, so the editor who made it owns the trigger
    let paused = Trigger { enabled: false, off: Some("why".into()), ..old.clone() };
    let reenabled = Trigger { enabled: true, off: None, ..paused.clone() };
    assert_eq!(owner_after(&paused, reenabled, Some(9)), Some(9), "a re-enable kept the old owner");
    // a change names its owner: the editor who made it, not the client's name
    assert_eq!(owner_after(&old, trigger(Some(5), true, "bell"), Some(9)), Some(9), "a foreign owner was kept");
    // a pause that also edits is a change, not a pause
    assert_eq!(owner_after(&old, trigger(Some(5), false, "bell"), Some(9)), Some(9), "a pause with an edit kept the owner");
}
