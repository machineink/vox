# Light, part 1: before and after

Each picture is the same shot twice: **part 0 on the left, part 1 on the right**. The change is
[light.md](../../design/light.md) part 1: the camera's exposure follows the sky's fill, a subtle
colour grade per sky style, bloom only above 1.6 (composited additively, so the frame itself is
not dimmed), and a near-plane defocus capped at three pixels that never touches the far field.

- `p1-yard.png`: the lamps glow and the rest of the frame does not. The character softens slightly,
  because the camera sits 3.4 m behind it and the focus is at 12 m.
- `p1-islands.png`, `p1-sea.png`: the grade and the exposure together. The fires and the lava carry
  the picture.
- Bloom, the grade and the defocus are all off at `Level::Low`, so the browser and mobile profiles
  are unchanged.

`palette.png` is the palette change (bead `vox-lo1.5`): each of the 39 changed tints, before above
and after below. It does not show in the world shots, because none of them has a cloth, stucco or
clay block in frame — the honest way to see it is the swatches. Glass and ice are deliberately not
in it: their blocks draw a tile from the atlas, so their manifest tint is never read
([light.md](../../design/light.md) 1.4).

`glass-tiles.png` is the same pull applied to the glass and ice tiles (bead `vox-lo1.23`), before
above and after below. Those faces draw from the atlas rather than from a material, so they needed
the tile regenerating, not a manifest edit.

The owner judges the look; this pass claims only that the numbers and the tests hold.
