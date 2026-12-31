"""Pictures of clips, drawn from the finished .glb files, so what is looked at is what the game gets."""
import io
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

import build_animals as B
from socials.pose import rot

ROOT = Path(__file__).resolve().parents[3]
W, H, SCALE, TIMES = 170, 200, 92, 5
LIGHT = np.array([0.35, 0.8, 0.5]) / np.linalg.norm([0.35, 0.8, 0.5])


def turn(q):
    x, y, z, w = np.asarray(q) / np.linalg.norm(q)
    return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])


class Model:
    def __init__(self, path, clips=None):
        self.j, self.b = B.load_glb(Path(path))
        self.up = {c: i for i, n in enumerate(self.j["nodes"]) for c in n.get("children", [])}
        iv = self.j["bufferViews"][self.j["images"][0]["bufferView"]]
        pal = np.array(Image.open(io.BytesIO(self.b[iv.get("byteOffset", 0):][:iv["byteLength"]])).convert("RGB"), float)
        self.mesh = {}
        for i, n in enumerate(self.j["nodes"]):
            if "mesh" in n:
                tris = []
                for pr in self.j["meshes"][n["mesh"]]["primitives"]:
                    p, u = (B.read_acc(self.j, self.b, pr["attributes"][k]) for k in ("POSITION", "TEXCOORD_0"))
                    ix = B.read_acc(self.j, self.b, pr["indices"]).ravel().astype(int).reshape(-1, 3)
                    uv = np.minimum((u[ix[:, 0]] * [pal.shape[1], pal.shape[0]]).astype(int), [pal.shape[1] - 1, pal.shape[0] - 1])
                    tris.append((p[ix], pal[uv[:, 1], uv[:, 0]]))
                self.mesh[i] = tuple(np.concatenate(x) for x in zip(*tris))
        self.clips = {}
        for j, b in [(self.j, self.b), *([B.load_glb(Path(clips))] if clips else [])]:
            for a in j["animations"]:
                ch = [(j["nodes"][c["target"]["node"]]["name"], c["target"]["path"], B.read_acc(j, b, a["samplers"][c["sampler"]]["input"]).ravel(), B.read_acc(j, b, a["samplers"][c["sampler"]]["output"]),
                       a["samplers"][c["sampler"]].get("interpolation") == "STEP") for c in a["channels"]]
                self.clips.setdefault(a["name"], (max(float(c[2][-1]) for c in ch), ch))

    def world(self, clip, t):
        """Node index -> (3x3, place)."""
        at = {i: [np.array(n.get("translation", (0, 0, 0)), float), n.get("rotation", (0, 0, 0, 1)), np.array(n.get("scale", (1, 1, 1)), float)] for i, n in enumerate(self.j["nodes"])}
        ids = {n["name"]: i for i, n in enumerate(self.j["nodes"])}
        for name, path, ts, vs, step in self.clips[clip][1]:
            if name not in ids:
                continue
            k = max(0, int(np.searchsorted(ts, t, "right")) - 1)
            v = vs[k]
            if not step and k + 1 < len(ts):
                v = v + (vs[k + 1] - v) * ((t - ts[k]) / max(1e-9, ts[k + 1] - ts[k]))
            at[ids[name]][("translation", "rotation", "scale").index(path)] = v
        done = {}

        def of(i):
            if i not in done:
                p, q, s = at[i]
                m = turn(q) * s
                if i in self.up:
                    pm, po = of(self.up[i])
                    done[i] = (pm @ m, po + pm @ p)
                else:
                    done[i] = (m, p)
            return done[i]
        return {i: of(i) for i in at}


def draw(model, clip, t, view=32):
    cam = rot((1, 0, 0), 9) @ rot((0, 1, 0), -view)
    img, depth = np.full((H, W, 3), (44.0, 48.0, 58.0)), np.full((H, W), -9.0)
    floor = np.array([[[-0.8, 0, -0.8], [0.8, 0, 0.8], [0.8, 0, -0.8]], [[-0.8, 0, -0.8], [-0.8, 0, 0.8], [0.8, 0, 0.8]]], float)
    todo = [(floor, np.array([[64.0, 70, 84]] * 2), True)]
    for i, (m, o) in model.world(clip, t).items():
        if i in model.mesh and np.abs(m).max() > 1e-3:
            tri, col = model.mesh[i]
            todo.append((tri @ m.T + o, col, False))
    for tri, col, flat in todo:
        nrm = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
        nrm /= np.linalg.norm(nrm, axis=1, keepdims=True) + 1e-12
        s = tri @ cam.T
        for q, c, n in zip(s, col, nrm):
            if not flat and (cam @ n)[2] <= 0:
                continue
            x, y, z = W / 2 + q[:, 0] * SCALE, H - 26 - q[:, 1] * SCALE, q[:, 2]
            x0, x1, y0, y1 = max(0, int(x.min())), min(W - 1, int(x.max()) + 1), max(0, int(y.min())), min(H - 1, int(y.max()) + 1)
            area = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0])
            if x1 < x0 or y1 < y0 or abs(area) < 1e-6:
                continue
            gx, gy = np.meshgrid(np.arange(x0, x1 + 1) + 0.5, np.arange(y0, y1 + 1) + 0.5)
            b = ((gx - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (gy - y[0])) / area
            g = ((x[1] - x[0]) * (gy - y[0]) - (gx - x[0]) * (y[1] - y[0])) / area
            zz = z[0] + b * (z[1] - z[0]) + g * (z[2] - z[0])
            on = (b >= -1e-6) & (g >= -1e-6) & (b + g <= 1 + 1e-6) & (zz > depth[y0:y1 + 1, x0:x1 + 1])
            depth[y0:y1 + 1, x0:x1 + 1][on] = zz[on]
            img[y0:y1 + 1, x0:x1 + 1][on] = c * (1.0 if flat else 0.55 + 0.45 * max(0.0, float(n @ LIGHT)))
    return Image.fromarray(np.clip(img, 0, 255).astype("u1"))


def compare(out, view=32):
    v = ROOT / "assets/models"
    old = Model(v / "blue.glb", ROOT / "assets/emotes/socials.glb")
    who = [("Blue today (10 joints)", old), ("Blue, 15 joints", Model(v / "variants/humanoid_blue.glb")), ("Dwarf, 15 joints", Model(v / "variants/humanoid_dwarf.glb"))]
    rows = [("Walk", "Walk"), ("Bow", "Bow"), ("Facepalm", "Facepalm"), ("Kneel", "Kneel"), ("Overhead smash", "Sword swing")]
    pic = Image.new("RGB", (3 * (TIMES * W + 10), len(rows) * (H + 18)), (24, 26, 32))
    d = ImageDraw.Draw(pic)
    for r, names in enumerate(rows):
        for c, (label, m) in enumerate(who):
            clip = names[0] if c == 0 else names[1]
            end = m.clips[clip][0]
            d.text((c * (TIMES * W + 10) + 4, r * (H + 18) + 3), f"{label}: {clip}", fill=(235, 235, 240))
            for k in range(TIMES):
                pic.paste(draw(m, clip, end * (k + 0.5) / TIMES, view), (c * (TIMES * W + 10) + k * W, r * (H + 18) + 17))
    pic.save(out)
    print(out, pic.size)


def clips(model, extra, names, out, per_row=3):
    """A sheet of clips, five moments of each."""
    m = Model(model, extra)
    cell = TIMES * W + 8
    pic = Image.new("RGB", (cell * per_row, (H + 16) * ((len(names) + per_row - 1) // per_row)), (24, 26, 32))
    d = ImageDraw.Draw(pic)
    for i, n in enumerate(names):
        x, y = i % per_row * cell, i // per_row * (H + 16)
        end = m.clips[n][0]
        d.text((x + 4, y + 2), f"{n}  ({end:.1f} s)", fill=(235, 235, 240))
        for k in range(TIMES):
            pic.paste(draw(m, n, end * (k + 0.5) / TIMES), (x + k * W, y + 15))
    pic.save(out)
    print(out, pic.size)


def line_up(who, out, clip="Idle", t=0.3, view=26, per_row=7):
    """Everyone, standing, to one scale. `who`: [(name, model)]."""
    global W, H, SCALE
    keep = W, H, SCALE
    W, H, SCALE = 480, 620, 210
    pic = Image.new("RGB", (240 * per_row, 330 * ((len(who) + per_row - 1) // per_row)), (24, 26, 32))
    d = ImageDraw.Draw(pic)
    for i, (name, path) in enumerate(who):
        m = Model(path)
        x, y = i % per_row * 240, i // per_row * 330
        pic.paste(draw(m, clip if clip in m.clips else list(m.clips)[-1], t if clip in m.clips else t * m.clips[list(m.clips)[-1]][0], view).resize((240, 310), Image.LANCZOS), (x, y))
        d.text((x + 120, y + 320), name if clip in m.clips else f"{name}: {list(m.clips)[-1]}", fill="white", anchor="mm")
    W, H, SCALE = keep
    pic.save(out)
    print(out, pic.size)
