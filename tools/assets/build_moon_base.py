#!/usr/bin/env python3
"""The Lander's Base: the first place on the Moon, where the station's lander comes down.

A small outpost on the grey regolith (data/worlds/moon, docs/design/scene-planets.md):

    the Pad        a round landing pad of metal plates ringed with lamps, where you arrive
    the Lander     the station's lander standing on the pad on four legs
    the Gate       a metal frame like the station's gates on the pad's north side, up to orbit
                   (you come out of it in the station's lander, in the Hub's north tunnel)
    the Hut        a low pressurised hut of concrete and glass east of the pad
    the Mast       an antenna mast with a dish, west of the pad

    python3 tools/assets/build_moon_base.py        # writes data/levels/moon_base.json

Coordinates are half-metre units (the file is written at quarter-metre blocks, twice these
numbers, by rescale_level.py); you walk at y = 0, and the regolith's top is y = -1. On the Moon
the place stands on its tile's ground (data/worlds/moon, `floor: -1`).
"""
import json
import math
from pathlib import Path

from rescale_level import rescale

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "data" / "levels" / "moon_base.json"

boxes = []


def box(block, a, b, **kw):
    boxes.append({"block": block, "from": list(a), "to": list(b), **kw})


def disc(block, cx, cz, y, r):
    box(block, (math.floor(cx - r), y, math.floor(cz - r)), (math.ceil(cx + r), y, math.ceil(cz + r)), round=1.0)


def main():
    # ---- the ground under it all: a level apron of gravel, so the pad sits flat
    disc("gravel", 0, 0, -1, 30)
    # ---- the Pad: metal plates, a painted ring, lamps set round its edge
    disc("metal", 0, 0, -1, 14.5)
    disc("concrete", 0, 0, -1, 12.5)
    disc("metal", 0, 0, -1, 3.5)
    for i in range(12):
        a = i / 12 * math.tau
        box("lamp", (round(math.cos(a) * 14), -1, round(math.sin(a) * 14)), (round(math.cos(a) * 14), -1, round(math.sin(a) * 14)))
    # ---- the Lander: a stubby hull on four legs, off to the pad's south side
    lz = 7
    for dx, dz in ((-4, -3), (4, -3), (-4, 3), (4, 3)):
        box("metal", (dx, 0, lz + dz), (dx, 3, lz + dz))
    box("pearl", (-4, 4, lz - 3), (4, 8, lz + 3), hollow=True)
    box("glass", (-2, 6, lz - 3), (2, 7, lz - 3))
    box("metal", (-3, 9, lz - 2), (3, 9, lz + 2))
    for x in (-2, 2):
        box("magma", (x, 3, lz), (x, 3, lz))
    # ---- the Gate, north: a metal frame with lights, as the station's gates are. Its posts stand
    # at x -5 and 4, so the opening (x -4 to 3) is centred on x 0, as the portal is
    gz = -12
    for x in (-5, 4):
        box("metal", (x, 0, gz), (x, 14, gz))
        for y in (0, 5, 10):
            box("lumen", (x, y, gz), (x, y, gz))
    box("metal", (-5, 14, gz), (4, 15, gz))
    # ---- the Hut, east: a low concrete box with a glass band and a door facing the pad
    hx = 22
    box("concrete", (hx - 5, 0, -6), (hx + 5, 5, 6), hollow=True)
    box("glass", (hx - 5, 3, -4), (hx - 5, 3, 4))
    box("glass", (hx + 5, 3, -4), (hx + 5, 3, 4))
    box("air", (hx - 5, 0, -1), (hx - 5, 2, 1))
    box("tile", (hx - 4, -1, -5), (hx + 4, -1, 5))
    box("lamp", (hx, 5, 0), (hx, 5, 0))
    box("planks", (hx + 2, 0, -5), (hx + 4, 0, -3))
    # ---- the Mast, west: a mast and a small dish
    mx = -22
    box("metal", (mx, 0, 0), (mx, 18, 0))
    for y, r in ((18, 1.5), (19, 2.6), (20, 3.4)):
        disc("pearl", mx, 0, y, r)
    box("lumen", (mx, 21, 0), (mx, 21, 0))

    level = {
        "name": "The Lander's Base",
        "about": "The first place on the Moon: a round landing pad ringed with lamps where you arrive, the "
                 "station's lander standing on it, the Gate north of it up to the station in orbit, a hut to "
                 "the east and an antenna mast to the west, on grey regolith under a black sky. "
                 "Made by tools/assets/build_moon_base.py; a place in data/worlds/moon.",
        "world": {
            "biome": "regolith",
            "sky": "moon",
            "time": 10.0,
            "weather": "none",
            # up to the station: you come out in the lander's cabin, facing the tunnel to the Hub
            # (orbit's "moon" portal, tools/assets/build_orbit.py)
            "portals": [
                {"name": "orbit", "at": [0, 0, gz + 0.5], "axis": "z", "size": [8, 14], "level": "orbit",
                 "url": ":7784", "arrive": [0, 0, -50], "yaw": 180},
            ],
            "hotbar": ["metal", "glass", "concrete", "tile", "pearl", "lamp", "lumen", "gravel", "basalt"],
        },
        "boxes": boxes,
    }
    # drawn in half-metre units; written at quarter-metre blocks (docs/design/block-scale.md)
    level = rescale(level, 2)
    # a waypoint in the base, where a trip to the Moon arrives, so a player who arrives finds it at once and can come back by it
    # (docs/design/waypoints.md); in final blocks, after the rescale
    level["world"]["waypoints"] = [{"name": "Moon Base", "at": [0.5, 0, -10.5], "yaw": 0}]
    OUT.write_text(json.dumps(level, indent=1))
    print(f"{OUT}: {len(boxes)} boxes, {OUT.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
