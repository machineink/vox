//! A claimed plot: an area of a world only its builders may change blocks inside, and how the
//! server reads one from the directory's rules and turns it into vox-core's check.

/// A claimed area (all heights): only its builders' accounts may change blocks inside.
#[derive(Debug, Clone, PartialEq)]
pub struct Plot {
    pub x0: i32,
    pub z0: i32,
    pub x1: i32,
    pub z1: i32,
    pub builders: Vec<u64>,
}

impl Plot {
    /// The same area as vox-core's rules see it (for the entity checks).
    pub(crate) fn area(&self) -> vox_core::edit::PlotArea {
        vox_core::edit::PlotArea { x0: self.x0, z0: self.z0, x1: self.x1, z1: self.z1, builders: self.builders.clone() }
    }

    pub(crate) fn from_json(v: &serde_json::Value) -> Option<Plot> {
        let i = |k: &str| v.get(k)?.as_i64().map(|n| n as i32);
        Some(Plot {
            x0: i("x0")?,
            z0: i("z0")?,
            x1: i("x1")?,
            z1: i("z1")?,
            builders: v.get("builders")?.as_array()?.iter().filter_map(|b| b.as_u64()).collect(),
        })
    }

    pub(crate) fn holds(&self, cell: [i32; 3]) -> bool {
        (self.x0..self.x1).contains(&cell[0]) && (self.z0..self.z1).contains(&cell[2])
    }
}

