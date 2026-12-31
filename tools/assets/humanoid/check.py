"""Measures the clips on every body, from the finished files: feet on the floor, hands where they are meant to be."""
import numpy as np

import build_animals as B
from . import moves
from .sheet import ROOT, Model


def corners(m, name):
    i = next(i for i, n in enumerate(m.j["nodes"]) if n["name"] == name)
    return i, m.mesh[i][0].reshape(-1, 3)


def report(name):
    m = Model(ROOT / f"assets/models/variants/humanoid_{name}.glb")
    ids = {n["name"]: i for i, n in enumerate(m.j["nodes"])}
    bad = []
    for clip, end, *_ in moves.ALL:
        low, high, palm = 9.0, -9.0, 9.0
        for k in range(41):
            w = m.world(clip, end * k / 40)
            feet = []
            for s in "LR":
                i, p = corners(m, f"Foot_{s}")
                feet.append((p @ w[i][0].T + w[i][1])[:, 1].min())
            low, high = min(low, *feet), max(high, min(feet))
            i, p = corners(m, "Hand_R")
            h = ids["Head"]
            hand = (p @ w[i][0].T + w[i][1] - w[h][1]) @ w[h][0]                # in the head's space
            face = np.array([0.0, 0.2, 0.30 + m.j["nodes"][ids["eyes_open"]]["translation"][2]])
            palm = min(palm, float(np.linalg.norm(np.maximum(0, np.maximum(hand.min(0) - face, face - hand.max(0))))))
        line = f"{name:6} {clip:12} lowest foot {low * 100:5.1f} cm, both feet off the floor by at most {high * 100:4.1f} cm"
        if clip == "Facepalm":
            line += f", hand to face {palm * 100:.1f} cm"
            bad += [line] * int(palm > 0.04)
        bad += [line] * int(low < -0.01 or high > 0.015)
        print(line)
    return bad
