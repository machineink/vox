"""The two-legged animals (the biped rig: the chicken): joints, default proportions and clips, as animals.md section 2 describes them.

The legs are solved, not keyed, as the quad's are (quad.py): each leg is a two-bone chain in the
sagittal plane (y up, z forward), and each clip says where every ankle should be, planted on the
ground or swinging over it. A planted foot stays flat on y = 0 and does not move in the world.
Sitting and sleeping settle the torso onto the ground instead, so the part that rests there
touches y = 0.

Rig frame: facing +Z, Y up, metres. Left is +X. Body is the hip joint, at the centre of the
torso's underside, and the torso rises from it. Joints carry no rest turn, so the body's 10 degree
forward lean (BODY_REST) and the neck and head angles are added by every clip.
"""
import math

from . import anim, core

JOINTS = ["Body", "Neck", "Head", "Beak", "Tail", "Wing_L", "Wing_R",
          "Thigh_L", "Shin_L", "Foot_L", "Thigh_R", "Shin_R", "Foot_R"]

PARENTS = {
    "Body": None, "Neck": "Body", "Head": "Neck", "Beak": "Head", "Tail": "Body",
    "Wing_L": "Body", "Wing_R": "Body",
    "Thigh_L": "Body", "Shin_L": "Thigh_L", "Foot_L": "Shin_L",
    "Thigh_R": "Body", "Shin_R": "Thigh_R", "Foot_R": "Shin_R",
}

FEET = ["Foot_L", "Foot_R"]

# Each side's thigh, shin and foot joints.
SIDES = {"L": ("Thigh_L", "Shin_L", "Foot_L"), "R": ("Thigh_R", "Shin_R", "Foot_R")}

DEFAULTS = {
    "body_length": 0.35,
    "body_width": 0.25,
    "body_height": 0.25,
    "thigh": 0.12,
    "shin": 0.12,
    "foot_length": 0.1,
    "foot_width": 0.06,
    "foot_height": 0.02,   # snapped up to whole voxels for the part and the ankle (see _snap)
    "neck_length": 0.12,
    "head": 0.12,          # a cube
    "beak": 0.05,          # 0 leaves the beak part out (its joint stays)
    "tail": 0.12,          # 0 leaves the tail part out
    "wing_thickness": 0.03,
    "wing_height": 0.15,
    "wing_length": 0.25,
}

GREY = 150
HEAD_LIGHTER = 40     # the head and beak are lighter, so the front reads
LEG_THICK = 0.05      # the legs' box width, one voxel

# Rest turns (degrees) carried by every clip: the body leans forward, the neck rises forward
# from the chest, and the head is brought back toward level.
BODY_REST = 10.0
# The thighs hang forward of Body's origin by this much (metres, in Body's frame). The torso's
# centre sits 0.125 m above the hips, so a 10 degree lean puts it about 0.022 m forward of them;
# with the legs under it the bird balances over its feet.
HIP_FORWARD = 0.022
NECK_REST = 20.0
HEAD_REST = -20.0
TAIL_REST = -45.0

# Each clip's length in seconds, once: its pose function and its Clip both read these.
IDLE_LENGTH = 3.0
WALK_LENGTH = 0.6
RUN_LENGTH = 0.35
PECK_LENGTH = 1.5
SIT_LENGTH = 3.0
SLEEP_LENGTH = 4.0
FLAP_LENGTH = 0.25
SPECIAL_LENGTH = 0.8

# Tuned values (degrees, metres) for the poses that are not solved from feet.
IDLE_HEAD_TURNS = [(0.0, 0.0), (0.9, 0.0), (1.2, 40.0), (1.8, 40.0), (2.1, -30.0), (2.7, -30.0), (3.0, 0.0)]
WALK_REACH_SHARE = 1 / 3  # each foot moves fore and aft by this share of the leg (0.08 m at the defaults)
WALK_LIFT = 0.05
WALK_DUTY = 0.6          # the stance is 60 % of the cycle, so one foot is always down
WALK_CROUCH = -0.02      # the hips sit 2 cm lower, which keeps the reach within the legs
WALK_HEAD_BOB = 5.0
RUN_REACH_SHARE = 0.5     # 0.12 m at the defaults
RUN_LIFT = 0.06
RUN_DUTY = 0.55
RUN_CROUCH = -0.045
RUN_BODY_LEAN = 10.0     # extra lean while running, on top of BODY_REST
RUN_WING = 35.0          # half open
RUN_HEAD_BOB = 6.0
PECK_BODY = 35.0         # the body tips forward at most this far; the neck and head do the rest
PECK_NECK = 170.0        # the neck's turn relative to the body at the bottom of a peck (neck points down-forward)
PECK_HEAD = -60.0        # the head's turn relative to the neck at the bottom of a peck
PECK_DIP = -0.16         # the hips drop while pecking, so the head reaches the ground
SIT_FEET = 0.08          # the feet tucked just forward of the hips
# Sleep: the neck folds down and back (-100 degrees about X from Body, so level with the back),
# and the head rests on the back's top, its beak pointing back and down at the level of the back
# (-40 degrees relative to the neck, and a 160 degree turn about the neck so it looks back, the
# beak tucked toward the wing). Found by sweeping these angles with the rig's own frames.
SLEEP_NECK = -100.0      # relative to Body
SLEEP_HEAD = -40.0       # relative to the neck
SLEEP_YAW = 160.0        # the head turned back, beak toward the back
# The wings lie at the body's side at 0 and beat out to FLAP_BEAT degrees about Z, never inward.
FLAP_BEAT = 70.0
SPECIAL_WINGS = [(0.0, 0.0), (0.25, 110.0), (0.55, 110.0), (0.8, 0.0)]
SPECIAL_NECK = [(0.0, 0.0), (0.25, 15.0), (0.55, 15.0), (0.8, 0.0)]


def _stand():
    """Both feet planted under their hips."""
    return {side: (0.0, 0.0) for side in SIDES}


def _legs(rig, base, steps, knee="back"):
    """The full pose: `base` plus each leg solved onto its foot step (anim.leg_pair, with the
    thigh and shin lengths from the proportions)."""
    return anim.leg_pair(rig, base, steps, SIDES, rig.proportions["thigh"],
                         rig.proportions["shin"], knee)


LEG_PARTS = {j for leg in SIDES.values() for j in leg}


def pose_parts(rig):
    """Names of the joints that carry a part."""
    return [j.name for j in rig.joints if j.part is not None]


def _joints(p):
    w, bh, length = p["body_width"], p["body_height"], p["body_length"]
    a, b = p["thigh"], p["shin"]
    fl, fw, fh = p["foot_length"], p["foot_width"], anim.ankle_height(p)
    neck, hd, bk, tail = p["neck_length"], anim.snap(p["head"]), p["beak"], p["tail"]
    wt, wh, wl = anim.snap(p["wing_thickness"]), p["wing_height"], p["wing_length"]
    hip_x = w / 4                     # the legs hang under the torso's sides, forward of the hips
    hip_height = fh + a + b           # the hips at rest: legs straight, feet under them

    def joint(name, at, part=None, colour=None):
        return core.Joint(name, PARENTS[name], at, part, colour or anim.colour(name))

    out = [
        # The hips are the torso's underside centre; the torso rises from them.
        joint("Body", (0.0, hip_height, 0.0), core.vbox(0, bh / 2, 0, w, bh, length)),
        # The neck rises from the front top of the torso.
        joint("Neck", (0.0, bh, 0.08), core.vbox(0, neck / 2, 0, 0.08, neck, 0.08)),
        joint("Head", (0.0, neck, 0.0), core.vbox(0, hd / 2, 0, hd, hd, hd), anim.colour("Head", GREY + HEAD_LIGHTER)),
        joint("Beak", (0.0, hd / 2, hd / 2),
              core.vbox(0, 0, bk / 2, 0.04, 0.03, bk) if bk > 0 else None,
              anim.colour("Beak", GREY + HEAD_LIGHTER)),
        joint("Tail", (0.0, bh * 0.8, -length / 2),
              core.vbox(0, tail / 2, 0, 0.08, tail, 0.06) if tail > 0 else None),
    ]
    # Folded wings hang flat against the sides, their inner face on the torso.
    for side, x in (("L", 1), ("R", -1)):
        out.append(joint(f"Wing_{side}", (x * w / 2, bh - 0.02, 0.0),
                         core.vbox(x * wt / 2, -wh / 2, 0, wt, wh, wl)))
    for side, x in (("L", hip_x), ("R", -hip_x)):
        thigh, shin, foot = SIDES[side]
        out += [
            joint(thigh, (x, 0.0, HIP_FORWARD), core.vbox(0, -a / 2, 0, LEG_THICK, a, LEG_THICK)),
            joint(shin, (0.0, -a, 0.0), core.vbox(0, -b / 2, 0, LEG_THICK, b, LEG_THICK)),
            # The foot's toes point forward from the ankle, its sole at the ankle's height below.
            joint(foot, (0.0, -b, 0.0), core.vbox(0, -fh / 2, 0.03, fw, fh, fl)),
        ]
    # Joint order must match JOINTS (the tests and the glTF node order rely on it).
    by_name = {j.name: j for j in out}
    return [by_name[n] for n in JOINTS]


def _clips(rig):
    # Strides scale with the legs: a step reaches a fixed share of the leg's length.
    leg = rig.proportions["thigh"] + rig.proportions["shin"]
    walk_reach = WALK_REACH_SHARE * leg
    run_reach = RUN_REACH_SHARE * leg

    def idle(t):
        s = math.sin(2 * math.pi * t / IDLE_LENGTH)
        base = {"Body": (BODY_REST + 1.0 * s, 0.0, 0.0),
                "Neck": (NECK_REST + 1.5 * s, 0.0, 0.0),
                "Head": (HEAD_REST, anim.keys(t, IDLE_HEAD_TURNS), 0.0),
                "Tail": (TAIL_REST + 3 * s, 0.0, 0.0)}
        return _legs(rig, base, _stand())

    def walk(t):
        spec = {"L": (0.0, WALK_DUTY, walk_reach, WALK_LIFT),
                "R": (0.5, WALK_DUTY, walk_reach, WALK_LIFT)}
        base = {"Body@": (0.0, WALK_CROUCH, 0.0),
                "Body": (BODY_REST, 0.0, 0.0),
                "Neck": (NECK_REST, 0.0, 0.0),
                "Head": (HEAD_REST + WALK_HEAD_BOB * math.sin(4 * math.pi * t / WALK_LENGTH), 0.0, 0.0),
                "Tail": (TAIL_REST, 0.0, 0.0)}
        return _legs(rig, base, anim.gait(t, WALK_LENGTH, spec))

    def run(t):
        spec = {"L": (0.0, RUN_DUTY, run_reach, RUN_LIFT),
                "R": (0.5, RUN_DUTY, run_reach, RUN_LIFT)}
        base = {"Body@": (0.0, RUN_CROUCH, 0.0),
                "Body": (BODY_REST + RUN_BODY_LEAN, 0.0, 0.0),
                "Neck": (NECK_REST, 0.0, 0.0),
                "Head": (HEAD_REST + RUN_HEAD_BOB * math.sin(4 * math.pi * t / RUN_LENGTH), 0.0, 0.0),
                "Tail": (TAIL_REST, 0.0, 0.0),
                "Wing_L": (0.0, 0.0, RUN_WING),
                "Wing_R": (0.0, 0.0, -RUN_WING)}
        return _legs(rig, base, anim.gait(t, RUN_LENGTH, spec))

    def peck(t):
        # Two pecks, centred at 30 % and 70 % of the clip; between them the bird stands.
        d = (anim.bump(t, 0.3 * PECK_LENGTH, 0.2 * PECK_LENGTH)
             + anim.bump(t, 0.7 * PECK_LENGTH, 0.2 * PECK_LENGTH))
        base = {"Body@": (0.0, PECK_DIP * d, 0.0),
                "Body": (BODY_REST + (PECK_BODY - BODY_REST) * d, 0.0, 0.0),
                "Neck": (NECK_REST + (PECK_NECK - NECK_REST) * d, 0.0, 0.0),
                "Head": (HEAD_REST + (PECK_HEAD - HEAD_REST) * d, 0.0, 0.0),
                "Tail": (TAIL_REST, 0.0, 0.0)}
        return _legs(rig, base, _stand())

    def _sitting(t, period, neck, head):
        base = {"Body": (BODY_REST, 0.0, 0.0), "Body@": (0.0, 0.0, 0.0),
                "Neck": neck, "Head": head, "Tail": (TAIL_REST, 0.0, 0.0)}
        # Every part that is not a leg must clear the ground; the legs are then folded onto it.
        base = anim.settle(rig, base, [n for n in pose_parts(rig) if n not in LEG_PARTS])
        x, y, z = base["Body@"]
        base["Body@"] = (x, y + 0.002 * math.sin(2 * math.pi * t / period), z)  # breathing
        return _legs(rig, base, {"L": (SIT_FEET, 0.0), "R": (SIT_FEET, 0.0)}, knee="up")

    def sit(t):
        s = math.sin(2 * math.pi * t / SIT_LENGTH)
        return _sitting(t, SIT_LENGTH, (NECK_REST + 1.5 * s, 0.0, 0.0), (HEAD_REST, 0.0, 0.0))

    def sleep(t):
        s = math.sin(2 * math.pi * t / SLEEP_LENGTH)
        return _sitting(t, SLEEP_LENGTH, (SLEEP_NECK + 1.0 * s, 0.0, 0.0), (SLEEP_HEAD, SLEEP_YAW, 0.0))

    def flap(t):
        # 0 at the side, FLAP_BEAT out at the middle of the beat; the cosine closes the loop.
        beat = FLAP_BEAT * (1 - math.cos(2 * math.pi * t / FLAP_LENGTH)) / 2
        base = {"Body": (BODY_REST, 0.0, 0.0),
                "Neck": (NECK_REST, 0.0, 0.0),
                "Head": (HEAD_REST, 0.0, 0.0),
                "Tail": (TAIL_REST, 0.0, 0.0),
                "Wing_L": (0.0, 0.0, beat),
                "Wing_R": (0.0, 0.0, -beat)}
        # The legs hang straight down (each turn cancels the body's lean), feet flat.
        for side in SIDES:
            thigh, shin, foot = SIDES[side]
            base[thigh] = (-BODY_REST, 0.0, 0.0)
            base[shin] = (0.0, 0.0, 0.0)
            base[foot] = (0.0, 0.0, 0.0)
        return base

    def special(t):
        base = {"Body": (BODY_REST, 0.0, 0.0),
                "Neck": (NECK_REST + anim.keys(t, SPECIAL_NECK), 0.0, 0.0),
                "Head": (HEAD_REST, 0.0, 0.0),
                "Tail": (TAIL_REST, 0.0, 0.0),
                "Wing_L": (0.0, 0.0, anim.keys(t, SPECIAL_WINGS)),
                "Wing_R": (0.0, 0.0, -anim.keys(t, SPECIAL_WINGS))}
        return _legs(rig, base, _stand())

    return {
        "idle": core.Clip(IDLE_LENGTH, True, idle),
        "walk": core.Clip(WALK_LENGTH, True, walk, moving=True),
        "run": core.Clip(RUN_LENGTH, True, run, moving=True),
        "peck": core.Clip(PECK_LENGTH, True, peck),
        "sit": core.Clip(SIT_LENGTH, True, sit),
        "sleep": core.Clip(SLEEP_LENGTH, True, sleep),
        "flap": core.Clip(FLAP_LENGTH, True, flap, grounded=False),
        "special": core.Clip(SPECIAL_LENGTH, False, special),
    }


def rig(**overrides):
    """The biped rig at the default proportions, with any of DEFAULTS overridden."""
    unknown = set(overrides) - set(DEFAULTS)
    if unknown:
        raise KeyError(f"biped: unknown proportions {sorted(unknown)}")
    proportions = dict(DEFAULTS)
    proportions.update(overrides)
    joints = _joints(proportions)
    r = core.Rig("biped", joints, {}, list(FEET), proportions)
    r.clips.update(_clips(r))
    return r
