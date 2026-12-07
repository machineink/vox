use crate::world::*;

#[test]
fn lightning_rolls_use_more_than_sixteen_bits() {
    // a 16-bit roll is below 65,536 always; a weak storm's chance needs the high bits too
    assert!((0..2000).any(|tick| lightning_roll(7, tick, 0, SALT_STRIKE) >= 65_536));
}
