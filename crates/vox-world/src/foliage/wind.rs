//! Wind in the vertex shader (`assets/shaders/foliage.wesl`, `foliage_prepass.wesl`): the CPU
//! animates nothing. Each vertex carries how far it may swing, the shader works out the rest from
//! the clock and where the plant stands.
//!
//! **The weight.** A vertex's colour alpha is its *bend weight*, 0 to 1: the farthest it swings,
//! in units of [`WIND_REF_M`] (half a metre), when the wind is a full breeze. Setting it where the
//! mesh is built keeps the shader free of any knowledge of species: a stiff trunk is 0, a crown's
//! tip is the most, and a tuft of grass 40 cm tall swings its few centimetres because its weight
//! is small, not because the shader knows it is grass ([`weight`]).
//!
//! **The shader.** `wind.xy` is the wind's direction on the ground, `wind.z` its strength
//! (0 calm, 1 a breeze). A gust front travels downwind across the whole stand, so neighbours
//! lean together; each plant sways on its own phase, hashed from where it roots (every plant of
//! a species shares one mesh, so the phase cannot be in the mesh); and the vertex flutters a
//! little on top, more the farther out it is. [`offset`] is the same sum in Rust, for the tests;
//! `shader_constants_match` keeps the constants in step.

use vox_art::grow::Mat;

/// What a bend weight of 1 means at full strength, metres: the sway of the very tip.
pub const WIND_REF_M: f32 = 0.5;
/// How fast the gust front crosses the ground, in radians of its wave per second of the clock.
pub const GUST_SPEED: f32 = 1.1;
/// The gust front's wave number, radians per metre along the wind.
pub const GUST_K: f32 = 0.09;
/// How fast a plant sways on its own phase, radians per second.
pub const SWAY_SPEED: f32 = 1.7;
/// How fast a leaf flutters, radians per second.
pub const FLUTTER_SPEED: f32 = 6.3;
/// The flutter's reach, as a share of the weight in metres.
pub const FLUTTER_M: f32 = 0.12;

/// The wind as the shader reads it (`wind` in `foliage.wesl`): direction on the ground (x, z),
/// strength, and a spare.
pub const DEFAULT_WIND: [f32; 4] = [0.8, 0.6, 1.0, 0.0];

/// How far the tip of a plant `height_m` tall sways in a full breeze, metres: about 3.5 % of its
/// height, never under 3 cm (grass moves) or over 28 cm (an oak's crown does not walk).
pub fn tip_sway_m(height_m: f32) -> f32 {
    (0.035 * height_m).clamp(0.03, 0.28)
}

/// How much of the sway a material takes: wood stays, leaves go. Dead wood, char, cactus and
/// crystal do not move at all.
pub fn stiffness(m: Mat) -> f32 {
    match m {
        Mat::DeadWood | Mat::Char | Mat::Cactus | Mat::CactusRib | Mat::Crystal | Mat::CrystalLight | Mat::GlowStem | Mat::Glow | Mat::CoralPink | Mat::CoralOrange | Mat::CoralPurple => 0.0,
        Mat::Bark | Mat::BirchBark | Mat::BirchMark | Mat::PalmBark | Mat::PalmRing => 0.25,
        Mat::Coconut => 0.5,
        _ => 1.0,
    }
}

/// The bend weight (0 to 1) of a voxel of material `m` whose middle is `h_m` metres above the
/// plant's root, on a plant `height_m` tall. It grows with the square of the height fraction, so
/// the base is held and the tip swings, as a bending beam does.
pub fn weight(m: Mat, h_m: f32, height_m: f32) -> f32 {
    let stiff = stiffness(m);
    if stiff <= 0.0 || height_m <= 0.0 {
        return 0.0;
    }
    let frac = (h_m / height_m).clamp(0.0, 1.0);
    (stiff * frac * frac * tip_sway_m(height_m) / WIND_REF_M).clamp(0.0, 1.0)
}

/// The wind: `dir` on the ground (x, z), `strength` (1 is a breeze).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wind {
    pub dir: [f32; 2],
    pub strength: f32,
}

impl Default for Wind {
    fn default() -> Self {
        Wind { dir: [DEFAULT_WIND[0], DEFAULT_WIND[1]], strength: DEFAULT_WIND[2] }
    }
}

impl Wind {
    /// The shader's uniform: the direction made a unit vector, so a caller can hand it the
    /// weather's wind in metres a second.
    pub fn uniform(&self) -> [f32; 4] {
        let len = (self.dir[0] * self.dir[0] + self.dir[1] * self.dir[1]).sqrt();
        let d = if len > 1e-4 { [self.dir[0] / len, self.dir[1] / len] } else { [DEFAULT_WIND[0], DEFAULT_WIND[1]] };
        [d[0], d[1], self.strength.clamp(0.0, 2.0), 0.0]
    }

    /// How the weather's wind (m/s, x and z) leans the plants: even a calm has a breath of air
    /// (0.25, a still tree looks dead), a 4.5 m/s breeze is 1, a gale is held to 2.
    pub fn from_weather(x: f32, z: f32) -> Wind {
        let speed = (x * x + z * z).sqrt();
        Wind { dir: [x, z], strength: (0.25 + speed / 6.0).clamp(0.25, 2.0) }
    }

    /// No wind at all: nothing sways (the lowest foliage level).
    pub fn still() -> Wind {
        Wind { dir: [DEFAULT_WIND[0], DEFAULT_WIND[1]], strength: 0.0 }
    }
}

/// A hash of two numbers to 0 to 1 (the shader's `hash12`).
fn hash12(x: f32, y: f32) -> f32 {
    let fract = |v: f32| v - v.floor();
    let (mut qx, mut qy) = (fract(x * 0.1031), fract(y * 0.1030));
    let d = qx * (qy + 33.33) + qy * (qx + 33.33);
    qx += d;
    qy += d;
    fract((qx + qy) * qx)
}

/// A plant's phase, 0 to 2 pi, from the block corner it roots at (`root` is its world position,
/// metres): the shader's `plant_phase`.
pub fn plant_phase(root: [f32; 3]) -> f32 {
    hash12((root[0] * 4.0).floor(), (root[2] * 4.0).floor()) * std::f32::consts::TAU
}

/// Where the wind moves a vertex at world position `p`, of a plant rooted at `root`, with bend
/// `weight`, at clock time `t` seconds: the shader's `wind_offset`, in metres, in world space.
pub fn offset(wind: Wind, root: [f32; 3], p: [f32; 3], weight: f32, t: f32) -> [f32; 3] {
    if weight <= 0.0 {
        return [0.0; 3];
    }
    let u = wind.uniform();
    let phase = plant_phase(root);
    let front = 0.5 + 0.5 * ((root[0] * u[0] + root[2] * u[1]) * GUST_K - t * GUST_SPEED).sin();
    let lean = (0.30 + 0.70 * front) * u[2];
    let bend = lean * (0.75 + 0.25 * (t * SWAY_SPEED + phase).sin());
    let along = bend * weight * WIND_REF_M;
    let flutter = (t * FLUTTER_SPEED + phase * 3.0 + p[0] * 2.1 + p[1] * 3.7 + p[2] * 2.9).sin() * FLUTTER_M * u[2] * weight;
    // the vertex also drops a little as it swings out, as a bent stem's tip does
    let drop = -0.5 * bend * bend * weight * weight * WIND_REF_M * 0.25;
    [u[0] * along + flutter * 0.6, flutter * 0.3 + drop, u[1] * along - flutter * 0.6]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader files, read at compile time: the constants must be the ones here.
    const FOLIAGE_WESL: &str = include_str!("../../../../assets/shaders/foliage.wesl");
    const PREPASS_WESL: &str = include_str!("../../../../assets/shaders/foliage_prepass.wesl");

    fn constant(src: &str, name: &str) -> f32 {
        let line = src
            .lines()
            .find(|l| l.trim_start().starts_with(&format!("const {name}: f32")))
            .unwrap_or_else(|| panic!("no `const {name}: f32` in the shader"));
        let v = line.split('=').nth(1).expect("a value").trim().trim_end_matches(';');
        v.parse().unwrap_or_else(|_| panic!("{name} = {v}"))
    }

    /// The shaders and the Rust mirror agree on the numbers (a drift would make the tests above
    /// describe a wind nobody sees).
    #[test]
    fn shader_constants_match() {
        for (file, src) in [("foliage.wesl", FOLIAGE_WESL), ("foliage_prepass.wesl", PREPASS_WESL)] {
            assert_eq!(constant(src, "WIND_REF_M"), WIND_REF_M, "{file}");
            assert_eq!(constant(src, "GUST_SPEED"), GUST_SPEED, "{file}");
            assert_eq!(constant(src, "GUST_K"), GUST_K, "{file}");
            assert_eq!(constant(src, "SWAY_SPEED"), SWAY_SPEED, "{file}");
            assert_eq!(constant(src, "FLUTTER_SPEED"), FLUTTER_SPEED, "{file}");
            assert_eq!(constant(src, "FLUTTER_M"), FLUTTER_M, "{file}");
        }
        // the two shaders carry the same wind function, so a shadow sways with its tree
        let body = |s: &str| {
            let a = s.find("fn wind_offset").expect("wind_offset");
            let b = s[a..].find("\n}\n").expect("end of wind_offset");
            s[a..a + b].to_string()
        };
        assert_eq!(body(FOLIAGE_WESL), body(PREPASS_WESL));
    }

    #[test]
    fn no_weight_no_movement() {
        let w = Wind::default();
        assert_eq!(offset(w, [3.0, 0.0, 4.0], [3.0, 2.0, 4.0], 0.0, 12.3), [0.0; 3]);
    }

    /// A vertex never moves farther than its weight allows: the bend (at most one unit of the
    /// reference) plus the flutter, whatever the clock says.
    #[test]
    fn a_vertex_stays_within_its_reach() {
        let w = Wind::default();
        for weight in [0.05, 0.3, 1.0] {
            let cap = weight * WIND_REF_M + FLUTTER_M * weight + 0.0625 * weight * weight + 0.01;
            let mut t = 0.0;
            while t < 60.0 {
                for root in [[0.0, 0.0, 0.0], [17.25, 3.0, -40.5], [-300.0, 9.0, 812.0]] {
                    let o = offset(w, root, [root[0], root[1] + 2.0, root[2]], weight, t);
                    let len = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt();
                    assert!(len <= cap, "weight {weight} t {t}: moved {len} of {cap}");
                }
                t += 0.37;
            }
        }
    }

    #[test]
    fn a_calm_is_still_and_a_gale_moves_more() {
        let calm = Wind { dir: [1.0, 0.0], strength: 0.0 };
        let gale = Wind { dir: [1.0, 0.0], strength: 2.0 };
        let mut moved = 0.0f32;
        for i in 0..100 {
            let t = i as f32 * 0.3;
            assert_eq!(offset(calm, [5.0, 0.0, 5.0], [5.0, 3.0, 5.0], 0.8, t), [0.0; 3]);
            let o = offset(gale, [5.0, 0.0, 5.0], [5.0, 3.0, 5.0], 0.8, t);
            moved = moved.max(o[0].abs());
        }
        assert!(moved > 0.2, "{moved}");
        assert_eq!(Wind::still().uniform()[2], 0.0);
        // a calm still breathes; a gale is held to twice a breeze
        assert_eq!(Wind::from_weather(0.0, 0.0).strength, 0.25);
        assert_eq!(Wind::from_weather(100.0, 0.0).strength, 2.0);
        assert!(Wind::from_weather(3.0, 0.0).strength > Wind::from_weather(1.0, 0.0).strength);
    }

    /// Plants of one mesh sway out of step: their phases differ by where they root.
    #[test]
    fn neighbours_sway_on_their_own_phase_but_a_gust_leans_them_together() {
        let a = plant_phase([10.0, 0.0, 10.0]);
        let b = plant_phase([10.25, 0.0, 10.0]);
        let c = plant_phase([10.0, 0.0, 14.0]);
        assert!(a != b && a != c && b != c);
        assert!((0.0..std::f32::consts::TAU).contains(&a));
        // the gust is the same wave over both, so at one instant two near plants lean the same side
        let w = Wind::default();
        let (oa, ob) = (offset(w, [10.0, 0.0, 10.0], [10.0, 3.0, 10.0], 1.0, 4.0), offset(w, [10.25, 0.0, 10.0], [10.25, 3.0, 10.0], 1.0, 4.0));
        assert!(oa[0] > 0.0 && ob[0] > 0.0, "{oa:?} {ob:?}");
    }

    #[test]
    fn the_shader_uniform_is_a_unit_direction() {
        let u = Wind { dir: [3.0, 4.0], strength: 0.5 }.uniform();
        assert!((u[0] - 0.6).abs() < 1e-6 && (u[1] - 0.8).abs() < 1e-6 && u[2] == 0.5);
        // no direction at all falls back to the default's
        let u = Wind { dir: [0.0, 0.0], strength: 1.0 }.uniform();
        assert_eq!([u[0], u[1]], [DEFAULT_WIND[0], DEFAULT_WIND[1]]);
    }

    #[test]
    fn weights_grow_with_height_and_stiff_things_stay() {
        // a crown's leaves: none at the root, most at the tip, in between more higher up
        assert_eq!(weight(Mat::Leaf, 0.0, 6.0), 0.0);
        let (low, mid, tip) = (weight(Mat::Leaf, 1.5, 6.0), weight(Mat::Leaf, 3.0, 6.0), weight(Mat::Leaf, 6.0, 6.0));
        assert!(0.0 < low && low < mid && mid < tip && tip <= 1.0, "{low} {mid} {tip}");
        // the tip's sway in metres is tip_sway_m
        assert!((tip * WIND_REF_M - tip_sway_m(6.0)).abs() < 1e-5);
        // wood moves a quarter as much as leaves at the same height; dead wood, char and cactus not at all
        assert!((weight(Mat::Bark, 4.0, 6.0) * 4.0 - weight(Mat::Leaf, 4.0, 6.0)).abs() < 1e-5);
        for m in [Mat::DeadWood, Mat::Char, Mat::Cactus, Mat::Crystal, Mat::Glow] {
            assert_eq!(weight(m, 5.0, 6.0), 0.0, "{m:?}");
        }
        // grass 40 cm tall swings centimetres, not the half metre a tree does
        let grass = weight(Mat::Grass, 0.4, 0.4) * WIND_REF_M;
        assert!((0.02..=0.05).contains(&grass), "{grass}");
        // a height past the plant's own is held to its tip; no height is no weight
        assert_eq!(weight(Mat::Leaf, 9.0, 6.0), tip);
        assert_eq!(weight(Mat::Leaf, 1.0, 0.0), 0.0);
    }

    #[test]
    fn tip_sway_is_a_few_percent_of_height_within_limits() {
        assert_eq!(tip_sway_m(0.1), 0.03);
        assert!((tip_sway_m(4.0) - 0.14).abs() < 1e-6);
        assert_eq!(tip_sway_m(100.0), 0.28);
    }
}
