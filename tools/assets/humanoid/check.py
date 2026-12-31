"""Measures the clips on every body: whether the solver put hands and feet where the move says, and, from the
finished files, whether each planted foot is on the floor, a kneeling knee is down and a facepalm is over the face."""
import numpy as np

from . import moves
from .body import solve
from .sheet import ROOT, Model

FLOOR, TOUCH, REACH = 0.01, 0.03, 0.01      # metres


def report(name, body):
    m = Model(ROOT / f"assets/models/variants/humanoid_{name}.glb")
    ids = {n["name"]: i for i, n in enumerate(m.j["nodes"])}
    bad = []

    def low(w, part):
        r, o = w[ids[part]]
        return float((m.mesh[ids[part]][0].reshape(-1, 3) @ r.T + o)[:, 1].min())

    for clip, end, _, pose, *_ in moves.ALL:
        feet, floating, palm, knee, foot, hand = 9.0, 0.0, 9.0, 9.0, 0.0, 0.0
        for k in range(41):
            t = end * k / 40
            p, missed = pose(t), {}
            solve(body, p, missed)
            foot, hand = max(foot, missed.get("fR", 0), missed.get("fL", 0)), max(hand, *(missed[s] * p[s + "on"] for s in "RL"))
            w = m.world(clip, t)
            for s in "LR":
                y = low(w, f"Foot_{s}")
                feet = min(feet, y)
                if p["f" + s][1] == 0:                    # one the move has on the floor
                    floating = max(floating, y)
            knee = min(knee, low(w, "LowerLeg_R"))
            r, o = w[ids["Hand_R"]]
            h, at = w[ids["Head"]]
            v = (m.mesh[ids["Hand_R"]][0].reshape(-1, 3) @ r.T + o - at) @ h                # in the head's space
            face = np.array([0.0, 0.2, 0.30 + m.j["nodes"][ids["eyes_open"]]["translation"][2]])
            # how far the middle of the hand is in front of the face, while it is over it
            mid = (v.min(0) + v.max(0)) / 2 - face
            if abs(mid[0]) < 0.12 and abs(mid[1]) < 0.12:
                palm = min(palm, float(mid[2]))
        faults = [w for w, wrong in (("a foot misses its place", foot > REACH), ("a hand misses the head", hand > TOUCH + 0.02), ("a foot is in the floor", feet < -FLOOR), ("a planted foot floats", floating > FLOOR),
                                     ("the knee is not on the floor", clip == "Kneel" and not -FLOOR < knee < 0.03), ("the hand is not on the face", clip == "Facepalm" and not -0.02 < palm < 0.10)) if wrong]
        line = f"{name:6} {clip:12} feet {feet * 100:5.1f} to {floating * 100:4.1f} cm, off target by {foot * 100:3.1f} cm" + (f", knee {knee * 100:.1f} cm" if clip == "Kneel" else "") + (f", middle of the hand {palm * 100:.1f} cm from the face" if clip == "Facepalm" else "")
        print(line, "  <-- " + "; ".join(faults) if faults else "")
        bad += [line] * bool(faults)
    return bad
