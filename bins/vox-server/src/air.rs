//! The air across a planet tile's edges (docs/design/planet-edges.md, E5c). Every `AIR_EVERY` a tile
//! sends each linked neighbour across one of its edges the edge column of its air (`Weather::edge_strip`),
//! and takes in the column a neighbour sent (`Weather::set_inflow`), which the weather then uses for the
//! air coming in through that edge. A world with no air (no weather, or no forcing) sends and takes none.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use vox_core::neighbour::AirMsg;
use vox_core::terrain::EDGES;

use crate::WorldState;

/// How often a tile sends the air at its edges (E5c): a neighbour's strip is kept for
/// `vox_core::weather::INFLOW_FRESH` seconds of weather time, so a few sends in that time keep it fresh.
pub(crate) const AIR_EVERY: Duration = Duration::from_secs(2);

/// The air's timer, and the neighbours whose refusal is already logged (a refusal every two seconds
/// would fill the log).
pub(crate) struct Air {
    at: Instant,
    refused: HashSet<String>,
}

impl Default for Air {
    fn default() -> Self {
        Air { at: Instant::now(), refused: HashSet::new() }
    }
}

impl WorldState {
    /// Sends the air at the edges once every [`AIR_EVERY`] (run from `Event::Tick`).
    pub(crate) fn export_air(&mut self) {
        if self.air.at.elapsed() < AIR_EVERY {
            return;
        }
        self.air.at = Instant::now();
        self.send_air();
    }

    /// Queues this tile's edge column for each linked neighbour across one of its edges. A neighbour
    /// across two edges (a planet two tiles wide) gets none: `air_in` refuses it on the other end too.
    pub(crate) fn send_air(&mut self) {
        let Some(tile) = self.planet_tile().cloned() else { return };
        let Some(w) = self.weather.as_ref() else { return };
        let linked: HashSet<String> = self.links.list().into_iter().filter(|n| n.linked).map(|n| n.world).collect();
        // (neighbour, its edge of ours) for each edge that leads somewhere
        let edges: Vec<(String, usize)> = EDGES.iter().enumerate().filter_map(|(side, (_, d))| tile.next(*d).map(|n| (n.id(), side))).collect();
        let mut across: HashMap<&str, usize> = HashMap::new();
        for (id, _) in &edges {
            *across.entry(id.as_str()).or_insert(0) += 1;
        }
        for (id, side) in &edges {
            if across[id.as_str()] != 1 || !linked.contains(id) {
                continue;
            }
            // no forcing: a plain grid has no edge to send
            let Some(strip) = w.edge_strip(*side) else { return };
            self.links.put_air(id, AirMsg { from: tile.at, strip });
        }
    }

    /// A neighbour's air (neighbours.rs). It is taken in as the air coming in through the edge the
    /// neighbour lies across, from this tile's side: `set_inflow` checks the strip's size, cell and
    /// values. Refused (logged once a neighbour) when the neighbour lies across no edge or two, or
    /// when the strip does not fit.
    pub(crate) fn air_in(&mut self, from: String, a: AirMsg) {
        let Some(tile) = self.planet_tile().cloned() else {
            return self.refuse_air(&from, "this world is not a planet's tile");
        };
        // the edge of ours the sender lies across: the sender's own side is the opposite one (`side ^ 1`)
        let sides: Vec<usize> = EDGES.iter().enumerate().filter(|(_, (_, d))| tile.next(*d).is_some_and(|n| n.id() == from && n.at == a.from)).map(|(i, _)| i).collect();
        let &[side] = sides.as_slice() else {
            return self.refuse_air(&from, "it does not lie across one edge of this tile");
        };
        let res = match self.weather.as_mut() {
            Some(w) => w.set_inflow(side, a.strip),
            // no air here (orbit): nothing to take it into
            None => return,
        };
        match res {
            Ok(()) => {
                self.air.refused.remove(&from);
            }
            Err(e) => self.refuse_air(&from, &e),
        }
    }

    fn refuse_air(&mut self, from: &str, why: &str) {
        if self.air.refused.insert(from.to_string()) {
            tracing::warn!("{}: air from {from} refused: {why}", self.cfg.name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use vox_core::planet::{Params, Planet};
    use vox_core::terrain::{Tile, tile_id};
    use vox_core::weather::Weather;

    const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

    /// Tile `at` of a 4 × 3 planet with no places, as a world (its name is its world id).
    fn tile(planet: &Arc<Planet>, at: [i32; 2]) -> WorldState {
        let tile = Tile::of_planet(&tile_id("earth", at), "earth", planet.clone()).unwrap();
        let mut c = crate::Config::new(":memory:", vox_core::palette_names(BLOCKS).unwrap());
        c.name = tile.id();
        c.tile = Some(tile);
        c.view_radius_m = 32.0;
        c.snow = false;
        c.wet = false;
        c.fire = false;
        WorldState::open(c).unwrap()
    }

    /// The cloud water in a grid's column at one edge (`side` as `EDGES`), summed over its levels.
    fn edge_cloud(w: &Weather, side: usize) -> f32 {
        let i = if side == 1 { 0 } else { w.nx - 1 };
        (0..w.ny).flat_map(|j| (0..w.nz).map(move |k| w.qc[w.idx(i, j, k)])).sum()
    }

    /// The mean east-west wind of a grid, m/s (negative: it blows west).
    fn mean_u(w: &Weather) -> f32 {
        let n = w.u.len() as f32;
        w.u.iter().sum::<f32>() / n
    }

    #[test]
    fn air_exchange_between_two_tiles() {
        let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
        // two neighbours in a row. The wind comes from the sky, so the cloud goes the way it blows: from
        // the upwind tile to the downwind one, in at the downwind tile's edge facing the upwind one.
        let west = tile(&planet, [1, 1]);
        let east = tile(&planet, [2, 1]);
        let westward = mean_u(east.weather.as_ref().unwrap()) < 0.0;
        let (mut src, dst_at) = if westward { (east, [1, 1]) } else { (west, [2, 1]) };
        // the side of the source that faces the destination; the destination takes the air in on the other side
        let src_side = if westward { 1 } else { 0 };
        let dst_side = src_side ^ 1;
        let (src_id, dst_id) = (src.cfg.name.clone(), tile_id("earth", dst_at));
        // two copies of the destination: one fed the source's air, one fed the same strip with no cloud in it
        let mut fed = tile(&planet, dst_at);
        let mut dry = tile(&planet, dst_at);
        assert_eq!(fed.cfg.name, dst_id);
        {
            let w = src.weather.as_mut().expect("a planet tile has air");
            for j in 0..w.ny {
                for k in 0..w.nz {
                    let i = if src_side == 1 { 0 } else { w.nx - 1 };
                    let c = w.idx(i, j, k);
                    w.qc[c] = 0.02;
                    w.qr[c] = 0.002;
                }
            }
        }
        src.links = Arc::new(crate::neighbours::Links::new(src_id.clone(), Some("s".into())));
        src.links.set_for_test([dst_id.clone()].into_iter());
        assert!(src.links.up_for_test(&dst_id).is_some(), "the link is up");
        fed.links = Arc::new(crate::neighbours::Links::new(dst_id.clone(), Some("s".into())));
        fed.links.set_for_test([src_id.clone()].into_iter());
        // ten exchanges of 2 s each: the source sends its edge column, each destination takes it and steps on
        for _ in 0..10 {
            src.weather.as_mut().unwrap().step(2.0);
            src.send_air();
            let air = src.links.take_air(&dst_id).expect("the source queued its air");
            assert_eq!(air.from, src.planet_tile().unwrap().at);
            let mut bare = air.clone();
            let m = usize::from(bare.strip.n) * usize::from(bare.strip.ny);
            bare.strip.fields[5 * m..].iter_mut().for_each(|v| *v = 0.0);
            fed.air_in(src_id.clone(), air);
            dry.air_in(src_id.clone(), bare);
            fed.weather.as_mut().unwrap().step(2.0);
            dry.weather.as_mut().unwrap().step(2.0);
        }
        let (f, d) = (edge_cloud(fed.weather.as_ref().unwrap(), dst_side), edge_cloud(dry.weather.as_ref().unwrap(), dst_side));
        assert!(f > d, "the destination's edge holds the source's cloud: fed {f}, dry {d}");
    }
}
