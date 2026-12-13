# Moons, phases and tides

Status: built (first slice). Owner's ask (2026-12-13): model the moons of Tempest, the half-metre
sea planet (ex-Dark Sea, `docs/design/world-block-size.md`). Any planet can have moons; Home has
none listed and is unchanged.

## What a planet says

`planet.ron` lists up to three moons and the sun's own tide (`vox_core::planet::Params::moons`,
`sun_tide_cm`; each number whole and clamped by `MoonSpec::sane`):

```ron
moons: [
    (name: "Lantern", period_mday: 8000, incl_deg: 6, start_permille: 120,
     radius_mdeg: 900, colour: (226, 232, 244), tide_cm: 80),
    (name: "Ember", period_mday: 1700, incl_deg: 14, start_permille: 610,
     radius_mdeg: 260, colour: (255, 150, 110), tide_cm: 30),
],
sun_tide_cm: 20,
```

That is Tempest's proposal: a big pale moon, **Lantern** (3.5 times Earth's moon's size in the
sky, a month of 10.9 planet days, so full about every 4.4 real hours with the 24-minute day), and
a small red-orange one, **Ember**, fast (a month of 1.8 days, full about every 43 minutes).
`retrograde: true` sends a moon round westwards.

## The model (`vox_core::planet::moons`)

Pure functions of planet time, like `planet::sky`: nothing stored, stepped or sent, the same bits
on every machine and in wasm (no `sin`; the rational `wave`).

- **Orbit:** a circle at a steady rate, `period_mday` thousandths of a planet day per turn against
  the stars; its longitude counts from the spring equinox, as the sun's does.
- **Phase:** the elongation (moon's longitude less the sun's) gives the lit share,
  `(1 − cos e) / 2`: new beside the sun, full opposite it.
- **Place in the sky:** it crosses the sky later than the sun by its elongation (a full moon is
  highest at midnight); its declination follows its longitude as the sun's follows the year, plus
  the orbit's inclination. Rise and set times, and moons up by day, follow.
- **Tide:** the equilibrium tide. Each moon, and the sun, lifts the sea by
  `tide_cm × (3 s² − 1) / 2` (`s`: the sine of its elevation): two highs a lunar day, springs at
  full and new moon, neaps at the quarters, a daily inequality from the declination. `tide_m` is
  the level against the highest possible, so it is 0 or below: Tempest's range is 1.95 m. The
  tests measure springs at 1.33 m and neaps at 0.86 m for Lantern alone.

## Drawn (`vox-world::outdoors`, `sky.wesl`, `water.wesl`)

- On a planet tile whose planet lists moons, `planet_moons` puts them in the sky in place of the
  style's own (earth and sea styles; Islands, Limbo, Orbit keep theirs). The sky shader lights a
  modelled moon from the real sun (`SkyUniform::moon_lit`), so its phase is true; by day its dark
  side lets the sky through.
- At night the brightest moon that is up keys the light, scaled by its phase, size and height.
  With no moon up the night is darker than the old stand-in moon made it.
- **The tide:** the generated sea is high water. As the tide ebbs, the water shader lowers the open
  tops that sit at the sea's own height (the swell uniform's z, against the shader's `SEA_SURFACE`), so the shallows' sand shows where the
  surface falls below it. Lakes, rivers above the sea and players' pools are left alone.

## Sync and cost

- **No message.** The tide and the moons are functions of planet time, which server and client
  both read from the wall clock (as the sun already is). When the server needs the tide (below),
  it calls the same `tide_m`.
- **Cost:** a few dozen float operations a frame on the CPU; one branch in the water vertex
  shader and one dot product in the moon's pixels. Nothing a Steam Deck will notice; no new
  geometry, textures or passes.

## Known limits, next steps

1. **The tide is drawn, not simulated.** The server's water blocks do not change: at low tide the
   uncovered flats are still water cells, so you swim there. Next: the body and the server's
   drowning check read `tide_m` and treat sea cells above the tide line as air (no edit, no
   message).
2. **High water only floods what the generator filled.** The tide never rises above the generated
   sea, so beaches are never covered. A flood tide over land needs a masked tide plane or real
   water edits; left until the tide is simulated.
3. **A sea wall does not hold back the tide** a player builds (the shader knows heights, not
   connectivity). Rare, and harmless while the tide only ebbs.
4. Not modelled: eclipses, moons' own orbits' precession, tides' lag and coastal amplification.
5. The half-metre planet: the water shader takes the sea's top in blocks times the block size, so
   it follows `Scale`. Its planet folder (owned by the block-size thread) adds the `moons` block
   above.
