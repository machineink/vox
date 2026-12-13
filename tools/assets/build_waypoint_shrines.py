#!/usr/bin/env python3
"""The waypoint shrines on the planet Home: one beside the yard and one small place per land biome, each a stone pad with a
pillar of the biome's own stone or wood and a glowing cap, and a waypoint on the pad
(docs/design/waypoints.md, "On the planet").

    python3 tools/assets/build_waypoint_shrines.py   # writes data/levels/way_<biome>.json
    cargo run -p vox-convert -- --all                  # and their world folders

Each is placed in data/worlds/home/world.ron, on the tile that
`cargo run --release -p vox-core --example waypoint_find` picks for its biome.

Blocks are a quarter of a metre. The pad's top is at y -1 (the place's floor), 16 x 16 blocks
(4 m) round the origin; the pillar is 2 x 2 blocks, 3 m tall with a lumen cap, 1.25 m north (-z) of
the origin. The waypoint is at the origin facing the pillar, where a tile with no other place
starts you too, so the origin is kept clear.
"""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# folder suffix: (waypoint name, pad block, pillar block)
SHRINES = {
    # beside the yard, on the landing tile: the way home
    "yard": ("The Yard", "cobblestone", "log"),
    "forest": ("Forest", "moss_cobblestone", "spruce_log"),
    "desert": ("Desert", "sandstone_bricks", "sandstone"),
    "tundra": ("Tundra", "stone_bricks", "spruce_log"),
    "swamp": ("Swamp", "moss_stone_bricks", "birch_log"),
    "jungle": ("Jungle", "moss_stone_bricks", "walnut_log"),
    "savanna": ("Savanna", "acacia_planks", "acacia_log"),
    "mountain": ("Mountain", "worn_stone_bricks", "granite"),
    "alpine": ("Alpine", "slate", "polished_stone"),
    "ice_cap": ("Ice Cap", "stone_bricks", "dense_ice"),
}


def shrine(name: str, pad: str, pillar: str) -> dict:
    return {
        "name": f"{name} waypoint",
        "about": f"A waypoint shrine on the planet Home, {"beside the yard" if name == "The Yard" else f"in its {name.lower()} biome"}: a {pad} pad with a "
        f"{pillar} pillar and a lumen cap. Walk onto the pad to find the waypoint. Blocks are a quarter "
        "of a metre; the pad's top is at y -1. Made by tools/assets/build_waypoint_shrines.py; a place "
        "in data/worlds/home (home's world.ron).",
        "boxes": [
            # a footing under the pad, so it doesn't stand on air where the ground dips
            {"block": pad, "from": [-8, -6, -8], "to": [7, -1, 7]},
            {"block": pillar, "from": [-1, 0, -6], "to": [0, 11, -5]},
            {"block": "lumen", "from": [-1, 12, -6], "to": [0, 13, -5]},
        ],
        "world": {"waypoints": [{"name": name, "at": [0.5, 0, 0.5], "yaw": 180}]},
    }


def main() -> None:
    for key, (name, pad, pillar) in SHRINES.items():
        path = ROOT / "data" / "levels" / f"way_{key}.json"
        path.write_text(json.dumps(shrine(name, pad, pillar), indent=1) + "\n")
        print(f"wrote {path.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
