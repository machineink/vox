#!/usr/bin/env python3
"""Tests for the animal rig core (fauna/core.py): boxes, rotations, clips, ground contact,
stride, the glTF bytes and the manifest, on a small test rig; then the same generic checks over
every real rig once its module builds one, and that the committed files match the sources.

    python3 tools/assets/test_fauna.py      # prints OK, or the failing test and exits 1
"""
import json
import math
import struct
import subprocess
import sys
import tempfile
import traceback
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from fauna import core, quad, biped, flier  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
REAL = (quad, biped, flier)


def close(a, b, tol=1e-9):
    assert abs(a - b) <= tol, f"{a} != {b}"


# ----------------------------------------------------------------------------------------------
# The test rig: Body with a box, one Leg hanging from it with a box. The walk plants the foot
# while the leg goes from -10 to +10 degrees (stance: Body stays down), then lifts it back
# (swing: Body rises up to 5 cm). It is not grounded: the lifted half leaves the ground.
# ----------------------------------------------------------------------------------------------
def walk_pose(t):
    return {"Leg": (-10.0 * math.cos(2 * math.pi * t), 0.0, 0.0),
            "Body@": (0.0, 0.05 * max(0.0, -math.sin(2 * math.pi * t)), 0.0)}


def make_rig(leg=0.5):
    joints = [
        core.Joint("Body", None, (0.0, leg, 0.0), part=core.vbox(0, 0.15, 0, 0.3, 0.3, 0.3)),
        core.Joint("Leg", "Body", (0.0, 0.0, 0.0), part=core.vbox(0, -leg / 2, 0, 0.1, leg, 0.1)),
    ]
    clips = {"walk": core.Clip(1.0, True, walk_pose, grounded=False, moving=True)}
    return core.Rig("test", joints, clips, ["Leg"], {"leg": leg})


def read_glb(path):
    b = Path(path).read_bytes()
    magic, ver, total = struct.unpack("<4sII", b[:12])
    assert magic == b"glTF" and ver == 2 and total == len(b), "bad glb header"
    jlen, jtype = struct.unpack("<II", b[12:20])
    assert jtype == 0x4E4F534A, "first chunk is not JSON"
    doc = json.loads(b[20:20 + jlen])
    blen, btype = struct.unpack("<II", b[20 + jlen:28 + jlen])
    assert btype == 0x004E4942, "second chunk is not BIN"
    return doc, b[28 + jlen:28 + jlen + blen]


def pose_equal(p, q, tol=1e-6):
    for k in set(p) | set(q):
        a = p.get(k, (0.0, 0.0, 0.0))
        b = q.get(k, (0.0, 0.0, 0.0))
        assert all(abs(x - y) <= tol for x, y in zip(a, b)), f"{k}: {a} != {b}"


# ----------------------------------------------------------------------------------------------
# Core tests
# ----------------------------------------------------------------------------------------------
def test_vbox_rounds_to_voxels():
    lo, hi = core.vbox(0, 0, 0, 0.42, 0.0, 0.1)
    close(hi[0] - lo[0], 0.45)   # 0.42 rounds up to nine 5 cm voxels
    close(hi[1] - lo[1], 0.05)   # a zero size still gets one voxel
    close(hi[2] - lo[2], 0.10)
    close((lo[0] + hi[0]) / 2, 0.0)
    lo, hi = core.vbox(0, 0, 0, 0.4, 0.4, 0.4)
    close(hi[0] - lo[0], 0.4)    # 0.4 is exactly eight voxels, not nine


def test_quaternions_turn_the_right_way():
    q = core.quat_axis((1, 0, 0), 90)
    v = core.qrot(q, (0, -1, 0))  # a hanging foot turned by +x swings backward (-Z)
    close(v[0], 0.0)
    close(v[1], 0.0)
    close(v[2], -1.0)
    v = core.qrot(core.euler(y=90), (0, 0, 1))
    close(v[0], 1.0)
    close(v[2], 0.0)


def test_samples_end_exactly_once():
    ts = core.samples(core.Clip(1.0, True, lambda t: {}))
    assert len(ts) == 31, len(ts)
    close(ts[0], 0.0)
    close(ts[1], 1 / 30)
    assert ts[-1] == 1.0 and ts[-2] < 1.0
    assert all(b > a for a, b in zip(ts, ts[1:])), "times not increasing"


def test_fk_rest_pose():
    rig = make_rig(0.5)
    fr = core.fk(rig, {})
    q, p = fr["Leg"]
    close(p[1], 0.5)  # the hip is at Body's origin, half a metre up
    c = core.corners(rig, {})["Leg"]
    close(float(c[:, 1].min()), 0.0)  # the foot rests on the ground
    close(float(c[:, 1].max()), 0.5)


def test_pose_rejects_unknown_joint():
    try:
        core.fk(make_rig(), {"Tail": (0, 0, 0)})
    except KeyError:
        return
    raise AssertionError("a pose for a joint the rig does not have must fail")


def test_loop_closes():
    clip = make_rig().clips["walk"]
    pose_equal(clip.pose(0.0), clip.pose(clip.length_s))


def test_stride_is_positive_and_grows_with_leg():
    short = core.measure(make_rig(0.4), make_rig(0.4).clips["walk"])["stride_m"]
    long = core.measure(make_rig(0.6), make_rig(0.6).clips["walk"])["stride_m"]
    assert short > 0 and long > 0, (short, long)
    assert long > short, (short, long)
    # The planted foot sweeps 2 * L * sin(10 degrees) over its stance.
    close(long, 2 * 0.6 * math.sin(math.radians(10)), tol=0.02)


def test_measure_lists_every_sample():
    rig = make_rig()
    m = core.measure(rig, rig.clips["walk"])
    assert len(m["lowest"]) == 31, len(m["lowest"])
    assert all(math.isfinite(x) for x in m["lowest"])
    still = core.Clip(1.0, True, lambda t: {}, moving=False)
    assert core.measure(rig, still)["stride_m"] is None


def test_glb_is_deterministic():
    rig = make_rig()
    with tempfile.TemporaryDirectory() as d:
        a, b = Path(d) / "a.glb", Path(d) / "b.glb"
        core.write_glb(rig, a)
        core.write_glb(rig, b)
        assert a.read_bytes() == b.read_bytes(), "same input, different bytes"
        assert a.read_bytes() == core.glb_bytes(rig)


def check_glb_structure(doc, binb):
    assert len(binb) % 4 == 0, "BIN chunk not padded to 4 bytes"
    assert doc["buffers"][0]["byteLength"] == len(binb), "buffer length differs from BIN"
    for v in doc["bufferViews"]:
        assert v["byteOffset"] % 4 == 0, "bufferView not 4-byte aligned"
        assert v["byteOffset"] + v["byteLength"] <= len(binb), "bufferView past the BIN"
    sizes = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}
    comp = {5123: 2, 5126: 4}
    for a in doc["accessors"]:
        v = doc["bufferViews"][a["bufferView"]]
        need = a["count"] * sizes[a["type"]] * comp[a["componentType"]]
        assert need <= v["byteLength"], "accessor larger than its bufferView"
    for anim in doc.get("animations", []):
        for s in anim["samplers"]:
            times = doc["accessors"][s["input"]]
            assert "min" in times and "max" in times, "animation times without min/max"
            out = doc["accessors"][s["output"]]
            assert out["count"] == times["count"], "sampler output and input counts differ"


def test_glb_structure_and_names():
    rig = make_rig()
    with tempfile.TemporaryDirectory() as d:
        path = Path(d) / "test.glb"
        core.write_glb(rig, path)
        doc, binb = read_glb(path)
    check_glb_structure(doc, binb)
    names = [n.get("name") for n in doc["nodes"]]
    for want in ["Animal", "Rig"] + [j.name for j in rig.joints]:
        assert want in names, f"node {want} missing"
    assert [a["name"] for a in doc["animations"]] == list(rig.clips), "animation names differ from clips"
    joint_names = {j.name for j in rig.joints}
    for anim in doc["animations"]:
        for ch in anim["channels"]:
            node = doc["nodes"][ch["target"]["node"]]["name"]
            assert node in joint_names, f"channel targets {node}, not a joint"
    assert len(doc["meshes"]) == 2, "one mesh per part expected"
    prim = doc["meshes"][0]["primitives"][0]
    assert doc["accessors"][prim["attributes"]["POSITION"]]["count"] == 24
    assert doc["accessors"][prim["indices"]]["count"] == 36


def test_manifest_shape():
    rig = make_rig()
    m = core.manifest([rig])
    assert m["version"] == 1 and m["units"] == "m" and m["facing"] == "+Z"
    r = m["rigs"]["test"]
    assert [j["name"] for j in r["joints"]] == ["Body", "Leg"]
    assert r["joints"][0]["parent"] is None and r["joints"][1]["parent"] == "Body"
    assert r["feet"] == ["Leg"] and r["proportions"] == {"leg": 0.5}
    walk = r["clips"]["walk"]
    assert walk["loops"] is True and walk["grounded"] is False
    assert walk["length_s"] == 1.0
    assert walk["stride_m"] is not None and walk["stride_m"] > 0
    json.dumps(m)  # plain values only


# ----------------------------------------------------------------------------------------------
# Generic checks for every real rig (none built yet: they run once a module's rig() exists)
# ----------------------------------------------------------------------------------------------
def real_rigs():
    for mod in REAL:
        rig = mod.rig()
        if rig is not None:
            yield mod, rig


def test_real_joint_tree():
    for mod, rig in real_rigs():
        names = [j.name for j in rig.joints]
        assert len(set(names)) == len(names), f"{rig.name}: joint names not unique"
        seen = set()
        roots = []
        for j in rig.joints:
            if j.parent is None:
                roots.append(j.name)
            else:
                assert j.parent in seen, f"{rig.name}: {j.name} before its parent {j.parent}"
            seen.add(j.name)
        assert roots == ["Body"], f"{rig.name}: roots {roots}"
        for f in rig.feet:
            assert f in names, f"{rig.name}: foot {f} is not a joint"
        assert names == list(mod.JOINTS), f"{rig.name}: joints differ from JOINTS"


def test_real_clips_are_finite_and_loop():
    for _, rig in real_rigs():
        for cname, clip in rig.clips.items():
            assert clip.length_s > 0, f"{rig.name}.{cname}: length"
            for t in core.samples(clip):
                for k, v in clip.pose(t).items():
                    assert all(math.isfinite(x) for x in v), f"{rig.name}.{cname}: {k} not finite"
            if clip.loops:
                pose_equal(clip.pose(0.0), clip.pose(clip.length_s))


def test_real_grounded_clips_touch_the_ground():
    for _, rig in real_rigs():
        for cname, clip in rig.clips.items():
            if not clip.grounded:
                continue
            for y in core.measure(rig, clip)["lowest"]:
                assert -0.01 <= y <= 0.02, f"{rig.name}.{cname}: lowest {y}"


def test_real_nothing_below_ground():
    # Every part's lowest corner, at every sample of every clip (grounded or not), is at or
    # above -5 mm (the agent's origin is the bottom of its nav box, so this holds for flight too).
    # The 1e-9 is float noise: a clip settled exactly onto -5 mm must pass. All failing clips are
    # listed in one run.
    floor = -0.005 - 1e-9
    failing = []
    for _, rig in real_rigs():
        for cname, clip in rig.clips.items():
            worst = None
            for t in core.samples(clip):
                for name, c in core.corners(rig, clip.pose(t)).items():
                    low = float(c[:, 1].min())
                    if low < floor and (worst is None or low < worst[0]):
                        worst = (low, name, t)
            if worst is not None:
                failing.append(f"{rig.name}.{cname}: {worst[1]} lowest {worst[0]:.4f} m at t={worst[2]:.3f}")
    assert not failing, "parts below the ground:\n  " + "\n  ".join(failing)


def test_real_moving_clips_have_stride():
    for _, rig in real_rigs():
        for cname, clip in rig.clips.items():
            if clip.moving:
                stride = core.measure(rig, clip)["stride_m"]
                assert stride is not None and stride > 0, f"{rig.name}.{cname}: stride {stride}"


def test_real_glb_is_deterministic_and_named():
    for _, rig in real_rigs():
        with tempfile.TemporaryDirectory() as d:
            a, b = Path(d) / "a.glb", Path(d) / "b.glb"
            core.write_glb(rig, a)
            core.write_glb(rig, b)
            assert a.read_bytes() == b.read_bytes(), f"{rig.name}: bytes differ"
            doc, binb = read_glb(a)
        check_glb_structure(doc, binb)
        assert [x["name"] for x in doc["animations"]] == list(rig.clips), f"{rig.name}: animation names"
        names = {n.get("name") for n in doc["nodes"]}
        assert {"Animal", "Rig"} <= names and {j.name for j in rig.joints} <= names


def test_committed_files_match_sources():
    r = subprocess.run([sys.executable, str(ROOT / "tools" / "assets" / "build_fauna.py"), "--check"],
                       capture_output=True, text=True)
    assert r.returncode == 0, r.stderr + r.stdout


def _accessor(doc, binb, idx):
    """An accessor's values as a float-ready array (FLOAT or USHORT components only)."""
    a = doc["accessors"][idx]
    bv = doc["bufferViews"][a["bufferView"]]
    n = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[a["type"]]
    dt = {5126: "<f4", 5123: "<u2"}[a["componentType"]]
    return np.frombuffer(binb, dt, a["count"] * n, bv["byteOffset"]).reshape(a["count"], n)


def _glb_of(rig):
    """The rig's binary glTF, read back from a file: (json document, BIN chunk)."""
    with tempfile.TemporaryDirectory() as d:
        path = Path(d) / "rig.glb"
        core.write_glb(rig, path)
        return read_glb(path)


def test_real_channels_carry_own_pose():
    for _, rig in real_rigs():
        doc, binb = _glb_of(rig)
        assert [a["name"] for a in doc["animations"]] == list(rig.clips), f"{rig.name}: clip order"
        for an, (cname, clip) in zip(doc["animations"], rig.clips.items()):
            ts = core.samples(clip)
            poses = [clip.pose(t) for t in ts]
            rotated, translated = set(), False
            for ch in an["channels"]:
                node = doc["nodes"][ch["target"]["node"]]["name"]
                s = an["samplers"][ch["sampler"]]
                out = _accessor(doc, binb, s["output"]).astype(float)
                times = _accessor(doc, binb, s["input"])[:, 0]
                assert len(times) == len(ts) and np.allclose(times, ts, atol=1e-6), f"{rig.name}.{cname}: times"
                if ch["target"]["path"] == "rotation":
                    rotated.add(node)
                    for k, p in enumerate(poses):
                        q = core.euler(*p.get(node, (0.0, 0.0, 0.0)))
                        ok = np.allclose(out[k], q, atol=1e-5) or np.allclose(out[k], -q, atol=1e-5)
                        assert ok, f"{rig.name}.{cname}: {node} at sample {k}: {out[k]} != {q}"
                else:
                    assert node == rig.joints[0].name, f"{rig.name}.{cname}: {node} translated"
                    translated = True
                    for k, p in enumerate(poses):
                        want = np.add(rig.joints[0].at, p.get("Body@", (0.0, 0.0, 0.0)))
                        assert np.allclose(out[k], want, atol=1e-5), f"{rig.name}.{cname}: Body at sample {k}"
            assert rotated == {j.name for j in rig.joints}, f"{rig.name}.{cname}: rotation channels"
            assert translated, f"{rig.name}.{cname}: no Body translation channel"


# (clip, loops, moving) in the order the design lists them (docs/design/animals.md section 2).
CLIP_TABLE = {
    "quad": [("idle", True, False), ("walk", True, True), ("run", True, True), ("hop", True, True),
             ("eat", True, False), ("sit", True, False), ("lie", True, False),
             ("shake", False, False), ("special", False, False)],
    "biped": [("idle", True, False), ("walk", True, True), ("run", True, True), ("peck", True, False),
              ("sit", True, False), ("sleep", True, False), ("flap", True, False),
              ("special", False, False)],
    "flier": [("perch", True, False), ("walk", True, True), ("takeoff", False, False),
              ("fly", True, False), ("glide", True, False), ("hover", True, False),
              ("land", False, False), ("sleep", True, False)],
}


def test_real_clip_table():
    for _, rig in real_rigs():
        got = [(c, k.loops, k.moving) for c, k in rig.clips.items()]
        assert got == CLIP_TABLE[rig.name], f"{rig.name}: clips {got} != {CLIP_TABLE[rig.name]}"


def test_real_stride_follows_legs():
    for mod, rig in real_rigs():
        keys = [k for k, v in mod.DEFAULTS.items()
                if any(s in k for s in ("leg", "thigh", "shin")) and isinstance(v, (int, float))]
        assert keys, f"{rig.name}: no leg proportions"
        longer = mod.rig(**{k: mod.DEFAULTS[k] * 1.3 for k in keys})
        for cname, clip in rig.clips.items():
            if not clip.moving:
                continue
            base = core.measure(rig, clip)["stride_m"]
            big = core.measure(longer, longer.clips[cname])["stride_m"]
            assert big > base, f"{rig.name}.{cname}: stride {big} with 1.3x legs, {base} at defaults"


def test_quad_eat_mouth_and_lie_torso():
    rig = quad.rig()
    eat = rig.clips["eat"]
    mouth = "Jaw" if rig.proportions["jaw"] > 0 else "Head"
    low = min(float(core.corners(rig, eat.pose(t))[mouth][:, 1].min()) for t in core.samples(eat))
    assert low <= 0.1, f"quad.eat: {mouth} never comes within 0.1 m of the ground (lowest {low})"
    lie = rig.clips["lie"]
    for t in core.samples(lie):
        y = float(core.corners(rig, lie.pose(t))["Body"][:, 1].min())
        assert abs(y) <= 0.05, f"quad.lie at t={t}: Body lowest corner {y} m from the ground"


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
