use super::*;
use crate::level::Generator;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use vox_core::generator::{Anchor, AnchorKind, Detail, Facing, GroundPolicy, Placement, Slot, Surround, SurroundMode, Transform};
use vox_core::{Bounds, Chunk, ChunkKey, World, palette_names};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn palette() -> Vec<String> {
    palette_names(&std::fs::read_to_string(data_dir().join("blocks.json")).unwrap()).unwrap()
}

/// The sample shrine, made in code: a stone-brick platform 9 × 9, four pillars, a cobblestone roof
/// and an altar with a lantern. `data/templates/shrine` is this, written by `write_dir`; the test
/// below says so (and rewrites it with `VOX_BLESS=1`).
pub fn shrine() -> Template {
    let spec = TemplateSpec {
        name: "shrine".into(),
        size: [9, 6, 9],
        palette: vec!["stone_bricks".into(), "cobblestone".into(), "polished_stone".into(), "lantern".into()],
        anchors: vec![
            Anchor { name: "steps".into(), kind: AnchorKind::Road, at: [4, 0, 8], facing: Facing::South },
            Anchor { name: "altar".into(), kind: AnchorKind::Spawn, at: [4, 1, 6], facing: Facing::North },
        ],
        tags: vec!["shrine".into(), "small".into()],
        ground: GroundPolicy::Pad,
        surround: Surround { radius: 8, mode: SurroundMode::Thin },
        slots: vec![Slot { name: "pillar".into(), block: "stone_bricks".into() }, Slot { name: "roof".into(), block: "cobblestone".into() }],
    };
    let mut c = Chunk::default();
    for x in 0..9 {
        for z in 0..9 {
            c.set([x, 0, z], 1); // the platform
            c.set([x, 5, z], 2); // the roof
        }
    }
    for (x, z) in [(0, 0), (8, 0), (0, 8), (8, 8)] {
        for y in 1..5 {
            c.set([x, y, z], 1); // the pillars
        }
    }
    c.set([4, 1, 4], 3); // the altar
    c.set([4, 2, 4], 4); // its lantern
    Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).unwrap()
}

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Temp {
        let p = std::env::temp_dir().join(format!("vox-template-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        Temp(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_template_folder_round_trips() {
    let dir = Temp::new("round");
    let t = shrine();
    t.write_dir(&dir.0).unwrap();
    assert!(dir.0.join("template.ron").is_file() && dir.0.join("zones/0_0.blocks").is_file());
    let back = Template::read_dir(&dir.0).unwrap();
    assert_eq!(back, t);
    // writing again over the same folder is the same folder
    t.write_dir(&dir.0).unwrap();
    assert_eq!(Template::read_dir(&dir.0).unwrap(), t);
    // geometry is a zone blob, not text
    assert!(std::fs::metadata(dir.0.join("zones/0_0.blocks")).unwrap().len() < 400);
}

#[test]
fn a_bad_folder_is_refused() {
    let dir = Temp::new("bad");
    shrine().write_dir(&dir.0).unwrap();
    // a zone file named for another zone
    std::fs::copy(dir.0.join("zones/0_0.blocks"), dir.0.join("zones/3_3.blocks")).unwrap();
    assert!(Template::read_dir(&dir.0).is_err());
    std::fs::remove_file(dir.0.join("zones/3_3.blocks")).unwrap();
    // a description that does not check (a slot with no palette entry)
    let text = std::fs::read_to_string(dir.0.join("template.ron")).unwrap().replace("\"cobblestone\",\n        ),", "\"nothing\",\n        ),");
    std::fs::write(dir.0.join("template.ron"), text).unwrap();
    assert!(Template::read_dir(&dir.0).is_err());
    // no description at all
    std::fs::remove_file(dir.0.join("template.ron")).unwrap();
    assert!(Template::read_dir(&dir.0).is_err());
}

/// `data/templates/shrine` is the folder the builder above writes. `VOX_BLESS=1 cargo test` rewrites it.
#[test]
fn the_shrine_in_data_is_what_the_builder_makes() {
    let dir = data_dir().join("templates/shrine");
    if std::env::var_os("VOX_BLESS").is_some() {
        shrine().write_dir(&dir).unwrap();
    }
    assert_eq!(Template::read_dir(&dir).unwrap(), shrine(), "run with VOX_BLESS=1 to rewrite data/templates/shrine");
}

#[test]
fn a_spec_places_the_shrine_turned_by_its_seed_with_nothing_growing_inside_it() {
    let pal = palette();
    let shrine = Arc::new(Template::read_dir(&data_dir().join("templates/shrine")).unwrap());
    let grass = pal.iter().position(|n| n == "grass").unwrap() as u16 + 1;
    let bounds = Bounds { lo: [-96, 0, -96], hi: [96, 64, 96] };
    let mut turns_seen = std::collections::BTreeSet::new();
    for seed in 0..24u64 {
        let spec = Generator::Place { template: "shrine".into(), seed, block: "stone".into(), height: 20, scatter: "grass".into(), permille: 600 };
        let g = spec.build(None, Some(shrine.clone()), Default::default()).unwrap();
        assert_eq!(g.name(), "place");
        let mut w = World::new(bounds, pal.len() as u16);
        g.fill(&mut w, [0, 0], &pal, Detail::Full);
        // the placement the generator made: the same transform, centred on the origin
        let t = Transform::from_seed(seed);
        turns_seen.insert((t.turns, t.mirror));
        let p = Placement { template: shrine.clone(), at: [-4, 21, -4], transform: t, swaps: vec![] };
        let (min, max) = p.footprint();
        let at = |x: i64, y: i32, z: i64| w.get([x as i32, y, z as i32]);
        // the platform is where the footprint says, on the plain's top (a pad at 20, so level)
        assert_eq!(at(min[0], 21, min[1]), pal.iter().position(|n| n == "stone_bricks").unwrap() as u16 + 1, "seed {seed}");
        assert_eq!(at(min[0] - 1, 21, min[1]), 0, "seed {seed}: nothing outside the footprint at the platform's height but scatter");
        let (mut inside, mut thin, mut open) = (0, 0, 0);
        for x in -96..96i64 {
            for z in -96..96i64 {
                // grass sits on top of the ground: y 21 outside the footprint (the platform's own layer is y 21 inside)
                let is = at(x, 21, z) == grass;
                let in_fp = x >= min[0] && x < max[0] && z >= min[1] && z < max[1];
                let d = (min[0] - x).max(x - (max[0] - 1)).max(min[1] - z).max(z - (max[1] - 1)).max(0);
                if in_fp {
                    inside += usize::from(is);
                } else if d < 8 {
                    thin += usize::from(is);
                } else {
                    open += usize::from(is);
                }
            }
        }
        assert_eq!(inside, 0, "seed {seed}");
        assert!(open > 4000, "seed {seed}: {open}");
        // thin: some, but fewer per column than open ground
        let skirt_cols = ((max[0] - min[0] + 16) * (max[1] - min[1] + 16) - (max[0] - min[0]) * (max[1] - min[1])) as f64;
        let open_cols = (192.0 * 192.0) - skirt_cols - ((max[0] - min[0]) * (max[1] - min[1])) as f64;
        assert!((thin as f64 / skirt_cols) < (open as f64 / open_cols), "seed {seed}: thin {thin} of {skirt_cols}, open {open} of {open_cols}");
        // the same again, byte for byte
        let mut again = World::new(bounds, pal.len() as u16);
        spec.build(None, Some(shrine.clone()), Default::default()).unwrap().fill(&mut again, [0, 0], &pal, Detail::Full);
        assert!(w.keys().into_iter().all(|k| w.chunk(k) == again.chunk(k)) && w.keys().len() == again.keys().len());
    }
    assert_eq!(turns_seen.len(), 8, "the 24 seeds turned it every way");
    // a place spec with no template is refused
    assert!(Generator::Place { template: "x".into(), seed: 0, block: "stone".into(), height: 0, scatter: String::new(), permille: 0 }.build(None, None, Default::default()).is_err());
}
