"""Fits a clip made for the standard body to another one: feet as far off the floor, hands at the same place on
the chest, the belly or the face, and held at the same angle."""
import numpy as np

from . import carry, curves
from .body import HEAD_BOX, JOINTS, PARENT, STANDARD, limb, quat, settle

RATE = curves.RATE
TRUNK = [n for n in JOINTS if n in ("Hips", "Chest") or "Leg" in n or "Foot" in n]
REST = [n for n in JOINTS if n not in TRUNK]


def matrices(q):
    q = q / np.linalg.norm(q, axis=1, keepdims=True)
    x, y, z, w = q.T
    return np.stack([np.stack([1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], -1), np.stack([2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], -1),
                     np.stack([2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)], -1)], 1)


def ramp(v, a, b):
    return min(1.0, max(0.0, (v - a) / (b - a)))


def on_body(body, p, sign):
    """Where a hand at `p` from the standard body's hips' joint, its chest upright, is on `body`, from the chest's."""
    B = STANDARD
    o, y, z = p[0] * sign, p[1], p[2]
    arm = body.arm / B.arm
    side, far = ramp(o, 0.15, 0.30), ramp(z, 0.24, 0.42)
    flat = y * body.torso / B.torso - body.waist
    hang = body.shoulder[1] - (B.shoulder[1] + B.waist - y) * arm
    free = max(side, far)
    return np.array([sign * o * (body.shoulder[0] / B.shoulder[0]), flat + (hang - flat) * free, (z + body.front * (1 - side)) * (1 - far) + (z * arm + body.front * 0.5) * far])


def on_face(body, p):
    return np.array([p[0] * body.head, p[1] * body.head + body.face[0], p[2] * body.head + body.face[1]])


def from_head(p):
    """How far a point is from the outside of the standard head, in the head's space."""
    lo, hi = HEAD_BOX
    return float(np.linalg.norm(np.maximum(0, np.maximum(np.array(lo) - p, p - np.array(hi)))))


def clip(tracks, end, body):
    """`tracks` as humanoid.carry has them, on `body`."""
    if body.same_bones(STANDARD):
        return tracks
    B = STANDARD
    if not any(n in JOINTS and path == "rotation" for n, path in tracks):
        return tracks                                            # only a face
    still = (np.array([0.0, max(end, 0.01)]), np.array([[0.0, 0, 0, 1]] * 2), False)
    tracks = {**{(n, "rotation"): still for n in JOINTS}, ("Hips", "translation"): (still[0], np.array([[0, B.hip, 0]] * 2), False), **tracks}
    ts = np.linspace(0, end, max(2, round(end * RATE) + 1))
    turns = {n: matrices(carry.sample(tracks[(n, "rotation")], ts)) for n in JOINTS}
    kt, kv, _ = tracks[("Hips", "translation")]
    at = np.stack([np.interp(ts, kt, np.asarray(kv)[:, i]) for i in range(3)], 1)
    legs = body.hip / B.hip
    out, place = {n: [] for n in JOINTS}, []
    for i in range(len(ts)):
        t = {n: turns[n][i] for n in JOINTS}
        new = dict(t)
        for s, sign in (("R", -1), ("L", 1)):
            up, low, hand = t[f"UpperArm_{s}"], t[f"LowerArm_{s}"], t[f"Hand_{s}"]
            root = np.array([sign * B.shoulder[0], *B.shoulder[1:]])
            elbow = root + up @ np.array([0, -B.upper, 0])
            wrist = elbow + up @ low @ np.array([0, -B.fore, 0])
            tip = wrist + up @ low @ hand @ np.array([0, -B.hand, 0])
            held = up @ low @ hand
            face = t["Head"].T @ (tip - np.array([0, B.neck, 0]))
            near = 1 - ramp(from_head(face), 0.06, 0.20)
            goal = on_body(body, tip + np.array([0, B.waist, 0]), sign)
            goal = goal + (np.array([0, body.neck, 0]) + t["Head"] @ on_face(body, face) - goal) * near
            root = np.array([sign * body.shoulder[0], *body.shoulder[1:]])
            pole = elbow - (np.array([sign * B.shoulder[0], *B.shoulder[1:]]) + wrist) / 2
            pole = pole + np.array([sign * 0.02, -0.02, -0.03])                    # a straight arm still bends the right way
            u, l = limb(goal - held @ np.array([0, -body.hand, 0]) - root, body.upper, body.fore, pole, False)
            new[f"UpperArm_{s}"], new[f"LowerArm_{s}"], new[f"Hand_{s}"] = u, l, (u @ l).T @ held
        p = at[i] * legs
        # what it stands, sits or lies on is as high off the floor as Blue's; its head and hands only need to clear it
        p[1] += max(settle(B, t, at[i], TRUNK) * legs - settle(body, new, p, TRUNK), min(0.0, settle(B, t, at[i], REST)) * legs - settle(body, new, p, REST))
        for n in JOINTS:
            out[n].append(new[n])
        place.append(p)
    done = dict(tracks)
    for n in JOINTS:
        q = []
        for m in out[n]:
            v = np.array(quat(m))
            q.append(-v if q and v @ q[-1] < 0 else v)
        q = np.array(q)
        k = curves.thin(ts, q, curves.TURN * 2)
        done[(n, "rotation")] = (ts[k], q[k], False)
    place = np.array(place) + [0, body.hover, 0]
    k = curves.thin(ts, place, curves.MOVE * 2)
    done[("Hips", "translation")] = (ts[k], place[k], False)
    return done
