# Scenes as planets: Ember, Lumen and the Moon

Status: **built (first slice)**, 2026-12-13. Owner's request: turn the hand-built scenes into
planets, as Home is. The owner chose the Islands, the Void and Orbit. The Dark Sea is a separate
planet of half-metre blocks ([world-block-size.md](world-block-size.md)).

Related: [planet.md](planet.md) (the generator, places, tiles), [biomes.md](biomes.md),
[waypoints.md](waypoints.md), ADR 0008.

## What a player sees

| Scene | Planet | Size | Look | How you get there |
| --- | --- | --- | --- | --- |
| The Islands | **Ember** (`data/worlds/ember`) | 100 × 100 tiles (25.6 km) | hot: cinder fields, ash wastes, black rock mountains, a dark sea; the islands' dark fog and three moons (`"sky": "islands"`) | Orbit's Ember Gate, the Void's Ember Door (port 7782, as before) |
| The Void | **Lumen** (`data/worlds/lumen`) | 100 × 100 tiles | white salt flats, low and smooth, still lakes and shallow seas in bright fog (`"sky": "void"`) | Orbit's new **Pale Gate** (south side of the Hub), port 7785 |
| Orbit | **The Moon** (`data/worlds/moon`) | 40 × 40 tiles (10 km) | grey regolith, crags and caves, no water or weather, low gravity, a black sky with Home hanging in it (`"sky": "moon"`) | the **Lander**'s cabin, through a doorway under its nose, port 7786 |

Orbit itself stays a station over Home: it is now the hub between the planets.

Each scene is its planet's first place (its landing tile, as the yard is Home's), placed at the
tile's centre:

- **Islands** on Ember tile (51, 25), y 286, `floor: -200`: the ground under the whole footprint is
  flattened 50 m below the plaza, so the islands float over a caldera instead of over endless fog.
- **The Void** on Lumen tile (29, 22), y 60, `floor: -1`: its Circle, doors and monoliths stand on
  the salt flats. Its Stair now ends at a doorway up to Orbit (the Void had no way back).
- **The Lander's Base** (`data/worlds/moon_base`, `tools/assets/build_moon_base.py`, new) on Moon
  tile (0, 19), y 316: a landing pad, the lander on its legs, a Gate up to Orbit, a hut and a mast.

The tiles were picked with `planet_landing` (flattest dry tiles of the right biome; see each
`world.ron`'s comments for the command).

## How it is built

Three knobs, all off for Home, so Home's planet and its goldens are unchanged:

- `Params::temp_offset_dc` (`planet.ron`): added to the whole planet's temperature, in tenths of a
  degree (Ember +22 C, the Moon -30 C). It moves the climate the weather reads and the biomes.
- `Params::biome_swap` (`planet.ron`): pairs that turn the biome Home's rules would choose into
  another one. Ember: meadows, forests and the like to `cinder`, jungles and deserts to
  `ash_wastes`. Lumen: every land biome to `salt_flats`. The Moon: everything to `regolith`.
  Applied in `Planet::biome_at` after `natural_biome`; an unknown name refuses the planet.
- **The planet's look**: a planet folder's own `world.ron` `settings` (sky, time, weather, hotbar)
  go into every tile's settings (`Planet::set_look`, merged in `terrain::Tile::settings`). Home's
  are empty, so its tiles keep the earth sky. The keys a tile decides (`atlas`, `planet`, `relief`,
  `biomes`) are never taken from it.

New biomes, appended to `data/biomes.json` (appending moves no existing id): `cinder`, `salt_flats`,
`regolith` (gravity 0.35, silent). The golden chunk hash folds Home's fifteen biomes' blocks only,
so adding a biome does not move it.

A new sky style, `moon` (`Style::Moon`, shader style 4 in `sky.wesl`): orbit's stars and hard sun
seen from the ground, the regolith's grey below the horizon instead of a planet, and Home drawn as a
large blue moon disc.

Routing: each planet is a `--world <id>@<port>` on the host (`ember@7782`, `lumen@7785`,
`moon@7786`), and the directory lists its landing tile and its atlas
(`atlas-ember-51-25=Ember=/w/7782/ws`, `--atlas ember=100x100`; the same for the others). Ember
keeps the islands' old port, so every doorway that named `:7782` reaches it; arrival points now
carry the place's height in the landing tile's blocks.

## Not done yet

- **Saved edits on the Islands**: production's `islands.db` is not carried onto Ember's landing tile.
  It stays on disk; copying its chunks onto tile (51, 25), moved by the place's y, is a separate step.
- **Waypoints**: the islands' six waypoints reach Ember's tile once places move waypoints (PR 208).
  Lumen and the Moon have none; shrines per biome, as Home's, are a follow-up.
- No magma seas (Ember's seas are water), no per-planet moons in the sky (the moons thread), no
  planet map drawn from orbit for the new planets, and the Void as a standalone world is kept for
  benchmarks only.
