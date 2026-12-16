# Clouds

Built (first slice, PR 240). The earth sky's clouds: a cumulus deck marched in the sky shader,
cirrus above it, storms with thunderheads and lightning, a quality setting, and optional cloud
shadows on the blocks. Code: `assets/shaders/sky.wesl` (`cloud_deck`, `cloud_density`,
`storm_cells`, `cloud_flat`, `cirrus`, `bolt`), `crates/vox-world/src/outdoors.rs` (the sky
uniform, the drift, `relief_to_blocks`), `crates/vox-world/src/outdoors/storm.rs` (storm level,
lightning), `assets/shaders/block.wesl` (`cloud_shadow`), `crates/vox-world/src/detail.rs`
(`clouds`, `cloud_shadows`).

## The look

The method follows a stylised real-time cloud post (r/Unity3D, "Realtime Volumetric Clouds"):
stylise inside the march, not after it. The density has firm edges; the light at each step is
remapped into a few soft flat tones; thin edges get a rim towards the sun. The physics under it
is the usual (Schneider's Horizon Zero Dawn clouds): a 2D coverage map, a height profile, 3D
billow erosion, a short march towards the sun per step (Beer's law with a multiple-scattering
floor), a powder term, and a two-lobe phase.

- **Deck:** 1.4 to 3.0 km over the eye. Coverage `fbm(q * 0.5)` against a threshold set by the
  cover and rising with height (flat bases, rounded tops).
- **Dusk:** the deck keeps the sun a little after the ground loses it (`sun_up` from -0.12),
  and while the sun is low the bases take a warm under-light, strongest towards the sun, and
  the ambient leans to the sun's colour.
- **Storm** (`sky.clouds.y`, 0-1): the deck gathers into cells about 10 km across (a 3-octave
  field at `q * 0.08`), over more of the sky as the storm grows. In a cell the base drops to
  0.9 km, the deck closes and the cloud is denser and darker.
- **Thunderheads:** where the storm is over 0.3, the cells' hearts grow columns to 9 km, a little
  narrower as they climb, with an anvil sheet from 7.3 km spread wider and carried downwind. The
  march reaches up to 30 km further in a storm, with up to 75% more steps, so far towers show
  over a clear foreground.
- **Lightning** (client-side only): `storm::Lightning` rolls flashes from the storm level (none
  under 0.35; one every 30 s at a storm's edge to one every 3 s at its heart; a planet's
  lightning rate up to twice as often). A flash has three return strokes in 0.55 s, a direction,
  a distance (3-25 km) and, for most near ones, a bolt. The shader lights the cloud near the
  flash from inside, brightens the sky towards it, and draws a jagged bolt with a fork under the
  base. The ambient light jumps with it. The world server's strikes (`sim_tick.rs`,
  `lightning_one`) are separate and are not these flashes. No thunder yet: it needs a real CC0
  recording.

The clouds sit on the world: the sky adds the camera's place (km) and the wind's drift, which
`update` adds up frame by frame (so a change of wind does not jump the deck).

## Quality

`Detail::clouds` (`--far-clouds`, `VOX_FAR_CLOUDS`, the launcher's Graphics page):

| Level | What | Profiles |
| --- | --- | --- |
| 0 flat | one layer read at the base, no march | mobile |
| 1 lite | 12 steps, 2 light taps, one billow octave | browser, Steam Deck |
| 2 full | 22 steps, 3 light taps | desktop |
| 3 high | 32 steps, 4 light taps | high |

Not measured on a real GPU yet. The next step for cost is drawing the deck at half or quarter
resolution with temporal reprojection, as the post does.

## Cloud shadows

`Detail::cloud_shadows` (`--far-cloud_shadows`, on for desktop and high). The block shader reads
the same coverage where the sun's ray through a point crosses the deck (1.7 km over the eye) and
cuts the sun's share of the light by up to 60% on faces turned to the sun. The block material
has no uniform buffer left (WebGPU's 12), so the cover, storm and drift ride in the snow uniform
(binding 107, now a `vec4`; `outdoors::cloud_shadow_word`). Only the blocks get them: characters,
props and the far field are not shadowed. A Bevy light texture (cookie) would cover everything
but needs clustered decals, which the browser and Metal lack.

## Commands

`world:clouds:<0-1>`, `world:storm:<0-1>` or `world:storm:auto`, `world:lightning` (a flash now).
