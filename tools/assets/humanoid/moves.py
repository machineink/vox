"""The trial's clips, written once for every body: standing, walking, and one move for each new joint."""
import math

from .body import ease, expand, between


def f(eyes="open", brows="normal", mouth="flat"):
    return {f"eyes_{eyes}", f"brows_{brows}", f"mouth_{mouth}"}


def keyed(keys):
    keys = [(t, expand(p)) for t, p in keys]

    def at(t):
        for (a, p), (b, q) in zip(keys, keys[1:]):
            if t <= b:
                return between(p, q, (t - a) / (b - a))
        return keys[-1][1]
    return at


def idle(t):
    w = 2 * math.pi * t / 3.0
    s = math.sin(w)
    return expand(dict(chest=(1.6 * s, 0, 0), head=(-1.2 * s, 2 * math.sin(w), 0), off=(0, -0.008 + 0.004 * s, 0), A=(0.38, 0.03 + 0.008 * s, 0.08), tail=14 * math.sin(2 * w)))


WALK, STRIDE = 2 / 3, 0.29


def foot(u):
    """Forward, up and tip of a foot `u` (0 to 1) through its step; 0 is the heel coming down in front."""
    if u < 0.55:
        v = u / 0.55
        return STRIDE * (1 - 2 * v), 0.0, -16 * (1 - ease(min(1, v / 0.25))) + 26 * ease(max(0, (v - 0.65) / 0.35))
    v = (u - 0.55) / 0.45
    return STRIDE * (2 * ease(v) - 1), 0.10 * math.sin(math.pi * v), 26 + (-16 - 26) * ease(v)


def walk(t):
    u = (t / WALK) % 1
    w = 2 * math.pi * u
    r, l = foot(u), foot((u + 0.5) % 1)
    s = math.cos(w)                                             # 1: the right foot in front
    arm = lambda k: (0.37, 0.05 + 0.03 * abs(k), 0.06 + 0.25 * k)
    return expand(dict(fR=(-0.02, r[1], r[0]), tR=r[2], fL=(-0.02, l[1], l[0]), tL=l[2], off=(0.022 * math.sin(w), -0.008 - 0.012 * math.cos(2 * w), 0),
                       hip=(3, 7 * s, -2.5 * math.sin(w)), chest=(2, -13 * s, 2.5 * math.sin(w)), head=(-4, 6 * s, 0), R=arm(-s), L=arm(s), tail=18 * math.sin(w)))


BOW = dict(hip=(26, 0, 0), chest=(30, 0, 0), head=(16, 0, 0), off=(0, -0.02, -0.07), R=(-0.04, 0.24, 0.30), Rp=(1, -0.5, 0.1), L=(0.36, 0.14, -0.18), Lp=(0.6, 0.2, -1), tail=0)
KNEEL = dict(off=(0, -0.25, -0.04), hip=(4, 0, 0), chest=(10, 0, 0), head=(18, 0, 0), fR=(0, 0, -0.26), tR=58, fL=(0.02, 0, 0.18), kR=(0.1, -1, 0.5), R=(0.0, 0.26, 0.31), Rp=(1, -0.6, 0), L=(0.2, 0.06, 0.26), Lp=(0.8, 0, -0.6))
PALM = dict(RH=(0.03, 0.22, 0.40), Rp=(0.7, -1, 0.2), hip=(3, 0, 0), chest=(9, 0, 0), head=(20, 6, 4), L=(0.34, 0.02, 0.1))
STANCE = dict(fL=(0.03, 0, 0.16), fR=(0.06, 0, -0.12), kR=(0.6, 0, 1), off=(0, -0.05, 0))
READY = {**STANCE, "hip": (0, -14, 0), "chest": (-2, -12, 0), "head": (2, 22, 0), "R": (0.28, 0.32, 0.26), "Rp": (0.8, -1, -0.3), "Ra": (0, 0.9, 0.5), "L": (0.36, 0.24, 0.2), "Lp": (0.7, -0.8, -0.4)}
RAISED = {**STANCE, "off": (0.0, -0.03, -0.05), "hip": (-4, -24, 0), "chest": (-12, -26, -6), "head": (6, 44, 0), "R": (0.46, 0.84, 0.0), "Rp": (1, 0.2, -0.3), "Ra": (0.2, 0.5, -0.9), "L": (0.34, 0.36, 0.3), "Lp": (0.7, -0.8, -0.4)}
CUT = {**STANCE, "off": (0.02, -0.09, 0.09), "tR": 34, "hip": (12, 14, 0), "chest": (16, 24, 4), "head": (-8, -28, 0), "R": (0.06, 0.38, 0.44), "Rp": (1, -0.4, 0), "Ra": (-0.35, -0.1, 1), "L": (0.44, 0.2, -0.12), "Lp": (0.5, 0, -1)}
THROUGH = {**CUT, "hip": (15, 24, 0), "chest": (20, 32, 6), "head": (-12, -42, 0), "R": (-0.16, 0.14, 0.34), "Ra": (-0.9, -0.55, 0.2)}

SHUT, SORE, FIERCE = f("shut", "normal", "smirk"), f("shut", "worried", "frown"), f("squint", "angry", "grit")
# name, seconds, loops, the pose at a time, [(from, face)], holds a sword
ALL = [
    ("Idle", 3.0, True, idle, [(0, f())], False),
    ("Walk", WALK, True, walk, [(0, f())], False),
    ("Bow", 1.9, False, keyed([(0, {}), (0.6, BOW), (1.25, BOW), (1.9, {})]), [(0, f(mouth="smirk")), (0.35, SHUT), (1.5, f(mouth="smirk"))], False),
    ("Facepalm", 2.1, False, keyed([(0, {}), (0.4, PALM), (1.0, {**PALM, "head": (25, -8, 4)}), (1.6, {**PALM, "head": (23, 7, 4)}), (2.1, {})]), [(0, f("squint", "worried")), (0.3, SORE)], False),
    ("Kneel", 2.4, False, keyed([(0, {}), (0.7, KNEEL), (1.7, KNEEL), (2.4, {})]), [(0, f()), (0.5, SHUT), (1.9, f())], False),
    ("Sword swing", 0.95, False, keyed([(0, READY), (0.3, RAISED), (0.44, CUT), (0.54, THROUGH), (0.68, THROUGH), (0.95, READY)]), [(0, f("open", "angry")), (0.25, FIERCE), (0.75, f("open", "angry"))], True),
]
