#!/usr/bin/env python3
"""Tests for the contact sheet's projections (fauna/sheet.py): the side view is seen from the
animal's right (screen right is +Z, -X nearest), the front view from in front (screen right is
+X, +Z nearest), and render() writes the same bytes twice in a row.

    python3 tools/assets/test_sheet.py      # prints OK, or the failing test and exits 1
"""
import sys
import tempfile
import traceback
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from fauna import core, sheet  # noqa: E402


def make_rig():
    """Body with a box at the origin, and two boxes: Ahead at +X and Behind at -X (a head at
    +Z is added so the side view can be checked in depth too)."""
    joints = [
        core.Joint("Body", None, (0.0, 0.5, 0.0), part=core.vbox(0, 0, 0, 0.3, 0.3, 0.3)),
        core.Joint("Ahead", "Body", (0.5, 0.0, 0.0), part=core.vbox(0, 0, 0, 0.1, 0.1, 0.1)),
        core.Joint("Behind", "Body", (-0.5, 0.0, 0.0), part=core.vbox(0, 0, 0, 0.1, 0.1, 0.1)),
        core.Joint("Head", "Body", (0.0, 0.0, 0.5), part=core.vbox(0, 0, 0, 0.1, 0.1, 0.1)),
        core.Joint("Tail", "Body", (0.0, 0.0, -0.5), part=core.vbox(0, 0, 0, 0.1, 0.1, 0.1)),
    ]
    clips = {"idle": core.Clip(1.0, True, lambda t: {}, grounded=False)}
    return core.Rig("test", joints, clips, [], {})


def centres(view):
    """{joint: (screen x, screen y, depth)} of each part's centre in one view."""
    rig = make_rig()
    corners = core.corners(rig, {})
    out = {}
    for name, c in corners.items():
        sx, sy, depth = sheet._project(view, c)
        out[name] = (float(sx.mean()), float(sy.mean()), float(depth.mean()))
    return out


def test_side_right_is_plus_z():
    c = centres("side")
    assert c["Head"][0] > c["Tail"][0], f"side: Head at screen x {c['Head'][0]}, Tail {c['Tail'][0]}"


def test_side_minus_x_is_nearest():
    c = centres("side")
    # Painted in order of depth ascending (far first), so the nearer part has the larger depth.
    assert c["Behind"][2] > c["Ahead"][2], f"side: Behind depth {c['Behind'][2]} <= Ahead {c['Ahead'][2]}"
    order = [n for _, n in sorted((v[2], n) for n, v in c.items() if n in ("Ahead", "Behind"))]
    assert order == ["Ahead", "Behind"], f"side paint order {order}: -X must be painted last"


def test_front_right_is_plus_x():
    c = centres("front")
    assert c["Ahead"][0] > c["Behind"][0], f"front: Ahead at screen x {c['Ahead'][0]}, Behind {c['Behind'][0]}"


def test_front_plus_z_is_nearest():
    c = centres("front")
    assert c["Head"][2] > c["Tail"][2], f"front: Head depth {c['Head'][2]} <= Tail {c['Tail'][2]}"
    order = [n for _, n in sorted((v[2], n) for n, v in c.items() if n in ("Head", "Tail"))]
    assert order == ["Tail", "Head"], f"front paint order {order}: +Z must be painted last"


def test_render_is_repeatable():
    rig = make_rig()
    with tempfile.TemporaryDirectory() as d:
        a, b = Path(d, "a.png"), Path(d, "b.png")
        size_a = sheet.render([rig], str(a))
        size_b = sheet.render([rig], str(b))
        assert size_a == size_b, f"sizes differ: {size_a} and {size_b}"
        assert a.read_bytes() == b.read_bytes(), "render() wrote different bytes on the second run"


TESTS = [v for k, v in sorted(globals().items()) if k.startswith("test_") and callable(v)]


def main():
    failed = 0
    for t in TESTS:
        try:
            t()
        except Exception:
            failed += 1
            print(f"FAIL {t.__name__}", file=sys.stderr)
            traceback.print_exc()
    if failed:
        print(f"{failed} of {len(TESTS)} failed", file=sys.stderr)
        return 1
    print("OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
