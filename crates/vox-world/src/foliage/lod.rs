//! The foliage LOD ladder: how far each size of a plant is drawn, per `Detail::foliage` level.
//!
//! A plant is drawn at up to three sizes, each a mesh shared by every plant of its species,
//! variant and look (so the engine batches them into one instanced draw):
//!
//! - **Near**: the voxels as grown (6.25 cm), out to `near_m`.
//! - **Mid**: the same plant at block size (25 cm, a tenth of the quads), out to `mid_m`.
//! - **Card**: the trunk at block size and the crown as alpha-cutout leaf cards
//!   (`foliage::cards`), out to `far_m`. A card plant is under a hundredth of a Near one.
//!
//! A plant with no crown to make cards of (a cactus, a snag, kelp, a crystal) has no Card size;
//! its Mid size reaches to `far_m` instead.
//!
//! Which size is drawn where is Bevy's own: each size's entity carries a [`VisibilityRange`], and
//! the engine's GPU mesh preprocessing (`bevy_pbr`'s `mesh_preprocess.wesl`) frustum-culls and
//! range-culls every instance on the GPU and writes the indirect draw arguments, with the
//! crossfade dithered in the fragment shader. This module is the table those ranges come from,
//! and the pure rules the plant systems use to decide which sizes a cell needs held.

use std::ops::Range;

/// One size of a plant.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lod {
    Near,
    Mid,
    Card,
}

/// Every distance the foliage systems use, metres. Built by [`Lods::for_level`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lods {
    /// Near plants are drawn out to this far, then fade into Mid over `near_fade_m` either side
    pub near_m: f32,
    pub near_fade_m: f32,
    /// Mid plants are drawn out to this far, then fade into Card
    pub mid_m: f32,
    pub mid_fade_m: f32,
    /// no plants beyond this; they fade out over the `far_fade_m` before it
    pub far_m: f32,
    pub far_fade_m: f32,
    /// ground cover (grass, ferns, flowers) is drawn this near, and at most `cover_max` at a time
    pub cover_m: f32,
    pub cover_max: usize,
    /// a leaf card stands for a cube of this many voxels on a side (12: three-quarters of a metre; 16 on the Deck)
    pub card_cell_vox: i32,
    /// the vertex shader sways what it draws (`Detail::foliage` 1 and up)
    pub sway: bool,
}

impl Lods {
    /// The table row for a foliage level (`Detail::foliage`, 0 to `detail::FOLIAGE_MAX`; a bigger
    /// level takes the last row).
    ///
    /// Level 2 is what the desktop drew before the cards, shortened where the Mid size now hands
    /// over: Near 18 m, far 96 m. The Deck's level 1 trades trees in full detail past 10 m (an
    /// oak is some 120,000 quads at 6 cm) for fill: its GPU is a quarter the desktop's.
    pub fn for_level(level: u8) -> Lods {
        let l = match level {
            0 => Lods { near_m: 6.0, near_fade_m: 1.0, mid_m: 16.0, mid_fade_m: 2.0, far_m: 40.0, far_fade_m: 6.0, cover_m: 14.0, cover_max: 200, card_cell_vox: 16, sway: false },
            1 => Lods { near_m: 10.0, near_fade_m: 1.5, mid_m: 26.0, mid_fade_m: 3.0, far_m: 72.0, far_fade_m: 8.0, cover_m: 18.0, cover_max: 400, card_cell_vox: 16, sway: true },
            2 => Lods { near_m: 18.0, near_fade_m: 2.0, mid_m: 44.0, mid_fade_m: 4.0, far_m: 96.0, far_fade_m: 8.0, cover_m: 24.0, cover_max: 800, card_cell_vox: 12, sway: true },
            _ => Lods { near_m: 24.0, near_fade_m: 2.0, mid_m: 56.0, mid_fade_m: 5.0, far_m: 128.0, far_fade_m: 10.0, cover_m: 32.0, cover_max: 1400, card_cell_vox: 12, sway: true },
        };
        l.for_platform()
    }

    /// A browser has less to spare than a desktop: `plants.rs` held its trees to 40 m before the
    /// cards, and the rows are cut back to that there.
    #[cfg(target_arch = "wasm32")]
    fn for_platform(mut self) -> Lods {
        self.far_m = self.far_m.min(40.0);
        self.mid_m = self.mid_m.min(self.far_m - self.far_fade_m - self.mid_fade_m);
        self.near_m = self.near_m.min(self.mid_m - self.mid_fade_m - self.near_fade_m);
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn for_platform(self) -> Lods {
        self
    }

    /// The distance, metres, the size `lod` of a plant ends at (the middle of its fade out).
    /// `cards` says whether the plant has a Card size: without one, Mid reaches `far_m`.
    pub fn end_m(&self, lod: Lod, cards: bool) -> f32 {
        match lod {
            Lod::Near => self.near_m,
            Lod::Mid if cards => self.mid_m,
            Lod::Mid | Lod::Card => self.far_m,
        }
    }

    /// The margins of `lod`'s visibility range as (start, end) pairs of distances: the size fades
    /// in over the first and out over the second (Bevy's `VisibilityRange`). Each size's end is the
    /// next size's start, so the two dither into each other and neither pops.
    pub fn range(&self, lod: Lod, cards: bool) -> (Range<f32>, Range<f32>) {
        let near_end = (self.near_m - self.near_fade_m)..(self.near_m + self.near_fade_m);
        let mid_end = (self.mid_m - self.mid_fade_m)..(self.mid_m + self.mid_fade_m);
        let far_end = (self.far_m - self.far_fade_m)..self.far_m;
        match lod {
            Lod::Near => (0.0..0.0, near_end),
            Lod::Mid if cards => (near_end, mid_end),
            Lod::Mid => (near_end, far_end),
            Lod::Card => (mid_end, far_end),
        }
    }

    /// Whether a plant whose cell can be as near as `d_min` metres (`plants::cell_band`) needs
    /// the size `lod` held. Near is held inside its fade out, Mid inside its own (or inside the
    /// far reach, with no cards). Card is always held for a plant that has one: the cells are
    /// counted across the ground but the range is the 3D distance, so a plant seen from well
    /// above is far even when its cell is near, and a Card is cheap.
    pub fn wanted(&self, lod: Lod, d_min: f32, cards: bool) -> bool {
        match lod {
            Lod::Near => d_min < self.near_m + self.near_fade_m,
            Lod::Mid => d_min < if cards { self.mid_m + self.mid_fade_m } else { self.far_m },
            Lod::Card => cards,
        }
    }

    /// The size an eye `d` metres off (3D) sees most of: the one with the biggest weight, the
    /// nearer size on a tie; none past the far reach. For the plant counts and the tests; the GPU
    /// does the real choice.
    pub fn lod_at(&self, d: f32, cards: bool) -> Option<Lod> {
        let w = self.weights_at(d, cards);
        if w.iter().sum::<f32>() <= 0.0 {
            return None;
        }
        let mut best = 0;
        for i in 1..3 {
            if w[i] > w[best] {
                best = i;
            }
        }
        Some([Lod::Near, Lod::Mid, Lod::Card][best])
    }

    /// How much of the sizes an eye `d` metres off sees: (Near, Mid, Card), each 0 to 1, the
    /// crossfade the visibility ranges dither. They sum to 1 inside the far reach and are all 0
    /// beyond it; where a size fades out the next fades in by the same amount, so the plant never
    /// thins out, and a plant fades to nothing only over the `far_fade_m` before `far_m`.
    pub fn weights_at(&self, d: f32, cards: bool) -> [f32; 3] {
        let up = |r: &Range<f32>| -> f32 {
            // 0 below the margin's start, 1 above its end (a margin of no width is a step)
            if r.end <= r.start { f32::from(d >= r.start) } else { ((d - r.start) / (r.end - r.start)).clamp(0.0, 1.0) }
        };
        let mut w = [0.0f32; 3];
        let mut shown = 1.0;
        for (i, lod) in [Lod::Near, Lod::Mid, Lod::Card].into_iter().enumerate() {
            if lod == Lod::Card && !cards {
                continue;
            }
            let (_, end) = self.range(lod, cards);
            // a size's own end margin takes that much of what is left
            let gone = if lod == Lod::Card || (lod == Lod::Mid && !cards) { 0.0 } else { up(&end) };
            w[i] = shown * (1.0 - gone);
            shown *= gone;
        }
        // the last size fades out over the far margin
        let last = if cards { 2 } else { 1 };
        let far = (self.far_m - self.far_fade_m)..self.far_m;
        w[last] *= 1.0 - up(&far);
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVELS: [u8; 4] = [0, 1, 2, 3];

    #[test]
    fn every_level_is_ordered_and_a_bigger_level_reaches_further() {
        let mut prev: Option<Lods> = None;
        for level in LEVELS {
            let l = Lods::for_level(level);
            // Near ends before Mid starts to end, Mid before the far margin begins
            assert!(l.near_m + l.near_fade_m <= l.mid_m - l.mid_fade_m, "level {level}");
            assert!(l.mid_m + l.mid_fade_m <= l.far_m - l.far_fade_m, "level {level}");
            assert!(l.near_fade_m > 0.0 && l.mid_fade_m > 0.0 && l.far_fade_m > 0.0);
            assert!(l.card_cell_vox >= 4 && l.cover_max > 0 && l.cover_m > 0.0);
            if let Some(p) = prev {
                assert!(l.near_m > p.near_m && l.mid_m > p.mid_m && l.far_m > p.far_m, "level {level} reaches no further");
                assert!(l.cover_m > p.cover_m && l.cover_max > p.cover_max, "level {level}");
            }
            prev = Some(l);
        }
        // a level past the table takes the last row
        assert_eq!(Lods::for_level(200), Lods::for_level(3));
    }

    /// The Deck's row (level 1) is the cheap one: shorter full-detail and block-size reaches
    /// than the desktop, bigger cards, less cover.
    #[test]
    fn the_deck_row_is_cheaper_than_the_desktop_row() {
        let deck = Lods::for_level(crate::detail::Profile::Deck.detail().foliage);
        let desk = Lods::for_level(crate::detail::Profile::Desktop.detail().foliage);
        assert!(deck.near_m < desk.near_m && deck.mid_m < desk.mid_m && deck.far_m < desk.far_m);
        assert!(deck.cover_max < desk.cover_max && deck.cover_m < desk.cover_m);
        assert!(deck.card_cell_vox > desk.card_cell_vox, "fewer, bigger cards");
        assert!(!Lods::for_level(0).sway && deck.sway && desk.sway);
    }

    /// Each size's end margin is the next size's start margin, so the two crossfade; the margins
    /// are in order (`VisibilityRange`'s rule), and the last size is gone by `far_m`.
    #[test]
    fn the_ranges_crossfade_and_are_in_order() {
        for level in LEVELS {
            let l = Lods::for_level(level);
            for cards in [true, false] {
                let sizes: &[Lod] = if cards { &[Lod::Near, Lod::Mid, Lod::Card] } else { &[Lod::Near, Lod::Mid] };
                for lod in sizes {
                    let (s, e) = l.range(*lod, cards);
                    assert!(s.start <= s.end && s.end <= e.start && e.start <= e.end, "level {level} {lod:?} {s:?} {e:?}");
                }
                for pair in sizes.windows(2) {
                    assert_eq!(l.range(pair[0], cards).1, l.range(pair[1], cards).0, "level {level} {pair:?}");
                }
                let last = *sizes.last().unwrap();
                assert!(l.range(last, cards).1.end <= l.far_m);
                assert_eq!(l.end_m(last, cards), l.far_m);
            }
        }
    }

    #[test]
    fn a_distance_wants_the_sizes_its_margin_shows() {
        let l = Lods::for_level(2);
        // inside the near size's fade out, Near, Mid and Card are all held; Card always
        assert!(l.wanted(Lod::Near, 5.0, true) && l.wanted(Lod::Mid, 5.0, true) && l.wanted(Lod::Card, 5.0, true));
        assert!(l.wanted(Lod::Near, l.near_m + l.near_fade_m - 0.1, true));
        assert!(!l.wanted(Lod::Near, l.near_m + l.near_fade_m, true));
        // past the mid reach only the card is held
        assert!(!l.wanted(Lod::Mid, l.mid_m + l.mid_fade_m, true) && l.wanted(Lod::Card, l.far_m, true));
        // with no cards: no Card, and Mid takes the whole reach
        assert!(!l.wanted(Lod::Card, 5.0, false));
        assert!(l.wanted(Lod::Mid, l.far_m - 1.0, false) && !l.wanted(Lod::Mid, l.far_m, false));
    }

    /// The weights are the crossfade: they sum to 1 until the far margin, never go negative, and
    /// the plant's weight moves from Near to Mid to Card as the eye backs away.
    #[test]
    fn the_weights_hand_over_one_size_to_the_next() {
        for level in LEVELS {
            let l = Lods::for_level(level);
            for cards in [true, false] {
                let mut prev_near = 1.0f32;
                let mut d = 0.0;
                while d < l.far_m + 5.0 {
                    let w = l.weights_at(d, cards);
                    assert!(w.iter().all(|x| (0.0..=1.0).contains(x)), "level {level} d {d}: {w:?}");
                    let sum: f32 = w.iter().sum();
                    if d <= l.far_m - l.far_fade_m {
                        assert!((sum - 1.0).abs() < 1e-4, "level {level} d {d}: {w:?} sum {sum}");
                    } else if d >= l.far_m {
                        assert!(sum.abs() < 1e-4, "level {level} d {d}: {w:?}");
                    }
                    assert!(w[0] <= prev_near + 1e-6, "Near only fades out as the eye backs away");
                    prev_near = w[0];
                    if !cards {
                        assert_eq!(w[2], 0.0);
                    }
                    d += 0.25;
                }
                // up close it is all Near; well out it is all Card (or Mid with no cards)
                assert_eq!(l.weights_at(0.0, cards)[0], 1.0);
                let out = l.weights_at(l.mid_m + l.mid_fade_m + 1.0, cards);
                assert_eq!(out[0], 0.0);
                assert_eq!(out[if cards { 2 } else { 1 }], 1.0);
            }
        }
    }

    #[test]
    fn the_size_an_eye_sees_follows_distance() {
        let l = Lods::for_level(2);
        assert_eq!(l.lod_at(1.0, true), Some(Lod::Near));
        assert_eq!(l.lod_at(l.near_m + 10.0, true), Some(Lod::Mid));
        assert_eq!(l.lod_at(l.mid_m + 10.0, true), Some(Lod::Card));
        // no cards: Mid all the way
        assert_eq!(l.lod_at(l.mid_m + 10.0, false), Some(Lod::Mid));
        assert_eq!(l.lod_at(l.far_m, true), None);
        assert_eq!(l.lod_at(l.far_m + 50.0, false), None);
    }
}
