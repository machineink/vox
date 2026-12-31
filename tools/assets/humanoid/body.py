"""The humanoid rig: fifteen joints, for anyone who stands on two legs and has two arms, at any
proportions. A pose says where the hands and feet are on Blue; the solver puts them in the same place
on another body: a hand on the face is on the face, a foot on the floor is flat on the floor.

A pose is a dict; anything left out is at rest. Metres and degrees, on Blue's body.

  hip, chest   the lean of each: (pitch, turn, roll). +pitch bends forward, +turn is to its left
  head         (pitch, turn, roll); +pitch looks down
  off          how far the hips move from standing: (right to left, up, forward)
  yaw          the whole body turned on the spot, feet too
  R, L         where a hand is, from the hips' joint of an upright body, moving with the chest:
               (out to its own side, up, forward)
  RH, LH       the same, but from the head's joint and turning with the head
  Rp, Lp       which way an elbow points (out, up, forward)
  Ra, La       which way a held thing points (out, up, forward), bending the wrist; left out, it is straight
  fR, fL       a foot's place, from where it stands at rest: (out, up, forward)
  tR, tL       a foot's tip: + is toes down, on the ball of the foot; - is toes up, on the heel
  nR, nL       which way a knee points (out, up, forward)
  jR, jL       a leg by its joints instead (hip pitch, hip turn, hip roll out, knee): sitting, lying, flips
  jump         the whole body off the ground, feet too
  share        how much of the lean `hip` the chest takes instead (degrees of pitch): the hands, the head and the
               legs' joints are where they would be if the hips had it all
  tail         the tail's turn, for those who have one
"""
import math
from dataclasses import dataclass

import numpy as np

from socials.pose import ease, euler, quat, rot, unit  # noqa: F401  (quat is used by the builder)

JOINTS = ["Hips", "Chest", "Head", *(f"{j}_{s}" for s in "LR" for j in ("UpperArm", "LowerArm", "Hand", "UpperLeg", "LowerLeg", "Foot"))]
PARENT = {"Hips": "Rig", "Chest": "Hips", "Head": "Chest", **{k: v for s in "LR" for k, v in {
    f"UpperArm_{s}": "Chest", f"LowerArm_{s}": f"UpperArm_{s}", f"Hand_{s}": f"LowerArm_{s}",
    f"UpperLeg_{s}": "Hips", f"LowerLeg_{s}": f"UpperLeg_{s}", f"Foot_{s}": f"LowerLeg_{s}"}.items()}}


@dataclass(frozen=True)
class Body:
    """Proportions, in metres."""
    name: str
    waist: float            # hips' joint to chest's
    neck: float             # chest's joint to head's
    shoulder: tuple         # from the chest's joint (out, up, forward)
    upper: float            # upper arm
    fore: float             # forearm, to the wrist
    hand: float             # wrist to the end of the hand
    leg_x: float            # each leg from the middle
    thigh: float
    shin: float
    ankle: float            # the ankle's height
    foot: tuple             # the sole, from under the ankle: (back, front)
    face: tuple = (0, 0)    # how far the face is from Blue's: (up, forward)
    leg: float = 0.10       # half the width of a leg
    front: float = 0.0      # how much farther forward the chest and belly are than Blue's
    arm_half: float = 0.075 # half the width of an arm
    trunk: tuple = (0.25, 0.15, 0.20)    # half the width of the trunk, and how far it goes back and forward
    head: float = 1.0       # the head's size against Blue's
    hover: float = 0.0      # how far off the ground it floats

    @property
    def hip(self):
        return self.thigh + self.shin + self.ankle

    def same_bones(self, other):
        return all(getattr(self, k) == getattr(other, k) for k in ("waist", "neck", "shoulder", "upper", "fore", "hand", "leg_x", "thigh", "shin", "ankle", "hover"))

    @property
    def arm(self):
        return self.upper + self.fore + self.hand

    @property
    def torso(self):
        return self.waist + self.neck

    def places(self):
        """Joint name -> its place in its parent."""
        out = {"Hips": (0, self.hip, 0), "Chest": (0, self.waist, 0), "Head": (0, self.neck, 0)}
        for s, sign in (("R", -1), ("L", 1)):
            out |= {f"UpperArm_{s}": (sign * self.shoulder[0], *self.shoulder[1:]), f"LowerArm_{s}": (0, -self.upper, 0), f"Hand_{s}": (0, -self.fore, 0),
                    f"UpperLeg_{s}": (sign * self.leg_x, 0, 0), f"LowerLeg_{s}": (0, -self.thigh, 0), f"Foot_{s}": (0, -self.shin, 0)}
        return out


# Blue's proportions are the ones every character had before, so their looks and clothes carry over
STANDARD = Body("standard", waist=0.20, neck=0.35, shoulder=(0.325, 0.30, 0.025), upper=0.25, fore=0.15, hand=0.10,
                leg_x=0.15, thigh=0.25, shin=0.20, ankle=0.10, foot=(-0.10, 0.20))
STOUT = Body("stout", waist=0.15, neck=0.30, shoulder=(0.40, 0.25, 0.05), upper=0.25, fore=0.15, hand=0.10,
             leg_x=0.175, thigh=0.15, shin=0.10, ankle=0.10, foot=(-0.15, 0.25), face=(0.0, -0.05), leg=0.15, arm_half=0.10, trunk=(0.30, 0.20, 0.20))
SLIM = Body("slim", waist=0.20, neck=0.35, shoulder=(0.275, 0.30, 0.0), upper=0.25, fore=0.20, hand=0.10,
            leg_x=0.10, thigh=0.30, shin=0.25, ankle=0.10, foot=(-0.10, 0.20), leg=0.075, trunk=(0.20, 0.15, 0.15), front=-0.05)
SMALL = Body("small", waist=0.15, neck=0.25, shoulder=(0.275, 0.20, 0.0), upper=0.20, fore=0.15, hand=0.10,
             leg_x=0.10, thigh=0.10, shin=0.10, ankle=0.10, foot=(-0.10, 0.20), trunk=(0.20, 0.15, 0.15), front=-0.05)
BIG = Body("big", waist=0.25, neck=0.40, shoulder=(0.525, 0.325, 0.0), upper=0.35, fore=0.25, hand=0.15,
           leg_x=0.20, thigh=0.30, shin=0.25, ankle=0.15, foot=(-0.15, 0.30), leg=0.15, arm_half=0.125, trunk=(0.40, 0.25, 0.25), front=0.05)
GIANT = Body("giant", waist=0.30, neck=0.50, shoulder=(0.60, 0.40, 0.0), upper=0.45, fore=0.30, hand=0.15,
             leg_x=0.225, thigh=0.40, shin=0.35, ankle=0.15, foot=(-0.20, 0.35), leg=0.175, arm_half=0.15, trunk=(0.45, 0.25, 0.30), front=0.10)
# half the small one, in blocks half the size, in the air
TINY = Body("tiny", waist=0.075, neck=0.125, shoulder=(0.1375, 0.10, 0.0), upper=0.10, fore=0.075, hand=0.05,
            leg_x=0.05, thigh=0.05, shin=0.05, ankle=0.05, foot=(-0.05, 0.10), leg=0.05, arm_half=0.0375, trunk=(0.10, 0.075, 0.075), front=-0.125, face=(0.0, 0.0), head=0.5, hover=0.65)
BODIES = {b.name: b for b in (STANDARD, STOUT, SLIM, SMALL, BIG, GIANT, TINY)}
HEAD_BOX = ((-0.35, -0.1, -0.3), (0.35, 0.5, 0.3))

REST = {"hip": (0, 0, 0), "chest": (0, 0, 0), "head": (0, 0, 0), "off": (0, 0, 0), "yaw": 0, "jump": 0, "tail": 0, "share": 0,
        "R": (0.38, 0.03, 0.08), "L": (0.38, 0.03, 0.08), "Rp": (0.4, -0.6, -1), "Lp": (0.4, -0.6, -1),
        "fR": (0, 0, 0), "fL": (0, 0, 0), "tR": 0, "tL": 0, "nR": (0.15, 0, 1), "nL": (0.15, 0, 1)}


def expand(p):
    """A written pose with its shorthands spelled out (`A`, `AH`, `Ap` are both hands) and rest in the gaps."""
    p = dict(p)
    for both, names in (("A", "RL"), ("AH", ("RH", "LH")), ("Ap", ("Rp", "Lp"))):
        if both in p:
            v = p.pop(both)
            for n in names:
                p.setdefault(n, v)
    q = {**REST, **p}
    # a hand goes to the head, and a wrist bends, by degrees: a clip can move between having one and not
    for s in "RL":
        q[s + "H"], q[s + "on"] = (p[s + "H"], 1.0) if s + "H" in p else ((0.1, 0.1, 0.42), 0.0)
        q[s + "a"], q[s + "bent"] = (p[s + "a"], 1.0) if s + "a" in p else ((0, 0, 1), 0.0)
    return {k: tuple(map(float, v)) if isinstance(v, (tuple, list)) else float(v) for k, v in q.items()}


def between(a, b, u):
    u = ease(u)
    # what a hand is not using yet is taken from the pose that uses it
    a, b = dict(a), dict(b)
    for s in "RL":
        for k, w in ((s + "H", s + "on"), (s + "a", s + "bent")):
            if not a[w]:
                a[k] = b[k]
            elif not b[w]:
                b[k] = a[k]
    mix = lambda x, y: tuple(i + (j - i) * u for i, j in zip(x, y)) if isinstance(x, tuple) else x + (y - x) * u
    return {k: mix(a[k], b[k]) for k in a}


def limb(to, a, b, pole, knee):
    """The two turns that put a limb's end at `to` from its root, the middle joint towards `pole`. The
    limb hangs down -Y; an elbow bends forward, a knee back."""
    d = min(max(float(np.linalg.norm(to)), abs(a - b) + 0.05), a + b - 1e-4)
    bend = math.acos(max(-1.0, min(1.0, (d * d - a * a - b * b) / (2 * a * b))))
    side = -1.0 if knee else 1.0
    end = np.array([0.0, -a - b * math.cos(bend), side * b * math.sin(bend)])
    e1, mid = unit(end), np.array([0.0, -a, 0.0])
    e2 = mid - (mid @ e1) * e1
    e2 = unit(e2) if np.linalg.norm(e2) > 1e-6 else np.array([0.0, 0.0, -side])
    f1 = unit(to)
    f2 = pole - (pole @ f1) * f1
    f2 = unit(f2) if np.linalg.norm(f2) > 1e-6 else unit(np.cross(f1, np.array([1.0, 0.0, 0.0])))
    return np.column_stack([f1, f2, np.cross(f1, f2)]) @ np.column_stack([e1, e2, np.cross(e1, e2)]).T, rot((1, 0, 0), side * -math.degrees(bend))


def swing(a, b, share=1.0):
    """The shortest turn that takes direction `a` to `b`, or a `share` of it."""
    axis, c = np.cross(a, b), float(np.clip(a @ b, -1, 1))
    n = np.linalg.norm(axis)
    return np.eye(3) if n < 1e-6 else rot(tuple(axis / n), share * math.degrees(math.acos(c)))


def lift(body, tip):
    """How far a foot tipped by `tip` degrees raises its ankle, and moves it, with the sole's end on the floor."""
    r = rot((1, 0, 0), tip)
    pivot = np.array([0.0, -body.ankle, body.foot[1] if tip > 0 else body.foot[0]])
    return -(r @ pivot)[1], pivot[2] - (r @ pivot)[2]


def tipped(body, tip):
    """The tip that raises this body's ankle as much, for the length of its legs, as `tip` raises Blue's: a
    long foot under a short leg goes up less far."""
    want = (lift(STANDARD, tip)[0] - STANDARD.ankle) * body.hip / STANDARD.hip
    lo, hi = 0.0, abs(tip)
    side = 1 if tip > 0 else -1
    if body is STANDARD or lift(body, tip)[0] - body.ankle <= want:
        return tip
    for _ in range(24):
        mid = (lo + hi) / 2
        lo, hi = (mid, hi) if lift(body, side * mid)[0] - body.ankle < want else (lo, mid)
    return side * lo


def hang(body, roots, ankles, y):
    """The hips' height nearest `y` from which both legs reach their feet, neither over-long nor over-folded."""
    far, near = body.thigh + body.shin - 1e-3, abs(body.thigh - body.shin) + 0.055
    ys = y + np.arange(-160, 161) * 0.0025
    cost = np.abs(ys - y)
    for root, ankle in zip(roots, ankles):
        d = np.sqrt((ankle[0] - root[0]) ** 2 + (ankle[2] - root[2]) ** 2 + (ankle[1] - root[1] - ys) ** 2)
        cost = cost + 1000 * (np.maximum(0, d - far) + np.maximum(0, near - d))
        cost = cost + np.where(ys + root[1] < ankle[1], 0.5, 0)              # hips under an ankle only if they must be
    return float(ys[int(np.argmin(cost))])


def solve(body, p, missed=None, raised=0.0):
    """Joint name -> rotation matrix, and the hips' place, for an expanded pose on `body`. `missed` is a
    dict that is given how far each hand and foot ends from where the pose wants it, in metres. `raised` holds the hips
    higher than the pose says (it is used here, to keep a kneeling knee out of the floor)."""
    B = STANDARD
    missed = {} if missed is None else missed
    legs, arms = body.hip / B.hip, body.shoulder[0] / B.shoulder[0]
    spin = rot((0, 1, 0), p["yaw"])
    h = spin @ euler(*p["hip"]) @ rot((1, 0, 0), -p["share"])
    out = {"Hips": h, "Chest": rot((1, 0, 0), p["share"]) @ euler(*p["chest"]), "Head": euler(*p["head"]), "Tail": rot((1, 0, 0), -10) @ rot((0, 1, 0), p["tail"])}
    ox, oy, oz = (v * legs for v in p["off"])
    at = spin @ np.array([ox, 0.0, oz]) + np.array([0.0, body.hip + oy + p["jump"] + raised, 0.0])
    sides = (("R", -1), ("L", 1))
    joints = [s for s, _ in sides if "j" + s in p]
    # ---- feet: the ankle goes where it must for the sole to touch, however the foot is tipped
    ankles, flat = {}, {}
    for s, sign in sides:
        fo, fy, fz = p["f" + s]
        tip = tipped(body, p["t" + s])
        flat[s] = spin @ rot((1, 0, 0), tip)
        rise, slide = lift(body, tip)
        ankles[s] = spin @ np.array([sign * (body.leg_x + fo * legs), 0.0, fz * legs + slide]) + np.array([0.0, fy * legs + rise + p["jump"], 0.0])
    planted = [(s, sign) for s, sign in sides if s not in joints]
    if planted:
        roots = [np.array([at[0], 0, at[2]]) + h @ np.array([sign * body.leg_x, 0, 0]) for _, sign in planted]
        at = np.array([at[0], hang(body, roots, [ankles[s] for s, _ in planted], at[1]), at[2]])
    for s, sign in sides:
        if s in joints:                                                       # a leg given by its joints: sitting, lying, flips
            x, turn, roll, knee = p["j" + s]
            out[f"UpperLeg_{s}"], out[f"LowerLeg_{s}"], out[f"Foot_{s}"] = rot((1, 0, 0), p["share"]) @ euler(x, sign * turn, sign * roll), rot((1, 0, 0), knee), np.eye(3)
        else:
            o, y, z = p["n" + s]
            root = np.array([sign * body.leg_x, 0.0, 0.0])
            up, low = limb(h.T @ (ankles[s] - at) - root, body.thigh, body.shin, h.T @ spin @ np.array([sign * o, y, z]), True)
            out[f"UpperLeg_{s}"], out[f"LowerLeg_{s}"], out[f"Foot_{s}"] = up, low, (h @ up @ low).T @ flat[s]
            end = at + h @ (root + up @ (np.array([0, -body.thigh, 0]) + low @ np.array([0, -body.shin, 0])))
            missed["f" + s] = float(np.linalg.norm(end - ankles[s]))
        # ---- hands: on this body's chest, or this body's face
        o, y, z = p[s]
        # a hand on the body is as far up it as on Blue; one out at the side hangs as far below the shoulder
        side = min(1.0, max(0.0, (o - 0.15) / 0.15))
        on, low_ = y * body.torso / B.torso - body.waist, body.shoulder[1] - (B.shoulder[1] + B.waist - y) * body.arm / B.arm
        chest = np.array([sign * o * arms, on + (low_ - on) * side, z + body.front * (1 - side)])
        o, y, z = p[s + "H"]
        face = np.array([0.0, body.neck, 0.0]) + out["Head"] @ np.array([sign * o * body.head, y * body.head + body.face[0], z * body.head + body.face[1]])
        to = chest + (face - chest) * p[s + "on"] - np.array([sign * body.shoulder[0], *body.shoulder[1:]])
        o, y, z = p[s + "p"]
        up, low = limb(to, body.upper, body.fore + body.hand, np.array([sign * o, y, z]), False)
        missed[s] = float(np.linalg.norm(up @ (np.array([0, -body.upper, 0]) + low @ np.array([0, -body.fore - body.hand, 0])) - to))
        o, y, z = p[s + "a"]
        arm = up @ low
        out[f"UpperArm_{s}"], out[f"LowerArm_{s}"], out[f"Hand_{s}"] = up, low, arm.T @ swing(arm[:, 2], unit(np.array([sign * o, y, z])), p[s + "bent"]) @ arm
    if planted and raised < 0.1:
        deep = settle(body, out, at) - p["jump"]
        if deep < -0.004:
            return solve(body, p, missed, raised - deep)
    if joints:
        at = at - np.array([0.0, settle(body, out, at) - p["jump"], 0.0]) * (1.0 if settle(body, out, at) < p["jump"] else max(0.0, 1 - p["jump"] / 0.1))
    return out, at


def corners(body):
    """Each part's box, in its own joint's space: what must not go through the floor."""
    x, (back, front), a, (w, deep, out) = body.leg, body.foot, body.arm_half, body.trunk
    k = body.head
    box = {"Hips": ((-w, 0, -deep), (w, body.waist, out)), "Chest": ((-w, 0, -deep), (w, body.neck, out)), "Head": ((-0.35 * k, -0.1 * k, -0.3 * k), (0.35 * k, 0.55 * k, 0.3 * k))}
    for s in "LR":
        box |= {f"UpperArm_{s}": ((-a, -body.upper, -a), (a, 0.05 * k, a)), f"LowerArm_{s}": ((-a, -body.fore, -a), (a, 0, a)), f"Hand_{s}": ((-a, -body.hand, -a), (a, 0, a)),
                f"UpperLeg_{s}": ((-x, -body.thigh, -x), (x, 0, x)), f"LowerLeg_{s}": ((-x, -body.shin, -x), (x, 0, x)), f"Foot_{s}": ((-x, -body.ankle, back), (x, 0, front))}
    return {n: np.array([[(a, b)[i][0], (a, b)[j][1], (a, b)[k][2]] for i in (0, 1) for j in (0, 1) for k in (0, 1)]) for n, (a, b) in box.items()}


def settle(body, turns, at, parts=None):
    """How high the lowest part of the body is, or of some `parts` of it."""
    places, box, world = body.places(), corners(body), {}
    for n in JOINTS:
        r, o = world.get(PARENT[n], (np.eye(3), np.zeros(3)))
        world[n] = (r @ turns[n], np.array(at) if n == "Hips" else o + r @ np.array(places[n]))
    return min(float((box[n] @ world[n][0].T + world[n][1])[:, 1].min()) for n in parts or JOINTS)
