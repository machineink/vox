//! Every base config the host builds names the host's one bag database, `<data>/bags.db`, and lists
//! the planets' databases to import old bags from. A base that missed it would keep its bag in
//! `atlas-<id>.db` (a planet tile) or in nothing (an instance), apart from the other worlds'.

use std::path::PathBuf;

use vox_host::{bag_imports, planet_base, world_base};

const BLOCKS: &str = include_str!("../../../data/blocks.json");

fn data_dir(what: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vox-host-bags-{}-{what}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn bags_every_base_the_host_builds_has_the_one_bag_database() {
    let data = data_dir("bases");
    std::fs::write(data.join("atlas-home.db"), b"").unwrap();
    std::fs::write(data.join("atlas-earth.db"), b"").unwrap();
    std::fs::write(data.join("limbo.db"), b"").unwrap();
    std::fs::write(data.join("atlas-home.db-wal"), b"").unwrap();
    let imports = bag_imports(&data);
    assert_eq!(imports, vec![data.join("atlas-earth.db"), data.join("atlas-home.db")], "only the planets' files, in a fixed order");
    let want = Some(data.join("bags.db"));
    let palette = || vox_core::palette_names(BLOCKS).unwrap();
    // the functions main.rs calls: `world_base` for `configure` (a --world world, an --atlas map, the instances) and `planet_base`
    let world = |db: PathBuf| world_base(&data, db, palette(), BLOCKS, &[], "127.0.0.1:7790", &imports);
    let bases = [
        ("a --world world", world(data.join("limbo.db"))),
        ("an --atlas map", world(data.join("atlas-earth.db"))),
        ("the instance base", world(":memory:".into())),
        ("a planet tile's base", planet_base(&data, "home", palette(), BLOCKS, &[], "127.0.0.1:7790", &imports)),
    ];
    for (what, cfg) in bases {
        assert_eq!(cfg.bag_db, want, "{what}");
        assert_eq!(cfg.bag_import, imports, "{what}");
    }
    assert_eq!(planet_base(&data, "home", palette(), BLOCKS, &[], "127.0.0.1:7790", &imports).db, data.join("atlas-home.db"));
    let _ = std::fs::remove_dir_all(data);
}

#[test]
fn bags_a_data_folder_with_no_planets_imports_nothing() {
    let data = data_dir("empty");
    assert!(bag_imports(&data).is_empty());
    assert!(bag_imports(&data.join("not-there")).is_empty());
    let _ = std::fs::remove_dir_all(data);
}
