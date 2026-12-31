"""Measures the shared clips on every race against the standard body, from the finished files: nobody sinks into
the floor more than Blue does, and a hand that is on Blue's face is on theirs.

    python3 -m humanoid.check_races        (from tools/assets)"""
import sys

import numpy as np

from . import races
from .body import BODIES, TINY
from .sheet import ROOT, Model


def measure(m, clip, t, body):
    w = m.world(clip, t)
    ids = {n["name"]: i for i, n in enumerate(m.j["nodes"])}

    def pts(n):
        r, o = w[ids[n]]
        return m.mesh[ids[n]][0].reshape(-1, 3) @ r.T + o
    low = min(pts(n)[:, 1].min() for n in ("Foot_L", "Foot_R", "Hips", "LowerLeg_L", "LowerLeg_R"))
    r, o = w[ids["Head"]]
    near = []
    for s in "LR":
        c = ((pts(f"Hand_{s}").min(0) + pts(f"Hand_{s}").max(0)) / 2 - o) @ r / body.head
        near.append(float(np.linalg.norm(np.maximum(0, np.maximum([-0.35, -0.1, -0.3] - c, c - [0.35, 0.5, 0.3])))))
    return low, min(near)


def main():
    blue = Model(ROOT / "assets/models/blue.glb")
    std = BODIES["standard"]
    bad = 0
    seen = set()
    for cid, make in races.ALL.items():
        body = make()[0].body
        if body.name in seen or body.name == "standard":
            continue
        seen.add(body.name)
        m = Model(ROOT / f"assets/models/{cid}.glb")
        legs, sink, reach = body.hip / std.hip, (0, ""), (0, "")
        for clip in [a["name"] for a in m.j["animations"]][:65]:
            end = blue.clips[clip][0]
            for t in np.linspace(0, end, 7):
                (l0, h0), (l1, h1) = measure(blue, clip, t, std), measure(m, clip, t, body)
                sink = max(sink, (l0 * legs - (l1 - body.hover), clip))
                if h0 < 0.06:
                    reach = max(reach, (h1 - h0, clip))
        fault = body is not TINY and (sink[0] > 0.05 or reach[0] > 0.16)
        bad += fault
        print(f"{body.name:9} ({cid}): at most {sink[0] * 100:.1f} cm lower than Blue ({sink[1]}), hands at most {reach[0] * 100:.1f} cm farther from the head ({reach[1]})", "<-- too far" if fault else "")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
