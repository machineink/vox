"""Shared core of the animal rigs: joints with box parts, clips as poses over time, the glTF
writer, the measures the client needs (ground contact, stride) and the manifest.

A rig is a tree of joints rooted at `Body`. Each joint sits at a rest position relative to its
parent and may carry one rigid box part in its own frame. A clip turns joints in place (and may
move `Body`), so no part ever bends. Numpy only, and deterministic: the same sources give the
same bytes.
"""
import json
import math
import struct
from dataclasses import dataclass
from typing import Callable, Optional

import numpy as np

# Parts are drawn in 5 cm voxels, as the avatars are; sizes are rounded up to whole voxels.
VOXEL = 0.05


@dataclass
class Joint:
    name: str
    parent: Optional[str]
    at: tuple
    part: Optional[tuple] = None
    colour: tuple = (150, 150, 150)


@dataclass
class Clip:
    length_s: float
    loops: bool
    pose: Callable
    grounded: bool = True
    moving: bool = False


@dataclass
class Rig:
    name: str
    joints: list
    clips: dict
    feet: list
    proportions: dict


def vbox(cx, cy, cz, sx, sy, sz):
    """A box centred at (cx, cy, cz) whose sizes round up to whole voxels (at least one).

    The small tolerance stops 0.4 / 0.05 (which is 8.000000000000002 in floats) from rounding
    up to nine voxels.
    """
    size = [max(1, math.ceil(s / VOXEL - 1e-6)) * VOXEL for s in (sx, sy, sz)]
    lo = tuple(c - s / 2 for c, s in zip((cx, cy, cz), size))
    hi = tuple(c + s / 2 for c, s in zip((cx, cy, cz), size))
    return lo, hi


# ----------------------------------------------------------------------------------------------
# Rotations: quaternions [x, y, z, w]. Copied from build_animals.py so the animals turn the way
# the avatars do.
# ----------------------------------------------------------------------------------------------
def quat_axis(axis, deg):
    h = math.radians(deg) / 2
    s = math.sin(h)
    return np.array([axis[0] * s, axis[1] * s, axis[2] * s, math.cos(h)])


def qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return np.array([aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx,
                     aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz])


def qrot(q, v):
    """Rotate vector v by unit quaternion q."""
    u = np.asarray(q[:3], float)
    w = float(q[3])
    t = 2.0 * np.cross(u, np.asarray(v, float))
    return np.asarray(v, float) + w * t + np.cross(u, t)


def euler(x=0, y=0, z=0):
    """y (turn) * x (pitch) * z (roll), degrees. +x tips forward / bends a knee back; -x raises an arm or
    leg forward; +z on a left limb lifts it outward (-z for a right limb)."""
    return qmul(qmul(quat_axis((0, 1, 0), y), quat_axis((1, 0, 0), x)), quat_axis((0, 0, 1), z))


# ----------------------------------------------------------------------------------------------
# Forward kinematics
# ----------------------------------------------------------------------------------------------
def frames(rig, pose):
    """{joint: (world_quat, world_pos)} in model space (Animal and Rig are the identity).

    `Body@` moves the root joint; it is the only translation a clip may give.
    """
    names = {j.name for j in rig.joints}
    for key in pose:
        if key not in names and key != "Body@":
            raise KeyError(f"{rig.name}: pose names no joint {key!r}")
    out = {}
    for j in rig.joints:
        rot = euler(*pose.get(j.name, (0.0, 0.0, 0.0)))
        at = np.array(j.at, float)
        if j.parent is None:
            out[j.name] = (rot, at + np.array(pose.get("Body@", (0.0, 0.0, 0.0)), float))
        else:
            pq, pp = out[j.parent]  # a parent is always defined before its child (checked by the tests)
            out[j.name] = (qmul(pq, rot), pp + qrot(pq, at))
    return out


def fk(rig, pose):
    return frames(rig, pose)


def _part_corners(joint, fr):
    q, p = fr[joint.name]
    lo, hi = joint.part
    return np.array([qrot(q, (x, y, z)) + p for x in (lo[0], hi[0]) for y in (lo[1], hi[1])
                     for z in (lo[2], hi[2])])


def _bottom_centre(joint, fr):
    """The middle of the part's bottom face, in model space."""
    q, p = fr[joint.name]
    lo, hi = joint.part
    return qrot(q, ((lo[0] + hi[0]) / 2, lo[1], (lo[2] + hi[2]) / 2)) + p


def corners(rig, pose):
    """{joint: 8x3 array} of each part's corners in model space."""
    fr = frames(rig, pose)
    return {j.name: _part_corners(j, fr) for j in rig.joints if j.part is not None}


# ----------------------------------------------------------------------------------------------
# Clips
# ----------------------------------------------------------------------------------------------
def samples(clip, fps=30):
    """Times 0, 1/fps, ... and the exact end, without a duplicate of the end."""
    end = clip.length_s
    times = []
    i = 0
    while i / fps < end - 1e-9:
        times.append(i / fps)
        i += 1
    times.append(end)
    return times


def measure(rig, clip):
    """{"lowest": [lowest corner y per sample], "stride_m": metres or None}.

    A stride is the ground a foot covers in one cycle. For each foot, sum its bottom centre's
    backward (-Z) travel over the sample pairs where that foot is on the ground (its lowest
    corner is <= 0.02 at the first sample of the pair). stride_m is the mean of those sums over
    the feet that have any such pair, rounded to 3 places. Every foot counts, so ties between
    feet (several planted at once) do not change the answer.
    """
    ts = samples(clip)
    frs = [frames(rig, clip.pose(t)) for t in ts]
    cs = [{j.name: _part_corners(j, fr) for j in rig.joints if j.part is not None} for fr in frs]
    lowest = [float(min(v[:, 1].min() for v in c.values())) for c in cs]
    stride = None
    if clip.moving:
        by_name = {j.name: j for j in rig.joints}
        sums = []
        for foot in rig.feet:
            total, seen = 0.0, False
            for k in range(len(ts) - 1):
                if float(cs[k][foot][:, 1].min()) <= 0.02:
                    total += (_bottom_centre(by_name[foot], frs[k])[2]
                              - _bottom_centre(by_name[foot], frs[k + 1])[2])
                    seen = True
            if seen:
                sums.append(total)
        if sums:
            stride = round(sum(sums) / len(sums), 3) + 0.0  # + 0.0 turns -0.0 into 0.0
    return {"lowest": lowest, "stride_m": stride}


# ----------------------------------------------------------------------------------------------
# glTF 2.0 writer (no skins: joint nodes and rigid mesh children)
# ----------------------------------------------------------------------------------------------
def _pad4(buf, fill):
    while len(buf) % 4:
        buf.append(fill)


def _box_mesh(lo, hi):
    """24 vertices (4 per face, flat normals) and 36 indices, counter-clockwise seen from outside."""
    pos, nrm, idx = [], [], []
    for a in range(3):
        b, c = (a + 1) % 3, (a + 2) % 3
        for s in (-1, 1):
            n = np.zeros(3)
            n[a] = s
            quad = []
            for u, v in ((0, 0), (1, 0), (1, 1), (0, 1)):
                p = np.zeros(3)
                p[a] = hi[a] if s > 0 else lo[a]
                p[b] = hi[b] if u else lo[b]
                p[c] = hi[c] if v else lo[c]
                quad.append(p)
            if np.dot(np.cross(quad[1] - quad[0], quad[2] - quad[0]), n) < 0:
                quad = [quad[0], quad[3], quad[2], quad[1]]
            base = len(pos)
            pos.extend(quad)
            nrm.extend([n] * 4)
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 3])
    return pos, nrm, idx


def glb_bytes(rig):
    """The rig as a binary glTF. Identical input gives identical bytes, on any machine: every float
    is rounded to 6 places before it is packed, so a last-bit difference in the maths cannot
    change a byte (-0.0 is written as 0.0)."""
    bin_ = bytearray()
    views, accessors = [], []

    def acc(arr, kind, comp, target=None, minmax=False):
        arr = np.asarray(arr)
        if comp == FLOAT:
            arr = (np.round(arr.astype(np.float64), 6) + 0.0).astype(np.float32)
        arr = np.ascontiguousarray(arr)
        _pad4(bin_, 0)  # every view starts on a 4-byte boundary
        view = {"buffer": 0, "byteOffset": len(bin_), "byteLength": arr.nbytes}
        if target:
            view["target"] = target
        bin_.extend(arr.tobytes())
        views.append(view)
        a = {"bufferView": len(views) - 1, "componentType": comp, "count": int(arr.shape[0]), "type": kind}
        if minmax:
            flat = arr.reshape(arr.shape[0], -1)  # a SCALAR's min and max are one-element lists
            a["min"] = [float(x) for x in flat.min(axis=0)]
            a["max"] = [float(x) for x in flat.max(axis=0)]
        accessors.append(a)
        return len(accessors) - 1

    FLOAT, USHORT = 5126, 5123
    ARRAY, INDEX = 34962, 34963

    node_of = {j.name: 2 + i for i, j in enumerate(rig.joints)}
    if len(node_of) != len(rig.joints):
        raise ValueError(f"{rig.name}: joint names are not unique")
    nodes = [{"name": "Animal", "children": [1]}, {"name": "Rig", "children": []}]
    for j in rig.joints:
        nodes.append({"name": j.name, "translation": [round(float(x), 6) + 0.0 for x in j.at], "children": []})
    for j in rig.joints:
        if j.parent is None:
            continue
        if j.parent not in node_of or node_of[j.parent] >= node_of[j.name]:
            raise ValueError(f"{rig.name}: {j.name} needs its parent defined before it")
        nodes[node_of[j.parent]]["children"].append(node_of[j.name])

    meshes = []
    for j in rig.joints:
        if j.part is None:
            continue
        pos, nrm, idx = _box_mesh(np.array(j.part[0], float), np.array(j.part[1], float))
        colour = np.tile(np.array(j.colour, np.float64) / 255.0, (24, 1))
        attrs = {"POSITION": acc(np.array(pos, np.float64), "VEC3", FLOAT, ARRAY, minmax=True),
                 "NORMAL": acc(np.array(nrm, np.float64), "VEC3", FLOAT, ARRAY),
                 "COLOR_0": acc(colour, "VEC3", FLOAT, ARRAY)}
        indices = acc(np.array(idx, np.uint16), "SCALAR", USHORT, INDEX)
        meshes.append({"primitives": [{"attributes": attrs, "indices": indices, "material": 0}]})
        nodes.append({"name": f"{j.name}_part", "mesh": len(meshes) - 1})
        nodes[node_of[j.name]]["children"].append(len(nodes) - 1)

    animations = []
    root = [j for j in rig.joints if j.parent is None]
    for cname, clip in rig.clips.items():
        ts = samples(clip)
        poses = [clip.pose(t) for t in ts]
        time_acc = acc(np.array(ts, np.float64), "SCALAR", FLOAT, minmax=True)
        samplers, channels = [], []
        for j in rig.joints:
            quats = np.array([euler(*p.get(j.name, (0.0, 0.0, 0.0))) for p in poses], np.float64)
            samplers.append({"input": time_acc, "output": acc(quats, "VEC4", FLOAT), "interpolation": "LINEAR"})
            channels.append({"sampler": len(samplers) - 1, "target": {"node": node_of[j.name], "path": "rotation"}})
            if j.parent is None:
                moved = np.array([np.add(j.at, p.get("Body@", (0.0, 0.0, 0.0))) for p in poses], np.float64)
                samplers.append({"input": time_acc, "output": acc(moved, "VEC3", FLOAT), "interpolation": "LINEAR"})
                channels.append({"sampler": len(samplers) - 1, "target": {"node": node_of[j.name], "path": "translation"}})
        animations.append({"name": cname, "samplers": samplers, "channels": channels})

    nodes[1]["children"] = [node_of[j.name] for j in root]
    for n in nodes:
        if "children" in n and not n["children"]:
            del n["children"]

    _pad4(bin_, 0)
    doc = {"asset": {"version": "2.0", "generator": "tools/assets/fauna/core.py"},
           "scene": 0, "scenes": [{"nodes": [0]}], "nodes": nodes,
           "materials": [{"name": "grey", "pbrMetallicRoughness": {
               "baseColorFactor": [1.0, 1.0, 1.0, 1.0], "metallicFactor": 0.0, "roughnessFactor": 1.0}}],
           "meshes": meshes, "accessors": accessors, "bufferViews": views,
           "buffers": [{"byteLength": len(bin_)}]}
    if animations:
        doc["animations"] = animations
    js = json.dumps(doc, separators=(",", ":")).encode()
    js += b" " * ((4 - len(js) % 4) % 4)
    body = bytes(bin_)
    total = 12 + 8 + len(js) + 8 + len(body)
    return (struct.pack("<4sII", b"glTF", 2, total)
            + struct.pack("<II", len(js), 0x4E4F534A) + js
            + struct.pack("<II", len(body), 0x004E4942) + body)


def write_glb(rig, path):
    with open(path, "wb") as f:
        f.write(glb_bytes(rig))


# ----------------------------------------------------------------------------------------------
# Manifest
# ----------------------------------------------------------------------------------------------
def _plain(v):
    """Lists and dicts of plain values, with every float rounded to 4 places."""
    if isinstance(v, dict):
        return {k: _plain(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [_plain(x) for x in v]
    if v is None or isinstance(v, (bool, str)):
        return v
    if isinstance(v, (int, np.integer)):
        return int(v)
    return round(float(v), 4)


def manifest(rigs):
    out = {}
    for rig in rigs:
        clips = {}
        for cname, clip in rig.clips.items():
            clips[cname] = {"length_s": clip.length_s, "loops": clip.loops, "grounded": clip.grounded,
                            "stride_m": measure(rig, clip)["stride_m"]}
        out[rig.name] = {"joints": [{"name": j.name, "parent": j.parent, "at": list(j.at)} for j in rig.joints],
                         "feet": list(rig.feet), "proportions": rig.proportions, "clips": clips}
    return _plain({"version": 1, "units": "m", "facing": "+Z", "rigs": out})
