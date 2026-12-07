use crate::world::idem_key;
use serde_json::json;

/// A `Make` body (as `make_body` builds it) with its place set to `x`.
fn body(x: f64) -> serde_json::Value {
    json!({ "at": [x, 0.0, 2.5], "axis": "x", "size": [1.0, 2.0], "yaw": 0, "to": "yard" })
}

#[test]
fn idem_key_is_stable_for_one_purchase() {
    // the same world, account, id and body give the same request id, whichever connection sends it
    assert_eq!(idem_key("yard", 8, 3, &body(1.5)), idem_key("yard", 8, 3, &body(1.5)));
    let key = idem_key("yard", 8, 3, &body(1.5));
    assert_eq!(key.len(), 32);
    assert!(key.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn idem_key_is_the_same_whatever_order_the_body_was_built_in() {
    // serde_json keeps object keys sorted (no preserve_order), so the body's text is canonical
    let a = json!({ "at": 1, "yaw": 2 });
    let b = json!({ "yaw": 2, "at": 1 });
    assert_eq!(idem_key("yard", 8, 3, &a), idem_key("yard", 8, 3, &b));
}

#[test]
fn idem_key_differs_by_id_account_world_and_body() {
    let base = idem_key("yard", 8, 3, &body(1.5));
    assert_ne!(base, idem_key("yard", 8, 4, &body(1.5)));
    assert_ne!(base, idem_key("yard", 9, 3, &body(1.5)));
    assert_ne!(base, idem_key("void", 8, 3, &body(1.5)));
    // the same edit id with another place is another request, not the first portal again
    assert_ne!(base, idem_key("yard", 8, 3, &body(2.5)));
}
