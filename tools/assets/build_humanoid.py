#!/usr/bin/env python3
"""The trial of the fifteen-joint humanoid rig (docs/design/humanoids.md): Blue and a dwarf, with the same
clips written once. Not shipped: it writes to assets/models/variants/.

    python3 tools/assets/build_humanoid.py                 # both models
    python3 tools/assets/build_humanoid.py --sheet o.png   # and today's Blue, the new Blue and the dwarf, side by side
"""
import io
import json
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_animals as B  # noqa: E402
from humanoid import curves, moves, people  # noqa: E402
from humanoid.body import JOINTS, PARENT, quat, solve  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets/models/variants"


def build(spec):
    """One character's .glb."""
    j0, bin0 = B.load_glb(B.TEMPLATE)
    iv = j0["bufferViews"][j0["images"][0]["bufferView"]]
    pal = B.Palette(Image.open(io.BytesIO(bin0[iv.get("byteOffset", 0):][:iv["byteLength"]])))
    out, body, parts = B.Out(), spec["body"], spec["parts"]
    nodes, ids, meshes = [], {}, []

    def node(name, parent, at=(0, 0, 0), mesh=None, **more):
        ids[name] = len(nodes)
        nodes.append({"name": name, "translation": [float(v) for v in at], **({"mesh": mesh} if mesh is not None else {}), **more})
        if parent:
            nodes[ids[parent]].setdefault("children", []).append(ids[name])

    def mesh(name, p, n, u, ix, mat=0):
        a = {"POSITION": out.acc(p, "VEC3", target=34962, minmax=True), "NORMAL": out.acc(n, "VEC3", target=34962), "TEXCOORD_0": out.acc(u, "VEC2", target=34962)}
        meshes.append({"name": name + "_mesh", "primitives": [{"attributes": a, "indices": out.acc(ix, "SCALAR", 5125, target=34963), "material": mat}]})
        return len(meshes) - 1

    def blocks(name, vox, shift=0.0):
        p, n, u, ix = B.mesh_vox(vox, pal)
        return mesh(name, p + np.array([shift, 0, shift], "f4") * B.V, n, u, ix)

    # the rig and its body type are in the file, so the game need not guess (docs/design/humanoids.md)
    node("Character", None, extras={"rig": "humanoid", "body": body.name})
    node("Rig", "Character")
    places = body.places()
    for n in JOINTS:
        node(n, PARENT[n], places[n], blocks(n, parts[n], spec["arm_shift"] if "Arm" in n or "Hand" in n else 0.0))
    if spec["tail_at"]:
        node("Tail", "Hips", spec["tail_at"], blocks("Tail", parts["Tail"]))
    # where things are worn and held, under the same names on every humanoid
    for s, sign in (("R", -1), ("L", 1)):
        node(f"Hold_{s}", f"Hand_{s}", (0, -body.hand / 2, 0.0))
        node(f"Hip_{s}", "Hips", (sign * (body.leg_x + 0.13), 0.05, 0.0))
    node("Back", "Chest", (0, body.neck / 2, -0.2))
    node("prop_sword", "Hold_R", (0, 0, 0), blocks("prop_sword", people.sword()), scale=[0.0, 0.0, 0.0])
    # the face kit, from the shared rig
    for n in j0["nodes"]:
        if n["name"] not in B.FACE_PARTS:
            continue
        pr = j0["meshes"][n["mesh"]]["primitives"][0]
        p, nm, u = (B.read_acc(j0, bin0, pr["attributes"][k]) for k in ("POSITION", "NORMAL", "TEXCOORD_0"))
        u[:, 1] *= 0.5                                           # the palette grew from 8 to 16 rows
        up, fwd = body.face
        mx, my, mz = spec["mouth"] if n["name"].startswith("mouth_") else (0, 0, 0)
        node(n["name"], "Head", (mx, my + up, mz + fwd), mesh(n["name"], p, nm, u, B.read_acc(j0, bin0, pr["indices"]).astype("u4").ravel(), pr.get("material", 0)), scale=n["scale"])

    anims = []
    for name, end, _, pose, faces, armed in moves.ALL:
        samplers, channels = [], []

        def add(n, path, ts, vs, step=False):
            samplers.append({"input": out.acc(np.array(ts, "f4"), "SCALAR", minmax=True), "output": out.acc(np.array(vs, "f4"), "VEC4" if path == "rotation" else "VEC3"), "interpolation": "STEP" if step else "LINEAR"})
            channels.append({"sampler": len(samplers) - 1, "target": {"node": ids[n], "path": path}})

        ts = curves.times(end)
        solved = [solve(body, pose(t)) for t in ts]
        for n in JOINTS + (["Tail"] if spec["tail_at"] else []):
            qs = []
            for turns, _ in solved:
                q = np.array(quat(turns[n]))
                qs.append(-q if qs and q @ qs[-1] < 0 else q)
            k = curves.thin(ts, qs, curves.TURN)
            add(n, "rotation", ts[k], np.array(qs)[k])
        at = np.array([at for _, at in solved])
        k = curves.thin(ts, at, curves.MOVE)
        add("Hips", "translation", ts[k], at[k])
        for part in B.FACE_PARTS:
            keys = [(t, part in s) for t, s in faces]
            keys.append((end, keys[-1][1]))
            add(part, "scale", [t for t, _ in keys], [(1, 1, 1) if on else (0, 0, 0) for _, on in keys], True)
        add("prop_sword", "scale", [0, end], [(1, 1, 1) if armed else (0, 0, 0)] * 2, True)
        anims.append({"name": name, "samplers": samplers, "channels": channels})

    buf = io.BytesIO()
    pal.img.save(buf, "PNG")
    image = out.view(buf.getvalue())
    while len(out.bin) % 4:
        out.bin.append(0)
    doc = {"asset": {"version": "2.0", "generator": "vox build_humanoid.py"}, "scene": 0, "scenes": [{"name": spec["label"], "nodes": [0]}], "nodes": nodes, "meshes": meshes, "materials": j0["materials"],
           "textures": j0["textures"], "samplers": j0.get("samplers", []), "images": [{"bufferView": image, "mimeType": "image/png", "name": "palette"}],
           "animations": anims, "accessors": out.accs, "bufferViews": out.views, "buffers": [{"byteLength": len(out.bin)}]}
    js = json.dumps({k: v for k, v in doc.items() if v != []}, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    return struct.pack("<4sII", b"glTF", 2, 28 + len(js) + len(out.bin)) + struct.pack("<I4s", len(js), b"JSON") + js + struct.pack("<I4s", len(out.bin), b"BIN\0") + bytes(out.bin)


def main():
    a = sys.argv[1:]
    for name, who in people.ALL.items():
        data = build(who())
        (OUT / f"humanoid_{name}.glb").write_bytes(data)
        print(f"humanoid_{name}.glb  {len(data) // 1024} KB")
    from humanoid import check
    bad = [line for name, who in people.ALL.items() for line in check.report(name, who()["body"])]
    if bad:
        raise SystemExit("out of place:\n" + "\n".join(bad))
    if "--sheet" in a:
        from humanoid import sheet
        sheet.compare(a[a.index("--sheet") + 1])


if __name__ == "__main__":
    main()
