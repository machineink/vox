use super::*;

/// `editors_all` (every account an editor) is for local play only: a world with a directory
/// URL or a directory key refuses to start with it, as flags.rs does.
#[test]
fn editors_all_is_refused_with_a_directory() {
    let mut c = Config::new(":memory:", vec![]);
    c.editors_all = true;
    c.directory_url = Some("http://127.0.0.1:7700".into());
    assert_eq!(Server::start(c).err().as_deref(), Some("editors_all is for local play and tests; not with a directory"));
    let mut c = Config::new(":memory:", vec![]);
    c.editors_all = true;
    c.directory = Some(vox_core::auth::key_from_seed([9; 32]).verifying_key());
    assert!(Server::start(c).is_err());
}

/// `witnesses` (named guests as witnesses) is for local play too: a world with a directory
/// URL or key refuses to start with it, as `editors_all` is.
#[test]
fn admit_witnesses_is_refused_with_a_directory() {
    let mut c = Config::new(":memory:", vec![]);
    c.witnesses = vec!["Sam".into()];
    c.directory_url = Some("http://127.0.0.1:7700".into());
    assert_eq!(Server::start(c).err().as_deref(), Some("witnesses is for local play and tests; not with a directory"));
    let mut c = Config::new(":memory:", vec![]);
    c.witnesses = vec!["Sam".into()];
    c.directory = Some(vox_core::auth::key_from_seed([9; 32]).verifying_key());
    assert!(Server::start(c).is_err());
}
