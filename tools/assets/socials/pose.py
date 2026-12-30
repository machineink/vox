"""Poses for the shared block rig, written as where the hands and feet are, not as joint angles.

A pose is a dict; anything it leaves out is at rest. Metres and degrees.

  hip    the body's lean: (pitch, turn, roll). +pitch bends forward, +turn is to its left
  off    how far the hips move from standing: (right to left, up, forward)
  yaw    the whole body turned on the spot, feet too
  jump   the whole body off the ground, feet too
  head   (pitch, turn, roll); +pitch looks down
  R, L   where a hand is, from the hips' joint: (out to its own side, up, forward)
  RH, LH the same, but from the head's joint and turning with the head
  A, AH  both hands at once
  Rp, Lp, Ap  which way an elbow points (out, up, forward)
  fR, fL a foot's place, from where it stands at rest: (out, up, forward)
  kR, kL a leg by its joints instead (hip pitch, hip turn, hip roll out, knee): sitting, lying, flips
  tail   the tail's turn, for those who have one

The hands and feet are solved with a two-bone reach, so feet stay planted while the body bows or
crouches. The head is large on these characters: a hand reaches the mouth, cheek, brow and the side
of the head, not its top.
"""
import math

import numpy as np

HIP_Y = 0.55
SHOULDER = (0.325, 0.5, 0.025)
HEAD_AT = np.array([0.0, 0.55, 0.0])
LEG_AT = 0.15
ARM = (0.25, 0.25)
LEG = (0.25, 0.30)

REST = {
    "hip": (0, 0, 0), "off": (0, 0, 0), "yaw": 0, "jump": 0, "head": (0, 0, 0), "tail": 0,
    "R": (0.38, 0.03, 0.08), "L": (0.38, 0.03, 0.08), "Rp": (0.4, -0.6, -1), "Lp": (0.4, -0.6, -1),
    "fR": (0, 0, 0), "fL": (0, 0, 0),
}


def rot(axis, deg):
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    x, y, z = axis
    return np.array([[c + x * x * (1 - c), x * y * (1 - c) - z * s, x * z * (1 - c) + y * s],
                     [y * x * (1 - c) + z * s, c + y * y * (1 - c), y * z * (1 - c) - x * s],
                     [z * x * (1 - c) - y * s, z * y * (1 - c) + x * s, c + z * z * (1 - c)]])


def euler(x=0, y=0, z=0):
    """Turn, then pitch, then roll: the order build_animals.euler uses."""
    return rot((0, 1, 0), y) @ rot((1, 0, 0), x) @ rot((0, 0, 1), z)


def quat(m):
    """A rotation matrix as (x, y, z, w)."""
    t = m[0][0] + m[1][1] + m[2][2]
    if t > 0:
        s = math.sqrt(t + 1) * 2
        q = ((m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, s / 4)
    else:
        i = int(np.argmax([m[0][0], m[1][1], m[2][2]]))
        j, k = (i + 1) % 3, (i + 2) % 3
        s = math.sqrt(max(1e-12, 1 + m[i][i] - m[j][j] - m[k][k])) * 2
        v = [0.0] * 4
        v[i], v[3] = s / 4, (m[k][j] - m[j][k]) / s
        v[j], v[k] = (m[j][i] + m[i][j]) / s, (m[k][i] + m[i][k]) / s
        q = tuple(v)
    n = math.sqrt(sum(c * c for c in q))
    return tuple(float(c / n) for c in q)


def unit(v):
    n = float(np.linalg.norm(v))
    return v / n if n > 1e-9 else np.array([0.0, -1.0, 0.0])


def reach(to, lengths, pole, knee):
    """The two turns (upper, lower) that put a limb's end at `to` from its root, the middle joint
    towards `pole`. The limb hangs down -Y at rest; an elbow bends forward, a knee back."""
    a, b = lengths
    d = float(np.linalg.norm(to))
    d = min(max(d, abs(a - b) + 0.06), a + b - 1e-4)
    bend = math.acos(min(1.0, max(-1.0, (d * d - a * a - b * b) / (2 * a * b))))
    side = -1.0 if knee else 1.0
    end = np.array([0.0, -a - b * math.cos(bend), side * b * math.sin(bend)])
    e1 = unit(end)
    mid = np.array([0.0, -a, 0.0])
    e2 = mid - (mid @ e1) * e1
    e2 = unit(e2) if np.linalg.norm(e2) > 1e-6 else np.array([0.0, 0.0, -side])
    f1 = unit(to)
    f2 = pole - (pole @ f1) * f1
    f2 = unit(f2) if np.linalg.norm(f2) > 1e-6 else unit(np.cross(f1, np.array([1.0, 0.0, 0.0])))
    upper = np.column_stack([f1, f2, np.cross(f1, f2)]) @ np.column_stack([e1, e2, np.cross(e1, e2)]).T
    return upper, rot((1, 0, 0), side * -math.degrees(bend))


def expand(p):
    """A written pose with its shorthands spelled out and rest in the gaps."""
    p = dict(p)
    for both, names in (("A", "RL"), ("AH", ("RH", "LH")), ("Ap", ("Rp", "Lp"))):
        if both in p:
            v = p.pop(both)
            for n in names:
                p.setdefault(n, v)
    q = {**REST, **p}
    turn = euler(*q["head"])
    for s, sign in (("R", -1), ("L", 1)):
        if s + "H" in q:
            o, y, z = q.pop(s + "H")
            v = HEAD_AT + turn @ np.array([sign * o, y, z])
            q[s] = (sign * float(v[0]), float(v[1]), float(v[2]))
    return {k: tuple(float(c) for c in v) if isinstance(v, (tuple, list)) else float(v) for k, v in q.items()}


def solve(p):
    """Joint name -> rotation matrix, and the hips' place, for an expanded pose."""
    spin = rot((0, 1, 0), p["yaw"])
    hips = spin @ euler(*p["hip"])
    ox, oy, oz = p["off"]
    at = spin @ np.array([ox, 0.0, oz]) + np.array([0.0, HIP_Y + oy + p["jump"], 0.0])
    out = {"Hips": hips, "Head": euler(*p["head"]), "Tail": rot((1, 0, 0), -10) @ rot((0, 1, 0), p["tail"])}
    for s, sign in (("R", -1), ("L", 1)):
        o, y, z = p[s]
        root = np.array([sign * SHOULDER[0], SHOULDER[1], SHOULDER[2]])
        po, py, pz = p[s + "p"]
        out[f"UpperArm_{s}"], out[f"LowerArm_{s}"] = reach(np.array([sign * o, y, z]) - root, ARM, np.array([sign * po, py, pz]), False)
        if "k" + s in p:
            x, turn, roll, knee = p["k" + s]
            out[f"UpperLeg_{s}"], out[f"LowerLeg_{s}"] = euler(x, sign * turn, sign * roll), rot((1, 0, 0), knee)
        else:
            fo, fy, fz = p["f" + s]
            foot = spin @ np.array([sign * (LEG_AT + fo), 0.0, fz]) + np.array([0.0, fy + p["jump"], 0.0])
            leg = hips.T @ (foot - at) - np.array([sign * LEG_AT, 0.0, 0.0])
            out[f"UpperLeg_{s}"], out[f"LowerLeg_{s}"] = reach(leg, LEG, hips.T @ spin @ np.array([sign * 0.15, 0.0, 1.0]), True)
    return settle(p, out, at)


# each part's box in its own joint's space, for finding the floor (assets/models/variants/rig.glb)
BOXES = {"Hips": ((-0.25, 0, -0.15), (0.25, 0.55, 0.2)), "Head": ((-0.35, -0.1, -0.3), (0.35, 0.55, 0.3)),
         **{f"UpperArm_{s}": ((-0.075, -0.25, -0.075), (0.075, 0.05, 0.075)) for s in "RL"}, **{f"LowerArm_{s}": ((-0.075, -0.25, -0.075), (0.075, 0, 0.075)) for s in "RL"},
         **{f"UpperLeg_{s}": ((-0.1, -0.25, -0.1), (0.1, 0, 0.1)) for s in "RL"}, **{f"LowerLeg_{s}": ((-0.1, -0.3, -0.1), (0.1, 0, 0.2)) for s in "RL"}}
CORNERS = {n: np.array([[(a, b)[i][0], (a, b)[j][1], (a, b)[k][2]] for i in (0, 1) for j in (0, 1) for k in (0, 1)]) for n, (a, b) in BOXES.items()}


def places(turns, at):
    """Joint name -> (turn, place) in the character's space."""
    h = turns["Hips"]
    out = {"Hips": (h, at), "Head": (h @ turns["Head"], at + h @ HEAD_AT)}
    for s, sign in (("R", -1), ("L", 1)):
        for limb, root, down in (("Arm", (sign * SHOULDER[0], *SHOULDER[1:]), ARM[0]), ("Leg", (sign * LEG_AT, 0, 0), LEG[0])):
            r, o = h @ turns[f"Upper{limb}_{s}"], at + h @ np.array(root)
            out[f"Upper{limb}_{s}"] = (r, o)
            out[f"Lower{limb}_{s}"] = (r @ turns[f"Lower{limb}_{s}"], o + r @ np.array([0, -down, 0]))
    return out


def lowest(turns, at):
    return min(float((CORNERS[n] @ r.T + o)[:, 1].min()) for n, (r, o) in places(turns, at).items())


def settle(p, turns, at):
    """Keeps the body on the floor. The rig has no ankle, so a bent knee tips the toes down: the body
    rises until they touch. A pose that gives its legs by their joints also comes down to rest."""
    gap = lowest(turns, at) - p["jump"]
    if gap < 0:
        at = at - np.array([0.0, gap, 0.0])
    elif "kR" in p:
        at = at - np.array([0.0, gap * max(0.0, 1 - p["jump"] / 0.1), 0.0])
    return turns, at


def ease(u):
    return u * u * (3 - 2 * u)


def at_time(keys, t):
    """The pose at `t` between written keys [(time, expanded pose)], eased in and out of each."""
    if t <= keys[0][0]:
        return dict(keys[0][1])
    for (t0, a), (t1, b) in zip(keys, keys[1:]):
        if t <= t1:
            u = ease((t - t0) / (t1 - t0))
            mix = lambda x, y: tuple(i + (j - i) * u for i, j in zip(x, y)) if isinstance(x, tuple) else x + (y - x) * u
            return {k: mix(a[k], b[k]) for k in a}
    return dict(keys[-1][1])


def shake(p, wobbles, t):
    """Adds the small repeated motions: (what, which part, size, times a second, from, to[, phase])."""
    for w in wobbles:
        name, i, size, hz, t0, t1 = w[:6]
        if not t0 <= t <= t1:
            continue
        ramp = min(1.0, (t - t0) / 0.12 if t0 > 0 else 1.0, (t1 - t) / 0.12 if len(w) < 8 else 1.0)
        v = size * ramp * math.sin(2 * math.pi * (hz * (t - t0) + (w[6] if len(w) > 6 else 0)))
        for n in (("R", "L") if name == "A" else (name,)):
            if isinstance(p[n], tuple):
                q = list(p[n])
                q[i] += v
                p[n] = tuple(q)
            else:
                p[n] += v
    return p
