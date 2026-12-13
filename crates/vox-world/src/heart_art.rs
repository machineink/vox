//! The health row's hearts as pixel art: an 11 by 10 heart with a black outline, drawn two screen
//! pixels to a texel with no smoothing. A heart holds three thirds of health; as health goes it
//! breaks from the right, a third at a time, with a black crack where the red stops and the lost
//! part dark. Four pictures (0 to 3 thirds) are made once at start; the row swaps between them.
//!
//! The hearts are red: the owner's rule is about the medic's cross (green, since the red cross
//! on white is protected), and a heart is not a cross.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// The heart, row by row: `X` outline, `o` inside, `.` clear.
const SHAPE: [&str; 10] = [
    "..XXX.XXX..",
    ".XoooXoooX.",
    "XoooooooooX",
    "XoooooooooX",
    "XoooooooooX",
    ".XoooooooX.",
    "..XoooooX..",
    "...XoooX...",
    "....XoX....",
    ".....X.....",
];
pub const WIDE: usize = 11;
pub const HIGH: usize = 10;
/// Screen pixels (UI) a texel is drawn at.
pub const SCALE: f32 = 2.0;

/// The thirds, by column: a third is the inside columns from its start up to the next's.
const THIRD_FROM: [usize; 3] = [1, 4, 7];

const OUTLINE: [u8; 4] = [8, 6, 10, 255];
const RED: [u8; 4] = [222, 36, 48, 255];
const RED_LIGHT: [u8; 4] = [255, 160, 160, 255];
const RED_DARK: [u8; 4] = [150, 14, 28, 255];
const LOST: [u8; 4] = [72, 66, 80, 210];

/// Thirds of a heart left in each of the ten hearts for `hp` of `max`: the row always holds 30
/// thirds, so a `max` of 20 is two thirds a point, rounded to the nearest third. Any health above
/// none shows at least a third, and any short of full loses at least one. A `max` of 0 is empty.
pub fn heart_thirds(hp: u8, max: u8) -> [u8; 10] {
    let mut row = [0u8; 10];
    if max == 0 {
        return row;
    }
    let hp = u32::from(hp.min(max));
    let max = u32::from(max);
    let mut units = (hp * 30 + max / 2) / max;
    if hp > 0 {
        units = units.max(1);
    }
    if hp < max {
        units = units.min(29);
    }
    for (i, h) in row.iter_mut().enumerate() {
        *h = units.saturating_sub(3 * i as u32).min(3) as u8;
    }
    row
}

/// The heart with `thirds` (0 to 3) left, as RGBA bytes, row by row.
pub fn heart_pixels(thirds: u8) -> Vec<u8> {
    let thirds = usize::from(thirds.min(3));
    // the first column that is lost, and the crack's column there
    let lost_from = if thirds == 3 { WIDE } else { THIRD_FROM[thirds] };
    let mut out = Vec::with_capacity(WIDE * HIGH * 4);
    for (y, row) in SHAPE.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            let px = match c {
                b'X' => OUTLINE,
                b'o' => {
                    // a zig-zag crack where a partial heart breaks
                    let crack = (1..3).contains(&thirds) && x == lost_from - (y % 2);
                    if crack {
                        OUTLINE
                    } else if x >= lost_from {
                        LOST
                    } else if (x, y) == (2, 2) || (x, y) == (3, 2) || (x, y) == (2, 3) {
                        RED_LIGHT
                    } else if y + 2 >= HIGH - 2 || (x + 1 >= WIDE - 2 && y >= 3) {
                        RED_DARK
                    } else {
                        RED
                    }
                }
                _ => [0, 0, 0, 0],
            };
            out.extend_from_slice(&px);
        }
    }
    out
}

/// The four hearts' pictures, by thirds left.
#[derive(Resource, Default)]
pub struct HeartImages(pub [Handle<Image>; 4]);

fn make(mut images: ResMut<Assets<Image>>, mut hearts: ResMut<HeartImages>) {
    for t in 0..4u8 {
        let mut img = Image::new(
            Extent3d { width: WIDE as u32, height: HIGH as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            heart_pixels(t),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        img.sampler = ImageSampler::nearest();
        hearts.0[usize::from(t)] = images.add(img);
    }
}

/// Makes the hearts' pictures before the HUD spawns its row. Added by [`crate::hud::HudPlugin`].
pub struct HeartArtPlugin;

impl Plugin for HeartArtPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HeartImages>().add_systems(PreStartup, make);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shape_is_eleven_by_ten_and_closed_by_its_outline() {
        assert!(SHAPE.iter().all(|r| r.len() == WIDE));
        assert_eq!(SHAPE.len(), HIGH);
        // every inside texel's four neighbours are inside or outline: the black border is whole
        for (y, row) in SHAPE.iter().enumerate() {
            for (x, c) in row.bytes().enumerate() {
                if c != b'o' {
                    continue;
                }
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let n = SHAPE[(y as i32 + dy) as usize].as_bytes()[(x as i32 + dx) as usize];
                    assert!(n == b'o' || n == b'X', "a gap in the outline by ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn thirds_fill_the_row_in_order() {
        assert_eq!(heart_thirds(20, 20), [3; 10]);
        assert_eq!(heart_thirds(0, 20), [0; 10]);
        assert_eq!(heart_thirds(30, 30), [3; 10]);
        // 14 of 20 is 21 thirds: seven whole hearts
        assert_eq!(heart_thirds(14, 20), [3, 3, 3, 3, 3, 3, 3, 0, 0, 0]);
        // 15 of 20 is 22.5 thirds, rounded to 23: the eighth heart has two thirds
        assert_eq!(heart_thirds(15, 20)[7], 2);
        assert_eq!(heart_thirds(16, 30)[5], 1);
        assert_eq!(heart_thirds(1, 200)[0], 1, "any health shows");
        assert_eq!(heart_thirds(199, 200)[9], 2, "short of full is never full");
        assert_eq!(heart_thirds(5, 0), [0; 10], "a maximum of 0 is empty, not a panic");
    }

    #[test]
    fn a_heart_loses_its_thirds_from_the_right_with_a_crack() {
        let at = |p: &[u8], x: usize, y: usize| -> [u8; 4] { p[(y * WIDE + x) * 4..][..4].try_into().unwrap() };
        let full = heart_pixels(3);
        let two = heart_pixels(2);
        let none = heart_pixels(0);
        assert_eq!(full.len(), WIDE * HIGH * 4);
        assert_eq!(at(&full, 8, 3), RED_DARK);
        assert_eq!(at(&two, 8, 3), LOST, "the right third is gone");
        assert_eq!(at(&two, 4, 3), RED, "the left two stay");
        assert!(at(&two, 7, 2) == OUTLINE || at(&two, 6, 3) == OUTLINE, "a crack where it broke");
        assert_eq!(at(&none, 2, 3), LOST);
        assert_eq!(at(&none, 0, 3), OUTLINE, "the outline stays when the heart is empty");
        assert_eq!(at(&full, 0, 0)[3], 0, "outside is clear");
    }
}
