---
type: Architecture
title: Weather Simulation
description: "A small server-side atmosphere model, with convection worked out above its 50 m of air, whose keyframes drive haze, fog, clouds, cumulus, showers, wind and the water standing on the ground in every client."
tags: [architecture, weather, simulation, vox-core]
generated: { by: agent/mcp, at: "2026-12-09T21:21:33Z" }
status: stable
code_refs: [crates/vox-core/src/weather.rs, crates/vox-world/src/outdoors.rs]
---

# Weather Simulation

Code: `crates/vox-core/src/weather.rs` (engine-free), with the visible half in `crates/vox-world/src/outdoors.rs` and `assets/shaders/block.wesl`.

## Model
- A grid of air cells, each 8 m across and 5 m tall (default 32 x 10 x 32), holding temperature, water vapour, cloud and fog water, rain, and wind in three directions. Weather works in metres, so the change to 0.25 m blocks didn't touch it.
- Each step:
  0. **Convection** (since 2026-12-09): the grid is only 50 m of air, while thermals climb hundreds of metres and cumulus start about a kilometre up, so convection is worked out above the grid. The warmest quarter of the air next to the ground is lifted (`weather::sounding`) through still air that is mixed (dry-adiabatic) up to 1.5 km by day (`mixed_depth`: 100 m at night), then cools at 6.5 K/km to the tropopause and is drier (0.6 of the climate's humidity, 0.9 in climates over saturation). The parcel rises dry until it saturates (the cloud base), then moist while it entrains the air round it (0.6 per km), until it is no lighter. Air less than 0.5 K warmer than its surroundings does not rise, so mist, fog, the luminous haze and snow stay lying. The result (`Convection`: thermal height, base, top, cover, shower, updraft) is not stored in keyframes; it is worked out again each step and on decoding a keyframe.
     - The cumulus's **shade** is cut from smooth noise about 500 m across that drifts on the wind, `cover` of the time over any column; it takes 75% of the sun's warmth off the ground there.
     - Deep cumulus (over 2.5 km, full at 8 km) **shower** up to 30 mm/h; the rain comes in at the top of the grid under the shade and falls through the air.
     - **Thermals** lift the air over sunlit ground warmer than its layer towards the updraft speed (the projection brings it down elsewhere).
  1. Forcing: wind is pulled towards the world's prevailing wind, slower near the ground on a log profile, with gusts from moving noise, and the ground warms or cools the air.
  2. Transport, buoyancy (rising air cools at the dry lapse rate, since 2026-12-09), condensation and precipitation.
  3. **Ground water**: per column, how full the ground's dips are (0-1). Rain fills them at a game's pace (2 mm/h fills them in about four minutes). Warm, dry, windy air dries them: about fifteen minutes on a mild day, and barely at all below 0 °C.
- A world starts with water in its dips from its climate's `wetness`.
- A level picks a climate preset: clear, haze, mist, fog, luminous, rain, storm, windy or snow.
- **Luminous**, the Void's preset, is a bright haze just short of saturation (humidity 0.98, since 2026-11-27). It was a saturated fog bank before, at 1.03. Combined with the sky's 450 m visibility and a thinner fog volume in `outdoors.rs`, you can see across the Void's builds (`architecture/quarter-metre-blocks-decision`).

What convection gives under a high sun (ten minutes in, 16 x 8 x 16 grid): the default climate (15 °C, 0.6) fair-weather cumulus based about 1.2 km, cover about 0.3; clear, thin cumulus at 1.8 km; 25 °C at 0.8 towers to 3.6 km and showers lightly; 30 °C at 0.85 to 4.2 km, about 5 mm/h; storm about 15 mm/h on top of its own rain. Measured with a throwaway probe, not a test.

## Network
- The **server** runs the simulation and sends keyframes (`ToClient::Weather`, droppable). From protocol 8 they carry the ground water (`Keyframe::ground`). Convection added no keyframe fields and no protocol change.
- Clients simulate locally between keyframes. On the desktop, the client steps a copy on a worker thread and swaps it in, so a step (about 2 ms) never holds up a frame.
- Clients may ask to change the weather: `world:weather:storm`, `world:wind:8:270`, `world:humidity:0.9`, `world:temperature:-3`.

## What it drives
- Visibility and distance haze.
- A volume of fog round the camera, at High quality. It is baked four rows a frame, about 0.6 ms a frame instead of 9 ms twice a second.
- Cloud cover (humidity's cover with the cumulus filling the clear part, `outdoors::with_cumulus`; greyer under showers), rain or snow, and the direction flames and water move.
- Wet ground and puddles in the ground's relief (`architecture/ground-relief-design`).
- A HUD line showing the air where you stand (`Air` also has `cumulus` and `shade`).

## Tests
In `vox-core`:
- It settles to its climate.
- Rain falls from storms, not from clear air, and the luminous haze has no fog bank and no rain.
- Fog lowers visibility, and wind follows the preset.
- Keyframes round-trip, ground water included, and wrong lengths are refused.
- Bad climates are made sane.
- Rain fills puddles and dry air empties them; soaked climates start wet; frozen puddles barely dry.
- Convection (`convection_tests`): the sounding (no rise without excess, dry thermals, cloud base near the lifting level, towers and showers in hot humid air), cumulus and its drifting shade cooling the ground over an hour, showers only under the shade, no cumulus at night or in mist and fog, thermals, convection rebuilt from a keyframe.

# Related Concepts
- [Design (proposed): Ground Relief and Puddles](ground-relief-design.md): Ground water per column fills the puddles drawn in the generated relief.
- [Quarter-metre blocks](quarter-metre-blocks-decision.md): the Void's thinner fog
