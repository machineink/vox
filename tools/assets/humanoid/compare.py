"""Compares characters on the humanoid rig with the same ones on the old rig, clip by clip:

    python3 -m humanoid.compare <folder of old .glb> [name ...]        (from tools/assets)

Legs and feet must be where they were, hands and held things where they were against the head, and the same
parts must show. It prints how far the head moves, which a bend at the waist changes."""
import sys
from pathlib import Path

import numpy as np

from .carry import ANEW, CUTS, ROLLED
from .sheet import ROOT, Model


def cloud(m, ids, w, part):
    """(low corner, high corner) of a part in the world; an old part that has been cut gives both halves apart."""
    p = m.mesh[ids[part]][0].reshape(-1, 3)
    r, o = w[ids[part]]
    return p, r, o


def ends(m, ids, w, part, new):
    """The far face's middle of a limb: the sole or the fingertips."""
    n = CUTS[part][0] if new else part
    p, r, o = cloud(m, ids, w, n)
    b = p.reshape(-1, 3)
    low = b[:, 1].min()
    mid = b[b[:, 1] < low + 1e-4]
    return r @ np.array([(mid[:, 0].min() + mid[:, 0].max()) / 2, low, (mid[:, 2].min() + mid[:, 2].max()) / 2]) + o


def report(old_dir, name):
    a, b = Model(Path(old_dir) / f"{name}.glb"), Model(ROOT / f"assets/models/{name}.glb")
    ia, ib = ({n["name"]: i for i, n in enumerate(m.j["nodes"])} for m in (a, b))
    names = [[x["name"] for x in m.j["animations"]] for m in (a, b)]
    bad = []
    if names[0] != names[1]:
        bad.append(f"{name}: clips differ")
    if set(ia) - set(ib):
        bad.append(f"{name}: lost {sorted(set(ia) - set(ib))}")
    worst = {"foot": (0, ""), "hand": (0, ""), "prop": (0, ""), "ground": (0, ""), "head": (0, "")}

    def note(kind, d, clip, t):
        worst[kind] = max(worst[kind], (float(d), f"{clip} at {t:.2f} s"))
    for clip, (end, tracks) in a.clips.items():
        if clip in ANEW + ROLLED:
            continue
        if abs(b.clips[clip][0] - end) > 0.011:
            bad.append(f"{name} {clip}: {end:.2f} s became {b.clips[clip][0]:.2f} s")
        # at the poses it was written with: between them the motion is a curve now, and was straight lines
        keys = [set(np.round(ts, 4)) for n, path, ts, _, step in tracks if not step and path == "rotation" and len(ts) > 2 and n != "Tail"]
        shared = sorted(set.intersection(*keys)) if keys else [0.0, end]
        for t in shared[:: max(1, len(shared) // 9)]:
            wa, wb = a.world(clip, t), b.world(clip, t)
            for s in "LR":
                note("foot", np.linalg.norm(ends(a, ia, wa, f"LowerLeg_{s}", False) - ends(b, ib, wb, f"LowerLeg_{s}", True)), clip, t)
                # a hand that was on the floor still is (in the Knockout it passes 1 to 3 cm away, falling)
                was, now = (ends(m, i, w, f"LowerArm_{s}", new)[1] for m, i, w, new in ((a, ia, wa, False), (b, ib, wb, True)))
                if was < 0.05:
                    note("ground", abs(was - now), clip, t)
                inhead = lambda w, i, p: w[i["Head"]][0].T @ (p - w[i["Head"]][1])
                note("hand", np.linalg.norm(inhead(wa, ia, ends(a, ia, wa, f"LowerArm_{s}", False)) - inhead(wb, ib, ends(b, ib, wb, f"LowerArm_{s}", True))), clip, t)
            note("head", np.linalg.norm(wa[ia["Head"]][1] - wb[ib["Head"]][1]), clip, t)
            for n, i in ia.items():
                if n not in ib or "mesh" not in a.j["nodes"][i]:
                    continue
                sa, sb = np.abs(wa[i][0]).max(), np.abs(wb[ib[n]][0]).max()
                if (sa > 0.01) != (sb > 0.01):
                    bad.append(f"{name} {clip} at {t:.2f}: {n} shows in one only")
                elif n.startswith("prop_") and sa > 0.01:
                    note("prop", np.linalg.norm(inhead(wa, ia, wa[i][1]) - inhead(wb, ib, wb[ib[n]][1])), clip, t)
    # the same blocks, standing
    area = [sum(float(np.linalg.norm(np.cross(q[:, 1] - q[:, 0], q[:, 2] - q[:, 0]), axis=1).sum() / 2) for q, _ in m.mesh.values()) for m in (a, b)]
    print(f"{name:22} {len(a.clips):3} clips; feet {worst['foot'][0] * 1000:.1f} mm, hands to head {worst['hand'][0] * 1000:.1f} mm, props {worst['prop'][0] * 1000:.1f} mm; head moves {worst['head'][0] * 100:.1f} cm ({worst['head'][1]}); surface {area[0]:.2f} to {area[1]:.2f} m2")
    # (a thing that hangs on the hips leans less now, as they do: the laser dot and the hydrant, by up to 6 cm)
    for kind, most in (("foot", 0.004), ("hand", 0.004), ("prop", 0.06), ("ground", 0.03)):
        if worst[kind][0] > most:
            bad.append(f"{name}: {kind} off by {worst[kind][0] * 1000:.0f} mm in {worst[kind][1]}")
    return bad


if __name__ == "__main__":
    which = sys.argv[2:] or sorted(p.stem for p in Path(sys.argv[1]).glob("*.glb"))
    faults = [x for n in which for x in report(sys.argv[1], n)]
    print("\n".join(faults[:40]) if faults else "all as they were")
    raise SystemExit(bool(faults))
