//! A saved world keeps its ids. The chunks store palette ids, so the palette a world was made
//! with is the one it reopens with: a name a later palette lists in another place does not
//! move the ids the world already has, and new names are added at the end.

use crate::world::*;

/// A database file of its own for one test.
fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-palette-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

fn open(db: &str, palette: &[&str]) -> WorldState {
    let mut c = Config::new(db, palette.iter().map(|n| n.to_string()).collect());
    c.name = "unit".into();
    WorldState::open(c).unwrap()
}

#[test]
fn palette_keeps_stored_order() {
    let path = db("palette-order");
    let cell = [1, -1, 1];
    {
        let mut s = open(&path, &["stone", "dirt"]);
        s.world.set(cell, 1);
        s.dirty.insert(ChunkKey::of(cell));
        s.flush().unwrap();
    }
    // the code now lists the names in another order, with a new one at the end
    let s = open(&path, &["dirt", "stone", "glass"]);
    assert_eq!(s.cfg.palette, ["stone", "dirt", "glass"]);
    assert_eq!(s.world.get(cell), 1);
    assert_eq!(s.cfg.palette[usize::from(s.world.get(cell)) - 1], "stone");
}

#[test]
fn far_classes_follow_the_stored_palette() {
    const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
    const SHAPES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/shapes.json"));
    let fresh = vox_core::palette_names_with(BLOCKS, SHAPES).unwrap();
    let bases = vox_core::palette_names(BLOCKS).unwrap();
    // the first planks variant the code lists (a slab), which the old world had and planks did not
    let variant = fresh
        .iter()
        .find(|n| vox_core::shape::base_of_any(n, &bases) == Some("planks"))
        .unwrap()
        .clone();
    let path = db("palette-far");
    {
        let mut s = open(&path, &["stone", variant.as_str()]);
        let cell = [1, -1, 1];
        s.world.set(cell, 1);
        s.dirty.insert(ChunkKey::of(cell));
        s.flush().unwrap();
    }
    // the open the server does: the classes come from the fresh palette, as main builds them
    let mut c = Config::new(&path, fresh.clone());
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.far_classes = vox_core::octree::Classes::from_palette(&fresh, BLOCKS).unwrap();
    let s = WorldState::open(c).unwrap();
    assert_eq!(s.cfg.palette[1], variant, "the stored order holds");
    let at = |name: &str| s.cfg.palette.iter().position(|n| n == name).unwrap() as u16 + 1;
    let fresh_at = fresh.iter().position(|n| n == "planks").unwrap() as u16 + 1;
    assert_ne!(at("planks"), fresh_at, "the two palettes must put planks at different ids");
    assert_eq!(s.cfg.far_classes.base(2), at("planks"), "the variant counts as its base in this world");
}
