# Natural light without new rendering: an art director's answer

A second opinion, asked for on 2026-12-04 after
[teardown-look-and-light.md](teardown-look-and-light.md) was written. That note is the engineer's
answer: four tiers, three of them renderer work. This one was asked the opposite question — how do
we make the light look natural with the renderer we have, as a choice rather than a feature — and
was told not to propose renderer features. It was written by an opus model reading `outdoors.rs`,
the level files, `data/biomes.json`, `data/materials.json` and the client's camera.

Its claims were spot-checked against the tree before this was committed: the yard's `"time": 16.5`
and `"clouds": 0.45` (`data/levels/yard.json` lines 7 and 11), the ambient values (`outdoors.rs`:
earth `450.0 + 350.0 * day` line 626, sea `900.0` line 931, islands `1600.0` line 962), and the
sky colour constants (lines 597 to 604) are all as it says. The perceptual claims are its opinion,
and worth treating as such.

Its headline, in one line: **the nominally dark worlds have more ambient fill than a sunny
afternoon**, and that single number is why nothing reads as lit.

---

I read the places you pointed me to — `outdoors.rs` (`earth_with_sun` lines 591-633, `islands_at` 940-966, `sea_at` 915-935, `limbo_at` 637-659, `orbit_with_sun` 750-776), the level files (`data/levels/yard.json`, `limbo.json`, `sea.json`, `islands.json`), `data/biomes.json`, the camera setup in `bins/vox-client/src/lib.rs` lines 528-540, and a representative slice of `data/materials.json`. What follows is a cinematographer's opinion about the choices, not a renderer proposal. I say where I think the renderer is the only answer at the end, and briefly.

## Why the picture reads artificial

The yard sits at `"time": 16.5` (yard.json line 7). Working the math in `day_sun` and `earth_with_sun`: at 16.5 hours the sun stands about 18° above the horizon, and the `dusk` weight in line 594 (`smooth(-0.22, 0.02, alt)`) is essentially zero. So you get the **mid-afternoon default**: a pale-blue horizon `[0.6, 0.76, 0.95]` against a vivid cerulean zenith `[0.16, 0.36, 0.88]`, with an almost-white sun `[1.0, 0.95, 0.87]` at nearly full 6,500 lux. That is the single most recognisable "a renderer with no art direction" picture in games: bright, high-key, no colour contrast between sun and sky, no horizon warmth, no long shadows. The cover of every stock Unity screenshot since 2015.

The yard is the game's first real place. It should look like a photograph someone took on purpose, not like a technical demo. **Change `yard.json` line 7 from `16.5` to `17.6`.** At 17.6 hours the sun sits about 5-6° up (`sun.y ≈ 0.09`); the `dusk` mix in `earth_with_sun` lerps the horizon strongly toward `[1.1, 0.48, 0.22]` and the zenith toward `[0.18, 0.22, 0.5]`, and `sun_light` interpolates toward the warm `[1.0, 0.5, 0.26]` while `sun_lux` drops to roughly 1,500. You lose nothing in legibility — the shadows are longer and more present, the brick house warms, the snowy hill picks up blue sky-fill on the shadow side — and you gain the one thing a non-bouncing renderer can trade on: a clean warm/cool split between key and sky. That split is what makes a flat-shaded scene look painted instead of plastic.

Also drop `"clouds": 0.45` to about `0.25`. 0.45 reads as heavy overcast, which fights a low sun for the same sky space; a quarter cover gives the sun something to peek between and casts a visible shape on the ground. If you ever want a "noon work day" look, make it a separate world or time-of-day preset, not the front door.

## The mood pieces are too bright

The real surprise reading `outdoors.rs`:

- `islands_at` line 962: `ambient: 1600.0`.
- `sea_at` line 931: `ambient: 900.0`.
- `earth_at` noon: `ambient: 450.0 + 350.0 ≈ 800.0`.

**The nominally dark, mysterious worlds have more ambient fill than a sunny afternoon.** That is the whole reason they do not read as dark. The description promises "floating islands in dark fog, three moons faint through it"; the numbers deliver a picture lit from everywhere, which is the opposite of mystery. The three coloured moons in `islands_at` cannot do their job as key lights because the fill is drowning them. Drop islands' `ambient` to about `350`, sea's to about `220`. The visibility (95 m islands, 120 m sea) is already right for mood; the ambient is what is wrong. Let the pale moon's `lux: 2200` (line in `islands_at`) do the keying — that is a believable full-moon number, and it only reads as moonlight if the fill does not pretend to be a cloudy afternoon. Expect a real jump: silhouettes against the coloured moons, lamps and fires that finally mean something, long rim-lit edges on bridges.

Earth ambient (450 + 350 × day) is fine in daylight but too high at the magic hour. Consider tapering it with `smooth(-0.1, 0.3, alt)` instead of day-weighted, so the fill fades with the sun and you get real dusk contrast at 17.6. Numerically: at the new yard time, ambient would land near 300 instead of near 500.

## The sky gradient does not match the sun

`earth_with_sun` lerps horizon → dusk horizon by a `dusk` weight, and zenith → dusk zenith by the same. That is right in structure. What is wrong is that at mid-sun angles the zenith stays `[0.16, 0.36, 0.88]` — a photographic blue, saturated like a polariser went on it — while the horizon is a flat pale. Real skies between 20° and 40° sun altitude have a yellow-green band above the horizon and a desaturated zenith. One cheap authored change (no new rendering): make `day_hor` a warmer `[0.72, 0.78, 0.86]` and `day_zen` a less saturated `[0.30, 0.46, 0.78]`. The horizon then carries a touch of the sun's warmth even at noon, which is how our eyes read "air," and the zenith stops competing with cloth and emissives for the viewer's colour attention.

## Fog and aerial perspective

`visibility: 520 - 260 * night` on earth is a reasonable day/night span. But "visibility" as single-distance Henyey-Greenstein fog is always the thing that reads as haze, not as distance. Two authored choices make it read better without a new pass:

1. Tint the fog toward the **horizon** colour at the current hour (I believe this is roughly what `ambient_color` in `outdoors.rs` 1994 and 2061 is doing — good; make sure it is the horizon at the current sun angle, not a world default). At 17.6 hours in the yard, the distance should warm visibly. That reads as *evening light scattering through air*, which is what we are selling.
2. Lean on the biome `fog` tints you already have (`data/biomes.json` lines 11, 20, 30, 40, etc.). `forest` fog `[0.86, 0.95, 0.86]` is a lovely choice; `swamp` `[0.82, 0.90, 0.76]` is right; `ash_wastes` `[0.82, 0.74, 0.70]` is right. Use them harder — multiply the current factor by 0.8 so they colour the air more clearly. The ground tinting the air above it is the single strongest cue of a "real place" that costs nothing.

## The materials: a few real problems

Reading `data/materials.json`:

- **Value range is narrow.** `grass_meadow` sits at luminance ≈ 0.12, `dirt_earth` ≈ 0.15, `gravel_pebbles` ≈ 0.20, `sand_beach` ≈ 0.31, `stone_grey`, `cobblestone_old`, `planks_tan`, `log_bark`, `basalt_banded` all cluster between 0.15 and 0.30. Most natural materials are in a narrow mid-dark band, which is accurate — but there is no **anchor black** (a true near-zero material you can set beside everything to give the eye a bottom) and the cloths are the only anchor **light** values. Add one more black-black (`charcoal` or `pitch`) at around `[0.02, 0.02, 0.03]` and make sure one off-white material (`chalk`, `lime_wash`) sits near `[0.86, 0.86, 0.83]`. The palette then has range, and lit by the warm/cool rig above, everything in the middle has somewhere to sit.

- **The cloths' saturation is the outlier.** `cloth_red`, `cloth_orange`, `cloth_yellow`, `cloth_magenta` (lines 1761-1950) are likely the most saturated surfaces in the game. In a scene with no bounced light, saturated opaque surfaces always look like stickers because nothing around them picks up their hue. Desaturate the brightest cloth swatches by about 15% at authoring — this is painterly common sense, not a loss. The sixteen-colour wool set is a holdover of the block-game grammar; if the brand allows, prune to twelve.

- **Emissives are already few and mean something**, which is correct: `lamp_brass` 6.0, `lumen_plaster` 2.2, `crystal_ice` 3.5, `magma_lava` 7.0, `fire_hearth` 8.0 (grep against materials.json). Hold that line. Any proposal to make more blocks glow should be refused unless the block carries a story reason. Bloom on an emissive is a *reward* for authored intent; bloom on everything bright is noise.

## What to change first, in what order, and what it would look like

1. **The ambient numbers in `outdoors.rs`.** Islands 1600 → 350, sea 900 → 220, earth ambient weighted by sun altitude rather than the `day` mask. One afternoon of work. The islands become a place you walk into with a torch. The sea becomes a storm you can feel. The yard stops looking like a tech demo. This is the single largest return in the plan, and it is one file.

2. **The yard's `time` and `clouds`.** 16.5 → 17.6, 0.45 → 0.25. Picture: long warm-side shadows across the cobbles, the snowy hill cool-blue in shade, the brick house catching gold, the station portal silhouetted against a dusk horizon. A single screenshot you would use on the store page.

3. **Horizon and zenith colours in `earth_with_sun`.** Desaturate the noon zenith; warm the noon horizon. Air that looks like air at every hour. Costs nothing.

4. **Biome fog tints used harder.** Walk from meadow into forest and feel the air turn green. Walk into ash wastes and feel it turn bronze. This sells the planet more than any amount of terrain detail.

5. **Palette anchors: one black, one off-white; cloths desaturated 15%.** A week of asset work with `tools/assets/build_materials.py`. The scene stops feeling like a plastic model kit.

6. **Only then** think about block light and sky light. The teardown doc is right that it is the big unlock, but you will have already picked up most of the perceived naturalness from the five steps above, at a tiny fraction of the cost. Do not confuse those two accounts.

## Where the renderer honestly has to help

Two things I can name quickly, and I will not dwell on either. First: without a propagated light field, interiors of the brick house in the yard will stay too dark to read once you drop ambient — which is correct outdoors and wrong indoors. The authored fix is to keep a little placed fire or lamp inside every interior, so the picture is lit by something *in the shot*. That is painterly discipline and it buys most of the mile. But eventually it bites, and that is Tier 2 in the teardown doc. Second: the cloth-sticker problem goes away for real only when a saturated red actually throws a hint of red onto what sits next to it — which is one bounce. Until then, the discipline is authoring restraint.

Everything else above is a choice, not a limit.