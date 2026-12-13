# The station in the sky

Status: built (first slice). Owner's ask (2026-12-13): "make Orbit a station in the sky and build
it out more". The Orbit world (`data/worlds/orbit`, built by `tools/assets/build_orbit.py`) is now
a body in Home's sky, and the station itself is bigger.

## What a planet says

`planet.ron` may name one station (`vox_core::planet::Params::station`, `StationSpec`; every number
whole and clamped by `StationSpec::sane`). Home's:

```ron
station: Some((
    name: "Orbit",
    over: (39, 154),   // the yard's tile: where it hangs and the fall from it lands
    alt_km: 250,
    period_s: 720,     // once round every 12 real minutes: two passes a 24-minute planet day
    heading_deg: 60,   // its ground track, clockwise from north
    start_permille: 0,
    span_m: 20000,     // drawn this wide (4.6 degrees overhead), so it reads from the ground
)),
```

It is the sky's, not the ground's: settlements' identity leaves it out, and nothing the generator
makes changes with it. Orbit's own `planet_below` carries the same block, so the vox-format test
that keeps Orbit's numbers equal to Home's still holds.

## The model (`vox_core::planet::station`, `vox-world::outdoors::station`)

- A circle `alt_km` over a sphere of 6371 km (the radius the sky's planet is drawn at), one turn
  every `period_s`. `turn(spec, t)` is the share of a turn past the tile it hangs over, a pure
  function of planet time like the moons', so everyone sees the same pass without a message.
- The map (200 tiles, 51 km) is far smaller than that sphere, so the ground track is held over the
  `over` tile on every turn; the eye's offset from that tile is in true kilometres. Everyone on
  Home sees much the same pass: it rises in the west-south-west, crosses near the zenith and sets
  in the east-north-east, up for about 9% of each turn (`visible_share`: about a minute in twelve).
- **Light:** the planet's shadow is a cylinder behind it; `sunlit` softens its edge over 60 km of
  air. So the station shines after sunset and before sunrise, and goes dark in the night's middle.
- **Falling from Orbit** (a world with `planet_below`): the station hangs straight overhead,
  shrinking at its real size (171 m) as you fall away from it (`descent_station`).

## Drawn (`sky.wesl`, `station`)

The station's plan as a flat shape on its deck's plane, seen from below with true foreshortening,
in units of its half-span: the Hub's dome, the truss and habitats, the Wheel and its girders, the
South Spoke, the solar wings, the lander north and the freighter south. Parts thinner than a pixel
are widened and dimmed, so from far below the ring, the wings and the dome still read. White hull,
grey metal and blue wings lit by the sun; warm windows, which show most in the planet's shadow;
beacons a few pixels across whatever its size (red west, green east, a white strobe on the Hub).
It sits behind the clouds and in front of the stars, and fades into the haze near the horizon.

Cost: three uniforms, an early-out by angle for every pixel not near it, and a dozen box distances
for the few that are. No geometry, textures or passes. The environment map leaves it out (too small
to light anything).

## The build (`tools/assets/build_orbit.py`)

Added to the Hub, truss, wings, radiators, habitats, mast and lander:

- **The Wheel**, a ring corridor round the Hub (walls at 93 and 99 half-metres, roof at 6), crossed
  by the truss's walkway east and west, in four quarters: the **Greenhouse** (north-east, earth
  floor, beds and cherry trees under a glass roof), the **Commons** (south-east, tables, benches,
  lamp posts), the **Observatory** (south-west, a glass floor over the planet, telescopes) and the
  **Quarters** (north-west, bunks and lockers). Four girders reach out to it from the dome.
- **The South Spoke**, a corridor from a new door on the dome's south side out to the Wheel and
  on to the **Freighter**, a cargo ship docked nose-in with crates in its hold, containers on its
  back and engine pods glowing.
- Beacon posts on the truss's ends. The inner solar wings are shortened to clear the Wheel.

The gates, the portals and the spawn are where they were.

## Known limits, next steps

1. The ground track is pinned over the yard; a real orbit would drift west with the planet's
   turn. Pinned, everyone gets regular passes.
2. Only Home names a station. Ember, Lumen and the Moon (which Orbit also links) could name their
   own, or Orbit's, from their `planet.ron`.
3. The plan is drawn flat: the dome, the radiators and the mast have no height in the sky.
4. A saved `orbit.db` keeps its blocks: the new parts appear where a server seeds the world fresh.

## Pictures

Drawn by the real client under software Vulkan (`tools/dev/screenshots.sh` views, `world:station:<turn>`
to pin the pass):

- From the yard at 11:00, the station overhead: [day.png](sky-station/day.png)
- At dusk, low in the east-north-east, nearly edge on, its beacons: [dusk.png](sky-station/dusk.png)
- At night, in the planet's shadow: a dark shape against the stars and a red beacon: [night.png](sky-station/night.png)
- The station from above, the Wheel round it: [outside.png](sky-station/outside.png)
- In the Wheel: the Greenhouse [greenhouse.png](sky-station/greenhouse.png) and the Commons [commons.png](sky-station/commons.png)
