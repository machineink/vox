"""Carries a character of the old ten-joint rig over to the humanoid rig: its blocks are cut at the new
joints, and its clips are given the new ones. The builders still write bodies as ten parts (a torso, a
forearm with its hand, a shin with its foot); this is the last step before the file is written, for models
(build_animals.build) and clothes (build_outfits).

In a carried clip the legs and the arms stay as they were: the feet to the millimetre, the hands where they
were against the chest and the face. What is new is that a bend is shared between the hips and the chest.
"""
import math

import numpy as np

from . import curves, moves
from .body import JOINTS, PARENT, STANDARD, limb, quat, rot, solve

# clips made anew (moves.py), and clips whose feet are given a roll at the ankle
ANEW, ROLLED = ("Idle",), ("Walk", "Run")

# the old order, then the new joints: clothes have a scene for each, in this order (`OUTFIT_JOINTS` in the
# game, the launcher and the site), and the old ones keep their numbers
OLD = ["Hips", "Head", "UpperArm_L", "LowerArm_L", "UpperArm_R", "LowerArm_R", "UpperLeg_L", "LowerLeg_L", "UpperLeg_R", "LowerLeg_R"]
ORDER = [*OLD, "Chest", "Hand_L", "Hand_R", "Foot_L", "Foot_R"]
assert sorted(ORDER) == sorted(JOINTS)

# where each old part is cut, in 5 cm blocks from its joint, and the part that takes the far side
WAIST, WRIST, ANKLE = 4, -3, -4
CUTS = {"Hips": ("Chest", WAIST, 1), **{f"LowerArm_{s}": (f"Hand_{s}", WRIST, -1) for s in "LR"}, **{f"LowerLeg_{s}": (f"Foot_{s}", ANKLE, -1) for s in "LR"}}
V = 0.05


def parts(old, core=True):
    """The fifteen parts of a body written as ten. `core`: a narrower waist runs up inside the chest, so
    that bending opens no gap (clothes are hollow and have none)."""
    from build_animals import Vox
    out = {k: v for k, v in old.items() if k not in CUTS}
    for nm, (far, at, side) in CUTS.items():
        if nm not in old:
            continue
        vox = old[nm]
        r, cut = vox.res, at * vox.res
        near, beyond = Vox(r), Vox(r)
        for (x, y, z), c in vox.v.items():
            if (y >= cut) == (side > 0):
                beyond.v[(x, y - cut, z)] = c
            else:
                near.v[(x, y, z)] = c
        near.inner, beyond.inner = {k for k in vox.inner if (k[1] >= cut) != (side > 0)}, {(x, y - cut, z) for x, y, z in vox.inner if (y >= cut) == (side > 0)}
        if core and nm == "Hips":
            for (x, y, z) in vox.v:
                if cut <= y < cut + 2 * r and all((x + dx, y, z + dz) in vox.v for dx in (-r, 0, r) for dz in (-r, 0, r)):
                    near.v[(x, y, z)] = vox.v.get((x, cut - 1, z), vox.v[(x, y, z)])[:3]
        out[nm], out[far] = near, beyond
    return out


def under(parent, at):
    """Where something that hung on an old joint goes: the joint that has taken over that end of it."""
    if parent in CUTS:
        far, cut, side = CUTS[parent]
        if (at[1] - cut * V) * side > -1e-6:
            return far, (at[0], at[1] - cut * V, at[2])
    return parent, tuple(at)


def nodes(j, shape):
    """Puts the new joints into the shared rig's scene. Old nodes keep their numbers. `shape` is the
    character's cut of clothes; all of today's have the standard proportions."""
    ids = {n["name"]: i for i, n in enumerate(j["nodes"])}
    up = {c: i for i, n in enumerate(j["nodes"]) for c in n.get("children", [])}

    def hang(name, parent, at, **more):
        if name not in ids:
            ids[name] = len(j["nodes"])
            j["nodes"].append({"name": name})
        i = ids[name]
        if i in up:
            j["nodes"][up[i]]["children"].remove(i)
        j["nodes"][i] |= {"translation": [float(v) for v in at], **more}
        up[i] = ids[parent]
        j["nodes"][ids[parent]].setdefault("children", []).append(i)

    places = STANDARD.places()
    for n in JOINTS:
        hang(n, PARENT[n], places[n], **({} if n in OLD else {"mesh": -1}))     # the builder gives it its mesh
    vest = j["nodes"][ids["vest"]].get("translation", (0, 0, 0))
    hang("vest", "Chest", (vest[0], vest[1] - STANDARD.waist, vest[2]))
    for h in ("hand_palm", "hand_point", "hand_thumb"):
        at = j["nodes"][ids[h]].get("translation", (0, 0, 0))
        hang(h, "Hand_R", (at[0], at[1] + STANDARD.fore, at[2]))
    points(hang, STANDARD)
    j["nodes"][ids["Character"]]["extras"] = {"rig": "humanoid", "body": shape}
    for n in j["nodes"]:
        if n.get("children") == []:
            del n["children"]


def points(hang, body):
    """Where things are held and worn, under the same names on every humanoid."""
    for s, sign in (("R", -1), ("L", 1)):
        hang(f"Hold_{s}", f"Hand_{s}", (0, -body.hand / 2, 0))
        hang(f"Hip_{s}", "Hips", (sign * (body.leg_x + 0.13), 0.05, 0))
    hang("Back", "Chest", (0, body.neck / 2, -0.2))


# ---- clips

def pitch_quat(deg):
    a = np.radians(np.atleast_1d(deg)) / 2
    return np.stack([np.sin(a), 0 * a, 0 * a, np.cos(a)], 1)


def mul(a, b):
    (ax, ay, az, aw), (bx, by, bz, bw) = a.T, b.T
    return np.stack([aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz], 1)


def bend(pitch):
    """How much of a forward or backward lean the chest takes: half of a bow, none of lying down or a flip."""
    a = abs((pitch + 180) % 360 - 180)
    share = 0.5 * a if a <= 45 else 22.5 * max(0.0, (90 - a) / 45)
    return math.copysign(share, (pitch + 180) % 360 - 180)


def lean(q):
    """The pitch of a turn made as turn, then pitch, then roll (build_animals.euler), degrees; -180 to 180."""
    x, y, z, w = q
    # where the body's up and forward go, seen from its own side
    up = np.array([2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w)])
    fwd = np.array([2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)])
    return math.degrees(math.atan2(-fwd[1], up[1]))


def sample(track, ts):
    """A rotation track at the times `ts`, the short way round between keys."""
    kt, kv, step = track
    out = []
    for t in ts:
        k = min(max(0, int(np.searchsorted(kt, t + 1e-6, "right")) - 1), len(kt) - 1)
        q = kv[k]
        if not step and k + 1 < len(kt) and kt[k + 1] > kt[k]:
            n = kv[k + 1] if q @ kv[k + 1] >= 0 else -kv[k + 1]
            q = q + (n - q) * min(1.0, max(0.0, (t - kt[k]) / (kt[k + 1] - kt[k])))
            q = q / np.linalg.norm(q)
        out.append(q)
    return np.array(out)


def length(name, end):
    """How long a shared clip is now."""
    return next((m[1] for m in moves.ALL if m[0] == name and name in ANEW), end)


def anew(name, end):
    """The tracks of a clip made for this rig (moves.py)."""
    pose = next(m[3] for m in moves.ALL if m[0] == name)
    ts = curves.times(end)
    solved = [solve(STANDARD, pose(t)) for t in ts]
    out = {("Hips", "translation"): (ts, np.array([at for _, at in solved]), False)}
    for n in JOINTS:
        out[(n, "rotation")] = (ts, quats([turns[n] for turns, _ in solved]), False)
    return out


def quats(turns):
    out = []
    for m in turns:
        q = np.array(quat(m))
        out.append(-q if out and q @ out[-1] < 0 else q)
    return np.array(out)


def matrix(q):
    x, y, z, w = q / np.linalg.norm(q)
    return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])


def ankles(tracks, end):
    """The same stride with feet that roll: each foot keeps half of its shin's tip, the ankle comes down as far
    as that lets it, and the point of the sole that was lowest stays where it was."""
    ts = curves.times(end)
    hips = [matrix(q) for q in sample(tracks[("Hips", "rotation")], ts)]
    kt, kv, _ = tracks[("Hips", "translation")]
    at = np.stack([np.interp(ts, kt, np.asarray(kv)[:, i]) for i in range(3)], 1)
    b = STANDARD
    sole = np.array([[0, -b.ankle, b.foot[0]], [0, -b.ankle, b.foot[1]]])
    out, deep = {}, np.zeros(len(ts))
    for s, sign in (("R", -1), ("L", 1)):
        ups, lows = ([matrix(q) for q in sample(tracks[(f"{j}_{s}", "rotation")], ts)] for j in ("UpperLeg", "LowerLeg"))
        new, lowest = [], []
        root = np.array([sign * b.leg_x, 0, 0])
        for h, p, up, low in zip(hips, at, ups, lows):
            shin = h @ up @ low
            knee = p + h @ (root + up @ np.array([0, -b.thigh, 0]))
            ankle = knee + shin @ np.array([0, -b.shin, 0])
            tip = math.degrees(math.atan2(-shin[1, 2], shin[1, 1]))
            for keep in (0.5, 0.6, 0.7, 0.8, 0.9, 1.0):                       # less of a roll where the leg would not reach
                foot = shin @ rot((1, 0, 0), -tip * (1 - keep))
                was, now = sole @ shin.T, sole @ foot.T
                k = int(np.argmin(was[:, 1]))
                goal = ankle + was[k] - now[k]
                if np.linalg.norm(goal - p - h @ root) <= b.thigh + b.shin - 1e-3 and (goal + now)[:, 1].min() > (ankle + was)[:, 1].min() - 0.004:
                    break
            u, l = limb(h.T @ (goal - p) - root, b.thigh, b.shin, h.T @ (knee - (p + h @ root + ankle) / 2 + 0.02 * h[:, 2]), True)
            new.append((u, l, (h @ u @ l).T @ foot))
            lowest.append((goal + now)[:, 1].min())
        deep = np.maximum(deep, -np.array(lowest))
        for n, turns in zip(("UpperLeg", "LowerLeg", "Foot"), zip(*new)):
            out[(f"{n}_{s}", "rotation")] = (ts, quats(turns), False)
    # and the body rides high enough that no foot goes through the floor
    out[("Hips", "translation")] = (ts, at + deep[:, None] * [0, 1, 0], False)
    return out


LOOPS = ("Idle", "Walk", "Run", "Fall")


def clip(tracks, end, name=None):
    """A clip of the old rig on the new one, its motion smoothed to 120 poses a second."""
    curved = lambda k, t: (*curves.smooth(t[0], t[1], end, name in LOOPS, k[1] == "rotation"), False)
    tracks = {k: curved(k, t) if not t[2] and k[1] != "scale" else t for k, t in tracks.items()}
    out = {}
    for k, (t, v, step) in carried(tracks, end, name).items():
        if not step and k[1] != "scale" and len(t) > 2:
            i = curves.thin(t, v, curves.TURN if k[1] == "rotation" else curves.MOVE)
            t, v = np.asarray(t)[i], np.asarray(v)[i]
        out[k] = (t, v, step)
    return out


def carried(tracks, end, name=None):
    """The tracks of a clip on the old rig, {(joint, path): (times, values, stepped)}, on the new one."""
    if name in ANEW:
        return {**tracks, **anew(name, end)}
    out = dict(tracks)
    still = (np.array([0.0, max(end, 0.01)]), np.array([[0.0, 0, 0, 1]] * 2), False)
    for n in ORDER[len(OLD):]:
        out[(n, "rotation")] = still
    if name in ROLLED:
        tracks = {**tracks, **ankles(tracks, end)}
        out |= tracks
    hips = tracks.get(("Hips", "rotation"))
    if hips is None or not any(abs(lean(q)) > 1 for q in hips[1]):
        return out
    legs = [("UpperLeg_L", "rotation"), ("UpperLeg_R", "rotation")]
    ts = np.unique(np.round(np.concatenate([curves.times(end), *(tracks[k][0] for k in [("Hips", "rotation"), *legs] if k in tracks)]), 4))
    q = sample(hips, ts)
    share = np.array([bend(lean(v)) for v in q])
    out[("Hips", "rotation")] = (ts, mul(q, pitch_quat(-share)), False)
    out[("Chest", "rotation")] = (ts, pitch_quat(share), False)
    # the legs do not notice (one the clip leaves alone hangs straight)
    for k in legs:
        out[k] = (ts, mul(pitch_quat(share), sample(tracks[k], ts) if k in tracks else pitch_quat(np.zeros(len(ts)))), False)
    return out
