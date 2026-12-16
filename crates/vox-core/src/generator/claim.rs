//! What layers claim of the ground: a footprint, how the ground meets it (the ground policy), and
//! what is done with the skirt round it (the surround). Structure layers publish [`Claim`]s in
//! [`Footprints`]; base layers read them to shape their columns, and dress layers read them to
//! stay out (`docs/design/world-generators.md`, "Templates").
//!
//! The distance rule and the easing are the ones the planet's settlements used before they were
//! claims (`planet/settlements`, `ground::ease`): moving them here changed no block.

/// How a claim's footprint meets the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GroundPolicy {
    /// The ground is cut or filled to the claim's level under the footprint and apron, and eases
    /// back to the natural ground across the skirt.
    Pad,
    /// As `Pad`, but the ease back comes in steps of [`TERRACE_STEP`] blocks.
    Terrace,
    /// The ground is left; the structure's layer fills pillars down to it.
    Stilts,
    /// The ground is left, and the structure is set where it is (floating or buried).
    Ignore,
}

/// What dress layers do in the skirt round a footprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SurroundMode {
    /// Nothing is put there.
    Clear,
    /// Less is put there, thinning to nothing at the footprint.
    Thin,
    /// The skirt is dressed as the rest of the ground is.
    Blend,
}

/// The skirt: how far it reaches beyond the footprint, in blocks, and what is done there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Surround {
    pub radius: i32,
    pub mode: SurroundMode,
}

/// A terrace's step, in blocks.
pub const TERRACE_STEP: i64 = 4;

/// Smoothstep: `t` in 0..1024 to 0..1024, flat at both ends.
pub fn ease(t: i64) -> i64 {
    t * t * (3 * 1024 - 2 * t) / (1024 * 1024)
}

/// One structure's claim on map columns. `min..max` is the footprint (`max` exclusive); the
/// apron is extra columns all round that are levelled with it; the skirt is `blend` columns beyond
/// that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claim {
    pub min: [i64; 2],
    pub max: [i64; 2],
    pub apron: i64,
    pub blend: i64,
    /// The ground's top block under the footprint, for `Pad` and `Terrace`.
    pub level: i64,
    pub policy: GroundPolicy,
    pub mode: SurroundMode,
}

impl Claim {
    /// A footprint with no say over the ground and no skirt.
    pub fn footprint(min: [i64; 2], max: [i64; 2]) -> Claim {
        Claim {
            min,
            max,
            apron: 0,
            blend: 0,
            level: 0,
            policy: GroundPolicy::Ignore,
            mode: SurroundMode::Blend,
        }
    }

    /// Whether map column `(x, z)` is in the footprint itself.
    pub fn covers(&self, x: i64, z: i64) -> bool {
        x >= self.min[0] && x < self.max[0] && z >= self.min[1] && z < self.max[1]
    }

    /// How far column `(x, z)` is from the pad (footprint plus apron): 0 in it, else the larger of
    /// the two axes' distances from its edge. `None` from the skirt's end out. The skirt is at least
    /// one column, so the pad itself always answers.
    pub fn reach(&self, x: i64, z: i64) -> Option<i64> {
        let (x0, x1) = (self.min[0] - self.apron, self.max[0] + self.apron - 1);
        let (z0, z1) = (self.min[1] - self.apron, self.max[1] + self.apron - 1);
        let d = (x0 - x).max(x - x1).max(z0 - z).max(z - z1).max(0);
        (d < self.blend.max(1)).then_some(d)
    }
}

/// The claims made on a chunk column so far, in the order they were made. Small (a chunk column
/// meets a handful of structures), so a list and not a grid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Footprints {
    claims: Vec<Claim>,
}

impl Footprints {
    /// Takes the columns `min..max` (half open) with no say over the ground. An empty rectangle
    /// takes nothing.
    pub fn add(&mut self, min: [i64; 2], max: [i64; 2]) {
        if min[0] < max[0] && min[1] < max[1] {
            self.claims.push(Claim::footprint(min, max));
        }
    }

    /// Adds a claim. An empty footprint is not kept.
    pub fn claim(&mut self, claim: Claim) {
        if claim.min[0] < claim.max[0] && claim.min[1] < claim.max[1] {
            self.claims.push(claim);
        }
    }

    pub fn claims(&self) -> &[Claim] {
        &self.claims
    }

    /// Whether map column `(x, z)` is in a footprint.
    pub fn covers(&self, x: i64, z: i64) -> bool {
        self.claims.iter().any(|c| c.covers(x, z))
    }

    /// Whether any footprint lies in `[min, max)`.
    pub fn touches(&self, min: [i64; 2], max: [i64; 2]) -> bool {
        self.claims.iter().any(|c| {
            c.min[0] < max[0] && c.max[0] > min[0] && c.min[1] < max[1] && c.max[1] > min[1]
        })
    }

    pub fn is_empty(&self) -> bool {
        self.claims.is_empty()
    }

    pub fn len(&self) -> usize {
        self.claims.len()
    }

    /// The claim whose pad or skirt reaches `(x, z)` nearest among those that shape the ground
    /// (`Pad` and `Terrace`), with its distance. A tie goes to the first made, so the answer does
    /// not depend on how the claims were found.
    fn nearest(&self, x: i64, z: i64) -> Option<(&Claim, i64)> {
        let mut best: Option<(&Claim, i64)> = None;
        for c in &self.claims {
            if !matches!(c.policy, GroundPolicy::Pad | GroundPolicy::Terrace) {
                continue;
            }
            if let Some(d) = c.reach(x, z).filter(|&d| best.is_none_or(|(_, bd)| d < bd)) {
                best = Some((c, d));
            }
        }
        best
    }

    /// Whether `(x, z)` is in a pad itself (distance 0), not its skirt.
    pub fn in_pad(&self, x: i64, z: i64) -> bool {
        self.nearest(x, z).is_some_and(|(_, d)| d == 0)
    }

    /// The ground at `(x, z)` once the claims have shaped it: `(top, water)` from the natural
    /// ground's. A pad column takes its claim's level and is dry; a skirt column eases from the level
    /// to its own height (in steps, for a terrace) and keeps its water where that lies above the new
    /// height. A column no claim reaches is returned as it came.
    pub fn shape(&self, x: i64, z: i64, height: i64, water: i64) -> (i64, i64) {
        let Some((c, d)) = self.nearest(x, z) else {
            return (height, water);
        };
        let level = c.level;
        let mut shaped = level + (height - level) * ease(d * 1024 / c.blend.max(1)) / 1024;
        if c.policy == GroundPolicy::Terrace {
            shaped = level + (shaped - level) / TERRACE_STEP * TERRACE_STEP;
        }
        let wet = d > 0 && water > height && water > shaped;
        (shaped, if wet { water } else { shaped })
    }

    /// How much a dress layer may put at `(x, z)`, in thousandths, given what it would put on open
    /// ground: nothing in a footprint or apron, and in a skirt by its mode (`Clear` none, `Thin` rising
    /// from none at the pad to all at the skirt's end, `Blend` all).
    pub fn allow(&self, x: i64, z: i64, permille: u32) -> u32 {
        let mut out = permille;
        for c in &self.claims {
            if c.covers(x, z) {
                return 0;
            }
            let Some(d) = c.reach(x, z) else { continue };
            let blend = c.blend.max(1);
            out = out.min(match c.mode {
                _ if d == 0 => 0,
                SurroundMode::Clear => 0,
                SurroundMode::Thin => (u64::from(permille) * d as u64 / blend as u64) as u32,
                SurroundMode::Blend => permille,
            });
        }
        out
    }
}
