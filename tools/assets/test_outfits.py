#!/usr/bin/env python3
"""Checks the wearable outfits (build_outfits.py, docs/design/wearable-outfits.md): every outfit
covers the torso on every shape, its layers stand outside the body they sit on, every body GLB has
one scene per joint in humanoid.carry.ORDER with no mesh under Head, and data/wardrobe.json
lists each outfit with a file per shape.

    python3 tools/assets/test_outfits.py      # prints OK, or the failing check and exits 1
"""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_animals as B  # noqa: E402
import build_outfits as O  # noqa: E402
from humanoid import carry  # noqa: E402
from humanoid.body import BODIES  # noqa: E402

ROOT = O.ROOT


def check(ok, msg):
    if not ok:
        print("FAIL:", msg)
        sys.exit(1)


def main():
    listed = json.loads((ROOT / "data/wardrobe.json").read_text())["items"]
    items = {i["id"]: i for i in listed}
    for i in listed:
        check(isinstance(i.get("label"), str) and i["label"], f"{i['id']}: no label")
        check((ROOT / "assets" / i["file"]).exists(), f"{i['id']}: {i['file']} is missing")
    # the game's own items come first, the outfits after them
    first_outfit = next(n for n, i in enumerate(listed) if i["file"].startswith("props/outfits/"))
    check(all(i["file"].startswith("props/outfits/") for i in listed[first_outfit:]), "an outfit item sits among the game's own")
    fit = json.loads((ROOT / "data/body_fit.json").read_text())
    check(set(fit.values()) <= {*O.SHAPES, *BODIES}, "body_fit.json names an unknown shape")
    check(fit.get("capybara.glb") == "wide" and fit.get("peanut.glb") == "peanut" and fit.get("blue.glb") == "standard", "body_fit.json measured wrong")
    for oid, _, _, fn in O.OUTFITS:
        it = items.get(f"outfit_{oid}")
        check(it is not None and it["slot"] == "body", f"{oid}: no body item in data/wardrobe.json")
        check(set(it["files"]) == set(O.SHAPES), f"{oid}: not a file for every shape")
        for piece in it["set"]:
            check(piece in items and items[piece]["slot"] in ("hat", "face"), f"{oid}: its set names {piece}, not a hat or face piece in the wardrobe")
        for shape in O.SHAPES:
            lay, before = O.layers(fn, shape)
            check(bool(lay["Hips"].v), f"{oid} on {shape}: nothing on the torso")
            before = carry.parts(before, core=False)
            j, _ = B.load_glb(ROOT / "assets" / it["files"][shape])
            check(len(j["scenes"]) == len(carry.ORDER), f"{oid} on {shape}: {len(j['scenes'])} scenes, not {len(carry.ORDER)}")
            check(not j["scenes"][carry.ORDER.index("Head")].get("nodes"), f"{oid} on {shape}: something under Head")
            for i, nm in enumerate(carry.ORDER):
                sc = j["scenes"][i]
                check(sc.get("name") == nm, f"{oid} on {shape}: scene {i} is {sc.get('name')}, not {nm}")
                if not sc.get("nodes") or not before[nm].v:
                    continue
                # the layer's mesh reaches past the bare part's box on some side (it is grown outwards)
                a = j["accessors"][j["meshes"][j["nodes"][sc["nodes"][0]]["mesh"]]["primitives"][0]["attributes"]["POSITION"]]
                lo, hi = O.box_of(before[nm])
                off = B.OFFSETS.get(nm, (0, 0, 0))
                blo, bhi = (lo + off) * B.V, (hi + off) * B.V
                check(any(a["min"][k] < blo[k] - 1e-4 or a["max"][k] > bhi[k] + 1e-4 for k in range(3)), f"{oid} on {shape}: {nm} layer inside the body")
    print("OK")


if __name__ == "__main__":
    main()
