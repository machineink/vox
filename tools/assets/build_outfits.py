#!/usr/bin/env python3
"""Wearable outfits: the cat family's 24 outfits cut out as clothes any character can wear, fitted
to each body shape (docs/design/wearable-outfits.md, section 4).

An outfit is the `outfit_<name>` function of build_cats.py run on a bare body of each shape
(standard, wide, peanut): every voxel it paints or adds is the outfit. What it puts on the head
becomes a hat (or a face piece), placed by head fit like the other hats. The rest is one layer per
joint, grown 0.6 voxel outwards so it covers the body it sits on, written as one GLB per outfit and
shape with one scene per joint (in `humanoid.carry.ORDER`; an empty scene where the outfit
has nothing).

    python3 tools/assets/build_outfits.py            # every outfit: assets/props/outfits/, data/wardrobe.json, data/body_fit.json
    python3 tools/assets/build_outfits.py --sheet    # also the review sheet: docs/avatar/outfits-sheet.png

Writes:
    assets/props/outfits/<name>/<shape>.glb    the body layers
    assets/props/outfits/<name>/hat.glb        the head part as a hat (if any)
    assets/props/outfits/<name>/face.glb       ... or as a face piece
    source/vox/props/outfits/<name>/<shape>.vox
    data/body_fit.json                         model file -> body shape, measured from assets/models
    data/wardrobe.json                         its outfit items replaced (the others kept as they are)
"""
import copy
import io
import json
import struct
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_animals as B  # noqa: E402
import build_cats as C  # noqa: E402
import build_roasted as R  # noqa: E402
from build_animals import Vox, V, JOINTS, OFFSETS  # noqa: E402
from humanoid import carry  # noqa: E402
from humanoid.races import ALL as RACES  # noqa: E402

ROOT = B.ROOT
SHAPES = ("standard", "wide", "peanut")
# a colour no outfit uses: what is still this colour after an outfit ran is bare body
MARK = (1, 2, 3)
# how far a layer stands off the body, in voxels on each side (no z-fighting, still a voxel look)
GROW = 0.6
# the head the cat outfits were made on is 14 voxels wide; hats are made for a 0.62 m head
# (`wardrobe::REFERENCE_WIDTH`), so the head's parts shrink by this much
HEAD_SCALE = 0.62 / (14 * V)
# the cat's head top and the front of its face, in voxels from the Head joint (head_base(top=10))
HEAD_TOP, FACE_Z, EYE_Y = 10, 6, 5

# id, what it is called, outfit function. The ids are the outfit's own; worn ids are
# `outfit_<id>` (body), `<id>_hat`, `<id>_face`.
OUTFITS = [
    ("chef", "chef's whites", "a chef's toque", C.outfit_chef),
    ("wizard", "a wizard's robe", "a wizard's hat", C.outfit_wizard),
    ("astronaut", "a spacesuit", "a bubble helmet", C.outfit_astronaut),
    ("pirate", "pirate's garb", "a pirate's bandana", C.outfit_pirate),
    ("knight", "a knight's armour", "an open helm", C.outfit_knight),
    ("detective", "a trench coat", "a deerstalker", C.outfit_detective),
    ("ninja", "a ninja suit", "a ninja's headband", C.outfit_ninja),
    ("royal", "a royal robe", "a jewelled crown", C.outfit_royal),
    ("sailor", "a sailor suit", "a sailor's cap", C.outfit_sailor),
    ("firefighter", "turnout gear", "a fire helmet", C.outfit_firefighter),
    ("barista", "a barista's apron", "a knit cap", C.outfit_barista),
    ("rockstar", "a leather jacket", "rock star shades", C.outfit_rockstar),
    ("dj", "a hoodie", "big headphones", C.outfit_dj),
    ("gardener", "overalls", "a straw sun hat", C.outfit_gardener),
    ("painter", "a painter's smock", "a beret", C.outfit_painter),
    ("scientist", "a lab coat", "goggles", C.outfit_scientist),
    ("cowboy", "a cowhand's waistcoat", "a cowhand's hat", C.outfit_cowboy),
    ("ballerina", "a tutu", "a silver tiara", C.outfit_ballerina),
    ("hero", "a super suit", "a domino mask", C.outfit_hero),
    ("lucky", "a lucky bib and bell", "red-lined ears", C.outfit_lucky),
    ("explorer", "an explorer's kit", "a pith helmet", C.outfit_explorer),
    ("sweater", "a cosy jumper", None, C.outfit_sweater),
    ("office", "a shirt and tie", "black-rimmed glasses", C.outfit_office),
    ("pajamas", "pyjamas", "a nightcap", C.outfit_pajamas),
]


# ---------------------------------------------------------------------------------- bare bodies
def bare(shape):
    """A body of `shape` in MARK: the parts an outfit paints, with the cat's head."""
    if shape == "peanut":
        p = R.base()
        for nm, vox in p.items():
            if isinstance(vox, Vox):
                vox.paint(lambda *_: True, MARK)
    else:
        p = B.standard_body(MARK, lambda t: None, lambda *a: None, lambda *a: None, MARK)
        if shape == "wide":
            p["Hips"] = Vox().box(-6, 6, 0, 11, -3, 4, MARK)   # wider, not deeper: front() paints z == 3
    p["Head"] = B.head_base(MARK, top=HEAD_TOP)
    p["_hand"] = MARK
    return p


def layers(fn, shape):
    """The outfit's voxels per part on `shape`: every voxel that is new or not MARK any more."""
    p = bare(shape)
    before = copy.deepcopy(p)
    fn(p)
    out = {}
    for nm in JOINTS:
        b = before[nm].v
        vox = Vox()
        vox.v = {k: c for k, c in p[nm].v.items() if b.get(k) != c and c != MARK}
        out[nm] = vox
    return out, before


def box_of(vox):
    ks = np.array(list(vox.v), "f4")
    return ks.min(axis=0), ks.max(axis=0) + 1


# --------------------------------------------------------------------------------------- meshes
def mesh(vox, pal, off=(0, 0, 0), grow_from=None, shift=(0, 0, 0), scale=1.0):
    """The primitives of one voxel layer, in metres. `grow_from` (the bare part's voxel box) grows
    the layer outwards from that box's middle by GROW voxels a side."""
    prims = []
    for tr in (False, True):
        p, n, u, ix = B.mesh_vox(vox, pal, tr)
        if not len(p):
            continue
        p = p + np.array(off, "f4") * V
        if grow_from is not None:
            lo, hi = grow_from
            lo, hi = (lo + np.array(off)) * V, (hi + np.array(off)) * V
            mid, size = (lo + hi) / 2, np.maximum(hi - lo, V)
            p = mid + (p - mid) * ((size + 2 * GROW * V) / size)
        p = (p + np.array(shift, "f4") * V) * scale
        prims.append((p.astype("f4"), n, u, ix, 1 if tr else 0))
    return prims


def write_glb(path, scenes, pal, name):
    """`scenes`: one list of primitives per scene (empty: an empty scene), one node and mesh each."""
    out = B.Out()
    nodes, meshes, sc = [], [], []
    for i, prims in enumerate(scenes):
        if not prims:
            sc.append({"name": carry.ORDER[i] if len(scenes) == len(carry.ORDER) else name, "nodes": []})
            continue
        ps = []
        for p, n, u, ix, mat in prims:
            a = {"POSITION": out.acc(p, "VEC3", target=34962, minmax=True), "NORMAL": out.acc(n, "VEC3", target=34962), "TEXCOORD_0": out.acc(u, "VEC2", target=34962)}
            ps.append({"attributes": a, "indices": out.acc(ix, "SCALAR", 5125, target=34963), "material": mat})
        label = carry.ORDER[i] if len(scenes) == len(carry.ORDER) else name
        meshes.append({"name": f"{name}_{label}", "primitives": ps})
        nodes.append({"name": f"{name}_{label}", "mesh": len(meshes) - 1})
        sc.append({"name": label, "nodes": [len(nodes) - 1]})
    buf = io.BytesIO()
    pal.img.save(buf, "PNG")
    iv = out.view(buf.getvalue())
    mats = [{"name": "Voxel", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0.0, "roughnessFactor": 0.85}},
            {"name": "VoxelTranslucent", "alphaMode": "BLEND", "doubleSided": True,
             "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "baseColorFactor": [1, 1, 1, 0.5], "metallicFactor": 0.0, "roughnessFactor": 0.3}}]
    j = {"asset": {"version": "2.0", "generator": "vox build_outfits.py"}, "scene": 0, "scenes": sc, "nodes": nodes, "meshes": meshes,
         "materials": mats, "textures": [{"sampler": 0, "source": 0}],
         "samplers": [{"magFilter": 9728, "minFilter": 9728, "wrapS": 33071, "wrapT": 33071}],
         "images": [{"bufferView": iv, "mimeType": "image/png", "name": "palette"}]}
    if not any(pr["material"] == 1 for m in meshes for pr in m["primitives"]):
        j["materials"] = mats[:1]
    j["accessors"], j["bufferViews"] = out.accs, out.views
    while len(out.bin) % 4:
        out.bin.append(0)
    j["buffers"] = [{"byteLength": len(out.bin)}]
    js = json.dumps(j, separators=(",", ":")).encode()
    while len(js) % 4:
        js += b" "
    glb = struct.pack("<III", 0x46546C67, 2, 28 + len(js) + len(out.bin)) + struct.pack("<II", len(js), 0x4E4F534A) + js + struct.pack("<II", len(out.bin), 0x004E4942) + bytes(out.bin)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(glb)
    return len(glb)


# ------------------------------------------------------------------------------------ the outfit
# outfits whose head layer is a hat and a face piece apart: below this height (voxels from the
# Head joint) is the face piece, placed at the eyes; the rest is the hat
FACE_BELOW = {"pirate": 8, "ninja": 8}
FACE_LABELS = {"pirate": "an eyepatch", "ninja": "a ninja's mask"}


def head_parts(oid, head):
    """The head's layer split: a hat if any of it reaches the head's top, else a face piece; the
    outfits in FACE_BELOW give both."""
    if not head.v:
        return None, None
    if oid in FACE_BELOW:
        hat, face = Vox(), Vox()
        for k, c in head.v.items():
            (face if k[1] < FACE_BELOW[oid] else hat).v[k] = c
        return (hat if hat.v else None), (face if face.v else None)
    if max(k[1] for k in head.v) >= HEAD_TOP - 1:
        return head, None
    return None, head


def build_one(oid, fn, pal_img):
    """Writes one outfit's files; returns its wardrobe items' extra fields."""
    out = ROOT / "assets/props/outfits" / oid
    src = ROOT / "source/vox/props/outfits" / oid
    files, sizes, hat, face = {}, {}, None, None
    for shape in SHAPES:
        pal = B.Palette(pal_img)
        lay, before = layers(fn, shape)
        # written as ten parts, worn on fifteen joints
        worn, body = carry.parts(lay, core=False), carry.parts(before, core=False)
        scenes = []
        for nm in carry.ORDER:
            if nm == "Head" or not worn[nm].v:
                scenes.append([])
                continue
            off = OFFSETS.get(nm, (0, 0, 0))
            scenes.append(mesh(worn[nm], pal, off, grow_from=box_of(body[nm])))
        src.mkdir(parents=True, exist_ok=True)
        rel = f"props/outfits/{oid}/{shape}.glb"
        sizes[shape] = write_glb(ROOT / "assets" / rel, scenes, pal, f"outfit_{oid}")
        files[shape] = rel
        B.write_vox(dict(parts={nm: lay[nm] for nm in JOINTS if nm != "Head" and lay[nm].v}, tail_at=None), (src / f"{shape}.vox"))
        if shape == "standard":
            hat, face = head_parts(oid, lay["Head"])
    extra = {}
    for kind, vox, shift in (("hat", hat, (0, -HEAD_TOP, 0)), ("face", face, (0, -EYE_Y, -FACE_Z))):
        if vox is None:
            continue
        pal = B.Palette(pal_img)
        rel = f"props/outfits/{oid}/{kind}.glb"
        write_glb(ROOT / "assets" / rel, [mesh(vox, pal, shift=shift, scale=HEAD_SCALE)], pal, f"{oid}_{kind}")
        B.write_vox(dict(parts={"Hips": vox}, tail_at=None), src / f"{kind}.vox")
        extra[kind] = rel
    return files, extra, sizes


# ---------------------------------------------------------------------------------- body shapes
def measure(path):
    """A model's body shape from its parts' bounds: thin legs are the peanut's, a torso 12 voxels
    wide or more is wide, else standard."""
    j, _ = B.load_glb(path)
    names = {n.get("name"): n for n in j["nodes"]}

    def width(nm):
        n = names.get(nm)
        if not n or "mesh" not in n:
            return None
        a = j["accessors"][j["meshes"][n["mesh"]]["primitives"][0]["attributes"]["POSITION"]]
        return round((a["max"][0] - a["min"][0]) / V)

    # a race says which body it has (build_races.py), and wears the standard cut stretched to it
    said = next((n["extras"].get("body") for n in j["nodes"] if n.get("name") == "Character" and "extras" in n), None)
    if said and said not in SHAPES:
        return said
    if f"{path.stem}" in RACES:
        return "standard"
    leg, torso = width("UpperLeg_L"), max(filter(None, (width("Hips"), width("Chest"))), default=None)
    if leg is None or torso is None:
        return None
    if leg < 3:
        return "peanut"
    return "wide" if torso >= 12 else "standard"


def body_fit():
    fit = {}
    for p in sorted((ROOT / "assets/models").glob("*.glb")):
        if p.stem.startswith("cat"):
            fit[p.name] = "standard"   # the cats are coats on the standard body (cat_body)
            continue
        s = measure(p)
        if s:
            fit[p.name] = s
    return fit


# ------------------------------------------------------------------------------- review sheet
def render_front(parts, back=False, px=4):
    """A flat picture of voxel parts placed at their joints, from the front (or the back)."""
    from PIL import Image
    pts = []
    for nm, vox in parts.items():
        base = B.JOINT_POS.get(nm, (0, 0, 0))
        off = OFFSETS.get(nm, (0, 0, 0))
        for (x, y, z), c in vox.v.items():
            X, Y, Z = x + off[0] + base[0] / V, y + base[1] / V, z + off[2] + base[2] / V
            pts.append((X, Y, Z, c))
    W, H = 34, 46
    img = Image.new("RGB", (W * px, H * px), (20, 24, 36))
    depth = {}
    for X, Y, Z, c in pts:
        sx = int(round((-X if back else X) + W / 2))
        sy = int(round(H - 2 - Y))
        d = -Z if back else Z
        if 0 <= sx < W and 0 <= sy < H and d >= depth.get((sx, sy), -1e9):
            depth[(sx, sy)] = d
            col = tuple(c[:3])
            if col == MARK:
                col = (150, 150, 160)
            for i in range(px):
                for k in range(px):
                    img.putpixel((sx * px + i, sy * px + k), col)
    return img


def sheet():
    from PIL import Image, ImageDraw
    cols = [(s, b) for s in SHAPES for b in (False, True)]
    tile_w, tile_h = 34 * 4, 46 * 4
    img = Image.new("RGB", (160 + tile_w * len(cols), 24 + tile_h * len(OUTFITS)), (12, 16, 28))
    d = ImageDraw.Draw(img)
    for ci, (s, b) in enumerate(cols):
        d.text((160 + ci * tile_w + 6, 6), f"{s} {'back' if b else 'front'}", fill=(230, 230, 230))
    for ri, (oid, label, _, fn) in enumerate(OUTFITS):
        d.text((6, 24 + ri * tile_h + tile_h // 2), oid, fill=(230, 230, 230))
        for ci, (s, b) in enumerate(cols):
            p = bare(s)
            fn(p)
            parts = {nm: p[nm] for nm in JOINTS}
            img.paste(render_front(parts, back=b), (160 + ci * tile_w, 24 + ri * tile_h))
    out = ROOT / "docs/avatar/outfits-sheet.png"
    img.save(out)
    print("wrote", out.relative_to(ROOT))


# ------------------------------------------------------------------------------------------ main
def main():
    from PIL import Image
    j0, bin0 = B.load_glb(B.TEMPLATE)
    iv = j0["bufferViews"][j0["images"][0]["bufferView"]]
    pal_img = Image.open(io.BytesIO(bin0[iv.get("byteOffset", 0):iv.get("byteOffset", 0) + iv["byteLength"]]))
    items = []
    for oid, label, head_label, fn in OUTFITS:
        files, extra, sizes = build_one(oid, fn, pal_img)
        assert head_label or not extra, f"{oid}: its head piece needs a label"
        body = {"id": f"outfit_{oid}", "label": label, "slot": "body", "file": files["standard"], "files": files, "set": []}
        items.append(body)
        if "hat" in extra:
            items.append({"id": f"{oid}_hat", "label": head_label, "slot": "hat", "file": extra["hat"]})
            body["set"].append(f"{oid}_hat")
        if "face" in extra:
            items.append({"id": f"{oid}_face", "label": FACE_LABELS.get(oid, head_label), "slot": "face", "file": extra["face"]})
            body["set"].append(f"{oid}_face")
        print(f"{oid:12} {' '.join(f'{s} {n // 1024} KB' for s, n in sizes.items())}  {', '.join(extra) or 'body only'}")
    # data/wardrobe.json: the outfit items replaced, every other item kept in its place
    wpath = ROOT / "data/wardrobe.json"
    w = json.loads(wpath.read_text())
    ours = {i["id"] for i in items}
    kept = [i for i in w["items"] if i["id"] not in ours and not i.get("file", "").startswith("props/outfits/")]
    w["items"] = kept + items
    wpath.write_text(json.dumps(w, indent=1) + "\n")
    fit = body_fit()
    (ROOT / "data/body_fit.json").write_text(json.dumps(fit, indent=1) + "\n")
    print(f"{len(OUTFITS)} outfits, {len(items)} wardrobe items; body fit for {len(fit)} models "
          f"({sum(1 for s in fit.values() if s == 'wide')} wide, {sum(1 for s in fit.values() if s == 'peanut')} peanut)")
    if "--sheet" in sys.argv:
        sheet()


if __name__ == "__main__":
    main()
