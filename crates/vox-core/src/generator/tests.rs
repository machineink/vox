use super::*;
use crate::world::{Bounds, World};

fn palette() -> Vec<String> {
    ["grass", "stone", "water"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn flat(height: i32) -> Flat {
    Flat {
        block: "stone".into(),
        height,
    }
}

#[test]
fn flat_fills_up_to_its_height_and_no_further() {
    let pal = palette();
    let stone = 2; // position + 1
    let g = flat(40);
    // y 0..31 is under 40: solid; y 32..63 holds rows 32..=40 then air
    let low = g.paint([0, 0], ChunkKey([3, 0, -2]), &pal).unwrap();
    assert!(low == Chunk::filled(stone));
    let mid = g.paint([0, 0], ChunkKey([3, 1, -2]), &pal).unwrap();
    assert_eq!(mid.get([5, 8, 5]), stone, "y 40 is the top block");
    assert_eq!(mid.get([5, 9, 5]), 0, "y 41 is air");
    assert!(
        g.paint([0, 0], ChunkKey([3, 2, -2]), &pal).is_none(),
        "above the plain is empty"
    );
    // below zero too: a negative key is still ground
    assert!(g.paint([0, 0], ChunkKey([0, -4, 0]), &pal).unwrap() == Chunk::filled(stone));
}

#[test]
fn flat_is_the_same_in_every_tile_and_leaves_out_a_block_the_palette_lacks() {
    let pal = palette();
    let key = ChunkKey([1, 0, 1]);
    assert!(flat(10).paint([0, 0], key, &pal) == flat(10).paint([7, -3], key, &pal));
    let missing = Flat {
        block: "lava".into(),
        height: 10,
    };
    assert!(missing.paint([0, 0], key, &pal).is_none());
}

#[test]
fn flat_fill_makes_the_same_chunks_as_paint() {
    let pal = palette();
    let g = flat(40);
    let mut world = World::new(
        Bounds {
            lo: [-64, -64, -64],
            hi: [64, 128, 64],
        },
        10,
    );
    g.fill(&mut world, [0, 0], &pal, Detail::Full);
    for kz in -2..=1 {
        for kx in -2..=1 {
            for ky in -2..=3 {
                let key = ChunkKey([kx, ky, kz]);
                assert!(
                    world.chunk(key).cloned() == g.paint([0, 0], key, &pal),
                    "{:?}",
                    key.0
                );
            }
        }
    }
    assert!(!world.keys().is_empty());
}

#[test]
fn void_makes_nothing() {
    let pal = palette();
    let g = Void;
    assert!(g.paint([0, 0], ChunkKey([0, 0, 0]), &pal).is_none());
    let mut world = World::new(Bounds::default(), 10);
    g.fill(&mut world, [0, 0], &pal, Detail::Full);
    assert!(world.keys().is_empty());
}

/// A layer that records the order it ran in, by writing its own block.
struct Mark(&'static str, LayerKind, u16);

impl Layer for Mark {
    fn name(&self) -> &'static str {
        self.0
    }
    fn kind(&self) -> LayerKind {
        self.1
    }
    fn paint(&self, _key: ChunkKey, _plan: &ColumnPlan, chunk: &mut Chunk) {
        chunk.set([0, 0, 0], self.2);
    }
}

#[test]
fn layers_run_base_then_structure_then_dress_whatever_the_order_given() {
    let stack = Layers::new(vec![
        Box::new(Mark("dress", LayerKind::Dress, 3)),
        Box::new(Mark("base", LayerKind::Base, 1)),
        Box::new(Mark("dress2", LayerKind::Dress, 4)),
        Box::new(Mark("structure", LayerKind::Structure, 2)),
    ]);
    assert_eq!(stack.names(), ["base", "structure", "dress", "dress2"]);
    // each overwrote the last: the final block is the last layer's
    assert_eq!(stack.chunk(ChunkKey([0, 0, 0])).get([0, 0, 0]), 4);
}

/// A structure layer that takes a column and a dress layer that leaves it alone.
struct Takes;
struct Spares;

impl Layer for Takes {
    fn name(&self) -> &'static str {
        "takes"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Structure
    }
    fn plan(&self, plan: &mut ColumnPlan) {
        plan.footprints.add([0, 0], [4, 4]);
        plan.raise_top(70);
        plan.keep(7u32);
    }
    fn paint(&self, _key: ChunkKey, _plan: &ColumnPlan, _chunk: &mut Chunk) {}
}

impl Layer for Spares {
    fn name(&self) -> &'static str {
        "spares"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Dress
    }
    fn paint(&self, _key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk) {
        // reads the footprints and what the structure kept
        assert_eq!(plan.kept::<u32>(), Some(&7));
        for x in 0..8 {
            if !plan.footprints.covers(i64::from(x), 0) {
                chunk.set([x, 0, 0], 9);
            }
        }
    }
}

#[test]
fn a_layer_reads_the_footprints_and_the_plan_of_the_layers_before_it() {
    let stack = Layers::new(vec![Box::new(Takes), Box::new(Spares)]);
    let plan = stack.plan_column(0, 0);
    assert_eq!(plan.top, 70);
    assert!(plan.footprints.covers(3, 3) && !plan.footprints.covers(4, 3));
    let chunk = stack.paint(&plan, ChunkKey([0, 0, 0]));
    assert_eq!((chunk.get([3, 0, 0]), chunk.get([4, 0, 0])), (0, 9));
}

#[test]
fn footprints_are_half_open_rectangles() {
    let mut f = Footprints::default();
    assert!(f.is_empty());
    f.add([10, 10], [10, 20]); // empty: takes nothing
    assert!(f.is_empty());
    f.add([10, 10], [20, 20]);
    assert!(f.covers(10, 10) && f.covers(19, 19) && !f.covers(20, 10) && !f.covers(9, 10));
    assert!(f.touches([19, 19], [30, 30]) && !f.touches([20, 0], [30, 30]));
}

#[test]
fn fill_skips_columns_above_their_top_and_chunks_outside_the_bounds() {
    let pal = palette();
    let g = flat(5);
    let mut world = World::new(
        Bounds {
            lo: [0, 0, 0],
            hi: [32, 96, 32],
        },
        10,
    );
    g.fill(&mut world, [0, 0], &pal, Detail::Full);
    assert_eq!(world.keys().len(), 1, "only the chunk the plain reaches");
}

#[test]
fn the_registry_names_every_generator_and_refuses_the_rest() {
    let args = Args::default();
    for name in NAMES.iter().filter(|n| !["planet", "place"].contains(n)) {
        let g = build(name, &args).unwrap();
        assert_eq!(g.name(), *name);
    }
    assert!(build("planet", &args).is_err(), "a planet needs its map");
    assert!(build("place", &args).is_err(), "a place needs its template");
    let err = build("castle", &args).err().unwrap();
    assert!(err.contains("castle") && err.contains("planet"), "{err}");
    let f = build(
        "flat",
        &Args {
            block: Some("grass".into()),
            height: Some(3),
            ..Args::default()
        },
    )
    .unwrap();
    assert_eq!(f.version(), 1);
    assert!(f.paint([0, 0], ChunkKey([0, -1, 0]), &palette()).is_some());
}

mod templates;

#[test]
fn merged_pools_take_the_newer_template_by_name_and_keep_the_rest() {
    use std::sync::Arc;
    let make = |name: &str, tag: &str| {
        let spec = TemplateSpec {
            name: name.into(),
            size: [1, 1, 1],
            palette: vec!["stone".into()],
            anchors: Vec::new(),
            tags: vec![tag.into()],
            ground: GroundPolicy::Pad,
            surround: Surround::none(),
            slots: Vec::new(),
        };
        let mut c = crate::world::Chunk::default();
        c.set([0, 0, 0], 1);
        Arc::new(Template::new(spec, [(crate::world::ChunkKey([0, 0, 0]), c)]).unwrap())
    };
    let old = TemplatePools::from_templates([make("a", "x"), make("b", "x")]);
    let saved = TemplatePools::from_templates([make("b", "y"), make("c", "y")]);
    let both = old.merged(&saved);
    assert_eq!(both.tagged("x").iter().map(|t| t.spec.name.as_str()).collect::<Vec<_>>(), ["a"]);
    assert_eq!(both.tagged("y").iter().map(|t| t.spec.name.as_str()).collect::<Vec<_>>(), ["b", "c"]);
    assert!(old.named("c").is_none(), "the pools merged from are not changed");
}
