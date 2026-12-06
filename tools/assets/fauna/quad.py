"""The four-legged animals (the quad rig): joints, default proportions and clips, as animals.md section 2 describes them.

The legs are solved, not keyed: each leg is a two-bone chain in the sagittal plane (y up, z
forward), and each clip says where every ankle should be (planted on the ground, or swinging
over it). Solving the legs keeps the planted feet exactly on y = 0 at every sample, and the
foot's turn cancels its leg's pitch so the sole stays flat. Body@ sets how low the hips sit.
Lying and sitting settle the torso instead, so the part that rests on the ground touches y = 0.
The shake counter-rolls each upper leg so its foot stays put while the body rolls.

Rig frame: facing +Z, Y up, metres. Left is +X. The torso is two parts: Body is the rear half
(its origin is the hind hips, at hip height), Chest the front half (its origin is the front
shoulders). Core joints carry no rest turn, so the neck's 45 degree lean is added by every clip
(NECK_REST) and the mannequin's own pose is upright.
"""
import math

from . import anim, core

JOINTS = ["Body", "Chest", "Neck", "Head", "Jaw", "Ear_L", "Ear_R", "Tail1", "Tail2",
          "HindUpper_L", "HindLower_L", "HindFoot_L", "HindUpper_R", "HindLower_R", "HindFoot_R",
          "FrontUpper_L", "FrontLower_L", "FrontFoot_L", "FrontUpper_R", "FrontLower_R", "FrontFoot_R"]

PARENTS = {
    "Body": None, "Chest": "Body", "Neck": "Chest", "Head": "Neck", "Jaw": "Head",
    "Ear_L": "Head", "Ear_R": "Head", "Tail1": "Body", "Tail2": "Tail1",
    "HindUpper_L": "Body", "HindLower_L": "HindUpper_L", "HindFoot_L": "HindLower_L",
    "HindUpper_R": "Body", "HindLower_R": "HindUpper_R", "HindFoot_R": "HindLower_R",
    "FrontUpper_L": "Chest", "FrontLower_L": "FrontUpper_L", "FrontFoot_L": "FrontLower_L",
    "FrontUpper_R": "Chest", "FrontLower_R": "FrontUpper_R", "FrontFoot_R": "FrontLower_R",
}

FEET = ["HindFoot_L", "HindFoot_R", "FrontFoot_L", "FrontFoot_R"]

# Each leg: its upper, lower and foot joints, and the joint its hip hangs from.
LEGS = {
    "HindL": ("HindUpper_L", "HindLower_L", "HindFoot_L", "Body"),
    "HindR": ("HindUpper_R", "HindLower_R", "HindFoot_R", "Body"),
    "FrontL": ("FrontUpper_L", "FrontLower_L", "FrontFoot_L", "Chest"),
    "FrontR": ("FrontUpper_R", "FrontLower_R", "FrontFoot_R", "Chest"),
}

DEFAULTS = {
    "body_length": 1.2,
    "body_width": 0.6,
    "body_height": 0.55,
    "leg_upper": 0.32,
    "leg_lower": 0.28,
    "foot": 0.05,          # the ankle's height above the ground when the leg is straight
    "neck_length": 0.45,
    "head_width": 0.35,
    "head_height": 0.35,
    "head_length": 0.45,
    "jaw": 0.12,           # 0 leaves the jaw part out (its joint stays)
    "ear": 0.1,            # 0 leaves both ears out
    "tail_length": 0.5,    # two equal segments; 0 leaves them out
}

GREY = 150
HEAD_LIGHTER = 40     # the head is lighter, so the front reads

# Rest turns (degrees) carried by every clip: the neck leans up and forward, and the head is
# brought back toward level.
NECK_REST = 45.0
HEAD_REST = -30.0


def _legs(rig, base, steps, roll=0.0):
    """The full pose: `base` (Body@, Body and Chest turns, the head and tail) plus each leg solved
    so its ankle sits at `steps[leg] = (dz, height)`, measured from its hip forward (dz) and up
    from the ground (height). A planted foot has height 0.

    roll (degrees) is the Body's roll about Z: each upper leg is turned back by it, so the legs
    keep their plane while the body rolls under them.
    """
    a = rig.proportions["leg_upper"]
    b = rig.proportions["leg_lower"]
    ground = rig.proportions["foot"]
    fr = core.frames(rig, base)
    pose = dict(base)
    for key, (dz, height) in steps.items():
        upper, lower, foot, parent = LEGS[key]
        pitch = anim.pitch(base, "Body") + (anim.pitch(base, "Chest") if parent == "Chest" else 0.0)
        hip = fr[upper][1]
        ankle = (ground + height, hip[2] + dz)
        u, lo, f = anim.solve((hip[1], hip[2]), ankle, a, b, pitch, knee="forward")
        pose[upper] = (u, 0.0, -roll)
        pose[lower] = (lo, 0.0, 0.0)
        pose[foot] = (f, 0.0, 0.0)
    return pose


def _leg(rig):
    """The leg's length (upper plus lower), the unit the gaits' reach and lift are fractions of."""
    return rig.proportions["leg_upper"] + rig.proportions["leg_lower"]


def _scale(rig):
    """This rig's leg length over the default one: 1.0 at the defaults."""
    return _leg(rig) / (DEFAULTS["leg_upper"] + DEFAULTS["leg_lower"])


def _stand():
    """Every foot planted under its hip."""
    return {key: (0.0, 0.0) for key in LEGS}


LEG_PARTS = {j for leg in LEGS.values() for j in leg[:3]}


def pose_parts(rig):
    """Names of the joints that carry a part."""
    return [j.name for j in rig.joints if j.part is not None]


def _rest(neck=0.0, head=0.0):
    """The neck and head turns every clip carries: the rest lean plus the clip's own."""
    return {"Neck": (NECK_REST + neck, 0.0, 0.0), "Head": (HEAD_REST + head, 0.0, 0.0)}


def _box(cx, cy, cz, sx, sy, sz):
    return core.vbox(cx, cy, cz, sx, sy, sz)


def _joints(p):
    w, bh, a, b, f = p["body_width"], p["body_height"], p["leg_upper"], p["leg_lower"], p["foot"]
    length = p["body_length"]
    hip_x = w / 3                      # legs hang near the sides of the torso
    chest_z = 0.75 * length            # the front shoulders: the middle of the front half
    hip_height = f + a + b             # the hips at rest: legs straight, feet under them
    head_w, head_h, head_l = p["head_width"], p["head_height"], p["head_length"]
    neck, jaw, ear, tail = p["neck_length"], p["jaw"], p["ear"], p["tail_length"]
    t = tail / 2

    def joint(name, at, part=None, colour=None):
        return core.Joint(name, PARENTS[name], at, part, colour or anim.colour(name))

    out = [
        # Rear half of the torso (Body) and front half (Chest): same width and height, so
        # together they read as one torso.
        joint("Body", (0.0, hip_height, 0.0),
              _box(0.0, bh / 2, (-0.1 + length / 2) / 2, w, bh, length / 2 + 0.1)),
        joint("Chest", (0.0, 0.0, chest_z), _box(0.0, bh / 2, 0.0, w, bh, length / 2)),
        # The neck rises from the front-top of the chest.
        joint("Neck", (0.0, bh, 0.2), _box(0.0, neck / 2, 0.0, 0.16, neck, 0.16)),
        joint("Head", (0.0, neck, 0.0), _box(0.0, head_h / 2, head_l / 2, head_w, head_h, head_l),
              anim.colour("Head", GREY + HEAD_LIGHTER)),
        joint("Jaw", (0.0, 0.0, head_l),
              _box(0.0, -0.025, jaw / 2, head_w * 0.6, 0.05, jaw) if jaw > 0 else None,
              anim.colour("Jaw", GREY + HEAD_LIGHTER)),
        joint("Ear_L", (head_w * 0.4, head_h * 0.9, head_l * 0.25),
              _box(0.0, ear / 2, 0.0, 0.05, ear, 0.06) if ear > 0 else None),
        joint("Ear_R", (-head_w * 0.4, head_h * 0.9, head_l * 0.25),
              _box(0.0, ear / 2, 0.0, 0.05, ear, 0.06) if ear > 0 else None),
        joint("Tail1", (0.0, bh - 0.1, -0.1), _box(0.0, -t / 2, 0.0, 0.08, t, 0.08) if tail > 0 else None),
        joint("Tail2", (0.0, -t, 0.0), _box(0.0, -t / 2, 0.0, 0.07, t, 0.07) if tail > 0 else None),
    ]
    for side, x in (("L", hip_x), ("R", -hip_x)):
        out += [
            joint(f"HindUpper_{side}", (x, 0.0, 0.0), _box(0.0, -a / 2, 0.0, 0.1, a, 0.1)),
            joint(f"HindLower_{side}", (0.0, -a, 0.0), _box(0.0, -b / 2, 0.0, 0.09, b, 0.09)),
            joint(f"HindFoot_{side}", (0.0, -b, 0.0), _box(0.0, -f / 2, 0.04, 0.12, f, 0.2)),
        ]
    for side, x in (("L", hip_x), ("R", -hip_x)):
        out += [
            joint(f"FrontUpper_{side}", (x, 0.0, 0.0), _box(0.0, -a / 2, 0.0, 0.1, a, 0.1)),
            joint(f"FrontLower_{side}", (0.0, -a, 0.0), _box(0.0, -b / 2, 0.0, 0.09, b, 0.09)),
            joint(f"FrontFoot_{side}", (0.0, -b, 0.0), _box(0.0, -f / 2, 0.04, 0.12, f, 0.2)),
        ]
    # Joint order must match JOINTS (the tests and the glTF node order rely on it).
    by_name = {j.name: j for j in out}
    return [by_name[n] for n in JOINTS]


def _clips(rig):
    def idle(t):
        s = math.sin(2 * math.pi * t / 3)
        # Breathing is the chest lifting, not the hips: any dip of the hips bends the legs.
        base = {"Chest": (1.5 * s, 0.0, 0.0),
                "Ear_L": (0.0, 0.0, 4 * s), "Ear_R": (0.0, 0.0, -4 * s),
                "Tail1": (0.0, 0.0, 8 * s), "Tail2": (0.0, 0.0, 6 * s)}
        base.update(_rest())
        return _legs(rig, base, _stand())

    def walk(t):
        L = 1.2
        # Reach 0.1 m keeps every foot within a nearly straight leg from hips at most 2 cm down.
        reach, lift = WALK_REACH * _leg(rig), WALK_LIFT * _leg(rig)
        spec = {"HindL": (0.0, 0.75, reach, lift), "FrontL": (0.25, 0.75, reach, lift),
                "HindR": (0.5, 0.75, reach, lift), "FrontR": (0.75, 0.75, reach, lift)}
        k = _scale(rig)  # crouches and bobs grow with the legs, as the reach does
        base = {"Body@": (0.0, k * (-0.015 + 0.005 * math.cos(4 * math.pi * t / L)), 0.0),
                "Tail1": (0.0, 0.0, 10 * math.sin(2 * math.pi * t / L))}
        base.update(_rest(head=3 * math.sin(2 * math.pi * t / L)))
        return _legs(rig, base, anim.gait(t, L, spec))

    def run(t):
        L = 0.6
        reach, lift = RUN_REACH * _leg(rig), RUN_LIFT * _leg(rig)
        spec = {"HindL": (0.0, 0.6, reach, lift), "HindR": (0.0, 0.6, reach, lift),
                "FrontL": (0.5, 0.6, reach, lift), "FrontR": (0.5, 0.6, reach, lift)}
        k = _scale(rig)
        base = {"Body@": (0.0, k * (-0.12 + 0.01 * math.cos(4 * math.pi * t / L)), 0.0),
                "Body": (3 * math.sin(2 * math.pi * t / L), 0.0, 0.0)}
        base.update(_rest())
        return _legs(rig, base, anim.gait(t, L, spec))

    def hop(t):
        L = 0.7
        # The hind pair pushes (the body rises 0.15 from a crouch and back); the front pair
        # swings and lands, so one pair is always on the ground. The crouch is deep enough that
        # the push can spread the hind feet fore and aft: with straight legs they cannot reach.
        hr, hl = HOP_HIND_REACH * _leg(rig), HOP_HIND_LIFT * _leg(rig)
        fr, fl = HOP_FRONT_REACH * _leg(rig), HOP_FRONT_LIFT * _leg(rig)
        spec = {"HindL": (0.0, 0.7, hr, hl), "HindR": (0.0, 0.7, hr, hl),
                "FrontL": (0.4, 0.6, fr, fl), "FrontR": (0.4, 0.6, fr, fl)}
        rise = 0.15 * 0.5 * (1 - math.cos(2 * math.pi * t / L))
        k = _scale(rig)
        base = {"Body@": (0.0, k * (-0.2 + rise), 0.0)}
        base.update(_rest())
        return _legs(rig, base, anim.gait(t, L, spec))

    def eat(t):
        L = 2.5
        base = {"Body@": (0.0, EAT_DIP, 0.0),
                "Chest": (EAT_CHEST, 0.0, 0.0),
                "Jaw": (6 + 6 * math.sin(2 * math.pi * 4 * t / L), 0.0, 0.0)}
        base.update(_rest(neck=EAT_NECK, head=EAT_HEAD))
        return _legs(rig, base, _stand())

    def sit(t):
        # Nose up about the hind hips; the rear of the torso is settled onto the ground, the
        # front legs reach down from the raised shoulders, the hind legs fold forward.
        # The tail lies out level behind the sitting body (a hanging tail would reach the
        # ground from the raised rear top and lift the whole body).
        base = {"Body": (SIT_PITCH, 0.0, 0.0), "Body@": (0.0, 0.0, 0.0),
                "Tail1": (90.0 - SIT_PITCH, 0.0, 0.0)}
        base.update(_rest())
        # Every part that is not a leg must clear the ground; the legs are solved onto it.
        base = anim.settle(rig, base, [n for n in pose_parts(rig) if n not in LEG_PARTS])
        x, y, z = base["Body@"]
        base["Body@"] = (x, y + 0.003 * math.sin(2 * math.pi * t / 3), z)
        steps = {"HindL": (SIT_HIND_REACH, 0.0), "HindR": (SIT_HIND_REACH, 0.0),
                 "FrontL": (0.0, 0.0), "FrontR": (0.0, 0.0)}
        return _legs(rig, base, steps)

    def lie(t):
        # The torso rests on the ground (Body@ settles on its lowest corner). The legs fold up
        # along the flanks, so their lowest corners stay just above the ground, the tail lies
        # out level behind, and the neck brings the head down in front.
        base = {"Body@": (0.0, 0.0, 0.0), "Tail1": (90.0, 0.0, 0.0)}
        base.update(_rest(neck=LIE_NECK, head=LIE_HEAD))
        for leg in ("L", "R"):
            for part, turn in zip(("Upper", "Lower", "Foot"), LIE_HIND):
                base[f"Hind{part}_{leg}"] = (turn, 0.0, 0.0)
            for part, turn in zip(("Upper", "Lower", "Foot"), LIE_FRONT):
                base[f"Front{part}_{leg}"] = (turn, 0.0, 0.0)
        base = anim.settle(rig, base, ["Body", "Chest"])
        # The folded legs' boxes are a voxel longer than their bones, so their hip ends dip a
        # couple of centimetres below the torso's bottom; lift the body until they clear the ground.
        corners = core.corners(rig, base)
        legs_low = min(float(corners[n][:, 1].min()) for n in LEG_PARTS)
        x, y, z = base["Body@"]
        lift = max(0.0, LIE_LEG_CLEAR - legs_low)
        # Breathing lifts the torso only (0 to 4 mm), so nothing sinks below the ground.
        base["Body@"] = (x, y + lift + 0.002 * (1 + math.sin(2 * math.pi * t / 4)), z)
        return base

    def shake(t):
        T = 0.8
        # 1.5 swings in the clip, damped to rest at both ends; at a quarter and a half of the
        # clip the roll is not zero (sin(0.75 pi) and sin(1.5 pi)).
        roll = SHAKE_ROLL * math.sin(2 * math.pi * 1.5 * t / T) * (1 - t / T)
        base = {"Body": (0.0, 0.0, roll),
                # The high side hangs off a rolled hip; a crouch of up to 6 cm keeps every foot
                # within reach there, and the crouch follows the roll so the rest pose stays straight.
                "Body@": (0.0, -SHAKE_CROUCH * abs(roll) / SHAKE_ROLL, 0.0)}
        base.update(_rest())
        return _legs(rig, base, _stand(), roll=roll)

    def special(t):
        head_butt = {
            "Neck": [(0.0, 0.0), (0.3, 35.0), (0.5, 35.0), (0.7, -25.0), (1.0, 0.0)],
            "Head": [(0.0, 0.0), (0.3, 20.0), (0.5, 20.0), (0.7, -10.0), (1.0, 0.0)],
        }
        return {"Neck": (NECK_REST + anim.keys(t, head_butt["Neck"]), 0.0, 0.0),
                "Head": (HEAD_REST + anim.keys(t, head_butt["Head"]), 0.0, 0.0)}

    return {
        "idle": core.Clip(3.0, True, idle),
        "walk": core.Clip(1.2, True, walk, moving=True),
        "run": core.Clip(0.6, True, run, moving=True),
        "hop": core.Clip(0.7, True, hop, moving=True),
        "eat": core.Clip(2.5, True, eat),
        "sit": core.Clip(3.0, True, sit),
        "lie": core.Clip(4.0, True, lie),
        "shake": core.Clip(0.8, False, shake),
        "special": core.Clip(1.0, False, special),
    }


# Tuned values (degrees, metres) for the poses that are not solved from feet.
EAT_DIP = -0.05          # the eat stance stays nearly straight
EAT_CHEST = 10.0         # the chest pitches down at most 10 degrees
EAT_NECK = 130.0         # extra neck turn on top of NECK_REST (neck nearly straight down)
EAT_HEAD = -60.0         # the head points down to the grass
SIT_PITCH = -40.0        # nose up about the hind hips
SIT_HIND_REACH = 0.25    # hind feet forward of the hips, folded beside the torso
LIE_NECK = 100.0         # extra neck turn on top of NECK_REST (neck comes down and forward)
LIE_HEAD = -100.0        # extra head turn on top of HEAD_REST (head rests on the ground in front)
LIE_HIND = (170.0, -80.0, -90.0)   # upper folds up the flank, lower lies back, foot level
LIE_FRONT = (170.0, 100.0, 90.0)   # the same, the lower lies forward
LIE_LEG_CLEAR = -0.005             # the folded legs' lowest corner, metres
# Gait reach and lift as fractions of the leg length (the defaults' 0.6 m leg gives walk 0.10 m
# reach and 0.08 m lift, run 0.18 m and 0.08 m, hop 0.10 m and 0.05 m behind, 0.12 m and 0.15 m
# in front), so a longer leg takes a longer stride.
WALK_REACH = 1 / 6
WALK_LIFT = 2 / 15
RUN_REACH = 0.3
RUN_LIFT = 2 / 15
HOP_HIND_REACH = 1 / 6
HOP_HIND_LIFT = 1 / 12
HOP_FRONT_REACH = 0.2
HOP_FRONT_LIFT = 0.25
SHAKE_ROLL = 15.0        # degrees
SHAKE_CROUCH = 0.06      # metres of crouch at the full roll


def rig(**overrides):
    """The quad rig at the default proportions, with any of DEFAULTS overridden."""
    unknown = set(overrides) - set(DEFAULTS)
    if unknown:
        raise KeyError(f"quad: unknown proportions {sorted(unknown)}")
    proportions = dict(DEFAULTS)
    proportions.update(overrides)
    joints = _joints(proportions)
    r = core.Rig("quad", joints, {}, list(FEET), proportions)
    r.clips.update(_clips(r))
    return r
