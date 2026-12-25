//! A tree as leaf cards, for the far end of the ladder (`foliage::lod`): the crown is a cloud of
//! alpha-cutout cards, one cluster for every three-quarter metre (or metre) cube it fills, and the trunk
//! is its block-size voxels. There is no blending: a card either covers a pixel or is discarded
//! (`foliage_card.wesl` cuts a ragged leaf shape out of each), so it writes depth like any solid
//! and costs no sorting.
//!
//! Each cluster is three crossed cards (two upright, one flat), so a crown reads from the side
//! and from above. All three share one normal, pointing out from the crown's middle, so the
//! crown is lit as a ball and not as a pile of flat plates. A card plant is a few hundred
//! triangles where the same oak at block size is some twenty thousand.
//!
//! Pure: [`build`] takes the grown voxels and returns buffers, so the budget and the shape are
//! tested without a GPU.

use std::collections::BTreeMap;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use vox_art::grow::{Mat, Plant, VOXEL_M};
use vox_core::plants::{self as shared, Part};

use super::wind;
use crate::plants::{Buffers, coarse, colour, faces_in};

/// A block's edge, m.
/// Voxels of a trunk block: half a metre.
const TRUNK_K: i32 = 8;
/// A crown with fewer clusters than this is not a crown (a sapling's two leaves): no cards.
pub const MIN_CLUSTERS: usize = 4;
/// A card's half-width as a share of its cluster's cell: wider than the cell, so neighbours
/// overlap and the crown has no daylight between its clusters (the leaf shape cuts holes).
const REACH: f32 = 0.72;

/// One cluster: the leaves of a cube of cells, as a point with a size and a colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cluster {
    /// where it is, metres, in the plant's frame (the root's voxel centred on x and z)
    pub centre: [f32; 3],
    /// half a card's width, m
    pub radius: f32,
    /// the mean colour of its leaves, linear
    pub colour: [f32; 3],
    /// 0 to 1, from where it is: turns its cards and shapes its leaves
    pub seed: f32,
    /// leaf voxels in it
    pub voxels: u32,
}

/// The vertices of a card plant: the crown's cards and the trunk's quads.
#[derive(Default)]
pub struct CardBuffers {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    /// across the card, 0 to 1
    pub uv: Vec<[f32; 2]>,
    /// x: the card's seed (shapes its leaves); y: 1 for a solid quad (the trunk), 0 for a card
    pub uv_b: Vec<[f32; 2]>,
    pub idx: Vec<u32>,
}

impl CardBuffers {
    /// Triangles in all.
    pub fn triangles(&self) -> usize {
        self.idx.len() / 3
    }

    pub fn into_mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.uv_b)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

fn mix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    x ^ (x >> 33)
}

/// The leaf clusters of `plant`: its crown voxels (not the glowing ones) counted in cubes of
/// `cell_vox` voxels, every cube with enough leaves in it giving one cluster. In key order, so
/// the same plant gives the same clusters.
pub fn clusters(plant: &Plant, cell_vox: i32) -> Vec<Cluster> {
    #[derive(Default)]
    struct Acc {
        n: u32,
        sum: [f32; 3],
        col: [f32; 3],
    }
    let cell_vox = cell_vox.max(1);
    let mut cells: BTreeMap<[i32; 3], Acc> = BTreeMap::new();
    for (p, m) in &plant.voxels {
        if shared::part_of(*m) != Some(Part::Crown) || m.glows() {
            continue;
        }
        let a = cells.entry([p[0].div_euclid(cell_vox), p[1].div_euclid(cell_vox), p[2].div_euclid(cell_vox)]).or_default();
        a.n += 1;
        // the voxel's middle: x and z are centred on the root voxel, y runs up from its floor
        a.sum[0] += p[0] as f32;
        a.sum[1] += p[1] as f32 + 0.5;
        a.sum[2] += p[2] as f32;
        let c = colour(*m);
        let l = Color::srgb_u8(c[0], c[1], c[2]).to_linear();
        a.col[0] += l.red;
        a.col[1] += l.green;
        a.col[2] += l.blue;
    }
    let min = ((cell_vox as u32).pow(3) / 40).max(4);
    let cell_m = cell_vox as f32 * VOXEL_M;
    cells
        .into_iter()
        .filter(|(_, a)| a.n >= min)
        .map(|(k, a)| {
            let n = a.n as f32;
            let h = mix64((k[0] as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (k[1] as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ (k[2] as i64 as u64).wrapping_mul(0x1656_67B1_9E37_79F9));
            let seed = (h >> 40) as f32 / (1u64 << 24) as f32;
            // a slight shade by seed, so a crown is not one flat green
            let shade = 0.9 + 0.2 * (((h >> 8) & 255) as f32 / 255.0);
            Cluster {
                centre: [a.sum[0] / n * VOXEL_M, a.sum[1] / n * VOXEL_M, a.sum[2] / n * VOXEL_M],
                radius: cell_m * REACH,
                colour: [a.col[0] / n * shade, a.col[1] / n * shade, a.col[2] / n * shade],
                seed,
                voxels: a.n,
            }
        })
        .collect()
}

/// The cards for `plant`, or none when it has no crown to make them of (a cactus, a snag, kelp,
/// a crystal, a plant burnt bare): such a plant keeps its block-size mesh to the far reach.
/// `cell_vox` is the cube a cluster stands for (`Lods::card_cell_vox`).
pub fn build(plant: &Plant, cell_vox: i32) -> Option<CardBuffers> {
    let clusters = clusters(plant, cell_vox);
    if clusters.len() < MIN_CLUSTERS {
        return None;
    }
    let height_m = plant.voxels.keys().map(|p| p[1] + 1).max().unwrap_or(0) as f32 * VOXEL_M;
    // the crown's middle, weighted by leaves, and its reach, for the outward normals
    let total: f32 = clusters.iter().map(|c| c.voxels as f32).sum();
    let mid = clusters.iter().fold([0.0f32; 3], |m, c| [m[0] + c.centre[0] * c.voxels as f32 / total, m[1] + c.centre[1] * c.voxels as f32 / total, m[2] + c.centre[2] * c.voxels as f32 / total]);
    let spread = clusters.iter().fold([0.1f32; 3], |s, c| [s[0].max((c.centre[0] - mid[0]).abs()), s[1].max((c.centre[1] - mid[1]).abs()), s[2].max((c.centre[2] - mid[2]).abs())]);
    let mut b = CardBuffers::default();
    for c in &clusters {
        // out from the crown's middle, scaled to its reach on each axis, and tipped up a little so
        // the tops are lit and the undersides are not
        let n = [(c.centre[0] - mid[0]) / spread[0], (c.centre[1] - mid[1]) / spread[1] + 0.35, (c.centre[2] - mid[2]) / spread[2]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-4);
        let n = [n[0] / len, n[1] / len, n[2] / len];
        // the cross turned by the seed, so a stand of one variant does not line its cards up
        let (s, co) = (c.seed * std::f32::consts::PI).sin_cos();
        let (a, z) = ([co, 0.0, s], [-s, 0.0, co]);
        let up = [0.0, 1.0, 0.0];
        for (u, v) in [(a, up), (z, up), (a, z)] {
            let base = b.pos.len() as u32;
            for (cu, cv, tu, tv) in [(-1.0f32, -1.0f32, 0.0f32, 0.0f32), (1.0, -1.0, 1.0, 0.0), (1.0, 1.0, 1.0, 1.0), (-1.0, 1.0, 0.0, 1.0)] {
                let p = [
                    c.centre[0] + c.radius * (cu * u[0] + cv * v[0]),
                    c.centre[1] + c.radius * (cu * u[1] + cv * v[1]),
                    c.centre[2] + c.radius * (cu * u[2] + cv * v[2]),
                ];
                // the ground is no place for a leaf
                let p = [p[0], p[1].max(0.0), p[2]];
                // the card's foot is a little darker: leaves in the shade of the crown
                let ao = if v == up { 0.8 + 0.2 * tv } else { 1.0 };
                b.pos.push(p);
                b.nrm.push(n);
                b.col.push([c.colour[0] * ao, c.colour[1] * ao, c.colour[2] * ao, wind::weight(Mat::Leaf, p[1], height_m)]);
                b.uv.push([tu, tv]);
                b.uv_b.push([c.seed, 0.0]);
            }
            b.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    // the trunk: wood below the crown, and the stem's core up through it, at half-metre blocks
    // (the branches inside a crown are left to the cards, which cover them; at this size they
    // would be solid cubes hiding the leaves)
    let crown_base = plant.voxels.iter().filter(|(_, m)| shared::part_of(**m) == Some(Part::Crown) && !m.glows()).map(|(p, _)| p[1]).min().unwrap_or(0);
    let core = 4;
    let wood = Plant {
        voxels: plant
            .voxels
            .iter()
            .filter(|(p, m)| shared::part_of(**m) == Some(Part::Trunk) && !m.glows() && (p[1] < crown_base || (p[0].abs() <= core && p[2].abs() <= core)))
            .map(|(p, m)| (*p, *m))
            .collect(),
    };
    let (trunk, _): (Buffers, Buffers) = faces_in(&coarse(&wood, TRUNK_K), TRUNK_K as f32 * VOXEL_M, height_m);
    let base = b.pos.len() as u32;
    b.uv.extend(trunk.pos.iter().map(|_| [0.5, 0.5]));
    b.uv_b.extend(trunk.pos.iter().map(|_| [0.0, 1.0]));
    b.pos.extend(trunk.pos);
    b.nrm.extend(trunk.nrm);
    b.col.extend(trunk.col);
    b.idx.extend(trunk.idx.iter().map(|i| i + base));
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foliage::lod::Lods;
    use crate::plants::{charred, mesh, snowy};
    use vox_art::grow::Species;

    fn tris(m: &Option<Mesh>) -> usize {
        m.as_ref().map_or(0, |m| m.indices().map_or(0, |i| i.len() / 3))
    }

    #[test]
    fn a_tree_becomes_a_few_hundred_cards_where_its_block_size_mesh_is_thousands() {
        for sp in [Species::Oak, Species::Birch, Species::Pine, Species::AutumnMaple, Species::Palm] {
            let plant = sp.grow(1);
            let near = mesh(&plant, VOXEL_M).0;
            let mid = mesh(&coarse(&plant, 4), vox_core::BLOCK_M).0;
            for level in [1u8, 2] {
                let cell = Lods::for_level(level).card_cell_vox;
                let cards = build(&plant, cell).unwrap_or_else(|| panic!("{sp:?} has a crown"));
                // its cards and trunk are a small share of the block-size mesh, and of the full one far smaller
                assert!(cards.triangles() * 3 < tris(&mid), "{sp:?} level {level}: {} cards vs {} mid", cards.triangles(), tris(&mid));
                assert!(cards.triangles() * 30 < tris(&near), "{sp:?} level {level}: {} cards vs {} near", cards.triangles(), tris(&near));
                assert!(cards.triangles() < 6000, "{sp:?}: {}", cards.triangles());
            }
        }
    }

    /// The Deck's bigger cube makes fewer clusters and a coarser trunk.
    #[test]
    fn the_deck_makes_fewer_cards_than_the_desktop() {
        let plant = Species::Oak.grow(1);
        let deck = build(&plant, Lods::for_level(1).card_cell_vox).unwrap();
        let desk = build(&plant, Lods::for_level(2).card_cell_vox).unwrap();
        assert!(deck.triangles() * 3 < desk.triangles() * 2, "deck {} desktop {}", deck.triangles(), desk.triangles());
    }

    #[test]
    fn the_buffers_are_well_formed() {
        let b = build(&Species::Oak.grow(3), 8).unwrap();
        let n = b.pos.len();
        assert!(n > 0 && n == b.nrm.len() && n == b.col.len() && n == b.uv.len() && n == b.uv_b.len());
        assert_eq!(b.idx.len() % 3, 0);
        assert!(b.idx.iter().all(|i| (*i as usize) < n));
        for nrm in &b.nrm {
            let l = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
            assert!((l - 1.0).abs() < 1e-3, "{nrm:?}");
        }
        for c in &b.col {
            assert!((0.0..=1.0).contains(&c[3]), "weight {}", c[3]);
        }
        for uv in b.uv.iter().chain(&b.uv_b) {
            assert!(uv.iter().all(|x| (0.0..=1.0).contains(x)));
        }
        // some quads are cards (a shaped leaf) and some solid (the trunk)
        assert!(b.uv_b.iter().any(|u| u[1] == 0.0) && b.uv_b.iter().any(|u| u[1] == 1.0));
    }

    /// Every card lies near the plant it stands for: within a card's reach of the crown's voxels.
    #[test]
    fn the_cards_stay_round_the_plant() {
        let plant = Species::Oak.grow(5);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in plant.voxels.keys() {
            let c = [p[0] as f32 * VOXEL_M, (p[1] as f32 + 0.5) * VOXEL_M, p[2] as f32 * VOXEL_M];
            for i in 0..3 {
                lo[i] = lo[i].min(c[i]);
                hi[i] = hi[i].max(c[i]);
            }
        }
        let slack = 8.0 * VOXEL_M * REACH * 2.0 + 16.0 * VOXEL_M;
        let b = build(&plant, 8).unwrap();
        for p in &b.pos {
            for i in 0..3 {
                assert!(p[i] >= lo[i] - slack && p[i] <= hi[i] + slack, "axis {i}: {} not in {}..{}", p[i], lo[i], hi[i]);
            }
        }
    }

    /// Higher leaves sway more (the weight is the same beam as the voxel mesh's), and the trunk
    /// moves less than the crown at the same height.
    #[test]
    fn the_wind_weights_follow_height() {
        let b = build(&Species::Oak.grow(1), 8).unwrap();
        let mut leaves: Vec<(f32, f32)> = b.pos.iter().zip(&b.col).zip(&b.uv_b).filter(|(_, u)| u[1] == 0.0).map(|((p, c), _)| (p[1], c[3])).collect();
        leaves.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (low, high) = (leaves[0], *leaves.last().unwrap());
        assert!(high.1 > low.1, "{low:?} {high:?}");
        let wood_max = b.col.iter().zip(&b.uv_b).filter(|(_, u)| u[1] == 1.0).map(|(c, _)| c[3]).fold(0.0f32, f32::max);
        assert!(wood_max <= high.1, "the trunk sways no more than the crown's top");
    }

    #[test]
    fn building_is_deterministic() {
        let plant = Species::Birch.grow(9);
        let (a, b) = (build(&plant, 8).unwrap(), build(&plant, 8).unwrap());
        assert_eq!(a.pos, b.pos);
        assert_eq!(a.idx, b.idx);
        assert_eq!(clusters(&plant, 8), clusters(&plant, 8));
    }

    /// Plants with no crown have no cards, so they keep their block-size mesh to the far reach.
    #[test]
    fn a_plant_with_no_crown_has_no_cards() {
        for sp in [Species::Cactus, Species::Snag, Species::Kelp, Species::CrystalSpire] {
            assert!(build(&sp.grow(1), 8).is_none(), "{sp:?}");
        }
        // an oak burnt bare is a trunk
        assert!(build(&charred(&Species::Oak.grow(1)), 8).is_none());
        // a sapling's two leaves are not a crown
        let mut sapling = Plant::default();
        sapling.voxels.insert([0, 0, 0], Mat::Bark);
        sapling.voxels.insert([0, 1, 0], Mat::Leaf);
        assert!(build(&sapling, 8).is_none());
    }

    /// Snow lies on the crown's top: its clusters are whiter than a plain crown's.
    #[test]
    fn a_snowy_crown_is_whiter() {
        let plain = Species::Oak.grow(1);
        let snow = snowy(&plain);
        let mean = |p: &Plant| {
            let c = clusters(p, 8);
            c.iter().map(|c| c.colour[0] + c.colour[1] + c.colour[2]).sum::<f32>() / c.len() as f32
        };
        assert!(mean(&snow) > mean(&plain) * 1.05, "{} vs {}", mean(&snow), mean(&plain));
    }

    #[test]
    fn a_cluster_needs_enough_leaves() {
        let mut p = Plant::default();
        // 11 leaves in one 8-voxel cell: under the minimum of 12 (a cell's 512 voxels / 40)
        for i in 0..11 {
            p.voxels.insert([i % 8, i / 8, 0], Mat::Leaf);
        }
        assert!(clusters(&p, 8).is_empty());
        p.voxels.insert([4, 1, 1], Mat::Leaf);
        let c = clusters(&p, 8);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].voxels, 12);
        assert!((c[0].radius - 8.0 * VOXEL_M * REACH).abs() < 1e-6);
        // glowing leaves make no cards
        let mut g = Plant::default();
        for i in 0..8 {
            g.voxels.insert([i, 0, 0], Mat::Glow);
        }
        assert!(clusters(&g, 8).is_empty());
    }
}
