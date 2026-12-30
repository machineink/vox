#!/usr/bin/env python3
"""Builds the social emotes: assets/emotes/socials.glb (clips only, no meshes, for the shared block
rig) and assets/emotes/socials.json (what each is called, its group, and the words that ask for it).

    python3 tools/assets/build_socials.py                      # both files
    python3 tools/assets/build_socials.py --sheet out.png      # and a contact sheet to look at
    python3 tools/assets/build_socials.py --sheet out.png Bow Wave --model cat
    python3 tools/assets/build_socials.py --check              # are the committed files up to date?

The moves are in tools/assets/socials/moves.py. The game adds the file's clips to every character
(crates/vox-world/src/socials.rs), so a new one needs no change to any model.
"""
import json
import math
import struct
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_animals as B  # noqa: E402
from socials import moves, pose, words  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets/emotes"
FPS = 24
HANDS = B.HIDDEN_PARTS
PARENT = {"Rig": "Character", "Hips": "Rig", "Head": "Hips", "Tail": "Hips", "vest": "Hips", "paint": "Head", "horns": "Head",
          **{f"Upper{l}_{s}": "Hips" for l in ("Arm", "Leg") for s in "LR"}, **{f"Lower{l}_{s}": f"Upper{l}_{s}" for l in ("Arm", "Leg") for s in "LR"},
          **{h: "LowerArm_R" for h in ("hand_palm", "hand_point", "hand_thumb")}, **{f: "Head" for f in B.FACE_PARTS}}
NODES = ["Character", *PARENT]


def frames(m):
    """[(time, pose)] at FPS, and the clip's length."""
    keys = [(t, pose.expand(p)) for t, p in m["keys"]]
    end = keys[-1][0]
    legs = {k for _, p in keys for k in p if k in ("kR", "kL")}
    for _, p in keys:
        for k in legs:
            p.setdefault(k, (0.0, 0.0, 0.0, 0.0))
    n = max(2, round(end * FPS) + 1)
    return [(end * i / (n - 1), pose.shake(pose.at_time(keys, end * i / (n - 1)), m["wobble"], end * i / (n - 1))) for i in range(n)], end


def thin(ts, vs, tol):
    """Drops the keys a straight line between their neighbours already gives."""
    keep, last = [0], 0
    for i in range(2, len(ts)):
        a, b = vs[last], vs[i]
        if any(np.abs(a + (b - a) * ((ts[k] - ts[last]) / (ts[i] - ts[last])) - vs[k]).max() > tol for k in range(last + 1, i)):
            keep.append(i - 1)
            last = i - 1
    return [*keep, len(ts) - 1]


def glb():
    ids = {n: i for i, n in enumerate(NODES)}
    nodes = [{"name": n} for n in NODES]
    for c, p in PARENT.items():
        nodes[ids[p]].setdefault("children", []).append(ids[c])
    data, views, accs, seen, anims = bytearray(), [], [], {}, []

    def acc(a, kind, bounds=False):
        a = np.asarray(a, "<f4")
        key = (kind, a.tobytes())
        if key not in seen:
            views.append({"buffer": 0, "byteOffset": len(data), "byteLength": a.nbytes})
            data.extend(a.tobytes())
            accs.append({"bufferView": len(views) - 1, "componentType": 5126, "count": len(a), "type": kind})
            seen[key] = len(accs) - 1
        if bounds:
            accs[seen[key]].update(min=[float(a.min())], max=[float(a.max())])
        return seen[key]

    for m in moves.ALL:
        fr, end = frames(m)
        samplers, channels, same = [], [], {}

        def add(node, path, ts, vs, step=False):
            s = (acc(ts, "SCALAR", True), acc(vs, "VEC4" if path == "rotation" else "VEC3"), "STEP" if step else "LINEAR")
            if s not in same:
                same[s] = len(samplers)
                samplers.append({"input": s[0], "output": s[1], "interpolation": s[2]})
            channels.append({"sampler": same[s], "target": {"node": ids[node], "path": path}})

        solved = [pose.solve(p) for _, p in fr]
        ts = [t for t, _ in fr]
        for j in (*B.JOINTS, "Tail"):
            qs, prev = [], None
            for turns, _ in solved:
                q = np.array(pose.quat(turns[j]))
                if prev is not None and q @ prev < 0:
                    q = -q                      # the short way round between keys
                qs.append(q)
                prev = q
            k = thin(ts, qs, 0.002)
            add(j, "rotation", [ts[i] for i in k], [qs[i] for i in k])
        at = [a for _, a in solved]
        k = thin(ts, at, 0.0008)
        add("Hips", "translation", [ts[i] for i in k], [at[i] for i in k])
        add("Rig", "scale", [0.0, end], [(1, 1, 1)] * 2, True)
        # the face and the hands: which part shows, from when
        for parts, line in ((B.FACE_PARTS, m["face"]), (HANDS, m["hands"])):
            for part in parts:
                on = [(t, part in s) for t, s in line]
                keys = [on[0], *(b for a, b in zip(on, on[1:]) if a[1] != b[1])]
                times = [t for t, _ in keys]
                if times[-1] < end:
                    keys.append((end, keys[-1][1]))
                add(part, "scale", [t for t, _ in keys], [(1, 1, 1) if o else (0, 0, 0) for _, o in keys], True)
        anims.append({"name": m["name"], "samplers": samplers, "channels": channels})
    while len(data) % 4:
        data.append(0)
    doc = {"asset": {"version": "2.0", "generator": "vox build_socials.py"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": nodes,
           "animations": anims, "accessors": accs, "bufferViews": views, "buffers": [{"byteLength": len(data)}]}
    js = json.dumps(doc, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    return struct.pack("<4sII", b"glTF", 2, 28 + len(js) + len(data)) + struct.pack("<I4s", len(js), b"JSON") + js + struct.pack("<I4s", len(data), b"BIN\0") + bytes(data)


def catalogue():
    asks = {}
    for word, clip in words.WORDS.items():
        asks.setdefault(clip, []).append(word)
    rows = [{"name": m["name"], "group": m["group"], **({"loop": True} if m["loop"] else {}), "words": sorted(asks.get(m["name"], []))} for m in moves.ALL]
    own = {m["name"] for m in moves.ALL}
    others = json.dumps({w: c for w, c in sorted(words.WORDS.items()) if c not in own})
    head = '{\n "about": "The social emotes (tools/assets/build_socials.py makes this; docs/design/socials.md). words: what a player might type for it.",\n "version": 1,\n "groups": '
    return head + json.dumps(moves.GROUPS) + ',\n "emotes": [\n' + ",\n".join("  " + json.dumps(r) for r in rows) + '\n ],\n "other_words": ' + others + "\n}\n"


def problems():
    names = [m["name"] for m in moves.ALL]
    bad = [f"two moves are called {n}" for n in set(names) if names.count(n) > 1]
    j, _ = B.load_glb(B.TEMPLATE)
    shared = {a["name"] for a in j["animations"]}
    for m in moves.ALL:
        if m["name"] in shared:
            bad.append(f"{m['name']} is already one of the shared clips")
        if m["group"] not in moves.GROUPS:
            bad.append(f"{m['name']}: no group {m['group']}")
        fr, end = frames(m)
        if not 0.6 <= end <= 8:
            bad.append(f"{m['name']} lasts {end:.1f} s")
        a, b = pose.solve(fr[0][1]), pose.solve(fr[-1][1])
        gap = max(np.abs(a[0][k] - b[0][k]).max() for k in a[0])
        if m["loop"] and gap > 0.02:
            bad.append(f"{m['name']} loops, but ends {gap:.2f} away from how it starts")
        for t, s in m["face"]:
            if len(s & set(B.FACE_PARTS)) != 3 or len(s) != 3:
                bad.append(f"{m['name']}: the face at {t} is {sorted(s)}")
    bad += [f"{w} asks for {c}, which is no move" for w, c in words.WORDS.items() if c not in names and c not in shared]
    bad += [f"{w} is both used and left out" for w in words.LEFT_OUT if w in words.WORDS]
    return bad


def main():
    a = sys.argv[1:]
    bad = problems()
    if bad:
        raise SystemExit("\n".join(bad))
    data, text = glb(), catalogue()
    if "--check" in a:
        same = (OUT / "socials.json").read_text() == text and (OUT / "socials.glb").read_bytes() == data
        print("up to date" if same else "out of date: run tools/assets/build_socials.py")
        raise SystemExit(0 if same else 1)
    if "--sheet" in a:
        from socials import sheet
        i = a.index("--sheet")
        model = a[a.index("--model") + 1] if "--model" in a else "blue"
        only = [x for k, x in enumerate(a) if k > i + 1 and x != "--model" and a[k - 1] != "--model"]
        sheet.render([m for m in moves.ALL if not only or m["name"] in only], frames, ROOT / f"assets/models/{model}.glb", a[i + 1])
        return
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "socials.glb").write_bytes(data)
    (OUT / "socials.json").write_text(text)
    print(f"{len(moves.ALL)} emotes, {len(words.WORDS)} words, {len(data) // 1024} KB")


if __name__ == "__main__":
    main()
