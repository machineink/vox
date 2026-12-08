//! How the camera follows you, and the fixed cameras a level places (moved from client/mod.rs, G4).

use super::*;

/// How the camera follows you.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CamMode {
    /// Through your own eyes, the mouse (or right stick) looks round; the default.
    First,
    /// Close behind your shoulder, the mouse looks round.
    Behind,
    /// From high up at an angle (like Diablo), zooming in and out; the mouse points at things.
    Diablo,
}

impl CamMode {
    /// The next view, round the three.
    pub fn next(self) -> CamMode {
        match self {
            CamMode::First => CamMode::Behind,
            CamMode::Behind => CamMode::Diablo,
            CamMode::Diablo => CamMode::First,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CamMode::First => "View: first person",
            CamMode::Behind => "View: behind",
            CamMode::Diablo => "View: from above",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            CamMode::First => "first",
            CamMode::Behind => "behind",
            CamMode::Diablo => "diablo",
        }
    }
}

/// A fixed camera for a place in the world: while you're in its zone the camera moves there
/// and either looks at a point or follows you with its eyes.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub name: String,
    /// the zone, in blocks (inclusive)
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// where the camera stands and what it looks at, m (no look: it watches you)
    pub at: Vec3,
    pub look: Option<Vec3>,
}

impl Shot {
    pub(super) fn from_json(v: &serde_json::Value) -> Option<Shot> {
        let v3 = |k: &str| -> Option<[f32; 3]> {
            let a = v.get(k)?.as_array()?;
            Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
        };
        let zone = v.get("zone")?;
        let z3 = |k: &str| -> Option<[f32; 3]> {
            let a = zone.get(k)?.as_array()?;
            Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
        };
        let (a, b) = (z3("from")?, z3("to")?);
        Some(Shot {
            name: v.get("name").and_then(|n| n.as_str()).unwrap_or("shot").to_string(),
            from: std::array::from_fn(|i| a[i].min(b[i])),
            to: std::array::from_fn(|i| a[i].max(b[i]) + 1.0),
            at: Vec3::from(v3("at")?),
            look: v3("look").map(Vec3::from),
        })
    }

    pub(super) fn contains(&self, p: [f32; 3]) -> bool {
        (0..3).all(|i| p[i] >= self.from[i] && p[i] < self.to[i])
    }
}
