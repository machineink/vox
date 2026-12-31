#!/usr/bin/env python3
"""Builds the races (docs/design/humanoids.md): assets/models/<id>.glb for each of humanoid/races.py, with the
eighty-nine shared clips fitted to its body and a move of its own, and its MagicaVoxel source.

    python3 tools/assets/build_races.py                  # all of them
    python3 tools/assets/build_races.py orc elf          # these
    python3 tools/assets/build_races.py --sheet out.png  # and a picture of everyone
Afterwards: make_portraits.py, build_wardrobe.py (head fits), build_outfits.py (who wears what), build_catalogue.py.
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
import build_socials as S  # noqa: E402
from humanoid import body, carry, curves, fit, races, signature  # noqa: E402

ROOT = B.ROOT
SHARED = {}


def shared(who):
    """The shared clips on a body: [(name, end, tracks)], the ones every character has, in their order."""
    if who.name in SHARED:
        return SHARED[who.name]
    j, b = B.load_glb(B.TEMPLATE)
    names = [n["name"] for n in j["nodes"]]
    out = []
    for a in j["animations"]:
        tracks, end = {}, 0.0
        for ch in a["channels"]:
            s = a["samplers"][ch["sampler"]]
            t = B.read_acc(j, b, s["input"]).ravel()
            end = max(end, float(t[-1]))
            tracks[(names[ch["target"]["node"]], ch["target"]["path"])] = (t.astype(float), B.read_acc(j, b, s["output"]).astype(float), s["interpolation"] == "STEP")
        end = carry.length(a["name"], end)
        tracks = carry.clip(tracks, end, a["name"])
        tracks = fit.clip(tracks, end, who)
        if who.hover:
            if a["name"] in ("Walk", "Run"):                      # it flies: leaning into it, legs trailing
                lean = 16 if a["name"] == "Walk" else 38
                p = body.expand(dict(hip=(lean, 0, 0), chest=(lean * 0.3, 0, 0), head=(-lean, 0, 0), A=(0.42, 0.06, -0.12), Ap=(0.3, 0, -1), jR=(lean * 0.8, 0, 3, 18), jL=(lean * 0.6, 0, 3, 30)))
                turns, at = body.solve(who, p)
                for n in body.JOINTS:
                    q = body.quat(turns[n])
                    tracks[(n, "rotation")] = ([0.0, end], [q, q], False)
                y = who.hip + who.hover
                tracks[("Hips", "translation")] = ([0.0, end / 2, end], [(0, y, 0), (0, y + 0.02, 0), (0, y, 0)], False)
            if ("Hips", "translation") in tracks:
                tracks |= S.flutter(end)
        out.append((a["name"], end, tracks))
    SHARED[who.name] = out
    return out


def fits(who):
    """{joint: (place, scale)}: how clothes cut for the standard body sit on this one's joints. The game, the
    launcher and the site hang them on a node of that shape (`Fit_<joint>`) where a character has one."""
    B0 = body.STANDARD

    def boxes(b):
        w, back, front = b.trunk
        a, l = b.arm_half, b.leg
        out = {"Hips": ((-w, 0, -back), (w, b.waist, front)), "Chest": ((-w, 0, -back), (w, b.neck, front))}
        for s in "LR":
            out |= {f"UpperArm_{s}": ((-a, -b.upper, -a), (a, 0, a)), f"LowerArm_{s}": ((-a, -b.fore, -a), (a, 0, a)), f"Hand_{s}": ((-a, -b.hand, -a), (a, 0, a)),
                    f"UpperLeg_{s}": ((-l, -b.thigh, -l), (l, 0, l)), f"LowerLeg_{s}": ((-l, -b.shin, -l), (l, 0, l)), f"Foot_{s}": ((-l, -b.ankle, b.foot[0]), (l, 0, b.foot[1]))}
        return out
    out = {}
    if who.same_bones(B0) and who.trunk == B0.trunk:
        return out
    here = boxes(who)
    for n, (lo, hi) in boxes(B0).items():
        lo, hi, to, up = (np.array(v, float) for v in (lo, hi, *here[n]))
        k = (up - to) / (hi - lo)
        out[n] = ((to + up) / 2 - (lo + hi) / 2 * k, k)
    if who.head != 1:
        out["Head"] = (np.zeros(3), np.full(3, who.head))
    return out


def build(cid):
    """The .glb of one race, and what is said of it."""
    f, label, about = races.ALL[cid]()
    who, k = f.body, f.b / B.V
    j0, bin0 = B.load_glb(B.TEMPLATE)
    iv = j0["bufferViews"][j0["images"][0]["bufferView"]]
    pal = B.Palette(Image.open(io.BytesIO(bin0[iv.get("byteOffset", 0):][:iv["byteLength"]])))
    out = B.Out()
    nodes, ids, meshes = [], {}, []

    def node(name, parent, at=(0, 0, 0), mesh=None, **more):
        ids[name] = len(nodes)
        nodes.append({"name": name, "translation": [float(v) for v in at], **({"mesh": mesh} if mesh is not None else {}), **more})
        if parent:
            nodes[ids[parent]].setdefault("children", []).append(ids[name])

    def mesh(name, prims):
        meshes.append({"name": name + "_mesh", "primitives": [
            {"attributes": {"POSITION": out.acc(p, "VEC3", target=34962, minmax=True), "NORMAL": out.acc(n, "VEC3", target=34962), "TEXCOORD_0": out.acc(u, "VEC2", target=34962)},
             "indices": out.acc(ix, "SCALAR", 5125, target=34963), "material": mat} for p, n, u, ix, mat in prims]})
        return len(meshes) - 1

    def blocks(name, vox):
        shift = f.shift.get(name, 0.0)
        prims = []
        for see_through in (False, True):
            p, n, u, ix = B.mesh_vox(vox, pal, see_through)
            if len(p):
                prims.append(((p + np.array([shift, 0, shift], "f4") * B.V) * k, n, u, ix, int(see_through)))
        assert prims, f"{cid}: {name} is empty"
        return mesh(name, prims)

    node("Character", None, extras={"rig": "humanoid", "body": who.name})
    node("Rig", "Character")
    places = who.places()
    for n in body.JOINTS:
        node(n, body.PARENT[n], places[n], blocks(n, f.p[n]))
    if f.tail_at:
        node("Tail", "Hips", f.tail_at, blocks("Tail", f.p["Tail"]))
    for s, sign in (("L", 1), ("R", -1)):
        if f"Wing_{s}" in f.p:
            node(f"Wing_{s}", "Chest", (sign * 0.02, who.neck * 0.6, -who.trunk[1] - 0.01), blocks(f"Wing_{s}", f.p[f"Wing_{s}"]))

    def hang(name, parent, at, **more):
        node(name, parent, at, **more)
    carry.points(hang, who)
    for n, (at, k3) in fits(who).items():
        node(f"Fit_{n}", n, at, scale=[float(v) for v in k3])
    face_mouth = getattr(f, "mouth", (0, 0, 0))
    for n in j0["nodes"]:
        nm = n["name"]
        if nm not in B.FACE_PARTS and nm not in ("hand_palm", "hand_point", "hand_thumb"):
            continue
        pr = j0["meshes"][n["mesh"]]["primitives"][0]
        if nm in B.FACE_PARTS:
            p, nv, u = (B.read_acc(j0, bin0, pr["attributes"][x]) for x in ("POSITION", "NORMAL", "TEXCOORD_0"))
            u[:, 1] *= 0.5                                       # the palette grew from 8 to 16 rows
            up, fwd = who.face
            m = face_mouth if nm.startswith("mouth_") else (0, 0, 0)
            node(nm, "Head", (m[0] * k, m[1] * k + up, m[2] * k + fwd), mesh(nm, [(p * k, nv, u, B.read_acc(j0, bin0, pr["indices"]).astype("u4").ravel(), pr.get("material", 0))]), scale=n["scale"])
        else:                                                     # a hand shape, past the end of this body's hand
            a = j0["accessors"][pr["attributes"]["POSITION"]]
            wide = who.arm_half / body.STANDARD.arm_half
            lo, hi = np.array(a["min"]) * [wide, k, wide], np.array(a["max"]) * [wide, k, wide]
            node(nm, "Hand_R", (0, 0.25 * k - who.hand, 0), mesh(nm, [(*B.mesh_box(lo.tolist(), hi.tolist(), f.p["Hand_R"].v[min(f.p["Hand_R"].v)][:3], pal), 0)]), scale=[0.0, 0.0, 0.0])

    own = signature.move(cid)
    tracks, end = S.tracks(own, who)
    anims = []
    for name, end, tracks in [*shared(who), (own["name"], end, tracks)]:
        tracks = {**tracks}
        if f.tail_at and ("Hips", "translation") in tracks and name != own["name"]:
            ts = np.linspace(0, end, max(3, round(end / 0.3) * 2 + 1))
            tracks[("Tail", "rotation")] = (ts, [body.quat(body.rot((1, 0, 0), -10) @ body.rot((0, 1, 0), (0, 16, 0, -16)[i % 4])) for i in range(len(ts))], False)
        samplers, channels = [], []
        for (nm, path), (t, v, step) in tracks.items():
            if nm not in ids:
                continue
            v = np.asarray(v, "f4")
            samplers.append({"input": out.acc(np.asarray(t, "f4"), "SCALAR", minmax=True), "output": out.acc(v, {3: "VEC3", 4: "VEC4"}[v.shape[1]]), "interpolation": "STEP" if step else "LINEAR"})
            channels.append({"sampler": len(samplers) - 1, "target": {"node": ids[nm], "path": path}})
        anims.append({"name": name, "samplers": samplers, "channels": channels})

    buf = io.BytesIO()
    pal.img.save(buf, "PNG")
    image = out.view(buf.getvalue())
    while len(out.bin) % 4:
        out.bin.append(0)
    doc = {"asset": {"version": "2.0", "generator": "vox build_races.py"}, "scene": 0, "scenes": [{"name": label, "nodes": [0]}], "nodes": nodes, "meshes": meshes, "materials": j0["materials"], "textures": j0["textures"],
           "samplers": j0.get("samplers", []), "images": [{"bufferView": image, "mimeType": "image/png", "name": "palette"}], "animations": anims, "accessors": out.accs, "bufferViews": out.views, "buffers": [{"byteLength": len(out.bin)}]}
    js = json.dumps({a: v for a, v in doc.items() if v != []}, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    glb = struct.pack("<4sII", b"glTF", 2, 28 + len(js) + len(out.bin)) + struct.pack("<I4s", len(js), b"JSON") + js + struct.pack("<I4s", len(out.bin), b"BIN\0") + bytes(out.bin)
    return glb, f, label, about


def source(cid, f):
    """The figure standing, as one MagicaVoxel model."""
    whole, at = B.Vox(), {None: np.zeros(3)}
    places = {**f.body.places(), "Tail": f.tail_at or (0, 0, 0), "Wing_L": (0.02, f.body.neck * 0.6, -f.body.trunk[1]), "Wing_R": (-0.02, f.body.neck * 0.6, -f.body.trunk[1])}
    parent = {**body.PARENT, "Tail": "Hips", "Wing_L": "Chest", "Wing_R": "Chest"}

    def where(n):
        return np.array(places[n]) + (where(parent[n]) if parent[n] in places else 0)
    for n, v in f.p.items():
        o = np.round(where(n) / f.b + [f.shift.get(n, 0), 0, f.shift.get(n, 0)] - 1e-6).astype(int) - [0, round(f.body.hip / f.b), 0]
        for (x, y, z), c in v.v.items():
            whole.v[(x + o[0], y + o[1], z + o[2])] = c
    B.write_vox(dict(parts={"Hips": whole}, tail_at=None), ROOT / "source/vox/characters" / f"{cid}.vox")


def main():
    a = sys.argv[1:]
    want = [x for i, x in enumerate(a) if not x.startswith("--") and (i == 0 or a[i - 1] != "--sheet")] or list(races.ALL)
    for cid in want:
        glb, f, label, _ = build(cid)
        (ROOT / "assets/models" / f"{cid}.glb").write_bytes(glb)
        source(cid, f)
        print(f"{cid}.glb  {len(glb) // 1024} KB  {f.body.name}  own clip: {signature.OWN[cid][0]}")
    if "--sheet" in a:
        from humanoid import sheet
        sheet.line_up([(races.ALL[c]()[1], ROOT / f"assets/models/{c}.glb") for c in races.ALL], a[a.index("--sheet") + 1])


if __name__ == "__main__":
    main()
