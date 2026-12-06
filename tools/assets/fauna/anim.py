"""The motion and leg helpers the animal rigs share (quad.py, biped.py, flier.py): easing and cycle
timing, a foot's path through a gait, the two-bone leg solve (and the pair of legs a biped or a
flier solves), the settle that puts the lowest part on the ground, and the part sizes and colours.

A rig states its own joints, poses and clips; these functions only turn times and feet into joint
turns, so a rig's output does not depend on which module holds the copy. Degrees are turns about
the axes core.euler uses; metres are the rig's units.
"""
import math

from . import core

GREY = 150          # a part's grey (0 to 255) before the shade of its side
LEFT_DARKER = 15    # left parts are a little darker, so a turned head reads as turned


def smooth(u):
    """0 to 1 with zero slope at both ends."""
    return (1 - math.cos(math.pi * u)) / 2


def phase(t, length, offset):
    """Fraction of a cycle at time t: exactly `offset` again at t = length, so loops close."""
    return (t / length + offset) % 1.0


def step(p, duty, reach, lift):
    """(dz, height) of a foot at cycle fraction p: planted and sliding back from +reach to -reach
    over `duty` of the cycle, then swung forward over the rest with a smooth lift. Stance and
    swing meet at the same point, so the foot never jumps."""
    if p < duty:
        return reach - 2 * reach * (p / duty), 0.0
    u = (p - duty) / (1 - duty)
    return -reach + 2 * reach * smooth(u), lift * math.sin(math.pi * u)


def keys(t, points):
    """A value through (time, value) points, eased between neighbours and held outside them."""
    if t <= points[0][0]:
        return points[0][1]
    for (t0, v0), (t1, v1) in zip(points, points[1:]):
        if t <= t1:
            return v0 + (v1 - v0) * smooth((t - t0) / (t1 - t0))
    return points[-1][1]


def bump(t, centre, half_width):
    """A smooth bump of height 1 at `centre`, zero outside `half_width` either side."""
    u = abs(t - centre) / half_width
    return 0.5 * (1 + math.cos(math.pi * u)) if u < 1 else 0.0


def gait(t, length, spec):
    """Foot steps for a gait. spec: {leg: (offset, duty, reach, lift)}."""
    return {key: step(phase(t, length, off), duty, reach, lift)
            for key, (off, duty, reach, lift) in spec.items()}


def pitch(pose, joint):
    """The x turn (degrees) a pose gives a joint; 0 when it gives none."""
    return pose.get(joint, (0.0, 0.0, 0.0))[0]


def solve(hip, ankle, a, b, parent, knee="back"):
    """Two-bone IK in the sagittal plane. hip and ankle are (y, z) in model space; parent is the
    world pitch (degrees) the upper bone hangs from. Returns the x turns, in degrees, of the upper
    bone (relative to its parent), the lower bone (relative to the upper) and the foot (relative to
    the lower, so the sole's world pitch is 0).

    `knee` picks the solution: "up" lifts the knee highest (a sitting bird needs it, its hips are
    near the ground); "back" bends the leg most backward (a bird's hock when it stands); "forward"
    bends it most forward (a quadruped's knee).

    A joint turned by +x swings the part it holds backward (see core.euler), so a downward leg
    at turn th has its end at (y, z) = (-cos th, -sin th) from its joint.
    """
    dy, dz = ankle[0] - hip[0], ankle[1] - hip[1]
    d = math.hypot(dy, dz)
    if d > a + b + 1e-6:
        raise ValueError(f"leg out of reach: {d:.4f} m, the leg is {a + b:.4f} m")
    d = min(d, a + b - 1e-9)
    cos_gamma = (a * a + d * d - b * b) / (2 * a * d)
    gamma = math.acos(max(-1.0, min(1.0, cos_gamma)))
    direction = math.atan2(-dz, -dy)
    candidates = []
    for side in (1.0, -1.0):
        alpha = direction + side * gamma
        at = (hip[0] - a * math.cos(alpha), hip[1] - a * math.sin(alpha))
        candidates.append((alpha, at))
    # A knee is (y, z): "up" takes the highest, "back" the most backward (lowest z), "forward"
    # the most forward (highest z).
    if knee == "up":
        alpha, at = max(candidates, key=lambda c: c[1][0])
    elif knee == "back":
        alpha, at = min(candidates, key=lambda c: c[1][1])
    elif knee == "forward":
        alpha, at = max(candidates, key=lambda c: c[1][1])
    else:
        raise ValueError(f"unknown knee {knee!r}")
    lower = math.atan2(-(ankle[1] - at[1]), -(ankle[0] - at[0]))
    return (math.degrees(alpha) - parent, math.degrees(lower - alpha), -math.degrees(lower))


def leg_pair(rig, base, steps, limbs, a, b, knee="back"):
    """`base` plus each leg solved so its ankle sits at steps[side] = (dz, height): dz forward of
    its hip, height up from the ground. limbs maps a side to its (thigh, shin, foot) joints; a and
    b are the thigh and shin lengths. A planted foot has height 0 (its sole, the ankle's height
    below it, rests on y = 0). The hip is where the thigh joint sits in `base`'s pose.
    """
    ground = ankle_height(rig.proportions)
    fr = core.frames(rig, base)
    hip_pitch = pitch(base, "Body")
    pose = dict(base)
    for side, (dz, height) in steps.items():
        thigh, shin, foot = limbs[side]
        hip = fr[thigh][1]
        ankle = (ground + height, hip[2] + dz)
        u, lo, f = solve((hip[1], hip[2]), ankle, a, b, hip_pitch, knee)
        pose[thigh] = (u, 0.0, 0.0)
        pose[shin] = (lo, 0.0, 0.0)
        pose[foot] = (f, 0.0, 0.0)
    return pose


def settle(rig, pose, parts=None):
    """Move Body@ so the lowest of `parts` (joint names; default every part) touches y = 0."""
    names = parts if parts is not None else [j.name for j in rig.joints if j.part is not None]
    corners = core.corners(rig, pose)
    lowest = min(float(corners[n][:, 1].min()) for n in names)
    x, y, z = pose.get("Body@", (0.0, 0.0, 0.0))
    pose["Body@"] = (x, y - lowest, z)
    return pose


def snap(size):
    """A size rounded up to whole voxels (at least one), as core.vbox rounds parts."""
    return max(1, math.ceil(size / core.VOXEL - 1e-6)) * core.VOXEL


def ankle_height(p):
    """The ankle's height when the foot is planted: the foot part's snapped height."""
    return snap(p["foot_height"])


def colour(name, base=GREY):
    """A part's grey: `base`, a little darker on a left (_L) part."""
    shade = base - LEFT_DARKER if name.endswith("_L") else base
    return (shade, shade, shade)
