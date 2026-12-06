# Light, part 0: before and after

Each picture is the same shot twice: **before on the left, after on the right**
(`tools/dev/screenshots.sh`, the same spots the README uses). The change is
[light.md](../../design/light.md) part 0: the dark worlds' ambient fill comes down, earth's fill
follows the sun's altitude, the yard moves to 17.6 with a quarter cloud, the day sky's zenith is
desaturated and its horizon warmed, and a biome's air tint is pushed a quarter further.

- `cmp-islands.png`, `cmp-sea.png`: the fill cut. The lava, the fires and the moons finally key.
- `cmp-yardhour.png`: the yard at 16.5 against 17.6, the same build, so the hour alone is visible.
  The other host shots (`cmp-yard.png`, `cmp-home.png`, `cmp-gate.png`, `cmp-orbit.png`,
  `cmp-fall.png`) are taken at `VOX_TIME` 11, the script's fixed hour, where noon's fill is
  unchanged by design and only the sky's colours move.
- `cmp-limbo.png`: Limbo has its own ambient and is unchanged, as expected.

The owner judges the look; this pass claims only that the numbers and the tests hold.
