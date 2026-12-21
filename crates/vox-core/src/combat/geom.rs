//! Hit tests for combat, with no engine and no world type: a fighter's box, the fan of an arc, a
//! ray or a segment against a box, and line of sight through the blocks (combat.md §2).
//!
//! Everything is in blocks, as the rest of `vox-core` is. The client's pointer pick and the
//! server's aim share [`ray_vs_body`], so what you see under the pointer is what the server hits.
//!
//! A heading `yaw` is the avatar's, as `WorldClient::yaw` and `travel` have it: it faces
//! `(sin yaw, cos yaw)` on the ground plane, so yaw 0 faces +z and `atan2(dx, dz)` is the heading
//! toward `(dx, dz)`.

use super::Who;
use crate::ray::raycast_with;
use crate::world::Cell;

/// How far above a body's head or below its feet an arc still reaches, in blocks. A swing goes a
/// little up and down, so a fighter on a step or in a jump is still hit.
pub const ARC_VERTICAL_SLACK: f32 = 0.5;

/// The longest line [`line_of_sight`] walks, in blocks. A longer one is not in sight: the
/// block walk adds 1.0 to a float distance, which stops changing it near 2^24 blocks, so a huge
/// finite length could spin for ever.
pub const MAX_SIGHT: f32 = 1024.0;

/// A block whose entry face is within this many blocks of the target point does not block the
/// line, so a point exactly on a face, give or take rounding, is not hidden by the block it
/// touches.
const SIGHT_EPSILON: f32 = 1e-3;

/// A fighter's box: its feet's middle, half its width and its height, all in blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub who: Who,
    /// the middle of the feet, as `body::Player`'s position is
    pub feet: [f32; 3],
    /// half the box's width, either side of the feet
    pub half: f32,
    pub height: f32,
}

impl Body {
    /// The middle of the box.
    pub fn centre(&self) -> [f32; 3] {
        [self.feet[0], self.feet[1] + self.height * 0.5, self.feet[2]]
    }

    /// The box's least and greatest corners.
    pub fn aabb(&self) -> ([f32; 3], [f32; 3]) {
        let f = self.feet;
        ([f[0] - self.half, f[1], f[2] - self.half], [f[0] + self.half, f[1] + self.height, f[2] + self.half])
    }

    /// The distance from `p` to the nearest point of the box: 0 when `p` is inside it, and infinite
    /// for a box that is not valid.
    pub fn distance_from(&self, p: [f32; 3]) -> f32 {
        if !self.is_valid() {
            return f32::INFINITY;
        }
        let (lo, hi) = self.aabb();
        let mut d2 = 0.0;
        for i in 0..3 {
            // `max` then `min`, not `clamp`, which panics on a NaN or reversed bound.
            let d = p[i] - p[i].max(lo[i]).min(hi[i]);
            d2 += d * d;
        }
        d2.sqrt()
    }

    /// Whether the box has finite numbers and no negative size. Input from the network may not.
    pub(crate) fn is_valid(&self) -> bool {
        self.feet.iter().all(|v| v.is_finite()) && self.half.is_finite() && self.height.is_finite() && self.half >= 0.0 && self.height >= 0.0
    }
}

/// The unit vector a heading faces on the ground plane, as `[x, z]`.
pub fn forward(yaw: f32) -> [f32; 2] {
    [yaw.sin(), yaw.cos()]
}

/// Whether `body` is in a fan from `origin`: a sector `deg` degrees wide (at most 360) centred on
/// the heading `yaw`, `reach` blocks long. The test is on the body's footprint on the ground
/// plane: it is hit if its nearest point, one of its corners, or where a fan edge or the line to
/// its middle first meets it is in the fan and within reach, so a wide body only partly inside
/// the fan is hit. Vertically, `origin`'s height must be within the body's height plus or minus
/// [`ARC_VERTICAL_SLACK`]. Anything not finite is a miss, and so is a `deg` that is not
/// positive or a negative `reach`.
pub fn in_arc(origin: [f32; 3], yaw: f32, deg: f32, reach: f32, body: &Body) -> bool {
    if !origin.iter().all(|v| v.is_finite()) || !yaw.is_finite() || !deg.is_finite() || !reach.is_finite() || !body.is_valid() {
        return false;
    }
    if deg <= 0.0 || reach < 0.0 {
        return false;
    }
    let (lo, hi) = body.aabb();
    if origin[1] < lo[1] - ARC_VERTICAL_SLACK || origin[1] > hi[1] + ARC_VERTICAL_SLACK {
        return false;
    }
    // `max` then `min`, not `clamp`, which panics on a reversed range.
    let (nx, nz) = (origin[0].max(lo[0]).min(hi[0]), origin[2].max(lo[2]).min(hi[2]));
    let (dx, dz) = (nx - origin[0], nz - origin[2]);
    let d2 = dx * dx + dz * dz;
    if d2 > reach * reach {
        return false;
    }
    // Standing inside the footprint (or on its edge) has no direction: it is in every fan.
    if d2 <= 1e-12 || deg >= 360.0 {
        return true;
    }
    let f = forward(yaw);
    let half = deg.to_radians() * 0.5;
    let min_cos = half.cos();
    // Whether the offset `(x, z)` from the origin is within reach and inside the fan.
    let in_fan = |x: f32, z: f32| {
        let l2 = x * x + z * z;
        l2 <= reach * reach && l2 > 1e-12 && (x * f[0] + z * f[1]) / l2.sqrt() >= min_cos
    };
    if in_fan(dx, dz) {
        return true;
    }
    for cx in [lo[0], hi[0]] {
        for cz in [lo[2], hi[2]] {
            if in_fan(cx - origin[0], cz - origin[2]) {
                return true;
            }
        }
    }
    // The fan's two edge rays, and the line to the body's middle if that heads into the fan.
    let (s, c) = half.sin_cos();
    let edges = [[f[0] * c + f[1] * s, f[1] * c - f[0] * s], [f[0] * c - f[1] * s, f[1] * c + f[0] * s]];
    let (mx, mz) = (body.feet[0] - origin[0], body.feet[2] - origin[2]);
    let ml = (mx * mx + mz * mz).sqrt();
    let mut rays = vec![edges[0], edges[1]];
    if ml > 1e-6 && (mx * f[0] + mz * f[1]) / ml >= min_cos {
        rays.push([mx / ml, mz / ml]);
    }
    rays.iter().any(|d| match slab(
        [origin[0], 0.0, origin[2]],
        [d[0], 0.0, d[1]],
        [lo[0], -1.0, lo[2]],
        [hi[0], 1.0, hi[2]],
        reach,
    ) {
        Some(t) => t <= reach,
        None => false,
    })
}

/// How far along a ray, `origin + d * t` for `t` in `0..=t_max`, the slab test first meets the box
/// `lo..hi`: 0 when it starts inside. `d` need not be a unit vector.
fn slab(origin: [f32; 3], d: [f32; 3], lo: [f32; 3], hi: [f32; 3], t_max: f32) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, t_max);
    for i in 0..3 {
        if d[i] == 0.0 {
            if origin[i] < lo[i] || origin[i] > hi[i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[i] - origin[i]) / d[i], (hi[i] - origin[i]) / d[i]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    Some(near)
}

/// How far along a ray from `origin` in direction `dir` (not necessarily a unit vector), in
/// blocks, it first meets `body`, within `max` blocks. 0 when `origin` is inside the box. `None`
/// for a miss, a zero or non-finite direction, or non-finite input.
pub fn ray_vs_body(origin: [f32; 3], dir: [f32; 3], max: f32, body: &Body) -> Option<f32> {
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len <= 1e-9 || !len.is_finite() || !max.is_finite() || max < 0.0 || !origin.iter().all(|v| v.is_finite()) || !body.is_valid() {
        return None;
    }
    let d = [dir[0] / len, dir[1] / len, dir[2] / len];
    let (lo, hi) = body.aabb();
    slab(origin, d, lo, hi, max)
}

/// Where the segment from `a` to `b` first meets the box `min..max`, as a fraction of the way
/// from `a` (0 when `a` is inside the box, at most 1). `None` for a miss or non-finite input.
/// A segment of no length meets the box only if it lies inside it. Used by projectiles (B9),
/// which move a step each tick.
pub fn segment_vs_aabb(a: [f32; 3], b: [f32; 3], min: [f32; 3], max: [f32; 3]) -> Option<f32> {
    let finite = |p: &[f32; 3]| p.iter().all(|v| v.is_finite());
    if !finite(&a) || !finite(&b) || !finite(&min) || !finite(&max) || (0..3).any(|i| min[i] > max[i]) {
        return None;
    }
    slab(a, [b[0] - a[0], b[1] - a[1], b[2] - a[2]], min, max, 1.0)
}

/// Whether nothing solid lies between `from` and `to`. A block whose entry face is before `to`
/// blocks the line, so a target point inside a solid block is not in sight; one exactly on a
/// block's face is (see [`SIGHT_EPSILON`]). Non-finite points, and points more than [`MAX_SIGHT`] apart, are not in sight.
pub fn line_of_sight(solid: &impl Fn(Cell) -> bool, from: [f32; 3], to: [f32; 3]) -> bool {
    if !from.iter().all(|v| v.is_finite()) || !to.iter().all(|v| v.is_finite()) {
        return false;
    }
    let dir = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len < 1e-6 {
        return true;
    }
    if len > MAX_SIGHT {
        return false;
    }
    match raycast_with(solid, from, dir, len) {
        Some(h) => h.distance >= len - SIGHT_EPSILON,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body_at(x: f32, y: f32, z: f32) -> Body {
        Body { who: Who::Agent(1), feet: [x, y, z], half: 1.2, height: 7.2 }
    }

    /// A thin body, so edge cases are about its middle.
    fn thin(x: f32, y: f32, z: f32) -> Body {
        Body { who: Who::Agent(1), feet: [x, y, z], half: 0.0, height: 7.2 }
    }

    #[test]
    fn centre_and_box_follow_the_feet() {
        let b = Body { who: Who::Player(2), feet: [10.0, 4.0, -3.0], half: 1.0, height: 6.0 };
        assert_eq!(b.centre(), [10.0, 7.0, -3.0]);
        assert_eq!(b.aabb(), ([9.0, 4.0, -4.0], [11.0, 10.0, -2.0]));
        assert_eq!(b.distance_from([10.0, 5.0, -3.0]), 0.0);
        assert_eq!(b.distance_from([13.0, 5.0, -3.0]), 2.0);
        // a bad box is infinitely far and never panics
        assert_eq!(Body { half: -1.0, ..b }.distance_from([0.0; 3]), f32::INFINITY);
        assert_eq!(Body { feet: [f32::NAN, 0.0, 0.0], ..b }.distance_from([0.0; 3]), f32::INFINITY);
    }

    #[test]
    fn forward_points_along_the_heading_the_client_uses() {
        // the client's `yaw = dx.atan2(dz)` and `(sin yaw, cos yaw)` ahead
        for (dx, dz) in [(0.0f32, 1.0f32), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0), (3.0, 4.0), (-2.0, 5.0)] {
            let f = forward(dx.atan2(dz));
            let len = (dx * dx + dz * dz).sqrt();
            assert!((f[0] - dx / len).abs() < 1e-5 && (f[1] - dz / len).abs() < 1e-5, "{dx},{dz}: {f:?}");
        }
        assert_eq!(forward(0.0), [0.0, 1.0], "yaw 0 faces +z");
    }

    // Yaw 0 faces +z. A 90-degree fan is 45 degrees either side.
    #[test]
    fn arc_edges_just_in_and_just_out() {
        let o = [0.0, 3.0, 0.0];
        // 10 blocks ahead, 44 degrees round: in; 46 degrees round: out.
        let at = |deg: f32| {
            let r = deg.to_radians();
            thin(10.0 * r.sin(), 0.0, 10.0 * r.cos())
        };
        assert!(in_arc(o, 0.0, 90.0, 12.0, &at(0.0)));
        assert!(in_arc(o, 0.0, 90.0, 12.0, &at(44.0)));
        assert!(in_arc(o, 0.0, 90.0, 12.0, &at(-44.0)));
        assert!(!in_arc(o, 0.0, 90.0, 12.0, &at(46.0)));
        assert!(!in_arc(o, 0.0, 90.0, 12.0, &at(-46.0)));
    }

    #[test]
    fn arc_turns_with_the_heading() {
        let o = [0.0, 3.0, 0.0];
        let east = thin(10.0, 0.0, 0.0);
        // forward is (sin yaw, cos yaw): a quarter turn faces +x
        assert!(in_arc(o, std::f32::consts::FRAC_PI_2, 90.0, 12.0, &east));
        assert!(!in_arc(o, -std::f32::consts::FRAC_PI_2, 90.0, 12.0, &east));
        assert!(!in_arc(o, 0.0, 90.0, 12.0, &east));
    }

    #[test]
    fn arc_misses_behind_and_beyond_reach() {
        let o = [0.0, 3.0, 0.0];
        assert!(!in_arc(o, 0.0, 90.0, 12.0, &thin(0.0, 0.0, -5.0)), "behind");
        assert!(!in_arc(o, 0.0, 359.0, 12.0, &thin(0.0, 0.0, 12.5)), "past reach");
        assert!(in_arc(o, 0.0, 90.0, 12.0, &thin(0.0, 0.0, 12.0)), "exactly at reach");
        assert!(!in_arc(o, 0.0, 90.0, 12.0, &thin(0.0, 0.0, 12.01)));
        // a full circle takes in what is behind
        assert!(in_arc(o, 0.0, 360.0, 12.0, &thin(0.0, 0.0, -5.0)));
    }

    #[test]
    fn arc_reaches_the_edge_of_a_wide_body() {
        let o = [0.0, 3.0, 0.0];
        // its middle is 12.5 away, its near face 11.3
        assert!(in_arc(o, 0.0, 90.0, 12.0, &body_at(0.0, 0.0, 12.5)));
        // standing inside the footprint is in every fan
        assert!(in_arc(o, 1.0, 10.0, 0.5, &body_at(0.5, 0.0, 0.5)));
    }

    #[test]
    fn arc_hits_a_wide_body_only_partly_in_the_fan() {
        let o = [0.0, 3.0, 0.0];
        // a 100-degree fan; the body's middle is 56 degrees round (outside), its near point
        // (1.8, 0.8) 66 degrees round (outside), but its corner (1.8, 3.2) is 29 degrees round
        let b = body_at(3.0, 0.0, 2.0);
        assert!(in_arc(o, 0.0, 100.0, 6.0, &b));
        // a 10-degree fan with reach 7: the nearest point (0.5, 2), the middle and the corners
        // within reach are all outside it, but its edge ray crosses the body at about 5.7 blocks
        let big = Body { who: Who::Agent(1), feet: [5.5, 0.0, 7.0], half: 5.0, height: 7.2 };
        assert!(in_arc(o, 0.0, 10.0, 7.0, &big), "an edge of the fan meets it");
        assert!(!in_arc(o, 0.0, 10.0, 5.0, &big), "but not within a reach of 5");
        // and one it misses
        assert!(!in_arc(o, std::f32::consts::PI, 100.0, 6.0, &b));
    }

    #[test]
    fn arc_refuses_a_fan_with_no_width_or_a_negative_reach() {
        let b = thin(0.0, 0.0, 5.0);
        assert!(!in_arc([0.0, 3.0, 0.0], 0.0, 0.0, 12.0, &b));
        assert!(!in_arc([0.0, 3.0, 0.0], 0.0, -90.0, 12.0, &b));
        assert!(!in_arc([0.0, 3.0, 0.0], 0.0, 90.0, -12.0, &b));
    }

    #[test]
    fn arc_checks_height_with_half_a_block_of_slack() {
        let o = [0.0, 3.0, 0.0];
        // the origin is at 3.0: feet 0.6 above it are outside the slack, 0.4 above inside
        assert!(!in_arc(o, 0.0, 90.0, 12.0, &thin(0.0, 3.6, 5.0)), "above");
        assert!(in_arc(o, 0.0, 90.0, 12.0, &thin(0.0, 3.4, 5.0)), "feet just inside the slack");
        // the head is 7.2 tall: feet at -4.3 put the head at 2.9, 0.1 under the origin
        assert!(in_arc(o, 0.0, 90.0, 12.0, &thin(0.0, -4.3, 5.0)));
        assert!(!in_arc(o, 0.0, 90.0, 12.0, &thin(0.0, -4.8, 5.0)), "below");
    }

    #[test]
    fn arc_refuses_non_finite_input() {
        let b = thin(0.0, 0.0, 5.0);
        assert!(!in_arc([f32::NAN, 3.0, 0.0], 0.0, 90.0, 12.0, &b));
        assert!(!in_arc([0.0, 3.0, 0.0], f32::NAN, 90.0, 12.0, &b));
        assert!(!in_arc([0.0, 3.0, 0.0], 0.0, f32::INFINITY, 12.0, &b));
        assert!(!in_arc([0.0, 3.0, 0.0], 0.0, 90.0, f32::NAN, &b));
        assert!(!in_arc([0.0, 3.0, 0.0], 0.0, 90.0, 12.0, &thin(f32::NAN, 0.0, 0.0)));
        assert!(!in_arc([0.0, 3.0, 0.0], 0.0, 90.0, 12.0, &Body { half: -1.0, ..b }));
    }

    #[test]
    fn a_ray_meets_a_body_and_reports_the_distance() {
        let b = body_at(0.0, 0.0, -10.0);
        let t = ray_vs_body([0.0, 3.0, 0.0], [0.0, 0.0, -1.0], 20.0, &b).expect("hit");
        assert!((t - 8.8).abs() < 1e-4, "{t}");
        // the length of the direction does not matter
        let t2 = ray_vs_body([0.0, 3.0, 0.0], [0.0, 0.0, -5.0], 20.0, &b).expect("hit");
        assert!((t - t2).abs() < 1e-4);
        // short of it, off to the side, over the head, behind
        assert_eq!(ray_vs_body([0.0, 3.0, 0.0], [0.0, 0.0, -1.0], 8.0, &b), None);
        assert_eq!(ray_vs_body([3.0, 3.0, 0.0], [0.0, 0.0, -1.0], 20.0, &b), None);
        assert_eq!(ray_vs_body([0.0, 8.0, 0.0], [0.0, 0.0, -1.0], 20.0, &b), None);
        assert_eq!(ray_vs_body([0.0, 3.0, 0.0], [0.0, 0.0, 1.0], 20.0, &b), None);
    }

    #[test]
    fn a_ray_from_inside_hits_at_zero_and_a_slanted_one_hits() {
        let b = body_at(0.0, 0.0, 0.0);
        assert_eq!(ray_vs_body([0.0, 3.0, 0.0], [1.0, 0.0, 0.0], 5.0, &b), Some(0.0));
        let t = ray_vs_body([0.0, 10.0, -10.0], [0.0, -1.0, 1.0], 30.0, &b).expect("slanted");
        assert!(t > 0.0 && t < 30.0);
    }

    #[test]
    fn a_ray_refuses_bad_input() {
        let b = body_at(0.0, 0.0, -10.0);
        assert_eq!(ray_vs_body([0.0, 3.0, 0.0], [0.0, 0.0, 0.0], 20.0, &b), None);
        assert_eq!(ray_vs_body([0.0, 3.0, 0.0], [f32::NAN, 0.0, -1.0], 20.0, &b), None);
        assert_eq!(ray_vs_body([f32::INFINITY, 3.0, 0.0], [0.0, 0.0, -1.0], 20.0, &b), None);
        assert_eq!(ray_vs_body([0.0, 3.0, 0.0], [0.0, 0.0, -1.0], f32::NAN, &b), None);
    }

    #[test]
    fn a_segment_gives_a_fraction() {
        let (lo, hi) = ([-1.0, 0.0, -11.0], [1.0, 8.0, -9.0]);
        let f = segment_vs_aabb([0.0, 3.0, 0.0], [0.0, 3.0, -20.0], lo, hi).expect("hit");
        assert!((f - 0.45).abs() < 1e-5, "{f}");
        // too short to arrive, and one that starts inside
        assert_eq!(segment_vs_aabb([0.0, 3.0, 0.0], [0.0, 3.0, -8.0], lo, hi), None);
        assert_eq!(segment_vs_aabb([0.0, 3.0, -10.0], [0.0, 3.0, -20.0], lo, hi), Some(0.0));
        // a segment of no length: only inside
        assert_eq!(segment_vs_aabb([0.0, 3.0, -10.0], [0.0, 3.0, -10.0], lo, hi), Some(0.0));
        assert_eq!(segment_vs_aabb([0.0, 3.0, 0.0], [0.0, 3.0, 0.0], lo, hi), None);
        // a miss to the side, and bad input
        assert_eq!(segment_vs_aabb([5.0, 3.0, 0.0], [5.0, 3.0, -20.0], lo, hi), None);
        assert_eq!(segment_vs_aabb([0.0, 3.0, 0.0], [f32::NAN, 3.0, -20.0], lo, hi), None);
        assert_eq!(segment_vs_aabb([0.0, 3.0, 0.0], [0.0, 3.0, -20.0], hi, lo), None);
    }

    #[test]
    fn sight_is_blocked_by_a_wall_and_not_by_air() {
        let wall = |c: Cell| c[2] == -5 && c[1] >= 0 && c[1] < 5;
        let from = [0.5, 3.5, 0.5];
        assert!(!line_of_sight(&wall, from, [0.5, 3.5, -10.5]));
        assert!(line_of_sight(&wall, from, [0.5, 3.5, -3.5]), "short of the wall");
        assert!(line_of_sight(&wall, from, [0.5, 12.5, -10.5]), "over the wall");
        assert!(line_of_sight(&|_: Cell| false, from, [30.5, 3.5, -10.5]));
        assert!(line_of_sight(&wall, from, from), "no distance");
        assert!(!line_of_sight(&wall, from, [f32::NAN, 0.0, 0.0]));
    }

    #[test]
    fn a_point_inside_a_block_is_not_in_sight() {
        let wall = |c: Cell| c[2] == -5;
        assert!(!line_of_sight(&wall, [0.5, 3.5, 0.5], [0.5, 3.5, -4.5]), "inside the wall");
    }

    #[test]
    fn a_line_longer_than_the_cap_is_not_in_sight_and_returns() {
        let none = |_: Cell| false;
        assert!(line_of_sight(&none, [0.5, 0.5, 0.5], [0.5, 0.5, MAX_SIGHT - 1.0]));
        assert!(!line_of_sight(&none, [0.5, 0.5, 0.5], [0.5, 0.5, MAX_SIGHT + 2.0]));
        // a huge finite length would never end the block walk
        assert!(!line_of_sight(&none, [0.0, 0.0, 0.0], [1.0e30, 0.0, 0.0]));
    }

    #[test]
    fn sight_up_to_a_wall_face_is_clear() {
        // a point exactly on a wall's face is not hidden by the block it touches
        let wall = |c: Cell| c[2] == -5;
        assert!(line_of_sight(&wall, [0.5, 3.5, 0.5], [0.5, 3.5, -4.0]));
    }
}
