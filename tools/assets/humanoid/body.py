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
  Ra, La       which way a held thing points (out, up, forward), bending the wrist; None leaves it straight
  fR, fL       a foot's place, from where it stands at rest: (out, up, forward)
  tR, tL       a foot's tip: + is toes down, on the ball of the foot; - is toes up, on the heel
  kR, kL       which way a knee points (out, up, forward)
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

    @property
    def hip(self):
        return self.thigh + self.shin + self.ankle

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
STOUT = Body("stout", waist=0.15, neck=0.30, shoulder=(0.40, 0.25, 0.025), upper=0.25, fore=0.15, hand=0.10,
             leg_x=0.175, thigh=0.15, shin=0.10, ankle=0.10, foot=(-0.15, 0.25), face=(0.0, -0.05))

REST = {"hip": (0, 0, 0), "chest": (0, 0, 0), "head": (0, 0, 0), "off": (0, 0, 0), "yaw": 0, "tail": 0,
        "R": (0.38, 0.03, 0.08), "L": (0.38, 0.03, 0.08), "Rp": (0.4, -0.6, -1), "Lp": (0.4, -0.6, -1), "Ra": None, "La": None,
        "fR": (0, 0, 0), "fL": (0, 0, 0), "tR": 0, "tL": 0, "kR": (0.15, 0, 1), "kL": (0.15, 0, 1)}


def expand(p):
    """A written pose with its shorthands spelled out (`A`, `AH`, `Ap` are both hands) and rest in the gaps."""
    p = dict(p)
    for both, names in (("A", "RL"), ("AH", ("RH", "LH")), ("Ap", ("Rp", "Lp"))):
        if both in p:
            v = p.pop(both)
            for n in names:
                p.setdefault(n, v)
    q = {**REST, **p}
    # a hand goes to the head by degrees, so a clip can move between the two ways of saying where it is
    for s in "RL":
        q[s + "H"], q[s + "on"] = (p[s + "H"], 1.0) if s + "H" in p else ((0.1, 0.1, 0.42), 0.0)
    return {k: tuple(map(float, v)) if isinstance(v, (tuple, list)) else v if v is None else float(v) for k, v in q.items()}


def between(a, b, u):
    u = ease(u)
    mix = lambda x, y: x if y is None else y if x is None else tuple(i + (j - i) * u for i, j in zip(x, y)) if isinstance(x, tuple) else x + (y - x) * u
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


def swing(a, b):
    """The shortest turn that takes direction `a` to `b`."""
    axis, c = np.cross(a, b), float(np.clip(a @ b, -1, 1))
    n = np.linalg.norm(axis)
    return np.eye(3) if n < 1e-6 else rot(tuple(axis / n), math.degrees(math.acos(c)))


def solve(body, p):
    """Joint name -> rotation matrix, and the hips' place, for an expanded pose on `body`."""
    B = STANDARD
    legs, arms = body.hip / B.hip, body.shoulder[0] / B.shoulder[0]
    spin = rot((0, 1, 0), p["yaw"])
    out = {"Hips": spin @ euler(*p["hip"]), "Chest": euler(*p["chest"]), "Head": euler(*p["head"]), "Tail": rot((1, 0, 0), -10) @ rot((0, 1, 0), p["tail"])}
    # ---- feet: the ankle goes where it must for the sole to touch, however the foot is tipped
    ankles, flat = {}, {}
    for s, sign in (("R", -1), ("L", 1)):
        fo, fy, fz = p["f" + s]
        tip = p["t" + s]
        flat[s] = spin @ rot((1, 0, 0), tip)
        back, front = body.foot
        pivot = np.array([0.0, -body.ankle, front if tip > 0 else back])
        rise = -(rot((1, 0, 0), tip) @ pivot)[1]
        # the ball or the heel stays put as the foot tips over it
        slide = pivot[2] - (rot((1, 0, 0), tip) @ pivot)[2]
        ankles[s] = spin @ np.array([sign * (body.leg_x + fo * legs), 0.0, fz * legs + slide]) + np.array([0.0, fy * legs + rise, 0.0])
    ox, oy, oz = (v * legs for v in p["off"])
    at = spin @ np.array([ox, 0.0, oz]) + np.array([0.0, body.hip + oy, 0.0])
    # the hips come down as far as the legs need to reach, and stay up as far as they need to fold
    for _ in range(40):
        far = [float(np.linalg.norm(ankles[s] - at - out["Hips"] @ np.array([sign * body.leg_x, 0, 0]))) for s, sign in (("R", -1), ("L", 1))]
        long, close = max(far) - (body.thigh + body.shin - 1e-3), abs(body.thigh - body.shin) + 0.055 - min(far)
        if long <= 0 and close <= 0:
            break
        at = at + np.array([0.0, close if close > 0 else -long, 0.0])
    for s, sign in (("R", -1), ("L", 1)):
        o, y, z = p["k" + s]
        h = out["Hips"]
        leg = h.T @ (ankles[s] - at) - np.array([sign * body.leg_x, 0.0, 0.0])
        up, low = limb(leg, body.thigh, body.shin, h.T @ spin @ np.array([sign * o, y, z]), True)
        out[f"UpperLeg_{s}"], out[f"LowerLeg_{s}"], out[f"Foot_{s}"] = up, low, (h @ up @ low).T @ flat[s]
        # ---- hands: on this body's chest, or this body's face
        o, y, z = p[s]
        # a hand on the body is as far up it as on Blue; one out at the side hangs as far below the shoulder
        side = min(1.0, max(0.0, (o - 0.15) / 0.15))
        on, hang = y * body.torso / B.torso - body.waist, body.shoulder[1] - (B.shoulder[1] + B.waist - y) * body.arm / B.arm
        chest = np.array([sign * o * arms, on + (hang - on) * side, z])
        o, y, z = p[s + "H"]
        face = np.array([0.0, body.neck, 0.0]) + out["Head"] @ np.array([sign * o, y + body.face[0], z + body.face[1]])
        to = chest + (face - chest) * p[s + "on"] - np.array([sign * body.shoulder[0], *body.shoulder[1:]])
        o, y, z = p[s + "p"]
        up, low = limb(to, body.upper, body.fore + body.hand, np.array([sign * o, y, z]), False)
        out[f"UpperArm_{s}"], out[f"LowerArm_{s}"], out[f"Hand_{s}"] = up, low, np.eye(3)
        if p[s + "a"] is not None:
            o, y, z = p[s + "a"]
            arm = up @ low
            out[f"Hand_{s}"] = arm.T @ swing(arm[:, 2], unit(np.array([sign * o, y, z]))) @ arm
    return out, at
