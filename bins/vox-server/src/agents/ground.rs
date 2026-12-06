//! The cells an agent's body is stopped by, for the nav search, the nav layer cache and steering.
//! It is the server's own rule for what holds a prop up (`World::stands` in `world.rs`): a block
//! that is neither air nor water, the endless floor below the world's floor height, and the cells
//! of colliding props (`body::Occupancy`). The search reads it through [`NavWorld`], a chunk at a
//! time where it can.

use vox_core::body::Occupancy;
use vox_core::nav::NavWorld;
use vox_core::{CHUNK, Cell, ChunkKey, World};

/// The server's world as an agent's body sees it. `water` is the palette id of "water" (air-like
/// for a body, as for a prop); `floor` is the endless floor's height: every cell below it is solid.
pub(crate) struct Ground<'a> {
    pub(crate) world: &'a World,
    pub(crate) water: Option<u16>,
    pub(crate) floor: Option<i32>,
    pub(crate) props: &'a Occupancy,
}

impl Ground<'_> {
    /// Is the cell at `c`, holding `block`, stopped by the floor, the block or a prop?
    fn stopped(&self, c: Cell, block: u16) -> bool {
        self.floor.is_some_and(|f| c[1] < f)
            || (block != 0 && Some(block) != self.water)
            || self.props.contains(c)
    }
}

impl NavWorld for Ground<'_> {
    fn solid(&self, c: Cell) -> bool {
        self.stopped(c, self.world.get(c))
    }

    /// A chunk looked up once for each stretch of the run inside it; a missing chunk is air.
    fn solid_run(&self, start: Cell, n: u32, out: &mut Vec<bool>) {
        let (y, z) = (start[1], start[2]);
        let end = i64::from(start[0]) + i64::from(n);
        let mut x = i64::from(start[0]);
        while x < end {
            let k = ChunkKey::of([x as i32, y, z]);
            let stop = (i64::from(k.origin()[0]) + i64::from(CHUNK)).min(end);
            let chunk = self.world.chunk(k);
            for cx in x..stop {
                let c = [cx as i32, y, z];
                let block = chunk.map_or(0, |ch| ch.get(c));
                out.push(self.stopped(c, block));
            }
            x = stop;
        }
    }
}

/// The palette id of the first block named "water": ids are the palette index plus one, as the server's `is_water`
/// reads them. `None` if the palette has no water, or the id would not fit a `u16`.
pub(crate) fn water_id(palette: &[String]) -> Option<u16> {
    let i = palette.iter().position(|n| n == "water")?;
    u16::try_from(i + 1).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::level;

    /// Stone at a few cells in chunks -2, -1, 0 and 1, water at (0, 1, 0), a floor at 0, and
    /// props at a cell in a chunk with blocks and one in a chunk that has none.
    fn fixture() -> (World, Occupancy) {
        let mut w = World::new(level::everywhere(), 3);
        for c in [
            [-33, 1, 0],
            [-1, 1, 0],
            [31, 1, 0],
            [32, 1, 0],
            [5, 2, 0],
            [-64, 1, 3],
        ] {
            w.set(c, 1);
        }
        w.set([0, 1, 0], 2);
        let mut occ = Occupancy::default();
        occ.extend([[40, 1, 0], [-50, 1, 0], [200, 1, 0]]);
        (w, occ)
    }

    #[test]
    fn solid_run_agrees_with_solid() {
        let (w, occ) = fixture();
        let g = Ground {
            world: &w,
            water: Some(2),
            floor: Some(0),
            props: &occ,
        };
        let starts = [-70, -65, -33, -32, -1, 0, 1, 31, 33, 38, 39, 199];
        for y in [-1, 0, 1, 2] {
            for &x in &starts {
                for z in [0, 3] {
                    for n in [1u32, 5, 40, 100, 300] {
                        let start = [x, y, z];
                        let mut out = Vec::new();
                        g.solid_run(start, n, &mut out);
                        assert_eq!(out.len(), n as usize, "run from {start:?} of {n}");
                        for i in 0..n {
                            let c = [x + i as i32, y, z];
                            assert_eq!(out[i as usize], g.solid(c), "cell {c:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn water_is_not_solid_other_blocks_are_air_is_not_and_below_the_floor_is() {
        let (w, occ) = fixture();
        let g = Ground {
            world: &w,
            water: Some(2),
            floor: Some(0),
            props: &occ,
        };
        assert!(!g.solid([0, 1, 0]), "water is not solid");
        assert!(g.solid([-1, 1, 0]), "stone is solid");
        assert!(!g.solid([10, 1, 10]), "air is not solid");
        assert!(g.solid([10, -1, 10]), "below the floor everything is solid");
        assert!(g.solid([40, 1, 0]), "a prop's cell is solid");
        let no_floor = Ground {
            world: &w,
            water: Some(2),
            floor: None,
            props: &occ,
        };
        assert!(!no_floor.solid([10, -1, 10]), "no floor, no solid ground");
        let no_water = Ground {
            world: &w,
            water: None,
            floor: Some(0),
            props: &occ,
        };
        assert!(
            no_water.solid([0, 1, 0]),
            "without a water id, water is solid"
        );
    }

    #[test]
    fn water_id_finds_water_and_none_without_it() {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<String>>();
        assert_eq!(water_id(&names(&["stone", "water", "wood"])), Some(2));
        assert_eq!(
            water_id(&names(&["water", "water"])),
            Some(1),
            "the first one"
        );
        assert_eq!(water_id(&names(&["stone"])), None);
        assert_eq!(water_id(&[]), None);
        let mut big = vec!["stone".to_string(); 65536];
        big.push("water".to_string());
        assert_eq!(water_id(&big), None, "id 65537 does not fit u16");
    }
}
