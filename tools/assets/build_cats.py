#!/usr/bin/env python3
"""The cat family: the classic grey tabby and twenty-four more cats, each its own coat, on the shared
block rig. Their outfits are wearables any character can put on (build_outfits.py); each cat
keeps the two emotes of the outfit it was first made in. The rig is shared, so the 100 body clips
and 24 face clips work on every cat.

Every cat carries the same cat props (a can of tuna, a fish, a ball of yarn, a cardboard box, a
laser dot and a catnip mouse) and plays the same six cat emotes with them (Tuna snack, Catch a
fish, Yarn ball, If I fits, Laser chase, Catnip). Each outfit adds two emotes of its own with its
own props, so a cat has eight own clips (the most an avatar has; F9-F12 play the first four).

    python3 tools/assets/build_cats.py               # every cat: assets/models/cat*.glb, source/vox/...
    python3 tools/assets/build_cats.py cat_chef      # just one
    python3 tools/assets/build_cats.py --props       # also the cat props alone (assets/props/cats/), for the wardrobe

All designs are original: ordinary coats and costumes, no characters from anywhere else.
"""
import copy
import io
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_animals as B  # noqa: E402
import build_roasted as R  # noqa: E402
from build_animals import Vox, standard_body, env, osc, face, WHITE, BLACK, GRIP, ball  # noqa: E402
from build_roasted import walk, kneel, both_knees, merge, prop  # noqa: E402
from clothing import disc, add, shirt, pants, shoes, gloves, front, back, collar  # noqa: E402

ROOT = B.ROOT
V = B.V

GOLD, SILVER, BROWN, PINK = (232, 190, 60), (196, 200, 208), (120, 84, 52), (238, 150, 160)


def clamp01(u):
    return min(1.0, max(0.0, u))


def ramp(t, a, b):
    """0 before a, 1 after b, smooth between"""
    u = clamp01((t - a) / (b - a))
    return u * u * (3 - 2 * u)


# ---------------------------------------------------------------------------------------- coats
# kind: tabby (stripes), solid, tuxedo, calico (patches), tortie (mottled), point (dark ears,
# mask, paws and tail), van (white, colour on the crown and tail), bicolor (colour over white),
# spots, ticked (flecked), smoke, sphynx (hairless)
COATS = {
    "grey_tabby": dict(fur=(150, 150, 160), mark=(92, 92, 104), white=(244, 242, 236), kind="tabby"),
    "orange_tabby": dict(fur=(226, 140, 60), mark=(176, 92, 34), white=(248, 232, 204), kind="tabby", nose=(228, 120, 110)),
    "black": dict(fur=(40, 38, 46), muzzle=(56, 54, 62), kind="solid", nose=(70, 58, 66), ear=(96, 72, 84)),
    "white": dict(fur=(246, 244, 240), kind="solid"),
    "calico": dict(fur=(246, 242, 234), mark=(222, 132, 56), mark2=(46, 42, 46), kind="calico"),
    "russian_blue": dict(fur=(118, 132, 156), muzzle=(132, 146, 170), mark=(150, 162, 182), kind="smoke", nose=(96, 104, 124), ear=(150, 130, 150)),
    "tortie": dict(fur=(52, 40, 36), mark=(200, 110, 50), mark2=(150, 80, 40), kind="tortie", muzzle=(70, 54, 46), nose=(90, 66, 60)),
    "smoke": dict(fur=(68, 68, 76), muzzle=(84, 84, 92), mark=(160, 160, 168), kind="smoke", nose=(80, 70, 80)),
    "cream": dict(fur=(240, 220, 184), mark=(226, 200, 160), kind="solid", ruff=True, muzzle=(248, 236, 212)),
    "tuxedo": dict(fur=(34, 32, 38), white=(246, 244, 238), kind="tuxedo", nose=(238, 150, 160)),
    "red_van": dict(fur=(246, 244, 238), mark=(220, 120, 50), kind="van"),
    "chocolate": dict(fur=(100, 64, 44), muzzle=(118, 78, 56), kind="solid", nose=(80, 50, 40), ear=(160, 110, 100)),
    "bengal": dict(fur=(214, 160, 84), mark=(92, 58, 30), mark2=(150, 96, 44), white=(238, 216, 170), kind="spots"),
    "lilac": dict(fur=(196, 182, 192), muzzle=(212, 200, 208), kind="solid", nose=(210, 150, 166)),
    "dilute_calico": dict(fur=(246, 242, 234), mark=(150, 160, 180), mark2=(232, 200, 156), kind="calico"),
    "seal_point": dict(fur=(238, 226, 204), mark=(84, 60, 46), kind="point", nose=(60, 44, 36), ear=(84, 60, 46), muzzle=(206, 182, 160)),
    "grey_white": dict(fur=(124, 124, 134), white=(246, 244, 240), kind="bicolor"),
    "cinnamon": dict(fur=(176, 104, 60), mark=(150, 84, 46), kind="tabby", faint=True, muzzle=(196, 130, 86), nose=(170, 90, 80)),
    "flame_point": dict(fur=(248, 238, 222), mark=(230, 140, 70), kind="point", ear=(230, 140, 70)),
    "silver_tabby": dict(fur=(206, 210, 216), mark=(44, 44, 52), white=(252, 252, 252), kind="tabby"),
    "lucky": dict(fur=(248, 246, 240), mark=(226, 136, 56), mark2=(42, 40, 44), kind="calico", sparse=True),
    "abyssinian": dict(fur=(186, 112, 58), mark=(118, 68, 34), mark2=(222, 164, 104), kind="ticked", muzzle=(222, 170, 120), nose=(196, 96, 86)),
    "sphynx": dict(fur=(236, 188, 176), mark=(214, 160, 150), kind="sphynx", muzzle=(240, 198, 188), nose=(214, 132, 132), ear=(244, 170, 170)),
    "maine_coon": dict(fur=(132, 92, 58), mark=(70, 46, 30), white=(236, 226, 206), kind="tabby", ruff=True, tufts=True, bushy=True),
    "tabby_white": dict(fur=(148, 116, 84), mark=(84, 62, 42), white=(246, 242, 234), kind="tabby", bicolor=True),
}


def h3(x, y, z, s=0):
    return B.hash3(int(round(x)), int(round(y)), int(round(z)), s)


def coat_colour(coat, part, x, y, z, X, Y, Z):
    """the coat's colour at one of a bare cat's fur voxels (local x, y, z; X, Y, Z about where it
    sits on the body, so patches carry over from part to part), or None to leave the fur"""
    k = coat["kind"]
    calm_face = part == "Head" and z >= 5 and 2 <= y <= 8 and abs(x + 0.5) <= 5.5
    white, mark, mark2 = coat.get("white"), coat.get("mark"), coat.get("mark2")
    # white chest and socks
    if white and k != "bicolor":
        if part == "Hips" and z == 3 and -3 <= x <= 2 and y >= 2:
            return white
        if part == "LowerArm" and y <= -4 or part == "LowerLeg" and y <= -5:
            return white
    if k == "tabby":
        if coat.get("bicolor") and (part in ("LowerArm", "LowerLeg") or part == "Hips" and z >= 2 and abs(x + 0.5) <= 3):
            return white
        every = 4 if coat.get("faint") else 3
        if part == "Hips" and (z < 3 or abs(x + 0.5) > 3) and y % every == 1:
            return mark
        if part == "Head" and ((z < 5 and y >= 6 and x % 3 == 0) or (z == 5 and y >= 8 and x in (-1, 0))):
            return mark
        if part in ("UpperArm", "UpperLeg") and y == -3:
            return mark
        if part == "Tail" and y % 3 == 0:
            return mark
    elif k == "tuxedo":
        if part == "Hips" and z >= 2 and abs(x + 0.5) <= 3.5 and y >= 1:
            return white
        if part == "Head" and z >= 5 and (y <= 1 or (x in (-1, 0) and y <= 9)):
            return white
        if part == "Tail" and y >= 8:
            return white
    elif k in ("calico",):
        th = 0.7 if coat.get("sparse") else 0.6
        if B.vnoise3(X / 4.0, Y / 4.0, Z / 4.0, 11) > th:
            return mark
        if B.vnoise3(X / 4.0, Y / 4.0, Z / 4.0, 29) > th + 0.04:
            return mark2
        if part == "Head" and coat.get("sparse") and y >= 8 and x <= -3:
            return mark2 if x <= -5 else mark                       # a patch over one ear
    elif k == "tortie":
        n = B.vnoise3(X / 2.5, Y / 2.5, Z / 2.5, 5)
        if n > 0.62:
            return mark
        if n > 0.55 or h3(X, Y, Z, 3) > 0.9:
            return mark2
    elif k == "point":
        if part == "Head" and (y >= 10 or (z >= 4 and abs(x + 0.5) <= 3.5 and y <= 2)):
            return mark
        if part == "LowerArm" and y <= -4 or part == "LowerLeg" and y <= -5 or part == "Tail" and y >= 3:
            return mark
        if part == "Head" and z >= 4 and abs(x + 0.5) <= 0.5 and y <= 5:
            return mark
    elif k == "van":
        if part == "Head" and y >= 7 and z <= 5 and x not in (-1, 0):
            return mark
        if part == "Tail":
            return mark
    elif k == "bicolor":
        if part == "Hips" and (z >= 2 and abs(x + 0.5) <= 3.5 or y <= 3):
            return white
        if part in ("LowerArm", "LowerLeg", "UpperLeg"):
            return white
        if part == "Head" and z >= 5 and (y <= 2 or (abs(x + 0.5) <= 1.5 and y <= 6)):
            return white
    elif k == "spots":
        if part == "Hips" and z == 3 and abs(x + 0.5) <= 3:
            return white
        if calm_face:
            return None
        n = B.vnoise3(X / 2.0, Y / 2.0, Z / 2.0, 17)
        if n > 0.7:
            return mark
        if n > 0.62:
            return mark2
    elif k == "ticked" and not calm_face:
        r = h3(X, Y, Z, 41)
        if r > 0.82:
            return mark
        if r < 0.14:
            return mark2
    elif k == "smoke" and not calm_face:
        if h3(X, Y, Z, 53) > 0.84:
            return mark
    elif k == "sphynx":
        if part == "Head" and z == 5 and y in (7, 9) and abs(x + 0.5) <= 4:
            return mark                                              # forehead wrinkles
        if part == "Hips" and z == 3 and y in (8, 10) and abs(x + 0.5) <= 3:
            return mark
    return None


def paint_coat(p, coat):
    fur = coat["fur"]
    for nm, vox in p.items():
        if not isinstance(vox, Vox):
            continue
        part = nm.split("_")[0] if nm != "Tail" else "Tail"
        if nm == "Tail":
            base = (0, 0.65, -0.15)
        else:
            base = B.JOINT_POS.get(nm, (0, 0, 0))
        bx, by, bz = base[0] / V, base[1] / V, base[2] / V
        for (x, y, z), c in list(vox.v.items()):
            if c != fur:
                continue
            col = coat_colour(coat, part, x, y, z, x + bx, y + by, z + bz)
            if col is not None:
                vox.v[(x, y, z)] = col


def light_face(h):
    """a dark face's front a shade lighter, so the face kit's dark eyes and mouth still read on it"""
    for (x, y, z), c in list(h.v.items()):
        if z == 5 and -6 <= x <= 5 and 2 <= y <= 9 and len(c) == 3 and 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2] < 90:
            h.v[(x, y, z)] = tuple(int(round(v + (255 - v) * 0.32)) for v in c)


def cat_body(coat):
    """a bare cat in `coat`: the classic cat's shape (once build_animals.cat), with
    a ruff, ear tufts, a bushy tail or the sphynx's big ears where the coat has them"""
    fur = coat["fur"]
    paw = coat.get("white") if coat["kind"] not in ("bicolor",) and coat.get("white") else fur
    if coat["kind"] == "bicolor" or coat.get("bicolor"):
        paw = coat["white"]
    nose = coat.get("nose", PINK)
    ear_in = coat.get("ear", PINK)
    muzzle = coat.get("muzzle", coat.get("white") or fur)
    if coat["kind"] in ("calico", "van"):
        muzzle = fur
    p = standard_body(fur, lambda t: None, lambda side, ua, la: None, lambda side, ul, ll: None, paw)
    h = B.head_base(fur, top=10)
    h.box(-3, 3, -2, 3, 6, 7, muzzle)                                       # small muzzle
    h.box(-1, 1, 2, 3, 7, 8, nose)                                          # nose
    if coat["kind"] == "sphynx":
        for x0, x1 in ((-7, -2), (2, 7)):                                   # big bat ears
            h.box(x0, x1, 10, 13, -2, 1, fur).box(x0 + 1, x1 - 1, 13, 15, -2, 1, fur)
            h.box(x0 + 1, x1 - 1, 10, 14, 1, 2, ear_in)
    else:
        for x0, x1 in ((-6, -3), (3, 6)):                                   # pointed ears
            h.box(x0, x1, 10, 12, -2, 1, fur).box(x0 + 1, x1 - 1, 12, 13, -2, 1, fur)
            h.box(x0 + 1, x1 - 1, 10, 12, 1, 2, ear_in)
            if coat.get("tufts"):
                h.box(x0 + 1, x1 - 1, 13, 15, -2, -1, coat["mark"])         # lynx tips
    if coat.get("ruff"):
        h.box(-8, -7, 0, 5, -3, 4, fur).box(7, 8, 0, 5, -3, 4, fur)        # cheek fluff
    if coat["kind"] != "sphynx":
        for y in (0, 2):                                                    # whiskers
            h.box(-10, -7, y, y + 1, 5, 6, WHITE if fur != WHITE and fur[0] < 230 else (200, 200, 206)).box(7, 10, y, y + 1, 5, 6, WHITE if fur[0] < 230 else (200, 200, 206))
    p["Head"] = h
    if coat.get("ruff"):
        p["Hips"].box(-4, 4, 6, 11, 3, 5, coat.get("white") or coat.get("muzzle") or fur)   # chest ruff
    if coat.get("bushy"):
        tail = Vox().box(-2, 2, 0, 2, -2, 0, fur).box(-2, 2, 1, 10, -4, -2, fur).box(-2, 2, 9, 11, -3, -1, fur)
    elif coat["kind"] == "sphynx":
        tail = Vox().box(0, 1, 0, 2, -2, 0, fur).box(0, 1, 1, 9, -3, -2, fur).box(0, 1, 8, 10, -2, -1, fur)
    else:
        tail = Vox().box(-1, 1, 0, 2, -2, 0, fur).box(-1, 1, 1, 9, -3, -2, fur).box(-1, 1, 8, 10, -2, -1, fur)
    p["Tail"] = tail
    paint_coat(p, coat)
    light_face(p["Head"])
    return p


# ---------------------------------------------------------------------------- shared cat props
def tuna_can():
    """an open can of tuna, its open end down the forearm (towards the mouth when the paw is up)"""
    v = disc(2.6, -1, 2, SILVER)
    v.paint(lambda x, y, z: y == 0, (40, 110, 190))                         # the label
    v.paint(lambda x, y, z: y == 0 and (x + z) % 3 == 0, (250, 250, 250))
    add(v, disc(2.0, -2, -1, (236, 150, 140)))                              # the tuna
    v.box(-1, 1, -3, -2, -1, 1, (226, 132, 120)).box(0, 1, -3, -2, 1, 2, (246, 176, 160))
    return v


def fish(c=(110, 150, 186), belly=(214, 226, 234), fin=(80, 112, 150)):
    """a whole fish held round its middle, side on"""
    v = Vox().box(-5, 5, -2, 1, 0, 1, c).box(-4, 4, -3, 2, 0, 1, c).box(-3, 3, 1, 2, 0, 1, fin)
    v.paint(lambda x, y, z: y <= -2, belly)
    v.box(5, 6, -1, 0, 0, 1, c).box(6, 8, -3, 2, 0, 1, fin).cut(7, 8, -1, 0, 0, 1)     # tail
    v.box(-4, -3, -1, 0, 0, 1, BLACK).box(-6, -5, -2, 0, 0, 1, c)                    # eye, snout
    v.box(-5, 5, -2, 1, -1, 0, c).box(-5, 5, -2, 1, 1, 2, c)                         # some thickness
    v.paint(lambda x, y, z: z != 0 and y <= -2, belly)
    return v


def yarn(c=(206, 52, 70), d=(150, 30, 48)):
    v = ball(2.7, c, cy=-1.5)
    v.paint(lambda x, y, z: (x + y) % 3 == 0 or (z - y) % 4 == 0, d)
    v.box(2, 3, -3, -2, -1, 0, c).box(3, 4, -5, -3, -1, 0, c).box(2, 3, -7, -5, -1, 0, c)   # a loose strand
    return v


def cardboard_box():
    """an open box on the floor (parented to the rig, so it stays put while the cat hops in)"""
    card, dark, tape = (196, 150, 98), (164, 120, 74), (226, 206, 160)
    v = Vox().box(-8, 8, 0, 9, -8, 9, card).cut(-7, 7, 1, 9, -7, 8)
    v.paint(lambda x, y, z: y == 0, dark)
    v.box(-8, 8, 8, 9, -8, -7, dark).box(-8, 8, 8, 9, 8, 9, dark)
    v.box(-9, -8, 8, 9, -8, 9, card).box(8, 9, 8, 9, -8, 9, card)               # side flaps folded out
    v.box(-10, -9, 7, 8, -8, 9, card).box(9, 10, 7, 8, -8, 9, card)
    v.box(-7, 7, 8, 9, 9, 10, card).box(-7, 7, 7, 8, 10, 11, card)              # front flap down
    v.box(-1, 1, 2, 8, 9, 10, tape)
    return v


def laser_dot():
    return Vox().box(-1, 1, 0, 1, -1, 1, (255, 40, 40)).box(-2, 2, 0, 1, 0, 1, (255, 110, 110)).box(0, 1, 0, 1, -2, 2, (255, 110, 110))


def catnip_mouse():
    grey, pink = (150, 146, 156), PINK
    v = Vox().box(-1, 1, -3, -1, -2, 2, grey).box(-1, 1, -3, -2, 2, 3, grey).box(0, 1, -2, -1, 2, 3, pink)   # body, snout
    v.box(-2, -1, -1, 0, 0, 1, pink).box(1, 2, -1, 0, 0, 1, pink)                       # ears
    v.box(0, 1, -3, -2, -4, -2, (90, 86, 96)).box(0, 1, -4, -3, -5, -4, (90, 86, 96))   # tail
    v.box(-1, 0, -2, -1, 2, 3, BLACK)
    v.box(0, 1, -1, 0, -1, 0, (90, 170, 80))                                            # a catnip leaf stitched on
    return v


def shared_props():
    return [
        prop("tuna", "LowerArm_L", tuna_can()),
        prop("fish", "LowerArm_R", fish(), at=(0.0, -0.27, 0.0)),
        prop("yarn_l", "LowerArm_L", yarn()),
        prop("yarn_r", "LowerArm_R", yarn()),
        prop("box", "Rig", cardboard_box(), at=(0.0, 0.0, 0.05)),
        prop("laser0", "Rig", laser_dot(), at=(0.3, 0.005, 0.55)),
        prop("laser1", "Rig", laser_dot(), at=(-0.35, 0.005, 0.7)),
        prop("laser2", "Rig", laser_dot(), at=(0.0, 0.005, 0.75)),
        prop("mouse", "LowerArm_R", catnip_mouse()),
    ]


# ---------------------------------------------------------------------------- shared cat clips
def tuna_snack(t):
    k = env(t, 0.0, 2.8, 0.35)
    chew = osc(t, 0.3, 5) * env(t, 0.8, 2.0, 0.1)
    return {"UpperArm_L": (-62 * k, 0, 6 - 26 * k), "LowerArm_L": (-14 - 62 * k, 0, 0), "Head": (14 * k + chew, 8 * k, 0), "Hips": (-3 * k, 0, 0),
            "UpperArm_R": (-30 * k, 0, -6 + 10 * k), "LowerArm_R": (-14 - 50 * k, 0, 0), "Tail": 30 * env(t, 0.5, 2.6, 0.3) + osc(t, 0.5, 10)}


def tuna_face(t):
    if t < 0.7:
        return face("eyes_wide", "brows_raised", "mouth_o")
    if t < 2.0:
        return face("eyes_shut", "brows_raised", "mouth_open" if (t % 0.3) < 0.15 else "mouth_grit")
    return face("eyes_squint", "brows_raised", "mouth_tongue")


def catch_fish(t):
    crouch = env(t, 0.0, 0.75, 0.2)
    swipe = env(t, 0.55, 0.85, 0.08)
    up = env(t, 0.85, 1.9, 0.2)
    eat = env(t, 1.8, 2.8, 0.2)
    return {"Hips": (16 * crouch - 6 * up, 0, 0), "Head": (22 * crouch - 12 * up + 12 * eat, 0, 0), "_hip": (0, -0.05 * crouch, 0),
            "UpperLeg_L": (-25 * crouch, 0, 0), "UpperLeg_R": (-25 * crouch, 0, 0), "LowerLeg_L": (40 * crouch, 0, 0), "LowerLeg_R": (40 * crouch, 0, 0),
            "UpperArm_R": (-50 * crouch - 20 * swipe - 75 * up - 62 * eat, 0, -6 + 4 * up + 26 * eat), "LowerArm_R": (-14 + 20 * swipe - 30 * up - 60 * eat, 0, 0),
            "UpperArm_L": (-30 * crouch, 0, 6 + 25 * up), "Tail": 20 * up + osc(t, 0.4, 10)}


def catch_face(t):
    if t < 0.55:
        return face("eyes_squint", "brows_angry", "mouth_flat")
    if t < 0.9:
        return face("eyes_wide", "brows_angry", "mouth_open")
    if t < 1.85:
        return face("eyes_open", "brows_raised", "mouth_grin")
    return face("eyes_shut", "brows_raised", "mouth_open" if (t % 0.24) < 0.12 else "mouth_grit")


def yarn_play(t):
    k = env(t, 0.0, 2.4, 0.3)
    side = 1 if (t % 1.2) < 0.6 else -1
    bat = env(t % 0.6, 0.15, 0.45, 0.1)
    return {"UpperArm_L": (-75 * k - 25 * bat * (side < 0), 0, 6 - 20 * k), "LowerArm_L": (-14 - 45 * k, 0, 0),
            "UpperArm_R": (-75 * k - 25 * bat * (side > 0), 0, -6 + 20 * k), "LowerArm_R": (-14 - 45 * k, 0, 0),
            "Head": (14 * k, 18 * side * k, 0), "Hips": (6 * k, 0, 4 * side * k), "Tail": osc(t, 0.6, 25)}


def yarn_props(t):
    return {"yarn_r"} if (t % 1.2) < 0.6 else {"yarn_l"}


def if_i_fits(t):
    look = env(t, 0.0, 0.6, 0.15)
    hop = env(t, 0.55, 1.0, 0.12)
    sit = ramp(t, 0.8, 1.3) * (1 - ramp(t, 2.75, 3.0))
    tuck = env(t, 0.55, 1.0, 0.12)
    pz = merge(both_knees(sit), {"Hips": (8 * sit, 0, 0), "Head": (22 * look - 6 * sit + osc(t, 1.6, 3) * sit, 0, 4 * sit),
                                 "UpperArm_L": (-40 * sit - 30 * tuck, 0, 6), "UpperArm_R": (-40 * sit - 30 * tuck, 0, -6),
                                 "LowerArm_L": (-14 - 30 * sit, 0, 0), "LowerArm_R": (-14 - 30 * sit, 0, 0), "Tail": -30 * sit})
    pz["_hip"] = (0, -0.29 * sit + 0.12 * hop, 0)
    pz["UpperLeg_L"] = (-50 * tuck, 0, 0)
    pz["UpperLeg_R"] = (-50 * tuck, 0, 0)
    pz["LowerLeg_L"] = (90 * max(sit, tuck), 0, 0)
    pz["LowerLeg_R"] = (90 * max(sit, tuck), 0, 0)
    return pz


def fits_face(t):
    if t < 0.55:
        return face("eyes_wide", "brows_raised", "mouth_o")
    if t < 1.3:
        return face("eyes_open", "brows_raised", "mouth_grin")
    return face("eyes_squint" if (t % 0.8) < 0.6 else "eyes_shut", "brows_normal", "mouth_smirk")


LASER_SPOTS = [(0.3, 0.55), (-0.35, 0.7), (0.0, 0.75)]   # x, z of each dot (matches shared_props)


def laser_chase(t):
    i = 0 if t < 0.7 else (1 if t < 1.4 else 2)
    x, z = LASER_SPOTS[i]
    turn = math.degrees(math.atan2(x, z))
    crouch = env(t, 0.0, 2.2, 0.25)
    wiggle = osc(t, 0.16, 7) * env(t, 1.4, 1.85, 0.05)
    pounce = env(t, 1.85, 2.5, 0.1)
    land = env(t, 2.1, 3.0, 0.15)
    return {"Hips": (20 * crouch + 25 * land, 0.5 * turn * (1 - land), wiggle), "Head": (30 * crouch - 20 * land, 0.6 * turn, 0),
            "_hip": (0, -0.1 * crouch + 0.1 * pounce - 0.1 * land, 0.22 * land),
            "UpperLeg_L": (-40 * crouch, 0, 0), "UpperLeg_R": (-40 * crouch, 0, 0), "LowerLeg_L": (50 * crouch, 0, 0), "LowerLeg_R": (50 * crouch, 0, 0),
            "UpperArm_L": (-40 * crouch - 60 * pounce - 20 * land, 0, 6), "UpperArm_R": (-40 * crouch - 60 * pounce - 20 * land, 0, -6),
            "LowerArm_L": (-14 + 10 * land, 0, 0), "LowerArm_R": (-14 + 10 * land, 0, 0), "Tail": osc(t, 0.3, 30) * crouch}


def laser_face(t):
    if t < 1.4:
        return face("eyes_left" if t < 0.7 else "eyes_right", "brows_raised", "mouth_o")
    if t < 2.1:
        return face("eyes_wide", "brows_angry", "mouth_grit")
    return face("eyes_squint", "brows_worried", "mouth_pout")


def laser_props(t):
    if t < 0.7:
        return {"laser0"}
    if t < 1.4:
        return {"laser1"}
    return {"laser2"} if t < 2.35 else set()


def catnip(t):
    sniff = env(t, 0.0, 1.0, 0.2)
    spin = ramp(t, 1.0, 2.2)
    hop = abs(math.sin(math.pi * clamp01((t - 1.0) / 0.6))) * env(t, 1.0, 2.2, 0.05)
    flop = env(t, 2.2, 3.4, 0.2)
    return {"UpperArm_R": (-62 * sniff + 20 * hop, 0, -6 + 26 * sniff - 50 * hop), "LowerArm_R": (-14 - 58 * sniff, 0, 0),
            "UpperArm_L": (0, 0, 6 + 60 * hop + 15 * flop), "Head": (6 * sniff + osc(t, 0.5, 10) * flop, 0, osc(t, 0.7, 12) * flop),
            "Hips": (0, 720 * spin, osc(t, 0.7, 8) * flop), "_hip": (0, 0.1 * hop - 0.03 * flop, 0),
            "UpperLeg_L": (0, 0, osc(t, 0.7, 5) * flop), "UpperLeg_R": (0, 0, osc(t, 0.7, 5) * flop), "Tail": 40 * hop + osc(t, 0.25, 30) * flop}


def catnip_face(t):
    if t < 1.0:
        return face("eyes_squint", "brows_raised", "mouth_o")
    if t < 2.2:
        return face("eyes_wide", "brows_raised", "mouth_grin")
    return face("eyes_x" if (t % 0.5) < 0.3 else "eyes_shut", "brows_worried", "mouth_tongue")


def shared_clips():
    return {
        "Tuna snack": ("Tuna snack", 2.8, tuna_snack, tuna_face, lambda t: {"tuna"} if 0.25 < t < 2.6 else set()),
        "Catch a fish": ("Catch a fish", 2.8, catch_fish, catch_face, lambda t: {"fish"} if t > 0.7 else set()),
        "Yarn ball": ("Yarn ball", 2.4, yarn_play, lambda t: face("eyes_right" if (t % 1.2) < 0.6 else "eyes_left", "brows_raised",
                                                                  "mouth_o" if (t % 0.6) < 0.3 else "mouth_grin"), yarn_props),
        "If I fits": ("If I fits", 3.0, if_i_fits, fits_face, lambda t: {"box"}),
        "Laser chase": ("Laser chase", 3.0, laser_chase, laser_face, laser_props),
        "Catnip": ("Catnip", 3.4, catnip, catnip_face, lambda t: {"mouse"}),
    }


# the classic cat's own four (from before the family); the classic keeps two of them
def stretch(t):
    k = env(t, 0.0, 2.0, 0.6)
    return {"UpperArm_L": (-165 * k, 0, 6), "UpperArm_R": (-165 * k, 0, -6), "LowerArm_L": (-14 + 10 * k, 0, 0), "LowerArm_R": (-14 + 10 * k, 0, 0),
            "Hips": (-8 * k, 0, 0), "Head": (-18 * k, 0, 0), "_hip": (0, 0.02 * k, 0), "Tail": 25 * k}


def hiss(t):
    k = env(t, 0.0, 1.2, 0.15)
    sh = osc(t, 0.07, 1.5) * k
    return {"Hips": (-10 * k, 0, sh), "UpperArm_L": (-75 * k, 0, 25 * k), "UpperArm_R": (-75 * k, 0, -25 * k), "LowerArm_L": (-14 - 50 * k, 0, 0),
            "LowerArm_R": (-14 - 50 * k, 0, 0), "Head": (12 * k, 0, 0), "UpperLeg_L": (-15 * k, 0, 8 * k), "UpperLeg_R": (-15 * k, 0, -8 * k),
            "LowerLeg_L": (30 * k, 0, 0), "LowerLeg_R": (30 * k, 0, 0), "_hip": (0, -0.04 * k, 0), "Tail": -35 * k}


def knock(t):
    reach = env(t, 0.0, 1.4, 0.4)
    swipe = env(t, 0.75, 1.05, 0.08)
    return {"UpperArm_R": (-80 * reach, 25 * swipe, -45 * swipe), "LowerArm_R": (-14 - 10 * reach, 0, 0), "Head": (10 * reach, -20 * reach + 35 * swipe, 0),
            "Hips": (6 * reach, 0, 0), "Tail": osc(t, 0.7, 12)}


def groom(t):
    k = env(t, 0.0, 1.6, 0.35)
    lick = osc(t, 0.3, 8) * k
    return {"UpperArm_L": (-55 * k, 0, 6 - 25 * k), "LowerArm_L": (-14 - 105 * k + lick, -30 * k, 0), "Head": (15 * k, -15 * k, -8 * k), "Tail": 10 * k}


# ---------------------------------------------------------------------------- pose snippets
def hold_r(k, up=0.0):
    """something held out in front in the right paw"""
    return {"UpperArm_R": (-70 * k - 30 * up, 0, -6 + 10 * k), "LowerArm_R": (-14 - 25 * k, 0, 0)}


def hold_l(k, up=0.0):
    return {"UpperArm_L": (-70 * k - 30 * up, 0, 6 - 10 * k), "LowerArm_L": (-14 - 25 * k, 0, 0)}


def to_mouth_r(k):
    return {"UpperArm_R": (-62 * k, 0, -6 + 26 * k), "LowerArm_R": (-14 - 60 * k, 0, 0)}


def to_mouth_l(k):
    return {"UpperArm_L": (-62 * k, 0, 6 - 26 * k), "LowerArm_L": (-14 - 60 * k, 0, 0)}


def overhead_r(k):
    return {"UpperArm_R": (-165 * k, 0, -6 - 4 * k), "LowerArm_R": (-14 - 10 * k, 0, 0)}


def overhead_l(k):
    return {"UpperArm_L": (-165 * k, 0, 6 + 4 * k), "LowerArm_L": (-14 - 10 * k, 0, 0)}


def wave_r(t, k, period=0.5):
    return {"UpperArm_R": (-10 * k, 0, -6 - 140 * k), "LowerArm_R": (-14 - 20 * k, 0, osc(t, period, 25) * k)}


def bow(k, deep=25):
    return {"Hips": (deep * k, 0, 0), "Head": (12 * k, 0, 0)}


def talk(t, a, b, open_="mouth_open", closed="mouth_grin"):
    return open_ if a < t < b and (t % 0.24) < 0.12 else closed


# ------------------------------------------------------------------------------------ outfits
# Each takes the bare cat's parts and dresses them; returns (props, clips, look). `look` goes
# into the catalogue's about.

def outfit_classic(p):
    return [], [("Knock it over", 1.4, knock, lambda t: face("eyes_squint", "brows_angry" if t < 0.75 else "brows_normal", "mouth_flat" if t < 1.05 else "mouth_smirk")),
                ("Hiss", 1.2, hiss, lambda t: face("eyes_wide", "brows_angry", "mouth_open" if 0.15 < t < 1.0 else "mouth_grit"))], ""


def outfit_chef(p):
    jacket, check, red = (248, 248, 244), (60, 60, 66), (200, 44, 44)
    shirt(p, jacket)
    pants(p, (236, 236, 236))
    p["Hips"].paint(lambda x, y, z: y < 2 and (x + y + z) % 2 == 0, check)                 # houndstooth trousers
    for s in ("L", "R"):
        p[f"UpperLeg_{s}"].paint(lambda x, y, z: (x + y + z) % 2 == 0, check)
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y > -5 and (x + y + z) % 2 == 0, check)
    shoes(p, BLACK)
    for y in (4, 6, 8):                                                                     # double-breasted buttons
        front(p, lambda x, yy, y=y: yy == y and x in (-3, 2), (190, 190, 196))
    p["Hips"].box(-4, 4, 9, 11, 3, 5, red).box(-1, 1, 7, 9, 4, 5, red)                     # neckerchief
    h = p["Head"]
    h.box(-6, 6, 10, 12, -5, 5, jacket).box(-7, 7, 12, 16, -6, 6, jacket).bevel(-7, 7, 12, 16, -6, 6, "top")   # toque
    h.paint(lambda x, y, z: y >= 13 and (x + z) % 4 == 0 and z == 5, (232, 232, 228))     # pleats
    bowl = disc(3.2, -2, 2, (220, 220, 228), hollow=2.2)
    add(bowl, disc(3.0, -3, -2, (220, 220, 228)), disc(2.2, 0, 1, (246, 226, 150)))
    props = [prop("bowl", "LowerArm_L", bowl, rot=(0, 0, 0)),
             prop("whisk", "LowerArm_R", Vox().box(0, 1, -4, 1, 0, 1, BROWN).box(-1, 2, -9, -4, -1, 2, SILVER).cut(0, 1, -8, -4, 0, 1))]

    def whisk(t):
        k = env(t, 0.0, 2.2, 0.3)
        c, s = osc(t, 0.35, 1) * k, osc(t, 0.35, 1, 0.25) * k
        return merge({"UpperArm_L": (-30 * k, 0, 6 - 20 * k), "LowerArm_L": (-14 - 62 * k, 0, 0)},
                     {"UpperArm_R": (-55 * k + 10 * c, 0, -6 + 25 * k + 10 * s), "LowerArm_R": (-14 - 50 * k, 0, 0), "Head": (18 * k, 0, 0), "Tail": osc(t, 0.7, 10)})

    def kiss(t):
        up = env(t, 0.1, 1.0, 0.2)
        fling = env(t, 0.9, 1.8, 0.2)
        return {"UpperArm_R": (-60 * up - 40 * fling, 0, -6 + 30 * up - 50 * fling), "LowerArm_R": (-14 - 80 * up, 0, 0), "Head": (-10 * fling, 0, 6 * fling),
                "Hips": (-4 * fling, 0, 0)}
    clips = [("Whisk it", 2.2, whisk, lambda t: face("eyes_squint", "brows_normal", "mouth_tongue" if 0.4 < t < 1.8 else "mouth_flat"), lambda t: {"bowl", "whisk"}),
             ("Chef's kiss", 1.9, kiss, lambda t: face("eyes_shut", "brows_raised", "mouth_pout" if t < 0.95 else "mouth_grin"), lambda t: {"hand_point"} if t < 0.95 else set())]
    return props, clips, "in chef's whites: double-breasted jacket, red neckerchief, houndstooth trousers and a tall toque"


def outfit_wizard(p):
    robe, star, dark = (84, 52, 140), (250, 214, 80), (60, 36, 104)
    shirt(p, robe)
    pants(p, robe)
    shoes(p, dark)
    p["Hips"].paint(lambda x, y, z: (x * 7 + y * 5 + z * 3) % 13 == 0, star)               # stars on the robe
    p["Hips"].box(-6, 6, -4, 2, -4, 5, robe).cut(-5, 5, -4, 2, -3, 4)                       # the robe's skirt
    p["Hips"].paint(lambda x, y, z: y == 1, (200, 160, 60))                                 # sash
    h = p["Head"]
    h.box(-9, 9, 10, 11, -8, 8, dark)                                                        # brim
    for i, (w, d) in enumerate(((6, 6), (5, 5), (4, 4), (3, 3), (2, 2), (2, 2), (1, 1))):
        h.box(-w, w, 11 + i * 2, 13 + i * 2, -d - 1 + i // 2, d - 1 + i // 2 + 1, robe)     # tall cone, tipping back
    h.paint(lambda x, y, z: y > 10 and (x * 3 + y * 7 + z) % 11 == 0, star)
    h.box(-6, 6, 11, 12, -6, 6, star)                                                        # band
    wand = Vox().box(0, 1, -10, 1, 0, 1, (90, 60, 40)).box(-1, 2, -12, -10, -1, 2, (255, 240, 150)).box(0, 1, -13, -12, 0, 1, WHITE)
    book = Vox().box(-3, 4, -6, 1, -1, 2, (120, 40, 40)).box(-3, 4, -6, 1, 0, 1, (240, 230, 200)).box(0, 1, -4, -2, 2, 3, star)
    sparkle = Vox()
    for (x, y, z) in ((0, 0, 0), (2, 1, 0), (-2, 2, 1), (1, 3, -1), (-1, -2, 0), (3, -1, 1), (-3, 0, -1), (0, 4, 0)):
        sparkle.box(x, x + 1, y, y + 1, z, z + 1, (255, 240, 140) if (x + y) % 2 else (190, 150, 255))
    props = [prop("wand", "LowerArm_R", wand), prop("spellbook", "LowerArm_L", book, rot=(0, 0, 0)),
             prop("sparkles", "LowerArm_R", sparkle, at=(0.0, -0.9, 0.0))]

    def cast(t):
        wind = env(t, 0.0, 1.0, 0.3)
        swirl = osc(t, 0.4, 20) * env(t, 0.2, 1.0, 0.1)
        point = env(t, 0.95, 2.2, 0.12)
        return {"UpperArm_R": (-150 * wind - 85 * point + 60 * point * 0 + swirl, 0, -6 - 20 * wind), "LowerArm_R": (-14 - 30 * wind + 20 * point, 0, 0),
                "UpperArm_L": (-20 * point, 0, 6 + 30 * point), "Hips": (-5 * wind + 6 * point, 0, 0), "Head": (-12 * wind + 6 * point, 0, 0),
                "UpperLeg_R": (-20 * point, 0, 0), "_hip": (0, -0.02 * point, 0), "Tail": 30 * point}

    def read(t):
        k = env(t, 0.0, 2.4, 0.3)
        trace = osc(t, 0.6, 12) * env(t, 0.4, 2.0, 0.2)
        return {"UpperArm_L": (-60 * k, 0, 6 - 15 * k), "LowerArm_L": (-14 - 40 * k, 0, 0), "UpperArm_R": (-45 * k, trace, -6 + 25 * k),
                "LowerArm_R": (-14 - 50 * k, 0, 0), "Head": (24 * k, osc(t, 1.2, 10) * k, 0)}
    clips = [("Cast a spell", 2.2, cast, lambda t: face("eyes_squint" if t < 1.0 else "eyes_wide", "brows_angry", "mouth_grit" if t < 1.0 else "mouth_open"),
              lambda t: {"wand", "sparkles"} if 1.0 < t < 2.0 else {"wand"}),
             ("Spellbook", 2.4, read, lambda t: face("eyes_left" if (t % 1.2) < 0.6 else "eyes_right", "brows_raised", "mouth_o" if t > 1.6 else "mouth_pout"),
              lambda t: {"spellbook", "wand"})]
    return props, clips, "in a starry purple wizard's robe and a tall pointed hat"


def outfit_astronaut(p):
    suit, orange, blue, glass = (236, 236, 232), (240, 120, 40), (60, 90, 170), (190, 220, 240, 110)
    shirt(p, suit)
    pants(p, suit)
    shoes(p, (150, 150, 156))
    gloves(p, (200, 200, 206))
    front(p, lambda x, y: 5 <= y <= 7 and -3 <= x <= 2, (70, 74, 84))                     # chest panel
    front(p, lambda x, y: y == 6 and x in (-2, 0), (240, 60, 60))
    front(p, lambda x, y: y == 6 and x == 1, (80, 200, 90))
    for s in ("L", "R"):
        p[f"UpperArm_{s}"].paint(lambda x, y, z: y == -1, orange)
    p["Hips"].box(-4, 4, 2, 10, -6, -3, (220, 220, 216)).box(-3, 3, 7, 9, -7, -6, blue)  # backpack
    p["Hips"].paint(lambda x, y, z: y == 1, blue)
    h = p["Head"]
    for x in range(-11, 11):                                                                # glass bubble helmet
        for y in range(-4, 16):
            for z in range(-10, 11):
                d = ((x + 0.5) / 10.5) ** 2 + ((y + 0.5 - 5.5) / 10.0) ** 2 + ((z + 0.5) / 10.5) ** 2
                if 0.86 <= d <= 1.0 and (x, y, z) not in h.v:
                    h.v[(x, y, z)] = glass
    h.box(-9, 9, -4, -2, -8, 8, (200, 200, 206)).cut(-8, 8, -4, -2, -7, 7).box(-8, 8, -4, -3, -7, 7, (200, 200, 206))   # neck ring
    flag = Vox().box(0, 1, -16, 2, 0, 1, (200, 200, 206)).box(1, 9, -16, -11, 0, 1, orange).box(1, 9, -14, -13, 0, 1, WHITE)
    flag.box(3, 5, -16, -14, 0, 1, WHITE).box(6, 8, -13, -11, 0, 1, (60, 90, 170))
    props = [prop("flag", "LowerArm_L", flag), prop("rock", "LowerArm_R", ball(2.2, (150, 140, 130), cy=-1).paint(lambda x, y, z: (x + y * 2 + z) % 4 == 0, (110, 104, 100)))]

    def lowg(t):
        u = (t % 1.3) / 1.3
        hop = math.sin(math.pi * u)
        k = env(t, 0.0, 2.6, 0.2)
        return {"_hip": (0, 0.22 * hop * k, 0), "UpperArm_L": (-40 * hop * k, 0, 6 + 40 * k), "UpperArm_R": (-40 * hop * k, 0, -6 - 40 * k),
                "UpperLeg_L": (-30 * hop * k, 0, 6 * k), "UpperLeg_R": (-10 * hop * k, 0, -6 * k), "LowerLeg_L": (40 * hop * k, 0, 0),
                "LowerLeg_R": (20 * hop * k, 0, 0), "Head": (-8 * hop * k, 0, 0), "Tail": 30 * hop}

    def plant(t):
        k = env(t, 0.1, 2.2, 0.3)
        push = env(t, 0.5, 0.9, 0.1)
        return merge(kneel(k), {"UpperArm_L": (-175 * k + 20 * push, 0, 6), "LowerArm_L": (-14 + 10 * k, 0, 0), "Head": (-20 * k, 0, 0),
                                "UpperArm_R": (-60 * env(t, 1.0, 2.2, 0.2), 0, -6 - 60 * env(t, 1.0, 2.2, 0.2)), "LowerArm_R": (-14 - 40 * env(t, 1.0, 2.2, 0.2), 0, 0)})
    clips = [("Low gravity", 2.6, lowg, lambda t: face("eyes_wide", "brows_raised", "mouth_grin" if (t % 1.3) < 0.9 else "mouth_o")),
             ("Plant the flag", 2.2, plant, lambda t: face("eyes_open" if t < 1.0 else "eyes_squint", "brows_raised", "mouth_grit" if t < 1.0 else "mouth_grin"),
              lambda t: {"flag", "rock"} if t > 1.0 else {"flag"})]
    return props, clips, "in a white spacesuit with a glass bubble helmet, orange armbands and a backpack"


def outfit_pirate(p):
    red, white, vest, sash = (196, 40, 44), (244, 240, 232), (40, 36, 40), (230, 180, 50)
    shirt(p, white)
    p["Hips"].paint(lambda x, y, z: y >= 2 and y % 2 == 0, red)                              # striped shirt
    for s in ("L", "R"):
        p[f"UpperArm_{s}"].paint(lambda x, y, z: y % 2 == 0, red)
    p["Hips"].paint(lambda x, y, z: y >= 2 and (abs(x + 0.5) >= 2.5 or z < 3), vest)       # open black waistcoat
    pants(p, (60, 66, 96), shorts=True)
    p["Hips"].paint(lambda x, y, z: y in (1, 2), sash).box(-5, -3, -1, 1, 4, 5, sash)
    shoes(p, (70, 46, 30))
    for s in ("L", "R"):
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: -4 <= y <= -3, (70, 46, 30))
    h = p["Head"]
    h.box(-7, 7, 8, 11, -6, 6, red).box(-6, 6, 11, 12, -5, 5, red).paint(lambda x, y, z: (x + y + z) % 3 == 0 and y >= 8, white)   # bandana
    h.box(6, 7, 6, 10, -8, -6, red).box(6, 7, 4, 7, -9, -8, red)                            # its knot tails
    h.box(-5, -1, 3, 7, 6, 7, BLACK).box(-7, -5, 7, 8, -6, 6, BLACK).box(-1, 7, 7, 8, 6, 7, BLACK)   # eyepatch (over the right eye) and strap
    h.box(7, 8, 0, 2, 1, 2, GOLD)                                                            # earring
    spy = Vox().box(-1, 1, -8, 1, -1, 1, (176, 128, 50)).box(-1, 1, -8, -7, -1, 1, (220, 180, 80)).box(-1, 1, -2, -1, -1, 1, (220, 180, 80))
    cut = Vox().box(-2, 2, -1, 0, -1, 1, GOLD).box(0, 1, 0, 2, 0, 1, BROWN).box(0, 1, -11, -1, 0, 1, SILVER).box(1, 2, -11, -3, 0, 1, SILVER).box(1, 2, -12, -11, 0, 1, SILVER)
    props = [prop("spyglass", "LowerArm_R", spy), prop("cutlass", "LowerArm_R", cut)]

    def look(t):
        k = env(t, 0.0, 2.4, 0.3)
        scan = osc(t, 2.0, 25) * env(t, 0.4, 2.2, 0.2)
        return {"UpperArm_R": (-40 * k, 0, -6 + 30 * k), "LowerArm_R": (-14 - 125 * k, 0, 0), "UpperArm_L": (-60 * k, 0, 6 - 10 * k), "LowerArm_L": (-14 - 60 * k, 0, 0),
                "Head": (-4 * k, scan, 0), "Hips": (0, scan * 0.5, 0)}

    def arr(t):
        k = env(t, 0.0, 1.8, 0.2)
        jab = env(t, 0.6, 1.0, 0.08)
        return merge(overhead_r(k), {"UpperArm_R": (60 * jab, 0, 0), "Hips": (-6 * k + 10 * jab, 0, 0), "Head": (-10 * k, 0, 0), "UpperLeg_L": (-30 * k, 0, 0),
                                     "LowerLeg_L": (20 * k, 0, 0), "UpperArm_L": (0, 0, 6 + 30 * k), "_hip": (0, -0.02 * k, 0), "Tail": 30 * k})
    clips = [("Spyglass", 2.4, look, lambda t: face("eyes_squint", "brows_angry" if t < 1.6 else "brows_raised", "mouth_flat" if t < 1.6 else "mouth_o"), lambda t: {"spyglass"}),
             ("Arr!", 1.8, arr, lambda t: face("eyes_open", "brows_angry", "mouth_open" if 0.5 < t < 1.3 else "mouth_grin"), lambda t: {"cutlass"})]
    return props, clips, "dressed as a pirate: striped shirt, black waistcoat, gold sash, red bandana, an eyepatch and a gold earring"


def outfit_knight(p):
    steel, dark, tabard, gold, plume = (176, 182, 192), (120, 126, 138), (44, 70, 150), GOLD, (200, 40, 44)
    shirt(p, steel)
    pants(p, steel)
    shoes(p, dark)
    gloves(p, dark)
    p["Hips"].paint(lambda x, y, z: abs(x + 0.5) <= 3.5 and (z == 3 or z == -3) and y >= 1, tabard)
    front(p, lambda x, y: (x in (-1, 0) and 3 <= y <= 8) or (y == 6 and -3 <= x <= 2), gold)   # a gold cross on the tabard
    p["Hips"].paint(lambda x, y, z: y == 1, (90, 60, 40))
    for s in ("L", "R"):
        p[f"UpperArm_{s}"].box(-3, 2, -2, 1, -3, 2, steel)                                   # pauldrons
        p[f"LowerLeg_{s}"].box(-2, 2, -2, 0, 2, 3, dark)
    h = p["Head"]
    h.box(-8, 8, 7, 11, -7, 7, steel).box(-8, -7, -2, 7, -7, 5, steel).box(7, 8, -2, 7, -7, 5, steel).box(-7, 7, -2, 11, -7, -6, steel)   # open helm
    h.box(-6, 6, 11, 12, -6, 6, steel).paint(lambda x, y, z: y == 7 and z >= 5, dark)
    h.box(-1, 1, 12, 16, -4, 2, plume).box(-1, 1, 14, 15, -6, -4, plume)                  # plume
    sword = Vox().box(-3, 3, -1, 0, -1, 1, gold).box(0, 1, 0, 3, 0, 1, (90, 60, 40)).box(0, 1, -16, -1, 0, 1, (226, 230, 236)).box(-1, 2, -15, -1, 0, 1, (210, 214, 222))
    shield = Vox().box(-5, 5, -1, 0, -6, 7, tabard).box(-4, 4, -1, 0, -8, -6, tabard).box(-2, 2, -1, 0, -9, -8, tabard)
    shield.box(-1, 1, -2, -1, -6, 6, gold).box(-4, 4, -2, -1, 1, 3, gold)
    props = [prop("sword", "LowerArm_R", sword), prop("shield", "LowerArm_L", shield, at=(0.0, -0.12, 0.0))]

    def oath(t):
        k = env(t, 0.1, 2.6, 0.35)
        return merge(kneel(k), {"UpperArm_R": (-60 * k, 0, -6 + 40 * k), "LowerArm_R": (-14 - 85 * k, 0, 0), "Head": (14 * env(t, 0.8, 2.0, 0.3), 0, 0),
                                "UpperArm_L": (10 * k, 0, 6 + 10 * k)})

    def guard(t):
        k = env(t, 0.0, 2.2, 0.25)
        b = osc(t, 1.1, 1) * k
        return {"UpperArm_L": (-75 * k, 0, 6 - 20 * k), "LowerArm_L": (-14 - 10 * k, -30 * k, 0), "UpperArm_R": (-30 * k + 10 * b, 0, -6 - 20 * k),
                "LowerArm_R": (-14 - 60 * k, 0, 0), "UpperLeg_L": (-30 * k, 0, 0), "LowerLeg_L": (30 * k, 0, 0), "UpperLeg_R": (25 * k, 0, 0),
                "Hips": (10 * k, 0, 0), "_hip": (0, -0.06 * k, 0), "Head": (4 * k, 0, 0)}
    clips = [("Knight's oath", 2.6, oath, lambda t: face("eyes_open" if t < 0.8 else "eyes_shut", "brows_normal" if t < 0.8 else "brows_raised", "mouth_flat" if t < 0.8 else "mouth_smirk"),
              lambda t: {"sword"}),
             ("Shield wall", 2.2, guard, lambda t: face("eyes_squint", "brows_angry", "mouth_grit"), lambda t: {"sword", "shield"})]
    return props, clips, "in a knight's armour: steel plate, a blue tabard with a gold cross, an open helm with a red plume"


def outfit_detective(p):
    coat, belt, check, check2 = (196, 168, 120), (120, 90, 60), (140, 110, 76), (176, 146, 104)
    shirt(p, coat)
    pants(p, (70, 64, 60))
    shoes(p, (60, 40, 28))
    p["Hips"].box(-6, 6, -4, 2, -4, 5, coat).cut(-5, 5, -4, 2, -3, 4).cut(-1, 1, -4, 2, 4, 5)   # coat skirts, split at the front
    p["Hips"].paint(lambda x, y, z: y == 2, belt).box(-1, 1, 2, 3, 4, 5, GOLD)
    front(p, lambda x, y: y >= 7 and x in (-2, 1), (176, 148, 102))                         # lapels
    for y in (4, 6):
        front(p, lambda x, yy, y=y: yy == y and x in (-3, 2), (80, 60, 40))
    h = p["Head"]
    h.box(-7, 7, 9, 12, -6, 6, check).box(-6, 6, 12, 13, -5, 5, check).box(-4, 4, 9, 10, 6, 9, check).box(-4, 4, 9, 10, -9, -6, check)   # deerstalker
    h.paint(lambda x, y, z: y >= 9 and (x + y + z) % 2 == 0 and (x, y, z) in h.v and h.v[(x, y, z)] == check, check2)
    h.box(-1, 1, 13, 14, -1, 1, check)
    mag = Vox().box(0, 1, -4, 1, 0, 1, (60, 40, 28)).box(-3, 4, -11, -4, 0, 1, GOLD).cut(-2, 3, -10, -5, 0, 1).box(-2, 3, -10, -5, 0, 1, (200, 230, 250, 110))
    note = Vox().box(-2, 2, -6, 0, -1, 1, (240, 236, 220)).box(-2, 2, -6, 0, -1, 0, (80, 60, 40))
    props = [prop("magnifier", "LowerArm_R", mag), prop("notebook", "LowerArm_L", note)]

    def search(t):
        k = env(t, 0.0, 2.6, 0.3)
        scan = osc(t, 1.3, 1) * k
        return {"Hips": (35 * k, 20 * scan, 0), "Head": (20 * k, 15 * scan, 0), "UpperArm_R": (-80 * k, 0, -6 + 15 * k), "LowerArm_R": (-14 - 30 * k, 0, 0),
                "UpperArm_L": (20 * k, 0, 6 + 10 * k), "LowerArm_L": (-14 - 70 * k, 0, 0), "UpperLeg_L": (-20 * k, 0, 0), "UpperLeg_R": (10 * k, 0, 0),
                "_hip": (0, -0.03 * k, -0.04 * k), "Tail": osc(t, 1.0, 15)}

    def aha(t):
        k = env(t, 0.2, 2.0, 0.15)
        return {"UpperArm_R": (-150 * k, 0, -6 + 10 * k), "LowerArm_R": (-14 - 20 * k, 0, 0), "Head": (-10 * k, 0, 8 * k), "Hips": (-5 * k, 0, 0),
                "UpperArm_L": (-40 * k, 0, 6 - 20 * k), "LowerArm_L": (-14 - 70 * k, 0, 0), "_hip": (0, 0.04 * env(t, 0.2, 0.5, 0.1), 0), "Tail": 35 * k}
    clips = [("Investigate", 2.6, search, lambda t: face("eyes_left" if (t % 1.3) < 0.65 else "eyes_right", "brows_angry", "mouth_pout"), lambda t: {"magnifier"}),
             ("Aha!", 2.0, aha, lambda t: face("eyes_wide" if t < 0.9 else "eyes_open", "brows_raised", "mouth_o" if t < 0.9 else "mouth_smirk"),
              lambda t: {"notebook", "hand_point"} if t > 0.2 else {"notebook"})]
    return props, clips, "as a detective: a belted tan trench coat and a checked deerstalker cap"


def outfit_ninja(p):
    gi, wrap, band = (34, 38, 56), (50, 56, 80), (196, 40, 44)
    shirt(p, gi)
    pants(p, gi)
    shoes(p, wrap)
    for s in ("L", "R"):
        p[f"LowerArm_{s}"].paint(lambda x, y, z: y in (-2, -3), wrap)
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y in (-3, -4), wrap)
    front(p, lambda x, y: y >= 4 and (x - (10 - y) // 2) in (-1, 0), wrap)                  # crossed collar
    p["Hips"].paint(lambda x, y, z: y in (2, 3), (60, 64, 76))
    h = p["Head"]
    h.box(-7, 7, 8, 10, -6, 6, band).box(-1, 1, 7, 9, -8, -6, band).box(-2, -1, 3, 8, -9, -8, band).box(1, 2, 4, 8, -9, -8, band)   # headband and tails
    h.box(-7, 7, -2, 2, -6, 6, gi).paint(lambda x, y, z: z >= 6 and y < 3, gi)              # face mask over the muzzle
    h.cut(-2, 2, 0, 2, 6, 8)                                                                 # ... with the mouth showing
    star = Vox().box(-1, 1, -2, 0, 0, 1, (170, 176, 186)).box(-3, -1, -1, 0, 0, 1, (170, 176, 186)).box(1, 3, -2, -1, 0, 1, (170, 176, 186))
    star.box(0, 1, -4, -2, 0, 1, (170, 176, 186)).box(-1, 0, 0, 2, 0, 1, (170, 176, 186))
    puff = Vox()
    for (x, y, z, r) in ((0, 4, 0, 5), (-4, 8, 1, 4), (4, 9, -1, 4), (0, 13, 0, 4), (-3, 16, 2, 3), (3, 3, 3, 3)):
        for dx in range(-r, r + 1):
            for dy in range(-r, r + 1):
                for dz in range(-r, r + 1):
                    if dx * dx + dy * dy + dz * dz <= r * r:
                        puff.v[(x + dx, y + dy, z + dz)] = (200, 200, 206, 170) if (dx + dy) % 3 else (230, 230, 234, 170)
    props = [prop("star", "LowerArm_R", star), prop("puff", "Rig", puff, at=(0.0, 0.0, 0.0))]

    def sneak(t):
        w = walk(t, 1.2, 25)
        w.update({"Hips": (20, 0, 0), "_hip": (0, -0.08 + abs(osc(t, 1.2, 0.015)), 0), "UpperArm_L": (-60, 0, 6), "LowerArm_L": (-80, 0, 0),
                  "UpperArm_R": (-50, 0, -6), "LowerArm_R": (-60, 0, 0), "Head": (-10, osc(t, 2.4, 25), 0), "Tail": -20})
        w["UpperLeg_L"] = (w["UpperLeg_L"][0] - 30, 0, 0)
        w["UpperLeg_R"] = (w["UpperLeg_R"][0] - 30, 0, 0)
        w["LowerLeg_L"] = (w["LowerLeg_L"][0] + 40, 0, 0)
        w["LowerLeg_R"] = (w["LowerLeg_R"][0] + 40, 0, 0)
        return w

    def vanish(t):
        k = env(t, 0.0, 2.4, 0.25)
        throw = env(t, 0.7, 1.0, 0.08)
        crouch = env(t, 1.0, 2.2, 0.2)
        return merge(both_knees(crouch), {"UpperArm_R": (-40 * k - 80 * throw, 0, -6 + 40 * k), "LowerArm_R": (-14 - 100 * k + 90 * throw, 0, 0),
                                          "UpperArm_L": (-40 * k, 0, 6 - 40 * k), "LowerArm_L": (-14 - 100 * k, 0, 0), "Head": (10 * k, 0, 0), "Hips": (10 * crouch, 0, 0)})
    clips = [("Sneak", 2.4, sneak, lambda t: face("eyes_left" if (t % 2.4) < 1.2 else "eyes_right", "brows_angry", "mouth_flat" if (t % 0.8) < 0.6 else "mouth_pout")),
             ("Vanish", 2.4, vanish, lambda t: face("eyes_squint" if t < 0.9 else "eyes_shut", "brows_angry", "mouth_grit" if t < 0.9 else "mouth_smirk"),
              lambda t: ({"star"} if t < 0.9 else set()) | ({"puff"} if 0.95 < t < 2.3 else set()))]
    return props, clips, "in a dark ninja suit with wrapped wrists and shins, a face mask and a red headband"


def outfit_royal(p):
    velvet, ermine, spot, gold, gem = (150, 24, 40), (248, 246, 240), (30, 28, 32), GOLD, (60, 140, 220)
    shirt(p, (240, 226, 190), sleeves="short")
    pants(p, (240, 226, 190))
    p["Hips"].box(-6, 6, -3, 11, -5, -3, velvet)                                             # the cape down the back
    p["Hips"].box(-6, 6, 9, 12, -4, 5, ermine).cut(-5, 5, 9, 12, -3, 4)                     # ermine collar
    p["Hips"].paint(lambda x, y, z: y >= 9 and (x * 3 + z) % 4 == 0 and (z >= 4 or z <= -4 or abs(x) >= 5), spot)
    front(p, lambda x, y: x in (-1, 0) and 2 <= y <= 8, gold)
    shoes(p, gold)
    h = p["Head"]
    h.box(-5, 5, 10, 12, -4, 4, gold).cut(-4, 4, 11, 12, -3, 3)                             # crown
    for x, z in ((-5, -4), (4, -4), (-5, 3), (4, 3), (-1, 3), (-1, -4), (-5, 0), (4, 0)):
        h.box(x, x + 1, 12, 14, z, z + 1, gold)
    h.box(-1, 1, 10, 12, 4, 5, gem).box(-5, -4, 11, 12, 0, 1, (220, 40, 60)).box(4, 5, 11, 12, 0, 1, (220, 40, 60))
    sceptre = Vox().box(0, 1, -10, 4, 0, 1, gold).box(-1, 2, 4, 7, -1, 2, gold).box(0, 1, 5, 6, 1, 3, gem).box(0, 1, 7, 8, 0, 1, gold)
    scroll = Vox().box(-1, 0, -12, 1, -1, 1, (220, 200, 150)).box(0, 7, -11, 0, 0, 1, (246, 236, 206)).box(7, 8, -12, 1, -1, 1, (220, 200, 150))
    scroll.box(2, 6, -4, -3, 0, 1, (120, 90, 60)).box(2, 5, -7, -6, 0, 1, (120, 90, 60)).box(3, 5, -10, -9, -1, 0, (190, 30, 40))
    props = [prop("sceptre", "LowerArm_L", sceptre), prop("scroll", "LowerArm_R", scroll, rot=(0, 0, 0))]

    def royal_wave(t):
        k = env(t, 0.0, 2.6, 0.35)
        w = osc(t, 1.0, 12) * env(t, 0.4, 2.2, 0.2)
        return {"UpperArm_R": (-40 * k, 0, -6 - 50 * k), "LowerArm_R": (-14 - 70 * k, w, 0), "UpperArm_L": (-40 * k, 0, 6 - 10 * k), "LowerArm_L": (-14 - 60 * k, 0, 0),
                "Head": (-10 * k, 0, 4 * k), "Hips": (-3 * k, 0, 0)}

    def decree(t):
        k = env(t, 0.0, 2.6, 0.3)
        return {"UpperArm_R": (-85 * k, 0, -6 + 25 * k), "LowerArm_R": (-14 - 30 * k, 0, 0), "UpperArm_L": (-20 * k, 0, 6 + 20 * k),
                "Head": (8 * k, 0, 0), "Hips": (-6 * k, 0, 0)}
    clips = [("Royal wave", 2.6, royal_wave, lambda t: face("eyes_squint", "brows_raised", "mouth_smirk" if t < 1.8 else "mouth_grin"), lambda t: {"sceptre"}),
             ("Royal decree", 2.6, decree, lambda t: face("eyes_left" if 0.4 < t < 1.2 else "eyes_open", "brows_raised", talk(t, 0.5, 2.2, "mouth_open", "mouth_smirk")),
              lambda t: {"scroll"})]
    return props, clips, "as royalty: a gold crown with jewels, a red velvet cape with an ermine collar, gold slippers"


def outfit_sailor(p):
    white, navy, red = (246, 246, 242), (36, 50, 96), (200, 40, 44)
    shirt(p, white, sleeves="short")
    pants(p, navy)
    shoes(p, BLACK)
    p["Hips"].box(-5, 5, 6, 11, -4, -3, navy).paint(lambda x, y, z: z == -4 and y == 7, white)   # the big square collar
    front(p, lambda x, y: y >= 6 and abs(x + 0.5) >= 10 - y, navy)
    p["Hips"].box(-1, 1, 5, 8, 4, 5, red).box(-2, 2, 7, 8, 4, 5, red)                      # neckerchief knot
    h = p["Head"]
    h.box(-6, 6, 10, 12, -5, 5, white).box(-6, 6, 10, 11, -5, 5, navy).bevel(-6, 6, 10, 12, -5, 5, "top")   # sailor's cap
    ring = disc(4.6, 0, 1, (240, 70, 60), hollow=2.6).paint(lambda x, y, z: (x >= 0) == (z >= 0), WHITE)
    lifering = Vox()
    for (x, y, z), c in ring.v.items():
        lifering.v[(x, -z - 5, y)] = c                                                      # stood up, facing forward
    props = [prop("lifering", "LowerArm_L", lifering, at=(0.0, -0.15, 0.0))]

    def ahoy(t):
        k = env(t, 0.0, 2.4, 0.3)
        brow = env(t, 0.1, 1.2, 0.2)
        wave = env(t, 1.1, 2.3, 0.2)
        return {"UpperArm_R": (-40 * brow - 10 * wave, 0, -6 + 30 * brow - 140 * wave), "LowerArm_R": (-14 - 120 * brow - 20 * wave, 0, osc(t, 0.4, 25) * wave),
                "UpperArm_L": (-30 * k, 0, 6 + 10 * k), "LowerArm_L": (-14 - 30 * k, 0, 0), "Head": (-6 * brow, osc(t, 1.0, 20) * brow, 0)}

    def sea_legs(t):
        k = env(t, 0.0, 2.6, 0.3)
        roll = osc(t, 1.3, 1) * k
        return {"Hips": (0, 0, 12 * roll), "Head": (8 * k, 0, -10 * roll), "UpperArm_L": (0, 0, 6 + 40 * k - 10 * roll), "UpperArm_R": (0, 0, -6 - 40 * k - 10 * roll),
                "UpperLeg_L": (0, 0, 10 * k - 8 * roll), "UpperLeg_R": (0, 0, -10 * k - 8 * roll), "_hip": (0.04 * roll, -0.02 * k, 0), "Tail": 20 * roll}
    clips = [("Ahoy!", 2.4, ahoy, lambda t: face("eyes_squint" if t < 1.1 else "eyes_open", "brows_raised", "mouth_flat" if t < 1.1 else "mouth_open" if (t % 0.4) < 0.2 else "mouth_grin"),
              lambda t: {"lifering"}),
             ("Sea legs", 2.6, sea_legs, lambda t: face("eyes_x" if t > 1.3 else "eyes_squint", "brows_worried", "mouth_wavy"))]
    return props, clips, "in a sailor suit: white top with a big navy collar, red neckerchief, navy trousers and a sailor's cap"


def outfit_firefighter(p):
    coat, band, helmet, black = (214, 176, 70), (220, 224, 220), (200, 36, 36), (36, 34, 38)
    shirt(p, coat)
    pants(p, coat)
    shoes(p, black)
    gloves(p, black)
    p["Hips"].paint(lambda x, y, z: y in (3, 7), band)
    for s in ("L", "R"):
        p[f"LowerArm_{s}"].paint(lambda x, y, z: y == -2, band)
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y == -3, band)
    front(p, lambda x, y: x in (-1, 0) and y >= 2, black)                                   # the coat's fastening
    h = p["Head"]
    h.box(-7, 7, 9, 12, -7, 6, helmet).box(-6, 6, 12, 13, -6, 5, helmet).box(-1, 1, 12, 14, -6, 5, helmet)   # helmet with a ridge
    h.box(-8, 8, 9, 10, -9, 7, helmet).box(-8, 8, 9, 10, -10, -9, helmet)                    # long back brim
    h.box(-2, 2, 10, 14, 6, 7, GOLD).box(-1, 1, 11, 13, 7, 8, (200, 36, 36))                 # front shield
    nozzle = Vox().box(-1, 1, -3, 1, -1, 1, black).box(-1, 1, -5, -3, -1, 1, SILVER).box(0, 1, 1, 6, 0, 1, (70, 70, 74))
    spray = Vox()
    for i in range(14):
        r = 1 + i // 5
        spray.box(-r, r, -6 - i, -5 - i, -r, r, (150, 200, 240, 130))
    kitten = Vox().box(-2, 2, -3, 1, -2, 1, (230, 140, 60)).box(-2, 2, 1, 4, -2, 2, (230, 140, 60)).box(-2, -1, 4, 5, -1, 1, (230, 140, 60)).box(1, 2, 4, 5, -1, 1, (230, 140, 60))
    kitten.box(-1, 0, 2, 3, 2, 3, BLACK).box(1, 2, 2, 3, 2, 3, BLACK).box(0, 1, 1, 2, 2, 3, PINK).paint(lambda x, y, z: y % 2 == 0 and z < 0, (196, 108, 40))
    props = [prop("nozzle", "LowerArm_R", nozzle), prop("spray", "LowerArm_R", spray), prop("kitten", "LowerArm_L", kitten, at=(0.05, -0.27, 0.06))]

    def hose(t):
        k = env(t, 0.0, 2.6, 0.3)
        sweep = osc(t, 1.3, 15) * env(t, 0.4, 2.3, 0.2)
        return {"UpperArm_R": (-75 * k, sweep, -6 + 15 * k), "LowerArm_R": (-14 - 10 * k, 0, 0), "UpperArm_L": (-60 * k, sweep, 6 - 20 * k), "LowerArm_L": (-14 - 30 * k, 0, 0),
                "Hips": (8 * k, sweep * 0.6, 0), "UpperLeg_L": (-25 * k, 0, 0), "LowerLeg_L": (20 * k, 0, 0), "UpperLeg_R": (20 * k, 0, 0), "_hip": (0, -0.03 * k, 0)}

    def rescue(t):
        k = env(t, 0.0, 2.6, 0.3)
        nuzzle = env(t, 1.2, 2.2, 0.2)
        return {"UpperArm_L": (-50 * k, 0, 6 - 25 * k), "LowerArm_L": (-14 - 70 * k, 0, 0), "UpperArm_R": (-40 * k, 0, -6 + 30 * k), "LowerArm_R": (-14 - 80 * k, 0, 0),
                "Head": (16 * nuzzle, 14 * nuzzle, 0), "Hips": (-4 * k, 0, 0), "Tail": osc(t, 0.6, 15)}
    clips = [("Hose down", 2.6, hose, lambda t: face("eyes_squint", "brows_angry", "mouth_grit"), lambda t: {"nozzle", "spray"} if 0.35 < t < 2.3 else {"nozzle"}),
             ("Kitten rescue", 2.6, rescue, lambda t: face("eyes_open" if t < 1.2 else "eyes_shut", "brows_raised", "mouth_grin" if t < 1.2 else "mouth_smirk"), lambda t: {"kitten"})]
    return props, clips, "in a firefighter's tan turnout coat with reflective bands, a red helmet with a gold shield, black boots and gloves"


def outfit_barista(p):
    apron, stripe, shirt_c = (150, 96, 60), (240, 226, 196), (40, 40, 46)
    shirt(p, shirt_c, sleeves="short")
    pants(p, (60, 66, 80))
    shoes(p, (240, 240, 236))
    p["Hips"].paint(lambda x, y, z: z >= 2 and y <= 8 and abs(x + 0.5) <= 4.5, apron)
    p["Hips"].paint(lambda x, y, z: z >= 2 and y in (4,) and abs(x + 0.5) <= 4.5, stripe)
    p["Hips"].box(-3, -1, 5, 6, 4, 5, stripe)                                                 # name tag
    h = p["Head"]
    h.box(-7, 7, 9, 11, -6, 6, (120, 60, 50)).box(-6, 6, 11, 12, -5, 5, (120, 60, 50)).paint(lambda x, y, z: y == 9, (150, 80, 66))   # knit beanie
    cup = disc(2.2, -1, 3, WHITE)
    add(cup, disc(1.6, 3, 4, (150, 96, 60)))
    cup.box(0, 1, 3, 4, 0, 1, WHITE).box(-1, 0, 3, 4, -1, 0, WHITE)                         # the latte heart
    cup.box(2, 4, 0, 2, 0, 1, WHITE).cut(2, 3, 1, 2, 0, 1)
    cup2 = Vox()
    for (x, y, z), c in cup.v.items():
        cup2.v[(x, y - 2, z)] = c
    pitcher = Vox().box(-2, 2, -6, 0, -2, 2, SILVER).box(-1, 1, -7, -6, 2, 4, SILVER).box(-1, 1, -6, -5, -1, 1, WHITE)
    props = [prop("latte", "LowerArm_L", cup2), prop("pitcher", "LowerArm_R", pitcher)]

    def art(t):
        k = env(t, 0.0, 2.4, 0.3)
        pour = env(t, 0.6, 1.9, 0.2)
        return merge(to_mouth_l(k * 0.8), {"UpperArm_R": (-60 * k, 0, -6 + 30 * k), "LowerArm_R": (-14 - 40 * k, 0, -20 * pour + osc(t, 0.3, 6) * pour),
                                           "Head": (25 * k, 0, 0), "Hips": (6 * k, 0, 0)})

    def sip(t):
        k = env(t, 0.0, 2.4, 0.3)
        return merge(to_mouth_l(k), {"Head": (-6 * env(t, 0.6, 1.6, 0.2), 0, 0), "UpperArm_R": (-30 * k, 0, -6 + 25 * k), "LowerArm_R": (-14 - 70 * k, 0, 0),
                                     "Tail": 25 * env(t, 1.4, 2.4, 0.2)})
    clips = [("Latte art", 2.4, art, lambda t: face("eyes_squint", "brows_worried" if t < 1.9 else "brows_raised", "mouth_tongue" if t < 1.9 else "mouth_grin"),
              lambda t: {"latte", "pitcher"}),
             ("Coffee sip", 2.4, sip, lambda t: face("eyes_shut", "brows_raised", "mouth_pout" if t < 1.5 else "mouth_smirk"), lambda t: {"latte"})]
    return props, clips, "as a barista: a black tee under a brown apron with a name tag, and a knit beanie"


def outfit_rockstar(p):
    leather, tee, stud, shades = (30, 30, 34), (196, 36, 44), (200, 204, 210), (20, 20, 24)
    shirt(p, leather)
    front(p, lambda x, y: abs(x + 0.5) <= 1.5 and y >= 2, tee)
    p["Hips"].paint(lambda x, y, z: y >= 2 and (x + y) % 3 == 0 and z == 3 and abs(x + 0.5) >= 2.5, stud)
    for s in ("L", "R"):
        p[f"UpperArm_{s}"].paint(lambda x, y, z: y == -1 and (x + z) % 2 == 0, stud)
    pants(p, (60, 70, 100))
    p["Hips"].paint(lambda x, y, z: y == 1, BLACK).box(-1, 1, 1, 2, 4, 5, SILVER)
    shoes(p, BLACK)
    h = p["Head"]
    h.box(-6, -1, 3, 7, 6, 7, shades).box(1, 6, 3, 7, 6, 7, shades).box(-1, 1, 5, 6, 6, 7, shades).box(-7, -6, 5, 6, -2, 6, shades).box(6, 7, 5, 6, -2, 6, shades)   # shades
    gt = Vox()
    body_c, pick = (220, 50, 50), WHITE
    gt.box(-4, 3, -3, 4, 0, 2, body_c).box(-5, 4, -2, 2, 0, 2, body_c).box(-3, 2, 4, 6, 0, 2, body_c)   # the guitar's body, at the belly
    gt.box(-2, 1, -2, 3, 2, 3, pick).box(-3, 2, 0, 1, 2, 3, BLACK)
    gt.box(3, 16, 3, 5, 1, 2, (110, 70, 40)).box(16, 19, 3, 6, 1, 2, BLACK)                # neck to the cat's left
    for x in range(5, 16, 3):
        gt.box(x, x + 1, 3, 5, 2, 3, SILVER)
    props = [prop("guitar", "Hips", gt, at=(-0.02, 0.18, 0.2), rot=(0, 0, 18))]

    def shred(t):
        k = env(t, 0.0, 2.6, 0.25)
        strum = osc(t, 0.2, 18) * env(t, 0.3, 2.4, 0.1)
        bang = osc(t, 0.4, 14) * env(t, 0.5, 2.4, 0.1)
        return {"UpperArm_L": (-55 * k, 0, 6 + 10 * k), "LowerArm_L": (-14 - 40 * k, -20 * k, 0), "UpperArm_R": (-25 * k + strum, 0, -6 + 25 * k),
                "LowerArm_R": (-14 - 60 * k, 0, 0), "Head": (12 * k + bang, 0, 0), "Hips": (4 * k, 0, 0), "UpperLeg_L": (-15 * k, 0, 8 * k), "UpperLeg_R": (10 * k, 0, -8 * k),
                "Tail": osc(t, 0.4, 30)}

    def slide(t):
        k = env(t, 0.0, 2.6, 0.25)
        return merge(both_knees(k), {"Hips": (-18 * k, 0, 0), "Head": (-15 * k, 0, 0), "UpperArm_L": (-55 * k, 0, 6 + 10 * k), "LowerArm_L": (-14 - 40 * k, -20 * k, 0),
                                     "UpperArm_R": (-20 * k, 0, -6 - 120 * env(t, 1.2, 2.4, 0.2)), "LowerArm_R": (-14 - 30 * k, 0, 0), "_hip": (0, 0, 0.3 * ramp(t, 0.0, 1.0) * k)})
    clips = [("Shred", 2.6, shred, lambda t: face("eyes_shut" if (t % 0.8) < 0.5 else "eyes_squint", "brows_angry", "mouth_grit" if (t % 0.4) < 0.2 else "mouth_open"), lambda t: {"guitar"}),
             ("Power slide", 2.6, slide, lambda t: face("eyes_shut", "brows_raised", "mouth_open"), lambda t: {"guitar"})]
    return props, clips, "as a rock star: a studded black leather jacket over a red tee, jeans, boots and dark shades"


def outfit_dj(p):
    hoodie, string, cans, cushion = (60, 200, 190), (240, 240, 236), (40, 40, 46), (200, 60, 160)
    shirt(p, hoodie)
    pants(p, (50, 50, 60))
    shoes(p, (240, 240, 236))
    p["Hips"].box(-5, 5, 9, 11, -5, -3, hoodie)                                              # the hood, down
    p["Hips"].box(-1, 0, 6, 10, 4, 5, string).box(1, 2, 6, 10, 4, 5, string)
    front(p, lambda x, y: 3 <= y <= 5 and abs(x + 0.5) <= 3, (40, 170, 160))                 # the pouch pocket
    h = p["Head"]
    h.box(-7, 7, 11, 12, -1, 1, cans)                                                         # headphones: the band over the top
    for x0 in (-9, 7):
        h.box(x0, x0 + 2, 3, 9, -3, 3, cans).box(x0 + (2 if x0 < 0 else -1), x0 + (3 if x0 < 0 else 0), 4, 8, -2, 2, cushion)
        h.box(x0 + (0 if x0 < 0 else 1), x0 + (1 if x0 < 0 else 2), 9, 12, -1, 1, cans)
    rec = disc(4.5, -1, 0, (24, 24, 28))                                                    # a record, flat to the forearm (faces out when held up)
    rec.paint(lambda x, y, z: (x + 0.5) ** 2 + (z + 0.5) ** 2 <= 2.5, (230, 70, 140)).box(0, 1, -2, -1, 0, 1, WHITE)
    props = [prop("record", "LowerArm_R", rec)]

    def drop(t):
        k = env(t, 0.0, 2.8, 0.25)
        bop = osc(t, 0.5, 1)
        drop_ = env(t, 1.6, 2.6, 0.1)
        return {"UpperArm_L": (-30 * k, 0, 6 - 20 * k), "LowerArm_L": (-14 - 125 * k, 0, 0), "Head": (10 * bop * k, 0, 6 * k), "_hip": (0, -abs(bop) * 0.03 * k, 0),
                "UpperArm_R": (-60 * k - 100 * drop_ + 20 * bop * drop_, 0, -6 - 10 * k), "LowerArm_R": (-14 - 30 * k, 0, 0), "UpperLeg_L": (-12 * abs(bop) * k, 0, 0),
                "LowerLeg_L": (20 * abs(bop) * k, 0, 0), "Tail": 20 * bop}

    def scratch(t):
        k = env(t, 0.0, 2.4, 0.25)
        s = osc(t, 0.3, 1) * env(t, 0.3, 2.1, 0.1)
        return {"UpperArm_R": (-60 * k, 25 * s, -6 + 20 * k), "LowerArm_R": (-14 - 20 * k, 0, 0), "UpperArm_L": (-30 * k, 0, 6 - 20 * k), "LowerArm_L": (-14 - 125 * k, 0, 0),
                "Head": (14 * k, -8 * s, 6 * k), "Hips": (4 * k, 0, 0)}
    clips = [("Drop the beat", 2.8, drop, lambda t: face("eyes_shut" if t < 1.6 else "eyes_wide", "brows_raised", "mouth_smirk" if t < 1.6 else "mouth_open")),
             ("Scratch", 2.4, scratch, lambda t: face("eyes_squint", "brows_angry", "mouth_pout" if (t % 0.3) < 0.15 else "mouth_o"), lambda t: {"record"})]
    return props, clips, "as a DJ: a teal hoodie, white trainers and big pink-cushioned headphones"


def outfit_gardener(p):
    denim, tshirt, straw, flower = (70, 100, 150), (110, 170, 80), (226, 200, 120), (230, 80, 110)
    shirt(p, tshirt, sleeves="short")
    pants(p, denim)
    p["Hips"].paint(lambda x, y, z: z >= 2 and abs(x + 0.5) <= 3.5 and y <= 8, denim)       # overall bib
    for x0 in (-3, 2):
        p["Hips"].paint(lambda x, y, z, x0=x0: x == x0 and y >= 8, denim)
    p["Hips"].box(-1, 1, 5, 7, 4, 5, (90, 120, 170))
    shoes(p, (110, 160, 80))
    h = p["Head"]
    h.box(-10, 10, 9, 10, -9, 9, straw).bevel(-10, 10, 9, 10, -9, 9).box(-6, 6, 10, 13, -5, 5, straw).box(-6, 6, 10, 11, -5, 5, (160, 60, 50))   # sun hat
    h.paint(lambda x, y, z: (x + z) % 3 == 0 and y in (9, 11, 12), (200, 176, 100))
    h.box(4, 6, 11, 13, 5, 6, flower).box(4, 5, 11, 12, 6, 7, (250, 220, 80))
    can = Vox().box(-3, 3, -7, -1, -2, 3, (90, 160, 120)).box(-1, 1, -1, 1, -1, 2, (90, 160, 120)).box(3, 5, -5, -4, 0, 1, (90, 160, 120)).box(5, 7, -4, -3, 0, 1, (90, 160, 120)).box(7, 8, -4, -2, -1, 2, SILVER)
    drops = Vox()
    for (x, y) in ((9, -4), (10, -7), (8, -9), (10, -11), (9, -13)):
        drops.box(x, x + 1, y, y + 1, 0, 1, (140, 190, 240, 150))
    carrot = Vox().box(-1, 1, -12, -2, -1, 1, (236, 120, 40)).box(0, 1, -13, -12, 0, 1, (236, 120, 40)).box(-1, 1, -2, 2, -1, 1, (80, 160, 60)).box(-2, 2, 1, 3, 0, 1, (80, 160, 60))
    carrot.box(-2, 2, -9, -8, -1, 1, (210, 100, 30))
    props = [prop("can", "LowerArm_R", can), prop("drops", "LowerArm_R", drops), prop("carrot", "LowerArm_R", carrot)]

    def water(t):
        k = env(t, 0.0, 2.4, 0.3)
        tip = env(t, 0.5, 2.0, 0.2)
        return {"UpperArm_R": (-60 * k, 0, -6 - 10 * k), "LowerArm_R": (-14 - 10 * k, 0, -35 * tip), "Head": (20 * k, -20 * k, 0), "Hips": (6 * k, -15 * k, 0),
                "UpperArm_L": (0, 0, 6 + 10 * k)}

    def harvest(t):
        crouch = env(t, 0.0, 1.2, 0.25)
        yank = env(t, 1.0, 2.6, 0.12)
        return merge(both_knees(crouch * 0.7), {"Hips": (35 * crouch - 10 * yank, 0, 0), "Head": (20 * crouch - 15 * yank, 0, 0),
                                                "UpperArm_R": (-50 * crouch - 120 * yank, 0, -6 - 20 * yank), "LowerArm_R": (-14 - 10 * yank, 0, 0),
                                                "UpperArm_L": (-50 * crouch, 0, 6 + 40 * yank), "Tail": 30 * yank})
    clips = [("Water the plants", 2.4, water, lambda t: face("eyes_open" if t < 0.5 else "eyes_squint", "brows_raised", "mouth_o" if 0.5 < t < 2.0 else "mouth_grin"),
              lambda t: {"can", "drops"} if 0.6 < t < 2.0 else {"can"}),
             ("Harvest", 2.6, harvest, lambda t: face("eyes_squint" if t < 1.0 else "eyes_wide", "brows_worried" if t < 1.0 else "brows_raised", "mouth_grit" if t < 1.1 else "mouth_grin"),
              lambda t: {"carrot"})]
    return props, clips, "as a gardener: denim overalls over a green tee, green boots and a straw sun hat with a flower"


def outfit_painter(p):
    smock, beret = (240, 238, 232), (200, 40, 50)
    shirt(p, smock)
    pants(p, (60, 60, 70))
    shoes(p, (110, 70, 40))
    blobs = [(230, 60, 60), (60, 120, 220), (250, 200, 60), (80, 180, 90)]
    p["Hips"].paint(lambda x, y, z: y >= 1 and B.hash3(x, y, z, 7) > 0.9, blobs[0])
    p["Hips"].paint(lambda x, y, z: y >= 1 and B.hash3(x, y, z, 8) > 0.92, blobs[1])
    p["Hips"].paint(lambda x, y, z: y >= 1 and B.hash3(x, y, z, 9) > 0.93, blobs[2])
    p["Hips"].box(-2, 2, 9, 11, 4, 5, (40, 40, 44)).box(-1, 1, 7, 9, 4, 5, (40, 40, 44))  # floppy bow
    h = p["Head"]
    h.box(-7, 6, 10, 12, -6, 5, beret).box(-8, 4, 11, 12, -5, 4, beret).box(0, 1, 12, 13, -1, 0, beret)   # beret, set at an angle
    brush = Vox().box(0, 1, -2, 6, 0, 1, (150, 110, 60)).box(0, 1, -3, -2, 0, 1, SILVER).box(-1, 2, -5, -3, 0, 1, (60, 120, 220))
    pal = Vox().box(-4, 5, -1, 0, -4, 4, (210, 170, 110)).cut(-1, 1, -1, 0, -1, 1)
    for i, (x, z) in enumerate(((-3, -3), (0, -3), (3, -3), (-3, 2), (3, 1))):
        pal.box(x, x + 1, 0, 1, z, z + 1, (blobs + [WHITE])[i])
    props = [prop("brush", "LowerArm_R", brush), prop("palette", "LowerArm_L", pal)]

    def paint_(t):
        k = env(t, 0.0, 2.6, 0.3)
        st = osc(t, 0.5, 1) * env(t, 0.4, 2.3, 0.15)
        return merge({"UpperArm_L": (-35 * k, 0, 6 + 15 * k), "LowerArm_L": (-14 - 50 * k, 0, 0)}, {"UpperArm_R": (-85 * k + 15 * st, 0, -6 + 10 * k), "LowerArm_R": (-14 - 30 * k - 10 * st, 0, 0), "Head": (0, 0, 10 * k + 4 * st),
                                 "Hips": (0, -10 * k, 0)})

    def master(t):
        back = env(t, 0.0, 2.6, 0.3)
        frame = env(t, 0.6, 2.2, 0.2)
        return {"_hip": (0, 0, -0.05 * back), "Hips": (-6 * back, 0, 0), "Head": (-4 * back, 0, 12 * frame), "UpperArm_L": (-90 * frame, 0, 6 - 30 * frame),
                "LowerArm_L": (-14 - 80 * frame, 0, 0), "UpperArm_R": (-90 * frame, 0, -6 + 30 * frame), "LowerArm_R": (-14 - 80 * frame, 0, 0)}
    clips = [("Paint", 2.6, paint_, lambda t: face("eyes_squint", "brows_normal", "mouth_tongue" if (t % 1.0) < 0.6 else "mouth_pout"), lambda t: {"brush", "palette"}),
             ("Masterpiece", 2.6, master, lambda t: face("eyes_squint" if t < 1.6 else "eyes_shut", "brows_raised", "mouth_o" if t < 1.6 else "mouth_grin"))]
    return props, clips, "as a painter: a white smock spattered with paint, a black floppy bow and a red beret worn at an angle"


def outfit_scientist(p):
    coat, goggle, lens = (246, 246, 244), (60, 60, 66), (120, 200, 210, 140)
    shirt(p, (140, 170, 210))
    p["Hips"].paint(lambda x, y, z: not (z == 3 and abs(x + 0.5) <= 1.5 and y >= 3), coat)  # lab coat, open at the front
    for s in ("L", "R"):
        p[f"UpperArm_{s}"].paint(lambda *_: True, coat)
        p[f"LowerArm_{s}"].paint(lambda x, y, z: y > -4, coat)
    p["Hips"].box(-6, 6, -4, 2, -4, 5, coat).cut(-5, 5, -4, 2, -3, 4).cut(-2, 2, -4, 2, 4, 5)
    pants(p, (60, 60, 70), y1=0)
    shoes(p, (40, 40, 44))
    front(p, lambda x, y: x == 3 and y in (6, 7), (60, 120, 220))                          # pen in the pocket
    h = p["Head"]
    h.box(-7, 7, 9, 10, -6, 6, goggle).box(-5, -1, 9, 12, 6, 7, goggle).box(1, 5, 9, 12, 6, 7, goggle)   # goggles pushed up
    h.box(-4, -2, 10, 11, 7, 8, lens).box(2, 4, 10, 11, 7, 8, lens)
    flask = Vox().box(-1, 1, -1, 2, -1, 1, (220, 236, 240, 130))
    for y, r in ((-2, 1.6), (-3, 2.2), (-4, 2.6), (-5, 2.6), (-6, 2.2)):
        add(flask, disc(r, y, y + 1, (110, 230, 110, 200) if y <= -3 else (220, 236, 240, 130)))
    bubbles = Vox().box(0, 1, 3, 4, 0, 1, (160, 250, 160, 180)).box(-1, 0, 5, 6, 0, 1, (160, 250, 160, 180)).box(1, 2, 7, 8, 0, 1, (160, 250, 160, 180))
    props = [prop("flask", "LowerArm_R", flask), prop("bubbles", "LowerArm_R", bubbles)]

    def mix(t):
        k = env(t, 0.0, 2.4, 0.3)
        swirl = osc(t, 0.3, 10) * env(t, 0.4, 1.4, 0.1)
        boom = env(t, 1.5, 2.4, 0.08)
        return {"UpperArm_R": (-70 * k, 0, -6 + 20 * k), "LowerArm_R": (-14 - 40 * k, 0, swirl), "Head": (10 * k - 20 * boom, 0, 0), "Hips": (-10 * boom, 0, 0),
                "UpperArm_L": (-30 * boom, 0, 6 + 50 * boom), "_hip": (0, 0, -0.04 * boom), "Tail": 40 * boom}

    def eureka(t):
        k = env(t, 0.1, 2.2, 0.2)
        hop = abs(math.sin(math.pi * clamp01((t - 0.3) / 0.5))) * env(t, 0.3, 0.8, 0.05)
        return merge(overhead_r(k), overhead_l(k), {"_hip": (0, 0.1 * hop, 0), "Head": (-14 * k, 0, 0), "Hips": (-6 * k, 0, 0), "Tail": 35 * k})
    clips = [("Mix it", 2.4, mix, lambda t: face("eyes_squint" if t < 1.5 else "eyes_x", "brows_raised" if t < 1.5 else "brows_worried", "mouth_o" if t < 1.5 else "mouth_wavy"),
              lambda t: {"flask", "bubbles"} if 0.4 < t < 1.6 else {"flask"}),
             ("Eureka!", 2.2, eureka, lambda t: face("eyes_wide", "brows_raised", "mouth_open" if t < 1.4 else "mouth_grin"), lambda t: {"flask", "bubbles"})]
    return props, clips, "as a scientist: an open white lab coat over a blue shirt, a pen in the pocket and goggles pushed up on the head"


def outfit_cowboy(p):
    hat, vest, band, jeans = (120, 76, 44), (150, 100, 60), (196, 40, 44), (60, 84, 130)
    shirt(p, (230, 214, 180))
    p["Hips"].paint(lambda x, y, z: y >= 2 and (abs(x + 0.5) >= 2.5 or z < 3), vest)
    p["Hips"].box(-4, 4, 9, 11, 3, 5, band).box(-2, 2, 7, 9, 4, 5, band).paint(lambda x, y, z: z >= 3 and y >= 7 and (x + y) % 3 == 0 and (x, y, z) in p["Hips"].v and p["Hips"].v[(x, y, z)] == band, WHITE)
    pants(p, jeans)
    p["Hips"].paint(lambda x, y, z: y == 1, (70, 44, 30)).box(-2, 2, 1, 2, 4, 5, (220, 200, 140))   # belt and buckle
    shoes(p, (100, 60, 36))
    for s in ("L", "R"):
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y >= -4 and y <= -3, (100, 60, 36))
    h = p["Head"]
    h.box(-11, 11, 9, 10, -9, 9, hat).bevel(-11, 11, 9, 10, -9, 9)                          # wide brim
    h.box(-11, -9, 10, 11, -8, 8, hat).box(9, 11, 10, 11, -8, 8, hat)                       # turned up at the sides
    h.box(-6, 6, 10, 14, -5, 5, hat).cut(-1, 1, 13, 14, -5, 5).box(-6, 6, 10, 11, -5, 5, (60, 40, 26))   # crown with a crease
    lasso = Vox()
    for a in range(0, 360, 12):
        x, z = 7 * math.cos(math.radians(a)), 7 * math.sin(math.radians(a))
        lasso.box(int(round(x)), int(round(x)) + 1, -1, 0, int(round(z)), int(round(z)) + 1, (210, 180, 120))
    lasso.box(0, 1, -1, 1, -7, 0, (210, 180, 120))
    props = [prop("lasso", "LowerArm_R", lasso, at=(0.0, -0.28, 0.0))]

    def lasso_(t):
        k = env(t, 0.0, 2.6, 0.25)
        throw = env(t, 1.9, 2.4, 0.08)
        return {"UpperArm_R": (-160 * k + 80 * throw, osc(t, 0.4, 20) * k, -6 - 10 * k), "LowerArm_R": (-14 - 10 * k, 0, 0), "UpperArm_L": (0, 0, 6 + 25 * k),
                "Head": (-10 * k, 0, 0), "UpperLeg_L": (-20 * k, 0, 0), "LowerLeg_L": (20 * k, 0, 0), "Hips": (-3 * k + 8 * throw, 0, 0)}

    def yeehaw(t):
        hop = abs(math.sin(math.pi * clamp01((t - 0.3) / 0.6))) * env(t, 0.3, 0.9, 0.05)
        k = env(t, 0.1, 2.2, 0.2)
        return merge(overhead_r(k), {"LowerArm_R": (0, 0, osc(t, 0.3, 30) * k), "_hip": (0, 0.12 * hop, 0), "UpperLeg_L": (-40 * hop, 0, 0),
                                     "LowerLeg_L": (60 * hop, 0, 0), "UpperArm_L": (0, 0, 6 + 30 * k), "Head": (-12 * k, 0, 0), "Tail": 40 * k})
    clips = [("Lasso", 2.6, lasso_, lambda t: face("eyes_squint", "brows_angry", "mouth_smirk" if t < 1.9 else "mouth_open"), lambda t: {"lasso"}),
             ("Yeehaw!", 2.2, yeehaw, lambda t: face("eyes_shut" if t < 1.0 else "eyes_open", "brows_raised", "mouth_open" if t < 1.3 else "mouth_grin"))]
    return props, clips, "as a cowhand: a brown cowboy hat, a leather waistcoat over a cream shirt, a red bandana, jeans and boots"


def outfit_ballerina(p):
    leo, tutu, tutu2, shoe = (246, 170, 196), (250, 206, 222), (246, 186, 208), (240, 160, 186)
    shirt(p, leo, sleeves="none")
    p["Hips"].paint(lambda x, y, z: y < 2, leo)
    for s in ("L", "R"):
        p[f"UpperLeg_{s}"].paint(lambda x, y, z: y >= -1, leo)
    shoes(p, shoe)
    for s in ("L", "R"):
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y == -4, shoe)
    add(p["Hips"], disc(8.6, 0, 1, tutu, hollow=4.5), disc(7.4, 1, 2, tutu2, hollow=4.5))   # the tutu
    p["Hips"].paint(lambda x, y, z: y in (0, 1) and (x + z) % 3 == 0 and (abs(x + 0.5) > 5 or abs(z + 0.5) > 4), WHITE)
    h = p["Head"]
    h.box(-5, 5, 10, 11, -1, 1, SILVER).box(-1, 1, 11, 12, -1, 1, SILVER).box(-1, 1, 11, 12, 1, 2, (190, 220, 250))   # tiara
    h.box(-3, -2, 10, 11, 1, 2, (190, 220, 250)).box(2, 3, 10, 11, 1, 2, (190, 220, 250))
    ribbon = Vox().box(0, 1, -10, 1, 0, 1, (240, 240, 240))
    for i in range(14):
        x = int(round(3 * math.sin(i * 0.7)))
        ribbon.box(x, x + 2, -10 - i, -9 - i, 0, 1, (230, 70, 130))
    props = [prop("ribbon", "LowerArm_R", ribbon)]

    def pirouette(t):
        k = env(t, 0.0, 2.6, 0.3)
        spin = ramp(t, 0.5, 2.1)
        return {"Hips": (0, 720 * spin, 0), "UpperArm_L": (-170 * k, 0, 6 + 10 * k), "UpperArm_R": (-170 * k, 0, -6 - 10 * k), "LowerArm_L": (-14 - 40 * k, 0, 0),
                "LowerArm_R": (-14 - 40 * k, 0, 0), "UpperLeg_R": (-40 * k, 0, -30 * k), "LowerLeg_R": (90 * k, 0, 0), "_hip": (0, 0.03 * k, 0), "Head": (-6 * k, 0, 0)}

    def ribbon_dance(t):
        k = env(t, 0.0, 2.6, 0.3)
        return {"UpperArm_R": (-120 * k + osc(t, 0.8, 40) * k, 0, -6 - 40 * k), "LowerArm_R": (-14, 0, osc(t, 0.4, 20) * k), "Hips": (0, 180 * ramp(t, 0.2, 2.4), 0),
                "UpperArm_L": (-30 * k, 0, 6 + 60 * k), "UpperLeg_L": (-30 * k, 0, 0), "_hip": (0, 0.02 * k, 0)}
    clips = [("Pirouette", 2.6, pirouette, lambda t: face("eyes_shut", "brows_raised", "mouth_smirk" if t < 2.1 else "mouth_grin")),
             ("Ribbon dance", 2.6, ribbon_dance, lambda t: face("eyes_squint" if (t % 1.2) < 0.8 else "eyes_shut", "brows_raised", "mouth_grin"), lambda t: {"ribbon"})]
    return props, clips, "as a ballerina: a pink leotard and tutu, pink ballet slippers and a silver tiara"


def outfit_hero(p):
    suit, cape, emblem, mask = (40, 80, 190), (210, 40, 50), GOLD, (30, 30, 40)
    shirt(p, suit)
    pants(p, suit)
    shoes(p, cape)
    gloves(p, cape)
    for s in ("L", "R"):
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y <= -3, cape)
    p["Hips"].paint(lambda x, y, z: y == 1, emblem)
    p["Hips"].box(-6, 6, -4, 11, -5, -3, cape)                                              # cape
    front(p, lambda x, y: (x, y) in {(-1, 5), (0, 5), (-1, 6), (0, 6), (-2, 7), (1, 7), (-1, 8), (0, 8), (-3, 6), (2, 6)} or (y == 4 and -2 <= x <= 1), emblem)   # a paw print
    h = p["Head"]
    h.box(-7, 7, 3, 7, 6, 7, mask).cut(-4, -1, 4, 6, 6, 7).cut(1, 4, 4, 6, 6, 7)          # domino mask with eye holes
    h.box(-8, -7, 4, 6, -2, 6, mask).box(7, 8, 4, 6, -2, 6, mask)

    def fly(t):
        k = env(t, 0.0, 2.6, 0.35)
        return {"Hips": (70 * k, 0, osc(t, 1.3, 4) * k), "Head": (-50 * k, 0, 0), "UpperArm_R": (-170 * k, 0, -6), "LowerArm_R": (-14 + 10 * k, 0, 0),
                "UpperArm_L": (10 * k, 0, 6 + 5 * k), "UpperLeg_L": (10 * k, 0, 0), "UpperLeg_R": (20 * k, 0, 0), "LowerLeg_R": (20 * k, 0, 0),
                "_hip": (0, 0.25 * k + osc(t, 1.3, 0.03) * k, -0.1 * k), "Tail": -40 * k}

    def landing(t):
        drop = ramp(t, 0.2, 0.55)
        k = env(t, 0.2, 2.6, 0.3)
        return merge(kneel(k), {"Hips": (25 * k, 0, 0), "Head": (-20 * env(t, 1.0, 2.6, 0.3), 0, 0), "UpperArm_R": (-30 * k, 0, -6 - 20 * k), "LowerArm_R": (-14 + 10 * k, 0, 0),
                                "UpperArm_L": (-20 * k, 0, 6 + 70 * k), "LowerArm_L": (-14, 0, 0), "_hip": (0, 0.3 * (1 - drop) * env(t, 0.0, 0.6, 0.1), 0)})
    clips = [("Fly", 2.6, fly, lambda t: face("eyes_squint", "brows_angry", "mouth_grin")),
             ("Hero landing", 2.6, landing, lambda t: face("eyes_shut" if t < 0.6 else "eyes_open", "brows_angry", "mouth_grit" if t < 1.0 else "mouth_smirk"))]
    return [], clips, "as a superhero of its own: a blue suit with a gold paw-print badge, a red cape, red boots and gloves, and a black domino mask"


def outfit_lucky(p):
    red, gold = (210, 40, 44), GOLD
    collar(p, red, bell=gold)
    p["Hips"].box(-2, 2, 6, 9, 4, 5, red).box(-1, 1, 5, 6, 4, 5, red).box(-1, 1, 7, 8, 5, 6, gold)   # red bib under the bell
    front(p, lambda x, y: (x, y) in {(-3, 4), (2, 4), (-2, 3), (1, 3)}, (240, 200, 80))
    h = p["Head"]
    h.box(-6, -3, 10, 12, 1, 2, red).box(3, 6, 10, 12, 1, 2, red)                           # red inside the ears
    coin = Vox().box(-2, 3, -6, 2, -1, 0, gold).box(-1, 2, -7, 3, -1, 0, gold).box(-1, 2, -4, 0, -2, -1, (200, 150, 30)).box(0, 1, -5, 1, -2, -1, (200, 150, 30))
    shower = Vox()
    for (x, y, z) in ((0, 0, 0), (4, 3, 1), (-4, 2, -1), (2, 7, 0), (-2, 9, 1), (5, 10, -1), (-5, 6, 0), (1, 12, 1)):
        shower.box(x, x + 2, y, y + 1, z, z + 1, gold)
    props = [prop("koban", "LowerArm_L", coin), prop("shower", "Head", shower, at=(0.0, 0.7, 0.1))]

    def beckon(t):
        k = env(t, 0.0, 2.8, 0.3)
        b = osc(t, 0.6, 1) * env(t, 0.3, 2.5, 0.2)
        return {"UpperArm_R": (-20 * k, 0, -6 - 130 * k), "LowerArm_R": (-14 - 20 * k - 50 * max(0, b), 0, 0), "UpperArm_L": (-50 * k, 0, 6 - 25 * k),
                "LowerArm_L": (-14 - 50 * k, 0, 0), "Head": (6 * max(0, b) * k, 0, 8 * k), "Tail": osc(t, 1.2, 15)}

    def fortune(t):
        k = env(t, 0.1, 2.6, 0.3)
        return merge(overhead_l(k), {"UpperArm_R": (-30 * k, 0, -6 - 50 * k), "Head": (-15 * k, 0, 0), "Hips": (-5 * k, 0, 0),
                                     "_hip": (0, 0.05 * env(t, 0.9, 1.4, 0.1), 0), "Tail": 30 * k})
    clips = [("Beckon", 2.8, beckon, lambda t: face("eyes_shut" if (t % 1.2) < 0.8 else "eyes_squint", "brows_raised", "mouth_grin"), lambda t: {"koban"}),
             ("Good fortune", 2.6, fortune, lambda t: face("eyes_up" if t < 1.0 else "eyes_wide", "brows_raised", "mouth_o" if t < 1.0 else "mouth_grin"),
              lambda t: {"koban", "shower"} if t > 0.9 else {"koban"})]
    return props, clips, "as a lucky beckoning cat: a red collar and bib with a big gold bell, red-lined ears, a gold coin in its paw"


def outfit_explorer(p):
    khaki, pocket, helmet, strap = (196, 176, 120), (176, 156, 100), (226, 214, 176), (120, 80, 46)
    shirt(p, khaki, sleeves="short")
    front(p, lambda x, y: y in (6, 7) and x in (-4, -3, 2, 3), pocket)
    pants(p, (150, 130, 90), shorts=True)
    shoes(p, (100, 66, 40))
    for s in ("L", "R"):
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y in (-4, -3), (226, 220, 206))
    p["Hips"].paint(lambda x, y, z: (z == 3 and x - y == -7) or (z == -3 and x + y == 5), strap)   # satchel strap across
    p["Hips"].box(-7, -5, 1, 5, -2, 3, strap).box(-7, -5, 4, 5, -2, 3, (90, 60, 36))
    h = p["Head"]
    h.box(-9, 9, 9, 10, -8, 8, helmet).bevel(-9, 9, 9, 10, -8, 8).box(-7, 7, 10, 13, -6, 6, helmet).bevel(-7, 7, 10, 13, -6, 6, "top")   # pith helmet
    h.box(-7, 7, 10, 11, -6, 6, (150, 120, 80)).box(-1, 1, 13, 14, -1, 1, helmet)
    mp = Vox().box(-5, 6, -1, 0, -1, 8, (236, 222, 180)).paint(lambda x, y, z: x % 3 == 0, (220, 204, 160))
    mp.box(-3, -1, -2, -1, 2, 3, (80, 150, 220)).box(1, 4, -2, -1, 4, 5, (100, 170, 90)).box(3, 4, -2, -1, 6, 7, (200, 40, 40)).box(-2, 3, -2, -1, 1, 2, (150, 100, 60))
    props = [prop("map", "LowerArm_L", mp, at=(0.0, -0.22, 0.0))]

    def read_map(t):
        k = env(t, 0.0, 2.6, 0.3)
        turn = env(t, 1.0, 1.8, 0.2)
        return merge(hold_l(k, 0.2), {"UpperArm_R": (-70 * k, 0, -6 + 25 * k), "LowerArm_R": (-14 - 40 * k, 0, 0), "LowerArm_L": (0, 60 * turn, 0),
                                      "Head": (22 * k, 0, 14 * turn), "Tail": osc(t, 1.0, 10)})

    def onward(t):
        k = env(t, 0.0, 2.4, 0.25)
        w = walk(t, 0.9, 30)
        w = {j: tuple(c * env(t, 0.6, 2.4, 0.2) for c in v) for j, v in w.items()}
        w.update({"UpperArm_R": (-95 * k, 0, -6), "LowerArm_R": (-14 + 10 * k, 0, 0), "Head": (-6 * k, 0, 0)})
        return w
    clips = [("Read the map", 2.6, read_map, lambda t: face("eyes_left" if t < 1.0 else "eyes_right", "brows_worried", "mouth_pout" if t < 1.8 else "mouth_wavy"),
              lambda t: {"map"}),
             ("Onward!", 2.4, onward, lambda t: face("eyes_open", "brows_raised", "mouth_open" if t < 0.8 else "mouth_grin"), lambda t: {"hand_point"} if t > 0.2 else set())]
    return props, clips, "as an explorer: a pith helmet, a khaki shirt with pockets, shorts, long socks, boots and a satchel"


def outfit_sweater(p):
    knit, cable, sock = (200, 60, 70), (230, 90, 96), (240, 220, 200)
    shirt(p, knit)
    p["Hips"].paint(lambda x, y, z: z == 3 and x in (-3, 2) and y % 2 == 0, cable)
    p["Hips"].paint(lambda x, y, z: z == 3 and x in (-4, 1, -2, 3) and y % 2 == 1, cable)
    p["Hips"].paint(lambda x, y, z: y == 2, (170, 40, 52))
    p["Hips"].box(-5, 5, 10, 12, -4, 5, knit).cut(-4, 4, 10, 12, -3, 4)                     # roll neck
    for s in ("L", "R"):
        p[f"LowerArm_{s}"].paint(lambda x, y, z: y == -3, (170, 40, 52))
    shoes(p, sock)
    for s in ("L", "R"):
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y <= -3, sock)
    mug = disc(2.2, -2, 3, (90, 140, 200))
    add(mug, disc(1.6, 3, 4, (110, 66, 40)))
    mug.box(0, 1, 3, 5, 0, 1, WHITE).box(-1, 0, 3, 4, 1, 2, WHITE)                          # marshmallows
    mug.box(2, 4, -1, 2, 0, 1, (90, 140, 200)).cut(2, 3, 0, 1, 0, 1)
    m2 = Vox()
    for (x, y, z), c in mug.v.items():
        m2.v[(x, y - 2, z)] = c
    props = [prop("cocoa", "LowerArm_L", m2)]

    def shiver(t):
        k = env(t, 0.0, 2.4, 0.3)
        sh = osc(t, 0.08, 3) * env(t, 0.3, 2.1, 0.1)
        return {"UpperArm_L": (-40 * k, 0, 6 - 30 * k), "LowerArm_L": (-14 - 90 * k, -40 * k, 0), "UpperArm_R": (-40 * k, 0, -6 + 30 * k), "LowerArm_R": (-14 - 90 * k, 40 * k, 0),
                "Hips": (6 * k, 0, sh), "Head": (10 * k, 0, -sh), "UpperLeg_L": (0, 0, -4 * k), "UpperLeg_R": (0, 0, 4 * k), "_hip": (0, -0.02 * k, 0), "Tail": -20 * k}

    def cocoa(t):
        k = env(t, 0.0, 2.6, 0.3)
        sip = env(t, 0.8, 1.8, 0.2)
        return merge({"UpperArm_L": (-50 * k - 12 * sip, 0, 6 - 26 * k), "LowerArm_L": (-14 - 50 * k - 10 * sip, 0, 0)},
                     {"UpperArm_R": (-50 * k, 0, -6 + 30 * k), "LowerArm_R": (-14 - 60 * k, 0, 0), "Head": (6 * k - 8 * sip, 0, 0), "Tail": 20 * env(t, 1.8, 2.6, 0.2)})
    clips = [("Shiver", 2.4, shiver, lambda t: face("eyes_squint", "brows_worried", "mouth_wavy" if (t % 0.3) < 0.15 else "mouth_grit")),
             ("Hot cocoa", 2.6, cocoa, lambda t: face("eyes_open" if t < 0.8 else "eyes_shut", "brows_raised", "mouth_pout" if t < 1.8 else "mouth_smirk"), lambda t: {"cocoa"})]
    return props, clips, "in a cosy red cable-knit roll-neck jumper and cream socks (a hairless cat feels the cold)"


def outfit_office(p):
    shirt_c, tie, glasses = (240, 242, 246), (50, 80, 170), (150, 154, 166)
    shirt(p, shirt_c)
    pants(p, (60, 62, 72))
    shoes(p, (40, 30, 26))
    p["Hips"].box(-1, 1, 3, 10, 4, 5, tie).box(-1, 1, 3, 4, 5, 6, tie).paint(lambda x, y, z: z == 4 and y % 3 == 0, (80, 110, 200))
    p["Hips"].box(-2, 2, 10, 11, 4, 5, shirt_c)
    p["Hips"].box(-6, -4, 7, 10, 3, 4, (230, 230, 230))                                      # lanyard badge
    h = p["Head"]
    h.box(-6, -1, 3, 4, 6, 7, glasses).box(-6, -1, 6, 7, 6, 7, glasses).box(-6, -5, 3, 7, 6, 7, glasses).box(-2, -1, 3, 7, 6, 7, glasses)
    h.box(1, 6, 3, 4, 6, 7, glasses).box(1, 6, 6, 7, 6, 7, glasses).box(1, 2, 3, 7, 6, 7, glasses).box(5, 6, 3, 7, 6, 7, glasses).box(-1, 1, 5, 6, 6, 7, glasses)
    h.box(-7, -6, 5, 6, -2, 6, glasses).box(6, 7, 5, 6, -2, 6, glasses)
    laptop = Vox().box(-5, 5, -1, 0, -6, 2, (170, 174, 184)).box(-4, 4, 0, 1, -5, 1, (60, 62, 70))
    laptop.box(-5, 5, 0, 8, -7, -6, (170, 174, 184)).box(-4, 4, 1, 7, -6, -5, (90, 170, 230))
    mug = disc(1.8, -2, 2, (240, 240, 240))
    mug.box(-1, 1, -1, 1, 1, 2, (50, 80, 170))
    props = [prop("laptop", "LowerArm_L", laptop, at=(0.0, -0.22, 0.05), rot=(-90, 0, 0)), prop("mug", "LowerArm_R", mug)]

    def typing(t):
        k = env(t, 0.0, 2.6, 0.3)
        tap = osc(t, 0.16, 8) * env(t, 0.3, 2.3, 0.1)
        return {"UpperArm_L": (-30 * k, 0, 6 - 10 * k), "LowerArm_L": (-14 - 50 * k, 0, 0), "UpperArm_R": (-45 * k + tap, 0, -6 + 20 * k), "LowerArm_R": (-14 - 50 * k, 0, 0),
                "Head": (22 * k, 0, 0), "Tail": osc(t, 0.6, 12)}

    def nap(t):
        droop = ramp(t, 0.3, 1.6) * (1 - ramp(t, 2.1, 2.25))
        jerk = env(t, 2.1, 2.5, 0.06)
        return merge(to_mouth_r(0.6), {"Head": (32 * droop - 12 * jerk, 0, 6 * droop), "Hips": (6 * droop, 0, 0), "UpperArm_L": (0, 0, 6 - 4 * droop),
                                       "_hip": (0, 0.02 * jerk - 0.02 * droop, 0), "Tail": -20 * droop})
    clips = [("Typing", 2.6, typing, lambda t: face("eyes_squint", "brows_angry" if t > 1.2 else "brows_normal", "mouth_flat" if t < 1.2 else "mouth_frown"), lambda t: {"laptop"}),
             ("Meeting nap", 2.8, nap, lambda t: face("eyes_squint" if t < 1.0 else ("eyes_shut" if t < 2.1 else "eyes_wide"), "brows_normal" if t < 2.1 else "brows_raised",
                                                      "mouth_flat" if t < 2.1 else "mouth_o"), lambda t: {"mug"})]
    return props, clips, "dressed for the office: a white shirt, a blue tie, grey trousers, a lanyard badge and black-rimmed glasses"


def outfit_pajamas(p):
    pj, stripe, cap, pom = (150, 190, 236), (240, 246, 252), (90, 110, 200), WHITE
    shirt(p, pj)
    pants(p, pj)
    for nm in ("Hips", "UpperArm_L", "UpperArm_R", "UpperLeg_L", "UpperLeg_R"):
        p[nm].paint(lambda x, y, z, nm=nm: (x % 3 == 0) and (nm != "Hips" or True) and p[nm].v.get((x, y, z)) == pj, stripe)
    for s in ("L", "R"):
        p[f"LowerArm_{s}"].paint(lambda x, y, z: y > -4 and x % 3 == 0, stripe)
        p[f"LowerLeg_{s}"].paint(lambda x, y, z: y > -5 and x % 3 == 0, stripe)
    shoes(p, (120, 80, 140))                                                                 # slippers
    for y in (3, 5, 7, 9):
        front(p, lambda x, yy, y=y: yy == y and x == -1, WHITE)
    h = p["Head"]
    h.box(-7, 7, 9, 11, -6, 6, cap).box(-6, 5, 11, 13, -5, 4, cap).box(-5, 3, 13, 14, -4, 2, cap)   # nightcap flopping over
    h.box(-4, 1, 14, 15, -5, 0, cap).box(-8, -4, 12, 14, -5, -1, cap).box(-10, -7, 10, 13, -5, -1, cap)
    h.box(-11, -8, 8, 11, -4, -1, pom)
    h.paint(lambda x, y, z: (x, y, z) in h.v and h.v[(x, y, z)] == cap and y % 2 == 0, (110, 130, 220))
    pillow = Vox().box(-5, 5, -9, -1, -1, 2, (246, 246, 252)).bevel(-5, 5, -9, -1, -1, 2).paint(lambda x, y, z: x in (-4, 3), (220, 226, 246))
    props = [prop("pillow", "LowerArm_R", pillow)]

    def yawn(t):
        k = env(t, 0.0, 2.6, 0.5)
        return {"UpperArm_L": (-160 * k, 0, 6 + 20 * k), "UpperArm_R": (-160 * k, 0, -6 - 20 * k), "LowerArm_L": (-14 - 30 * k, 0, 0), "LowerArm_R": (-14 - 30 * k, 0, 0),
                "Head": (-22 * k, 0, 0), "Hips": (-6 * k, 0, 0), "_hip": (0, 0.02 * k, 0), "Tail": 20 * k}

    def fight(t):
        k = env(t, 0.0, 2.4, 0.2)
        a = env(t, 0.2, 0.7, 0.12)
        b = env(t, 0.9, 1.4, 0.12)
        c = env(t, 1.6, 2.1, 0.12)
        swing = max(a, c)
        return {"UpperArm_R": (-160 * k + 110 * swing - 60 * b, 30 * b, -6 - 20 * k + 50 * b), "LowerArm_R": (-14 - 20 * k, 0, 0), "Hips": (14 * swing - 10 * b, 20 * b - 20 * swing, 0),
                "Head": (6 * swing, 0, 0), "UpperArm_L": (-30 * k, 0, 6 + 20 * k), "UpperLeg_L": (-20 * k, 0, 0), "LowerLeg_L": (20 * k, 0, 0), "Tail": osc(t, 0.4, 30)}
    clips = [("Big yawn", 2.6, yawn, lambda t: face("eyes_shut", "brows_worried" if t < 1.8 else "brows_normal", "mouth_open" if 0.4 < t < 1.9 else "mouth_wavy")),
             ("Pillow fight", 2.4, fight, lambda t: face("eyes_squint", "brows_raised", "mouth_open" if (t % 0.7) < 0.35 else "mouth_grin"), lambda t: {"pillow"})]
    return props, clips, "in striped blue pyjamas, purple slippers and a floppy nightcap with a pompom"


# id, name in the picker, outfit label, coat, outfit
CATS = [
    ("cat", "Cat", "Classic", "grey_tabby", outfit_classic),
    ("cat_chef", "Chef cat", "Chef", "orange_tabby", outfit_chef),
    ("cat_wizard", "Wizard cat", "Wizard", "black", outfit_wizard),
    ("cat_astronaut", "Astronaut cat", "Astronaut", "white", outfit_astronaut),
    ("cat_pirate", "Pirate cat", "Pirate", "calico", outfit_pirate),
    ("cat_knight", "Knight cat", "Knight", "russian_blue", outfit_knight),
    ("cat_detective", "Detective cat", "Detective", "tortie", outfit_detective),
    ("cat_ninja", "Ninja cat", "Ninja", "smoke", outfit_ninja),
    ("cat_royal", "Royal cat", "Royal", "cream", outfit_royal),
    ("cat_sailor", "Sailor cat", "Sailor", "tuxedo", outfit_sailor),
    ("cat_firefighter", "Firefighter cat", "Firefighter", "red_van", outfit_firefighter),
    ("cat_barista", "Barista cat", "Barista", "chocolate", outfit_barista),
    ("cat_rockstar", "Rock star cat", "Rock star", "bengal", outfit_rockstar),
    ("cat_dj", "DJ cat", "DJ", "lilac", outfit_dj),
    ("cat_gardener", "Gardener cat", "Gardener", "dilute_calico", outfit_gardener),
    ("cat_painter", "Painter cat", "Painter", "seal_point", outfit_painter),
    ("cat_scientist", "Scientist cat", "Scientist", "grey_white", outfit_scientist),
    ("cat_cowboy", "Cowhand cat", "Cowhand", "cinnamon", outfit_cowboy),
    ("cat_ballerina", "Ballerina cat", "Ballerina", "flame_point", outfit_ballerina),
    ("cat_hero", "Super cat", "Superhero", "silver_tabby", outfit_hero),
    ("cat_lucky", "Lucky cat", "Lucky", "lucky", outfit_lucky),
    ("cat_explorer", "Explorer cat", "Explorer", "abyssinian", outfit_explorer),
    ("cat_sweater", "Sweater cat", "Cosy sweater", "sphynx", outfit_sweater),
    ("cat_office", "Office cat", "Office", "maine_coon", outfit_office),
    ("cat_pajamas", "Sleepy cat", "Pyjamas", "tabby_white", outfit_pajamas),
]

COAT_WORDS = {
    "grey_tabby": "grey tabby", "orange_tabby": "orange tabby", "black": "black", "white": "white", "calico": "calico",
    "russian_blue": "blue-grey shorthair", "tortie": "tortoiseshell", "smoke": "smoke-grey", "cream": "fluffy cream longhair with a ruff",
    "tuxedo": "black-and-white tuxedo", "red_van": "white with a ginger crown and tail", "chocolate": "chocolate-brown", "bengal": "spotted gold",
    "lilac": "lilac", "dilute_calico": "soft blue-and-cream calico", "seal_point": "seal-point (cream with dark points)", "grey_white": "grey-and-white",
    "cinnamon": "cinnamon tabby", "flame_point": "flame-point (cream with ginger points)", "silver_tabby": "silver tabby", "lucky": "white with ginger and black spots",
    "abyssinian": "ticked ruddy", "sphynx": "hairless pink sphynx with big ears", "maine_coon": "big brown tabby with lynx ear tufts, a ruff and a bushy tail",
    "tabby_white": "brown tabby-and-white",
}

SHARED_ORDER = ["Catch a fish", "Yarn ball", "If I fits", "Laser chase", "Catnip"]


# the coat's name in the picker: "<name> cat" (the classic grey tabby is just "Cat")
COAT_NAMES = {
    "grey_tabby": "Grey tabby", "orange_tabby": "Orange tabby", "black": "Black", "white": "White", "calico": "Calico",
    "russian_blue": "Blue-grey", "tortie": "Tortoiseshell", "smoke": "Smoke", "cream": "Cream longhair", "tuxedo": "Tuxedo",
    "red_van": "Ginger-crowned", "chocolate": "Chocolate", "bengal": "Spotted", "lilac": "Lilac", "dilute_calico": "Soft calico",
    "seal_point": "Seal-point", "grey_white": "Grey-and-white", "cinnamon": "Cinnamon", "flame_point": "Flame-point",
    "silver_tabby": "Silver tabby", "lucky": "Lucky", "abyssinian": "Ticked", "sphynx": "Sphynx", "maine_coon": "Maine Coon",
    "tabby_white": "Tabby-and-white",
}


def spec_for(entry):
    """A cat: its bare coat (the outfit is a wearable now, build_outfits.py), its eight clips and
    their props. The outfit function still runs, on a copy, for the two emotes and props it gives."""
    cid, _name, outfit, coat_id, fn = entry
    coat = COATS[coat_id]
    p = cat_body(coat)
    props, own, _look = fn(copy.deepcopy(p))
    shared = shared_clips()
    # F9-F12 play the first four: the tuna, then the outfit's two, then the fish
    clips = [shared["Tuna snack"]] + own + [shared[n] for n in SHARED_ORDER]
    coat_name = COAT_NAMES[coat_id]
    label = "Cat" if cid == "cat" else f"{coat_name} cat"
    if cid == "cat":
        about = "Grey tabby cat: striped back and crown, white chest and socks, pink nose, whiskers, tall tail."
    else:
        words = COAT_WORDS[coat_id]
        about = f"{label}: {'an' if words[0] in 'aeiou' else 'a'} {words} cat."
        if words.lower() == coat_name.lower():
            about = f"{label}."
        about += f" Its own two emotes are from the {outfit} outfit, which any character can wear."
    about += " Like every cat, it snacks on tuna, catches a fish, bats a ball of yarn, squeezes into a box, chases a laser dot and goes wild for catnip."
    sway = dict(axis="z", amp=14, period=1.8)
    return dict(name=cid, label=label, parts=p, props=shared_props() + props, clips=clips, mouth=(0, -0.03, 0.05), tail_at=(0.0, 0.1, -0.15),
                tail_sway=sway, note=about, outfit=outfit, coat=coat_name)


def write_shared_props(pal_img):
    out, src = ROOT / "assets/props/cats", ROOT / "source/vox/props/cats"
    out.mkdir(parents=True, exist_ok=True)
    src.mkdir(parents=True, exist_ok=True)
    for pr in shared_props():
        if pr["name"] in ("tuna", "fish", "yarn_r", "mouse"):
            name = {"yarn_r": "yarn"}.get(pr["name"], pr["name"])
            R.write_prop(dict(pr, name=name), out / f"{name}.glb", src / f"{name}.vox", pal_img)


def main():
    from PIL import Image
    j0, bin0 = B.load_glb(B.TEMPLATE)
    iv = j0["bufferViews"][j0["images"][0]["bufferView"]]
    pal_img = Image.open(io.BytesIO(bin0[iv.get("byteOffset", 0):iv.get("byteOffset", 0) + iv["byteLength"]]))
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if "--props" in sys.argv:
        write_shared_props(pal_img)
    for entry in CATS:
        if args and entry[0] not in args:
            continue
        spec = spec_for(entry)
        glb, own, _ = B.build(spec, j0, bin0, pal_img)
        (ROOT / "assets/models" / f"{spec['name']}.glb").write_bytes(glb)
        spec = spec_for(entry)
        B.write_vox(spec, ROOT / "source/vox/characters" / f"{spec['name']}.vox")
        print(f"{spec['name']}.glb  {len(glb) // 1024} KB  own clips: {', '.join(own)}")


if __name__ == "__main__":
    main()
