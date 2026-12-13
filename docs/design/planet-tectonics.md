# Planet generator 4: tectonics and wind-driven climate

Status: built (generator 4, step 1 of the Tempest generator sequence). Off by default: a planet
uses it only when its `planet.ron` says `generator: 4`. Home and every planet without that line
stay on generator 3, and generator 3's goldens are unchanged.

Code: `crates/vox-core/src/planet/tectonics.rs`, `crates/vox-core/src/planet/winds.rs`, with the
switch in `Params::generator` (`planet/mod.rs`) and the call sites in `map.rs`, `ground.rs` and
`Planet::new`.

![Tempest, generator 3 and generator 4](planet-tectonics/tempest-before-after.png)

![Tempest's plates and borders](planet-tectonics/tempest-tectonics.png)

Both pictures: seed 2118999712, 256 × 128 tiles, `land_permille` 200, heights halved (Tempest's
half-metre numbers). Make them with
`cargo run --release -p vox-core --example planet_map -- --seed 2118999712 --size 256x128 --land 200 --mountain 225 --continent 30 --ocean 50 --generator 4 --out /tmp/tempest`.

## Plates

Generator 3 had plates only as a ridge rule: two plates closing on each other raised a range at
their border. Generator 4 keeps the same plate centres and motions and adds:

- **Crust.** Each plate is continental or oceanic. Plates are taken in an order from the seed and
  made continental until they cover the land share and a fifth more.
- **Continents on continental plates.** The continents' noise is lifted on continental plates and
  sunk on oceanic ones (`CRUST_LEAN`), eased to nothing at a border between the two kinds so a
  coast is not cut along the border. The sea line still keeps `land_permille`.
- **Borders that bend.** The point a cell is measured from is pushed about by two octaves of noise
  (up to a tenth of the grid), so plates are not polygons.

## Borders

At each cell near a border, the two plates' relative motion is split into closing or opening
(along the line between their centres) and sliding (across it). The larger names the border:

| Border | Where | Landform |
| --- | --- | --- |
| Collision | continent meets continent | wide, high range |
| Trench | the oceanic (sinking) side of a convergent border | a deep cut a cell or two from the border |
| Coastal range | the continental side above a sinking ocean plate | a range a third of the reach inland |
| Island arc | the upper side where ocean sinks under ocean | volcanic islands, broken by noise |
| Mid-ocean ridge | plates parting under the sea | a broad rise, kept 8 blocks under the sea |
| Rift | plates parting under land | a valley between raised shoulders |
| Transform | plates sliding past | a scarp: one side up, one side down |

The ranges and arcs feed `ridge`, so `landform` puts crests on them as before.

## Hotspots

`2 + plates / 3` hotspots, fixed under the moving plates. Each makes a chain of seven cones along
its plate's motion: the newest stands well clear of the sea, each older one is lower, and the last
are drowned seamounts. On a continental plate the cones are half as high (a caldera or a volcanic
plateau). These are Tempest's basalt stacks.

## Winds and moisture

Generator 3 swept each row east or west and recorded rain along it, which made streaks. Generator 4
carries a moisture field on a two-dimensional wind:

- **Winds by latitude**, three cells a hemisphere: trade winds (from the east, towards the
  equator) below 30°, westerlies (from the west, towards the pole) to 60°, polar easterlies beyond.
  The bands blend over 5°; at the polar front the wind keeps moving so its storms still carry water.
- **Uptake over the sea**, more over a warm sea, up to what air that warm can hold.
- **Rain over land**: a base rate by latitude (wet near the equator, dry near 30° where the deserts
  are, wetter in the westerlies, dry at the poles), plus much more where the land rises into the
  wind. Land gives back a third. Air carried onto colder land drops what it can no longer hold.
- **Rain shadow** follows: the windward side of a range is wet, the lee is dry. The trades shadow
  the west side of a range, the westerlies the east side.
- Moisture is the average rain over the last 48 of 160 passes, 0 to 1000; the sea is 1000.

## Temperature and biomes

The latitude and height rule stays. Generator 4 adds `temp_adj`: land interiors poleward of 40°
lose up to 4 C with distance from the sea, and coasts the westerlies blow onto gain up to 2 C.
`biome_at` adds it to its temperature and reads the new moisture, so the biomes follow the winds:
deserts at 20° to 35° and behind ranges, jungle near the equator, forest on wet windward slopes.
The sky (`planet::sky`) reads the same temperature and moisture, so the weather follows too.

## Cost

Tempest's 256 × 128 grid builds in about 0.12 s (generator 3: 0.05 s). The wind passes are
`160 × cells`, so a 2,048-cell-square grid would take a few seconds; no such planet uses
generator 4 yet.

## Next

Step 2 (erosion and coasts) builds on the borders here: trenches and ridges give the coasts
their shape, and the rain field is what erosion should spend. Steps 3 (the map in levels) and 4
(cube-sphere) follow; moons run in parallel and do not touch these files.
