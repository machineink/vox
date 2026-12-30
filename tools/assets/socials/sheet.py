"""A contact sheet of the moves: each at five moments, drawn on a real character's blocks."""
import numpy as np
from PIL import Image, ImageDraw

import build_animals as B
from . import pose

W, H, PER_ROW = 118, 150, 3
LIGHT = np.array([0.35, 0.8, 0.5])
PARENT = {"Head": "Hips", "Tail": "Hips", **{f"Upper{l}_{s}": "Hips" for l in ("Arm", "Leg") for s in "LR"},
          **{f"Lower{l}_{s}": f"Upper{l}_{s}" for l in ("Arm", "Leg") for s in "LR"}}


def parts(path):
    """node -> [(corners, colour)], and node -> (parent, place)."""
    j, b = B.load_glb(path)
    from io import BytesIO
    iv = j["bufferViews"][j["images"][0]["bufferView"]]
    pal = Image.open(BytesIO(b[iv.get("byteOffset", 0):iv.get("byteOffset", 0) + iv["byteLength"]])).convert("RGB")
    up = {c: n["name"] for n in j["nodes"] for c in n.get("children", [])}
    out, where = {}, {}
    for i, n in enumerate(j["nodes"]):
        where[n["name"]] = (up.get(i), np.array(n.get("translation") or (0, 0, 0), float))
        if "mesh" not in n or n["name"].startswith(("prop_", "Head_bare", "paint", "horns", "vest")):
            continue
        quads = []
        for pr in j["meshes"][n["mesh"]]["primitives"]:
            p = B.read_acc(j, b, pr["attributes"]["POSITION"])
            u = B.read_acc(j, b, pr["attributes"]["TEXCOORD_0"])
            ix = B.read_acc(j, b, pr["indices"]).ravel().astype(int).reshape(-1, 3)
            for t in ix:
                c = pal.getpixel((min(pal.width - 1, int(u[t[0]][0] * pal.width)), min(pal.height - 1, int(u[t[0]][1] * pal.height))))
                quads.append((p[t], np.array(c, float)))
        out[n["name"]] = quads
    return out, where


def draw(model, turns, at, shown, view=28):
    out, where = model
    cam = pose.rot((1, 0, 0), 8) @ pose.rot((0, 1, 0), -view)
    im = Image.new("RGB", (W, H), (44, 48, 58))
    d = ImageDraw.Draw(im)
    world = {}

    def frame(n):
        if n not in world:
            up, place = where[n]
            if n == "Hips":
                world[n] = (turns["Hips"], np.array(at))
            elif up in (None, "Character", "Rig"):
                world[n] = (np.eye(3), place)
            else:
                r, o = frame(up)
                world[n] = (r @ turns.get(n, np.eye(3)), o + r @ place)
        return world[n]

    def put(v):
        q = cam @ v
        return W / 2 + q[0] * 62, H - 22 - q[1] * 62

    d.polygon([put(np.array(c, float)) for c in ((-0.7, 0, -0.7), (0.7, 0, -0.7), (0.7, 0, 0.7), (-0.7, 0, 0.7))], fill=(60, 66, 78))
    faces = []
    for n, quads in out.items():
        if (n in B.FACE_PARTS or n in B.HIDDEN_PARTS) and n not in shown:
            continue
        r, o = frame(n)
        for p, c in quads:
            v = p @ r.T + o
            nrm = np.cross(v[1] - v[0], v[2] - v[0])
            nrm = nrm / (np.linalg.norm(nrm) + 1e-9)
            s = v @ cam.T
            if (cam @ nrm)[2] <= 0:
                continue
            faces.append((s[:, 2].mean() + (0.04 if n in B.FACE_PARTS else 0), v, c * (0.55 + 0.45 * max(0.0, float(nrm @ LIGHT)))))
    for _, v, c in sorted(faces, key=lambda f: f[0]):
        d.polygon([put(x) for x in v], fill=tuple(int(min(255, x)) for x in c))
    return im


def render(moves, frames, model_path, out):
    model = parts(model_path)
    cols, cell = 5, W * 5 + 8
    rows = (len(moves) + PER_ROW - 1) // PER_ROW
    sheet = Image.new("RGB", (cell * PER_ROW, (H + 16) * rows), (24, 26, 32))
    d = ImageDraw.Draw(sheet)
    for i, m in enumerate(moves):
        fr, end = frames(m)
        x0, y0 = (i % PER_ROW) * cell, (i // PER_ROW) * (H + 16)
        d.text((x0 + 4, y0 + 2), f"{m['name']}  ({m['group']}, {end:.1f} s{', loop' if m['loop'] else ''})", fill=(235, 235, 240))
        for c in range(cols):
            t, p = fr[round((c + 0.5) / cols * (len(fr) - 1))]
            at = lambda line: next(s for k, s in reversed(line) if k <= t + 1e-6)
            sheet.paste(draw(model, *pose.solve(p), at(m["face"]) | at(m["hands"])), (x0 + c * W, y0 + 15))
    sheet.save(out)
    print(out, sheet.size)
