//! The replication grid and the pose rate rule (`world::replicate`): who gets a pose, how often.

use crate::world::replicate::*;
use vox_core::Scale;

const NEAR: f32 = 128.0; // 32 m at 0.25 m blocks
const VIEW: f32 = 256.0;

#[test]
fn pose_interest_far_player_is_skipped() {
    assert_eq!(pose_rate(VIEW + 1.0, NEAR, Some(VIEW), false, false), Rate::Skip);
}

#[test]
fn pose_interest_near_player_is_full() {
    assert_eq!(pose_rate(10.0, NEAR, Some(VIEW), false, false), Rate::Full);
    assert_eq!(pose_rate(NEAR, NEAR, Some(VIEW), false, false), Rate::Full);
}

#[test]
fn pose_interest_mid_range_is_every_third() {
    assert_eq!(pose_rate(NEAR + 1.0, NEAR, Some(VIEW), false, false), Rate::Every(3));
    assert_eq!(pose_rate(VIEW, NEAR, Some(VIEW), false, false), Rate::Every(3));
}

#[test]
fn pose_interest_party_at_5000_blocks_gets_party() {
    assert_eq!(pose_rate(5000.0, NEAR, Some(VIEW), true, false), Rate::Party(6));
    // a party member beside you gets every pose, never fewer than a stranger in the same spot
    assert_eq!(pose_rate(1.0, NEAR, Some(VIEW), true, false), Rate::Full);
}

#[test]
fn pose_interest_no_view_gets_full() {
    assert_eq!(pose_rate(5000.0, NEAR, None, false, false), Rate::Full);
    assert_eq!(pose_rate(5000.0, NEAR, None, true, true), Rate::Full);
}

#[test]
fn pose_interest_nan_is_skipped() {
    assert_eq!(pose_rate(f32::NAN, NEAR, Some(VIEW), false, false), Rate::Skip);
    assert_eq!(pose_rate(f32::INFINITY, NEAR, None, true, true), Rate::Skip);
}

#[test]
fn pose_interest_watcher_gets_every_third() {
    assert_eq!(pose_rate(1.0, NEAR, Some(VIEW), false, true), Rate::Every(3));
    assert_eq!(pose_rate(5000.0, NEAR, Some(VIEW), false, true), Rate::Every(3));
}

#[test]
fn pose_interest_near_radius_follows_the_scale() {
    assert_eq!(near_blocks(Scale::Quarter), 128.0);
    assert_eq!(near_blocks(Scale::Half), 64.0);
}

#[test]
fn pose_interest_due_every_three_is_one_in_three() {
    for start in 0..3u64 {
        let hits = (start..start + 3).filter(|n| due(Rate::Every(3), *n)).count();
        assert_eq!(hits, 1);
    }
    assert_eq!((0..300u64).filter(|n| due(Rate::Every(3), *n)).count(), 100);
    assert_eq!((0..300u64).filter(|n| due(Rate::Party(6), *n)).count(), 50);
}

#[test]
fn pose_interest_due_full_skip_and_zero() {
    assert!((0..10u64).all(|n| due(Rate::Full, n)));
    assert!((0..10u64).all(|n| !due(Rate::Skip, n)));
    assert!(due(Rate::Every(0), 7));
}

/// A small xorshift so the test needs no dependency and always sees the same points.
fn rng(state: &mut u64) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state % 20_001) as f32 / 10.0 - 1000.0
}

#[test]
fn pose_interest_grid_near_matches_brute_force() {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut points: Vec<(u64, [f32; 3])> = (0..200u64).map(|id| (id, [rng(&mut s), rng(&mut s), rng(&mut s)])).collect();
    // fixed points on cell edges (the cell is 64 blocks), on both sides of zero
    for (i, (x, z)) in [(64.0, 0.0), (-64.0, 0.0), (128.0, -128.0), (-128.0, -64.0), (-0.0, 64.0), (-64.0, -64.0), (63.9, -64.1)].into_iter().enumerate() {
        points.push((1000 + i as u64, [x, 0.0, z]));
    }
    let mut grid = Grid::new();
    grid.rebuild(points.iter().copied());
    for (at, radius) in [([0.0, 0.0, 0.0], 128.0), ([500.0, 3.0, -400.0], 300.0), ([-999.0, 0.0, 999.0], 64.0), ([0.0, 0.0, 0.0], 5000.0), ([10.0, 0.0, 10.0], 0.0), ([-64.0, 0.0, -64.0], 64.0), ([64.0, 0.0, 0.0], 128.0), ([0.0, 0.0, 0.0], 1e12), ([0.0, 0.0, 0.0], f32::MAX)] {
        let mut got: Vec<u64> = grid.near(at, radius).collect();
        got.sort_unstable();
        let mut want: Vec<u64> = points
            .iter()
            .filter(|(_, p)| {
                let (dx, dz) = (p[0] - at[0], p[2] - at[2]);
                dx * dx + dz * dz <= radius * radius
            })
            .map(|(id, _)| *id)
            .collect();
        want.sort_unstable();
        assert_eq!(got, want, "at {at:?} radius {radius}");
    }
}

#[test]
fn pose_interest_grid_skips_non_finite_and_rebuilds() {
    let mut grid = Grid::new();
    grid.rebuild([(1, [0.0, 0.0, 0.0]), (2, [f32::NAN, 0.0, 0.0]), (3, [0.0, 0.0, f32::INFINITY])].into_iter());
    assert_eq!(grid.near([0.0; 3], 10.0).collect::<Vec<_>>(), vec![1]);
    assert_eq!(grid.near([f32::NAN, 0.0, 0.0], 10.0).count(), 0);
    assert_eq!(grid.near([0.0; 3], f32::NAN).count(), 0);
    assert_eq!(grid.near([0.0; 3], -1.0).count(), 0);
    grid.rebuild(std::iter::empty());
    assert_eq!(grid.near([0.0; 3], 10.0).count(), 0);
}
