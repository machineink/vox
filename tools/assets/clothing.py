"""Clothing on the shared block rig: painting a body's parts (shirt, trousers, shoes, gloves, the
torso's front and back, a collar) and small voxel shapes (a disc). Used by the cat family
(build_cats.py), whose outfits are written with these, and by the wearable outfits cut from them
for every body shape (build_outfits.py).
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from build_animals import Vox  # noqa: E402


def disc(r, y0, y1, c, hollow=None, cx=0.0, cz=0.0):
    """a flat cylinder round the y axis, centred half a voxel off the grid; `hollow` cuts its middle"""
    v = Vox()
    R_ = int(r) + 1
    for x in range(-R_ - 1, R_ + 1):
        for z in range(-R_ - 1, R_ + 1):
            d = (x + 0.5 - cx) ** 2 + (z + 0.5 - cz) ** 2
            if d <= r * r and (hollow is None or d > hollow * hollow):
                for y in range(y0, y1):
                    v.v[(x, y, z)] = c
    return v


def add(v, *others):
    for o in others:
        v.v.update(o.v)
    return v


# ------------------------------------------------------------------------------- clothing helpers
def shirt(p, c, sleeves="long", y0=2):
    p["Hips"].paint(lambda x, y, z: y >= y0, c)
    for s in ("L", "R"):
        if sleeves in ("long", "short"):
            p[f"UpperArm_{s}"].paint(lambda *_: True, c)
        if sleeves == "long":
            p[f"LowerArm_{s}"].paint(lambda x, y, z: y > -4, c)


def pants(p, c, shorts=False, y1=2):
    p["Hips"].paint(lambda x, y, z: y < y1, c)
    for s in ("L", "R"):
        p[f"UpperLeg_{s}"].paint(lambda *_: True, c)
        if not shorts:
            p[f"LowerLeg_{s}"].paint(lambda x, y, z: y > -5, c)


def shoes(p, c):
    for s in ("L", "R"):
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y <= -5, c)


def gloves(p, c):
    for s in ("L", "R"):
        p[f"LowerArm_{s}"].paint(lambda x, y, z: y <= -4, c)
    p["_hand"] = c


def front(p, pred, c):
    """paint the torso's front face where pred(x, y)"""
    p["Hips"].paint(lambda x, y, z: z == 3 and pred(x, y), c)


def back(p, pred, c):
    p["Hips"].paint(lambda x, y, z: z == -3 and pred(x, y), c)


def collar(p, c, bell=None):
    p["Hips"].box(-5, 5, 10, 11, -3, 4, c)
    if bell:
        p["Hips"].box(-1, 1, 8, 10, 4, 5, bell)
