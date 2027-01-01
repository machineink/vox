#!/usr/bin/env python3
"""Limbo: the white place where you wait before you spawn.

An endless, flat, white space: the same pale floor as the Void (drawn by the floor shader;
everything below it is solid) under a white sky, with nothing standing in it. There are no
pillars, doorways, lights, cameras or portals. A player who has not spawned yet stands here.
Players may not build here (`"build": false`), and the world is marked `"limbo": true`. Its
`respawn` setting says where a player goes on to from here (Lanternford, the city on Home, `:7781`) after 5 s,
or after 60 s on their own.

    python3 tools/assets/build_limbo.py       # writes data/levels/limbo.json

Coordinates are half-metre units (the file is written at quarter-metre blocks, twice these
numbers, by rescale_level.py), the same as build_void.py; y = 0 is the floor's top. The bounds
are the Void's, so the floor goes on as far as the Void's does.
"""
import json
from pathlib import Path

from rescale_level import rescale

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "data" / "levels" / "limbo.json"


def main():
    # no boxes: the floor is the world's "floor" setting, drawn by the shader
    boxes = []
    level = {
        "name": "Limbo",
        "about": "Limbo: an endless white space where you wait before you spawn. Floor and sky are "
                 "the same white; nothing stands here. Made by tools/assets/build_limbo.py.",
        "world": {
            "sky": "limbo",
            "time": 0.0,
            "floor": 0,
            "weather": "luminous",
            "build": False,
            "limbo": True,
            # rescale_level.py leaves "respawn" alone, so these are written as they are: the arrival
            # point is in blocks already (the origin is the same at any scale), the times in seconds.
            # players spawn in Lanternford's square on the planet. (0, 21, 19) is on the square's paving,
            # in data/worlds/home/world.ron ("lanternford", y 21), the arrival orbit's way home uses too
            "respawn": {"url": ":7781", "level": "lanternford", "arrive": [0, 21, 19], "yaw": 0, "wait_s": 5, "auto_s": 60},
            "camera": {"yaw": 0, "zoom": 14},
        },
        # the Void's bounds: 25.6 km across, from 16 m under the floor to 96 m over it
        "bounds": {"lo": [-25600, -32, -25600], "hi": [25600, 192, 25600]},
        "boxes": boxes,
    }
    # drawn in half-metre units; written at quarter-metre blocks (docs/design/block-scale.md)
    level = rescale(level, 2)
    OUT.write_text(json.dumps(level, indent=1))
    print(f"{OUT}: {len(boxes)} boxes, {OUT.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
