#!/usr/bin/env python3
"""The one-time pass that made the colour sets less saturated (light part 1, bead vox-lo1.5): pull the colour sets' tints 15 per cent toward their own
luminance, in data/materials/sources.json, and write the same change into data/materials.json's
tint and average columns. It was run once, and it is **not idempotent**: running it again pulls another 15 per cent from
tints that have already been pulled. It is kept as the record of what was done, not as a step to
repeat.

A colour variant shares its base's texture and differs only by a linear tint (build_materials.py's
`index`: average = the base photo's linear average times the tint), so this is a data change: no
map is rebuilt and no texture is touched. The script recomputes each average exactly as `index`
would, from the base row already in data/materials.json.

The greys (white, light grey, grey, black) keep their tints: they carry no saturation to lose, and
black and white are the palette's anchors.
"""
import json
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
PULL = 0.15
GREYS = {"white", "light_grey", "grey", "black"}
# Glass's and ice's blocks draw their faces from a tile in the atlas, not from the material, so their
# manifest tint is never read: changing it would move no pixel. They are left out (see light.md 1.4).
TILE_DRAWN = {"ice_clear"}


def luminance(c):
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def desaturated(tint):
    y = luminance(tint)
    return [round(c + (y - c) * PULL, 4) for c in tint]


def main():
    src_path = REPO / "data/materials/sources.json"
    tab_path = REPO / "data/materials.json"
    src = json.loads(src_path.read_text())
    tab = json.loads(tab_path.read_text())
    rows = {m["name"]: m for m in tab["materials"]}

    changed = []
    for entry in src["materials"]:
        if entry.get("source") != "variant" or not entry.get("tint"):
            continue
        name = entry["name"]
        # glass's variants are named `glass_<colour>_tint`, so the trailing word comes off first
        suffix = name.split("_", 1)[1] if "_" in name else name
        suffix = suffix[: -len("_tint")] if suffix.endswith("_tint") else suffix
        if suffix in GREYS or name in TILE_DRAWN or name.endswith("_tint"):
            continue
        old = [float(c) for c in entry["tint"]]
        new = desaturated(old)
        if new == old:
            continue
        # the base photo's own linear average, as `index` reads it from the 128 px map
        base_row = rows[entry["of"]]
        base_tint = base_row.get("tint", [1.0, 1.0, 1.0])
        photo = [a / t for a, t in zip(base_row["average"], base_tint)]

        entry["tint"] = new
        row = rows[name]
        row["tint"] = new
        row["average"] = [round(p * t, 6) for p, t in zip(photo, new)]
        changed.append(name)

    src_path.write_text(json.dumps(src, sort_keys=True, indent=2) + "\n")
    tab_path.write_text(json.dumps(tab, sort_keys=True, indent=2) + "\n")
    print(f"{len(changed)} tints pulled {PULL:.0%} toward their luminance")
    print(", ".join(changed))


if __name__ == "__main__":
    main()
