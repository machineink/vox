"""Who is built on the humanoid rig: each one's blocks, a part per joint, in 5 cm blocks from the joint."""
import build_animals as B
from build_animals import Vox

from .body import STANDARD, STOUT


def split(vox, keep):
    """Two parts from one: the blocks `keep(x, y, z)` holds, and the rest."""
    a, b = Vox(vox.res), Vox(vox.res)
    for k, c in vox.v.items():
        (a if keep(*k) else b).v[k] = c
    return a, b


def moved(vox, dy):
    out = Vox(vox.res)
    out.v = {(x, y + dy, z): c for (x, y, z), c in vox.v.items()}
    return out


def blue():
    """Blue as he was, cut at the new joints."""
    spec = B.blue()
    old = spec["parts"]
    p = {"Head": old["Head"], "Tail": old["Tail"]}
    top, low = split(old["Hips"], lambda x, y, z: y >= 4)
    coat = (92, 104, 124)
    # a narrower core runs up inside the chest, so a bend at the waist opens no gap
    p["Hips"], p["Chest"] = low.box(-4, 4, 4, 6, -2, 3, coat), moved(top, -4)
    for s in "LR":
        fore, hand = split(old[f"LowerArm_{s}"], lambda x, y, z: y >= -3)
        shin, foot = split(old[f"LowerLeg_{s}"], lambda x, y, z: y >= -4)
        p |= {f"UpperArm_{s}": old[f"UpperArm_{s}"], f"LowerArm_{s}": fore, f"Hand_{s}": moved(hand, 3), f"UpperLeg_{s}": old[f"UpperLeg_{s}"], f"LowerLeg_{s}": shin, f"Foot_{s}": moved(foot, 4)}
    return dict(name="blue", label="Blue", body=STANDARD, parts=p, hand=(240, 240, 236), mouth=spec["mouth"], tail_at=spec["tail_at"], arm_shift=0.5)


def dwarf():
    """A dwarf: broad, short in the leg, long in the arm, and mostly beard."""
    skin, nose = (214, 158, 122), (200, 128, 100)
    red, red_lt, red_dk = (168, 78, 32), (196, 104, 46), (128, 54, 24)
    tunic, tunic_dk = (56, 92, 74), (42, 70, 58)
    hide, hide_dk, gold, iron, trews, sole = (122, 80, 46), (84, 54, 32), (222, 176, 64), (148, 152, 160), (92, 78, 66), (44, 34, 28)
    hair = lambda x, y, z: (red, red, red_lt, red, red_dk, red, red)[(x * x * 3 + y * 5 + z * z * 11 + x * y * 7 + y * z * 3) % 7]

    p = {}
    p["Hips"] = Vox().box(-6, 6, 0, 3, -4, 4, trews).box(-6, 6, 2, 3, -4, 4, hide_dk).box(-2, 2, 1, 3, 4, 5, gold).box(-1, 1, 2, 3, 4, 5, hide_dk).box(-5, 5, 3, 5, -3, 3, tunic_dk)
    chest = Vox().box(-6, 6, 0, 6, -4, 4, tunic)
    chest.paint(lambda x, y, z: abs(x + 0.5) > 4 and y < 5, tunic_dk)
    chest.box(-7, 7, 5, 6, -5, 4, hide).box(-7, 7, 4, 5, -5, -4, hide).paint(lambda x, y, z: y == 5 and (x + z) % 3 == 0, hide_dk)      # a hide over the shoulders
    p["Chest"] = chest
    for s in "LR":
        p[f"UpperArm_{s}"] = Vox().box(-2, 2, -5, 1, -2, 2, tunic).paint(lambda x, y, z: y == -5, tunic_dk)
        p[f"LowerArm_{s}"] = Vox().box(-2, 2, -3, 0, -2, 2, hide).paint(lambda x, y, z: y in (-1, -3), hide_dk).paint(lambda x, y, z: y == -2 and z == 1 and x in (-1, 0), gold)
        p[f"Hand_{s}"] = Vox().box(-2, 2, -2, 0, -2, 3, skin)
        p[f"UpperLeg_{s}"] = Vox().box(-3, 3, -3, 0, -3, 3, trews)
        p[f"LowerLeg_{s}"] = Vox().box(-3, 3, -2, 0, -3, 3, hide).paint(lambda x, y, z: y == -1, hide_dk)
        p[f"Foot_{s}"] = Vox().box(-3, 3, -2, 0, -3, 5, hide).paint(lambda x, y, z: y == -2, sole).paint(lambda x, y, z: z == 4 and y == -1, iron)
    h = Vox().box(-6, 6, -2, 9, -5, 5, skin)
    fuzz = Vox()
    fuzz.box(-6, 6, 8, 10, -6, 5, red).box(-6, 6, 0, 9, -6, -5, red).box(-7, -6, 2, 9, -5, 1, red).box(6, 7, 2, 9, -5, 1, red)                # hair
    fuzz.box(-7, -5, -2, 5, 0, 6, red).box(5, 7, -2, 5, 0, 6, red)                                                                            # up the jaw
    fuzz.box(-5, 5, -4, 0, 2, 7, red).box(-3, 3, -6, -4, 4, 7, red).box(-1, 1, -7, -6, 5, 7, red)                                           # the beard
    fuzz.box(-4, 4, 2, 3, 5, 6, red).box(-5, -3, 0, 2, 5, 6, red).box(3, 5, 0, 2, 5, 6, red)                                                  # moustache
    fuzz.box(-5, -3, -8, -4, 4, 6, red).box(3, 5, -8, -4, 4, 6, red)                                                                       # two braids
    for (x, y, z) in fuzz.v:
        h.v[(x, y, z)] = hair(x, y, z)
    for x0 in (-5, 3):
        h.box(x0, x0 + 2, -7, -6, 4, 6, gold)
    h.bevel(-6, 6, -2, 10, -6, 5, "top")
    h.box(-8, -6, 3, 6, 0, 2, skin).box(6, 8, 3, 6, 0, 2, skin)                                                                                  # ears
    h.box(-1, 1, 3, 5, 5, 6, skin).box(-2, 2, 2, 4, 5, 7, nose)                                                                                 # a good nose
    p["Head"] = h
    return dict(name="dwarf", label="Dwarf", body=STOUT, parts=p, hand=skin, mouth=(0, 0, 0), tail_at=None, arm_shift=0.0)


def sword():
    """Held in the fist, the blade out along +Z."""
    steel, edge, gold, grip = (188, 194, 204), (226, 230, 236), (206, 162, 60), (84, 54, 32)
    v = Vox().box(-1, 1, -1, 1, -3, 3, grip).box(-1, 1, -1, 1, -4, -3, gold).box(-1, 1, -3, 3, 3, 4, gold).box(-1, 1, -1, 1, 4, 17, steel)
    return v.box(-1, 1, 0, 1, 4, 17, edge).box(-1, 1, 0, 1, 17, 18, edge)


ALL = {"blue": blue, "dwarf": dwarf}
