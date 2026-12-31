"""Builds the Christmas collection: a pack.json schema 2 folder of look parts (ADR 0022).

    python tools/assets/build_collections.py

Writes source/packs/vox-christmas/: four worn items (a hat, a garland, a jumper, a candy cane),
three emotes, their small JSON files, and pack.json with every file pinned by size and SHA-256.
All shapes are original voxel builds in the project's style. Nothing here is signed; a collection
is submitted to the directory, where a moderator approves its hash.
"""
import hashlib, io, json, math, struct, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_animals as B
from humanoid.body import PARENT as RIG  # noqa: E402
from build_animals import Vox, WHITE
from build_roasted import write_prop
from build_wardrobe import ring

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "source/packs/vox-christmas"
RED, RED_D, GREEN, GREEN_D, GOLD = (200, 40, 48), (150, 28, 36), (46, 130, 70), (30, 96, 52), (240, 196, 60)


def festive_hat():
    """A floppy red hat with a white band and a gold bobble, leaning back."""
    v = Vox()
    ring(v, 7, 0, 0, 2, WHITE)
    for y in range(2, 10):
        r = 5.4 * (1 - (y - 2) / 10) + 0.8
        ring(v, r, 0, y, y + 1, RED if y % 3 else RED_D, cx=-0.45 * (y - 2), cz=0)
    v.box(-6, -3, 8, 11, -1, 2, GOLD)
    return v


def garland():
    """A green rope of leaves round the neck with red and gold baubles."""
    v = Vox()
    ring(v, 7.5, 5.5, 0, 2, GREEN)
    ring(v, 7.5, 6.3, 2, 3, GREEN_D)
    for i, c in enumerate([RED, GOLD, RED, GOLD, RED, GOLD, RED, GOLD]):
        a = i * math.tau / 8
        x, z = int(round(6.6 * math.cos(a))), int(round(6.6 * math.sin(a)))
        v.box(x, x + 2, -1, 1, z, z + 2, c)
    return v


def jumper():
    """A red knitted jumper with a white hem and a green stripe, over the hips and chest."""
    v = Vox()
    v.box(-5, 5, 0, 7, -3, 3, RED)
    v.box(-5, 5, 0, 1, -3, 3, WHITE)
    v.box(-5, 5, 3, 4, -3, 3, GREEN)
    v.box(-7, -5, 3, 7, -2, 2, RED).box(5, 7, 3, 7, -2, 2, RED)
    return v


def candy_cane():
    """A red and white striped cane to hold."""
    v = Vox()
    for y in range(0, 9):
        v.box(-1, 1, y, y + 1, -1, 1, RED if (y // 2) % 2 == 0 else WHITE)
    v.box(-1, 3, 9, 10, -1, 1, WHITE).box(2, 4, 8, 9, -1, 1, RED)
    return v


ITEMS = [
    ("festive-hat", "a festive hat", "hat", festive_hat, "Head", (0.0, 0.6, 0.0)),
    ("garland", "a holly garland", "neck", garland, "Head", (0.0, 0.02, 0.0)),
    ("jumper", "a knitted jumper", "body", jumper, "Chest", (0.0, -0.2, 0.0)),
    ("candy-cane", "a candy cane", "hand", candy_cane, "Hand_R", (0.0, -0.1, 0.05)),
]


def quat(axis, deg):
    h = math.radians(deg) / 2
    s = math.sin(h)
    return [axis[0] * s, axis[1] * s, axis[2] * s, math.cos(h)]


# the whole skeleton, joint under joint: a clip finds a character's parts by their path from the root
PARENT = {"Rig": "Character", **RIG}
BONES = ["Character", *PARENT]


def emote_glb(clip, tracks):
    """tracks: {bone: [(time, rotation quaternion)]}. One animation named `clip`, rotations only."""
    nodes = [{"name": b} for b in BONES]
    for b, p in PARENT.items():
        nodes[BONES.index(p)].setdefault("children", []).append(BONES.index(b))
    binary = bytearray()
    views, accessors, samplers, channels = [], [], [], []

    def add(data, count, kind):
        while len(binary) % 4:
            binary.append(0)
        views.append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(data)})
        binary.extend(data)
        accessors.append({"bufferView": len(views) - 1, "componentType": 5126, "count": count, "type": kind})
        return len(accessors) - 1

    for bone, keys in tracks.items():
        t = add(b"".join(struct.pack("<f", k[0]) for k in keys), len(keys), "SCALAR")
        r = add(b"".join(struct.pack("<4f", *k[1]) for k in keys), len(keys), "VEC4")
        samplers.append({"input": t, "output": r, "interpolation": "LINEAR"})
        channels.append({"sampler": len(samplers) - 1, "target": {"node": BONES.index(bone), "path": "rotation"}})
    while len(binary) % 4:
        binary.append(0)
    doc = {"asset": {"version": "2.0", "generator": "vox build_collections.py"}, "scene": 0, "scenes": [{"nodes": [0]}],
           "nodes": nodes, "bufferViews": views, "accessors": accessors, "buffers": [{"byteLength": len(binary)}],
           "animations": [{"name": clip, "samplers": samplers, "channels": channels}]}
    js = json.dumps(doc, separators=(",", ":")).encode()
    while len(js) % 4:
        js += b" "
    total = 12 + 8 + len(js) + 8 + len(binary)
    return (struct.pack("<III", 0x46546C67, 2, total) + struct.pack("<II", len(js), 0x4E4F534A) + js
            + struct.pack("<II", len(binary), 0x004E4942) + bytes(binary))


X, Z, Y = (1, 0, 0), (0, 0, 1), (0, 1, 0)
ID = [0, 0, 0, 1]


def loop(rots, period):
    """Evenly spaced keys over `period` seconds, the last key equal to the first."""
    n = len(rots)
    keys = [(period * i / n, r) for i, r in enumerate(rots)]
    return keys + [(period, rots[0])]


def jingle():
    # shake the hips and swing both arms for two seconds
    return {
        "Hips": loop([quat(Z, 8), ID, quat(Z, -8), ID], 0.5) + [(k[0] + 0.5, k[1]) for k in loop([quat(Z, 8), ID, quat(Z, -8), ID], 0.5)][1:],
        "UpperArm_L": [(0, ID), (0.5, quat(Z, -140)), (1.0, quat(Z, -60)), (1.5, quat(Z, -140)), (2.0, ID)],
        "UpperArm_R": [(0, ID), (0.5, quat(Z, 140)), (1.0, quat(Z, 60)), (1.5, quat(Z, 140)), (2.0, ID)],
    }


def cheer():
    return {
        "UpperArm_L": [(0, ID), (0.4, quat(Z, -170)), (1.2, quat(Z, -170)), (1.6, ID)],
        "UpperArm_R": [(0, ID), (0.4, quat(Z, 170)), (1.2, quat(Z, 170)), (1.6, ID)],
        "Head": [(0, ID), (0.4, quat(X, -15)), (1.2, quat(X, -15)), (1.6, ID)],
    }


def carol():
    # a slow sway with the head lifted, singing
    return {
        "Hips": [(0, ID), (1.0, quat(Z, 5)), (2.0, ID), (3.0, quat(Z, -5)), (4.0, ID)],
        "Head": [(0, ID), (0.6, quat(X, -22)), (3.4, quat(X, -22)), (4.0, ID)],
        "UpperArm_L": [(0, ID), (0.6, quat(X, -50)), (3.4, quat(X, -50)), (4.0, ID)],
        "UpperArm_R": [(0, ID), (0.6, quat(X, -50)), (3.4, quat(X, -50)), (4.0, ID)],
    }


EMOTES = [("jingle", "Jingle", jingle), ("cheer", "Cheer", cheer), ("carol", "Carol", carol)]


def main():
    from PIL import Image
    j0, bin0 = B.load_glb(B.TEMPLATE)
    iv = j0["bufferViews"][j0["images"][0]["bufferView"]]
    pal_img = Image.open(io.BytesIO(bin0[iv.get("byteOffset", 0):iv.get("byteOffset", 0) + iv["byteLength"]]))
    for sub in ("wardrobe", "emotes"):
        (OUT / "look" / sub).mkdir(parents=True, exist_ok=True)
    (ROOT / "source/vox/props/christmas").mkdir(parents=True, exist_ok=True)
    items = []
    for id_, label, slot, fn, parent, off in ITEMS:
        name = id_.replace("-", "_")
        write_prop({"name": name, "vox": fn(), "off": (0, 0, 0)}, OUT / f"look/wardrobe/{name}.glb", ROOT / f"source/vox/props/christmas/{name}.vox", pal_img)
        items.append({"id": id_, "label": label, "slot": slot, "file": f"look/wardrobe/{name}.glb", "parent": parent, "offset": list(off), "scale": 1.0})
    (OUT / "look/wardrobe/items.json").write_text(json.dumps({"items": items}, indent=1) + "\n")
    emotes = []
    for id_, label, fn in EMOTES:
        (OUT / f"look/emotes/{id_}.glb").write_bytes(emote_glb(id_, fn()))
        emotes.append({"id": id_, "label": label, "file": f"look/emotes/{id_}.glb", "clip": id_})
    (OUT / "look/emotes/emotes.json").write_text(json.dumps({"emotes": emotes}, indent=1) + "\n")
    files = []
    for p in sorted(OUT.rglob("*")):
        if p.is_file() and p.name != "pack.json":
            b = p.read_bytes()
            files.append({"path": p.relative_to(OUT).as_posix(), "sha256": hashlib.sha256(b).hexdigest(), "size": len(b)})
    manifest = {"schema": 2, "id": "vox-christmas", "version": "1.0.0", "name": "Christmas", "season": "christmas",
                "protocol": {"min": 23, "max": 23}, "files": files}
    (OUT / "pack.json").write_text(json.dumps(manifest, indent=1) + "\n")
    print(f"{len(items)} items, {len(emotes)} emotes, {len(files)} files in {OUT}")


if __name__ == "__main__":
    main()
