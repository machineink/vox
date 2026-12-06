"""The winged animals (the flier rig: a parrot-sized mannequin): joints, default proportions and
clips, as animals.md section 2 describes them.

Rig frame: facing +Z, Y up, metres. Left is +X. Body is the hip joint, at the underside of the
torso; the torso rises from it and runs fore and aft along Z. A body pitch of -30 degrees (the
front end up) is the perching stance. Wings hang from the shoulders at the body's sides. A wing's
flap is a turn about Z (the body's fore-and-aft axis), so +z lifts a left wing (core.euler); its
sweep is a turn about Y, forward and back. A folded wing hangs down the side: its inner segment
turned -90 degrees about Z, its outer segment turned 155 degrees about Y, which folds it back and
up along the inner, against the body's side and no higher than the back.

Legs are two bones (thigh = `leg`, shin = `shin`) and an ankle, solved in the sagittal plane as
biped.py solves its legs. Each clip says where every ankle should be, planted on the ground or
swinging over it. Clips that leave the ground tuck the legs (_tuck). Joints carry no rest turn, so
every clip states the body's pitch, the neck, the head and the legs itself. Grounded clips
(perch, walk, sleep) keep the lowest corner on y = 0.
"""
import math

from . import anim, core

JOINTS = ["Body", "Neck", "Head", "Beak", "Tail",
          "WingInner_L", "WingOuter_L", "WingInner_R", "WingOuter_R",
          "Leg_L", "Shin_L", "Foot_L", "Leg_R", "Shin_R", "Foot_R"]

PARENTS = {
    "Body": None, "Neck": "Body", "Head": "Neck", "Beak": "Head", "Tail": "Body",
    "WingInner_L": "Body", "WingOuter_L": "WingInner_L",
    "WingInner_R": "Body", "WingOuter_R": "WingInner_R",
    "Leg_L": "Body", "Shin_L": "Leg_L", "Foot_L": "Shin_L",
    "Leg_R": "Body", "Shin_R": "Leg_R", "Foot_R": "Shin_R",
}

FEET = ["Foot_L", "Foot_R"]

# Each side's thigh, shin and foot joints.
LIMBS = {"L": ("Leg_L", "Shin_L", "Foot_L"), "R": ("Leg_R", "Shin_R", "Foot_R")}

DEFAULTS = {
    "body_length": 0.22,
    "body_width": 0.12,
    "body_height": 0.14,
    "leg": 0.04,           # hip to knee (the thigh); the stride scales with it
    "shin": 0.04,          # knee to ankle; the stride scales with it
    "foot_length": 0.06,
    "foot_width": 0.04,
    "foot_height": 0.02,   # snapped up to whole voxels; the ankle stands this high when planted
    "neck_length": 0.05,
    "head": 0.09,          # a cube
    "beak": 0.04,          # 0 leaves the beak part out (its joint stays)
    "tail_width": 0.06,
    "tail_thickness": 0.02,
    "tail_length": 0.18,   # 0 leaves the tail part out
    "wing_inner": 0.14,
    "wing_outer": 0.18,
    "wing_depth": 0.12,
    "wing_thickness": 0.02,
}

GREY = 150
HEAD_LIGHTER = 40     # the head and beak are lighter, so the front reads
LEG_THICK = 0.05      # the legs' box width, one voxel

BODY_PITCH = -30.0    # perching: the front end up 30 degrees
NECK_WORLD = 15.0     # the neck leans forward 15 degrees from vertical
HEAD_WORLD = 0.0      # the beak level
NECK_UPRIGHT = 20.0   # hovering: the neck nearly upright
TAIL_BACK = 0.0       # the tail carries on the body's line

PERCH_BREATH = 1.0    # degrees of body pitch in each breath
IDLE_HEAD_TURNS = [(0.0, 0.0), (0.9, 0.0), (1.2, 40.0), (1.8, 40.0), (2.1, -30.0), (2.7, -30.0), (3.0, 0.0)]
TAIL_FLICK = 25.0     # the tail lifts this far in a flick

WALK_REACH_SHARE = 1 / 3  # each foot slides fore and aft by this share of the leg (leg + shin)
WALK_LIFT = 0.03          # a swinging foot clears the ground by this much at the top of its step
WALK_DUTY = 0.6           # the stance is 60 % of the cycle, so one foot is always down
WALK_CROUCH_MARGIN = 0.008  # the hips sit this much lower than full reach, for roll and sway
WALK_ROLL = 8.0           # the body rolls this far to each side, once a step
WALK_HEAD_BOB = 4.0

LEG_TUCK = 50.0       # the thighs trail back in flight, the shins folded under
FLY_BEAT = 50.0       # inner wings beat this far either side
FLY_OUTER = 20.0      # outer wings bend this far, a little behind the inner
FLY_LAG = 0.9         # radians the outer segment lags the inner
GLIDE_SWAY = 3.0      # the body rolls this far, slowly, while gliding

# Each clip's length, once: the Clip list and the clip's own pose both read these.
PERCH_LENGTH = 3.0
WALK_LENGTH = 0.5
TAKEOFF_LENGTH = 0.6      # once, the wings open
FLY_LENGTH = 0.3          # one flap
GLIDE_LENGTH = 2.0        # one sway of the body
HOVER_LENGTH = 0.2        # one sweep
LAND_LENGTH = 0.6         # once, the wings fold
SLEEP_LENGTH = 4.0        # one breath

# Airborne clips lift the body (Body@) so no part dips under the ground line (test_fauna's floor).
# Unlifted, the wing tips dip 5.5 cm in fly and 5.9 cm in takeoff's downstroke, and hover's feet
# 17 cm. takeoff ramps up to FLY_LIFT as the wings open and land ramps down from it; fly, glide
# and takeoff's end share it, so takeoff hands over to fly without a jump.
FLY_LIFT = 0.065
HOVER_LIFT = 0.17
TAKEOFF_WING_LIFT = 0.02  # the lift while the wings first lift (the wing tips clear the ground by 2 cm)

TAKEOFF_CROUCH = -40.0    # the body tips further forward to crouch
HOVER_PITCH = -75.0       # upright
HOVER_SWEEP = 60.0        # the wings sweep this far forward and back, about Y
HOVER_OUTER = 15.0        # the outer wings follow a little behind
HOVER_LAG = 0.6
HOVER_LEG = 20.0          # the thighs hang back, the shins straight down

WING_FOLDED = -90.0   # the inner wing hangs down the side (the right wing is the mirror)
WING_TIP_FOLD = 155.0 # the outer wing folded back and up along the inner, against the side

SLEEP_NECK = -60.0    # the neck folds back over the body
SLEEP_HEAD = -60.0    # the head lowered onto the back, beak down
SLEEP_YAW = 160.0     # the head turned back, beak tucked under a wing


def _posture(pitch, neck_world, head_world, yaw=0.0, roll=0.0):
    """Body, neck and head. The neck and head are given in world pitch and turned into the
    local turns their parents leave them (a neck at world 15 under a body at -30 is local 45)."""
    return {"Body": (pitch, 0.0, roll),
            "Neck": (neck_world - pitch, 0.0, 0.0),
            "Head": (head_world - neck_world, yaw, 0.0)}


def _wings(pose, inner, outer, sweep=0.0, outer_sweep=0.0):
    """The left wing: inner and outer flap (turn about Z, degrees), and the sweep of the inner
    (about Y, forward and back) and of the outer relative to it (outer_sweep, about Y: the fold).
    The right wing mirrors them."""
    pose["WingInner_L"] = (0.0, sweep, inner)
    pose["WingInner_R"] = (0.0, -sweep, -inner)
    pose["WingOuter_L"] = (0.0, outer_sweep, outer)
    pose["WingOuter_R"] = (0.0, -outer_sweep, -outer)
    return pose


def _tuck(pose, pitch, thigh, knee):
    """Both legs at a world thigh angle (degrees, +x swings a leg backward) with the knee bent by
    `knee` (the shin's turn relative to the thigh). The foot is flat on its own."""
    for side in LIMBS:
        leg, shin, foot = LIMBS[side]
        pose[leg] = (thigh - pitch, 0.0, 0.0)
        pose[shin] = (knee, 0.0, 0.0)
        pose[foot] = (-(thigh + knee), 0.0, 0.0)
    return pose


def _solve_legs(rig, base, steps, knee="back"):
    """The full pose: `base` plus each leg solved onto its foot step (anim.leg_pair, with the
    leg and shin lengths from the proportions)."""
    return anim.leg_pair(rig, base, steps, LIMBS, rig.proportions["leg"],
                         rig.proportions["shin"], knee)


def _plate(side, length, depth, thick):
    """A flat wing segment: its near edge at the joint, reaching out along side * X, lying in the
    XZ plane (thickness along Y) when open."""
    reach = side * anim.snap(length)
    d, t = anim.snap(depth), anim.snap(thick)
    return ((min(0.0, reach), -t / 2, -d / 2), (max(0.0, reach), t / 2, d / 2))


def _fly_outer(t):
    """The outer wing's flap in fly at time t. takeoff ends and land starts on its value at 0."""
    return FLY_OUTER * math.sin(2 * math.pi * t / FLY_LENGTH - FLY_LAG)


def _joints(p):
    bw, bh, bl = anim.snap(p["body_width"]), anim.snap(p["body_height"]), anim.snap(p["body_length"])
    a, b = p["leg"], p["shin"]
    hip = anim.ankle_height(p) + a + b      # the hips at rest: legs straight, feet on the ground
    neck_s, hd = anim.snap(p["neck_length"]), anim.snap(p["head"])
    bk = anim.snap(p["beak"]) if p["beak"] > 0 else 0.0
    tail_l = anim.snap(p["tail_length"]) if p["tail_length"] > 0 else 0.0
    tw, tt = anim.snap(p["tail_width"]), anim.snap(p["tail_thickness"])
    thick, limb_t = anim.snap(p["wing_thickness"]), anim.snap(LEG_THICK)
    shoulder_y = bh * 0.8
    root_x = bw / 2 + thick / 2          # the wing's root sits just outside the body's side

    def joint(name, at, part=None):
        colour = anim.colour(name, GREY + HEAD_LIGHTER if name in ("Head", "Beak") else GREY)
        return core.Joint(name, PARENTS[name], at, part, colour)

    out = [
        # The hips are the torso's underside centre; the torso rises from them.
        joint("Body", (0.0, hip, 0.0), ((-bw / 2, 0.0, -bl / 2), (bw / 2, bh, bl / 2))),
        # The neck rises from the front top of the torso.
        joint("Neck", (0.0, bh, bl / 2 - 0.05),
              ((-0.025, 0.0, -0.025), (0.025, neck_s, 0.025))),
        joint("Head", (0.0, neck_s, 0.0), ((-hd / 2, 0.0, -hd / 2), (hd / 2, hd, hd / 2))),
        joint("Beak", (0.0, hd / 2, hd / 2),
              ((-0.025, -0.025, 0.0), (0.025, 0.025, bk)) if bk > 0 else None),
        # The tail carries on from the back of the torso, flat and long.
        joint("Tail", (0.0, bh * 0.7, -bl / 2),
              ((-tw / 2, -tt / 2, -tail_l), (tw / 2, tt / 2, 0.0)) if tail_l > 0 else None),
    ]
    # Folded wings hang down the sides; the outer segment is folded back along the inner.
    for s, name in ((1, "L"), (-1, "R")):
        out.append(joint(f"WingInner_{name}", (s * root_x, shoulder_y, 0.0),
                         _plate(s, p["wing_inner"], p["wing_depth"], p["wing_thickness"])))
        out.append(joint(f"WingOuter_{name}", (s * anim.snap(p["wing_inner"]), 0.0, 0.0),
                         _plate(s, p["wing_outer"], p["wing_depth"], p["wing_thickness"])))
    for name, s in (("L", 1), ("R", -1)):
        leg, shin, foot = LIMBS[name]
        out.append(joint(leg, (s * bw / 4, 0.0, 0.0),
                         ((-limb_t / 2, -anim.snap(a), -limb_t / 2), (limb_t / 2, 0.0, limb_t / 2))))
        out.append(joint(shin, (0.0, -a, 0.0),
                         ((-limb_t / 2, -anim.snap(b), -limb_t / 2), (limb_t / 2, 0.0, limb_t / 2))))
        # The foot's toes point forward from the ankle, its sole at the ankle's height below.
        fl, fw, fh = anim.snap(p["foot_length"]), anim.snap(p["foot_width"]), anim.ankle_height(p)
        out.append(joint(foot, (0.0, -b, 0.0),
                         ((-fw / 2, -fh, -fl / 4), (fw / 2, 0.0, fl * 3 / 4))))
    # Joint order must match JOINTS (the tests and the glTF node order rely on it).
    by_name = {j.name: j for j in out}
    return [by_name[n] for n in JOINTS]


def _clips(rig):
    a, b = rig.proportions["leg"], rig.proportions["shin"]
    reach = WALK_REACH_SHARE * (a + b)
    # The hips sit this far below full reach, so a planted foot at its furthest is still in reach.
    crouch = (a + b) - math.sqrt((a + b) ** 2 - reach ** 2) + WALK_CROUCH_MARGIN

    def perch(t):
        s = math.sin(2 * math.pi * t / PERCH_LENGTH)
        pitch = BODY_PITCH + PERCH_BREATH * s
        pose = _posture(pitch, NECK_WORLD + 1.5 * s, HEAD_WORLD, yaw=anim.keys(t, IDLE_HEAD_TURNS))
        pose["Tail"] = (TAIL_BACK + TAIL_FLICK * anim.bump(t, 2.2, 0.25), 0.0, 0.0)
        pose = _solve_legs(rig, pose, {"L": (0.0, 0.0), "R": (0.0, 0.0)})
        _wings(pose, WING_FOLDED, 0.0, outer_sweep=WING_TIP_FOLD)
        return anim.settle(rig, pose)

    def walk(t):
        steps = {}
        for side, off in (("L", 0.0), ("R", 0.5)):
            steps[side] = anim.step(anim.phase(t, WALK_LENGTH, off), WALK_DUTY, reach, WALK_LIFT)
        pose = _posture(BODY_PITCH, NECK_WORLD,
                        HEAD_WORLD + WALK_HEAD_BOB * math.sin(4 * math.pi * t / WALK_LENGTH),
                        roll=WALK_ROLL * math.sin(2 * math.pi * t / WALK_LENGTH))
        pose["Body@"] = (0.0, -crouch, 0.0)
        pose = _solve_legs(rig, pose, steps)
        _wings(pose, WING_FOLDED, 0.0, outer_sweep=WING_TIP_FOLD)
        return pose

    def takeoff(t):
        pitch = anim.keys(t, [(0.0, BODY_PITCH), (0.2, TAKEOFF_CROUCH), (0.6, 0.0)])
        pose = _posture(pitch, NECK_WORLD, HEAD_WORLD)
        _tuck(pose, pitch,
              anim.keys(t, [(0.0, 0.0), (0.25, LEG_TUCK), (TAKEOFF_LENGTH, LEG_TUCK)]),
              anim.keys(t, [(0.0, 0.0), (0.25, -LEG_TUCK), (TAKEOFF_LENGTH, -LEG_TUCK)]))
        inner = anim.keys(t, [(0.0, WING_FOLDED), (0.2, 0.0), (0.3, -50.0), (0.45, 45.0), (TAKEOFF_LENGTH, 0.0)])
        fold = anim.keys(t, [(0.0, WING_TIP_FOLD), (0.25, 0.0), (TAKEOFF_LENGTH, 0.0)])
        outer = anim.keys(t, [(0.0, 0.0), (TAKEOFF_LENGTH, _fly_outer(0.0))])
        pose = _wings(pose, inner, outer, outer_sweep=fold)
        lift = anim.keys(t, [(0.0, 0.0), (0.1, TAKEOFF_WING_LIFT), (0.2, TAKEOFF_WING_LIFT), (0.3, FLY_LIFT),
                             (TAKEOFF_LENGTH, FLY_LIFT)])
        pose["Body@"] = (0.0, lift, 0.0)
        return pose

    def fly(t):
        pose = _posture(0.0, NECK_WORLD, HEAD_WORLD)
        _tuck(pose, 0.0, LEG_TUCK, -LEG_TUCK)
        pose = _wings(pose, FLY_BEAT * math.sin(2 * math.pi * t / FLY_LENGTH), _fly_outer(t))
        pose["Body@"] = (0.0, FLY_LIFT, 0.0)
        return pose

    def glide(t):
        pose = _posture(0.0, NECK_WORLD, HEAD_WORLD, roll=GLIDE_SWAY * math.sin(2 * math.pi * t / GLIDE_LENGTH))
        _tuck(pose, 0.0, LEG_TUCK, -LEG_TUCK)
        pose = _wings(pose, 0.0, 0.0)
        pose["Body@"] = (0.0, FLY_LIFT, 0.0)
        return pose

    def hover(t):
        pose = _posture(HOVER_PITCH, NECK_UPRIGHT, HEAD_WORLD)
        _tuck(pose, HOVER_PITCH, HOVER_LEG, -HOVER_LEG)
        pose = _wings(pose, 0.0, 0.0,
                      sweep=-HOVER_SWEEP * math.sin(2 * math.pi * t / HOVER_LENGTH),
                      outer_sweep=-HOVER_OUTER * math.sin(2 * math.pi * t / HOVER_LENGTH - HOVER_LAG))
        pose["Body@"] = (0.0, HOVER_LIFT, 0.0)
        return pose

    def land(t):
        pitch = anim.keys(t, [(0.0, 0.0), (0.3, -15.0), (LAND_LENGTH, BODY_PITCH)])
        pose = _posture(pitch, NECK_WORLD, HEAD_WORLD)
        _tuck(pose, pitch,
              anim.keys(t, [(0.0, LEG_TUCK), (0.35, -40.0), (LAND_LENGTH, 0.0)]),
              anim.keys(t, [(0.0, -LEG_TUCK), (0.35, -40.0), (LAND_LENGTH, 0.0)]))
        inner = anim.keys(t, [(0.0, 0.0), (0.25, 40.0), (LAND_LENGTH, WING_FOLDED)])
        outer = anim.keys(t, [(0.0, _fly_outer(0.0)), (LAND_LENGTH, 0.0)])
        fold = anim.keys(t, [(0.0, 0.0), (LAND_LENGTH, WING_TIP_FOLD)])
        pose = _wings(pose, inner, outer, outer_sweep=fold)
        pose["Body@"] = (0.0, anim.keys(t, [(0.0, FLY_LIFT), (0.3, FLY_LIFT), (LAND_LENGTH, 0.0)]), 0.0)
        return pose

    def sleep(t):
        s = math.sin(2 * math.pi * t / SLEEP_LENGTH)
        pitch = BODY_PITCH + PERCH_BREATH * s
        pose = _posture(pitch, SLEEP_NECK + PERCH_BREATH * s, SLEEP_HEAD, yaw=SLEEP_YAW)
        pose = _solve_legs(rig, pose, {"L": (0.0, 0.0), "R": (0.0, 0.0)})
        _wings(pose, WING_FOLDED, 0.0, outer_sweep=WING_TIP_FOLD)
        return anim.settle(rig, pose)

    return {
        "perch": core.Clip(PERCH_LENGTH, True, perch),
        "walk": core.Clip(WALK_LENGTH, True, walk, moving=True),
        "takeoff": core.Clip(TAKEOFF_LENGTH, False, takeoff, grounded=False),
        "fly": core.Clip(FLY_LENGTH, True, fly, grounded=False),
        "glide": core.Clip(GLIDE_LENGTH, True, glide, grounded=False),
        "hover": core.Clip(HOVER_LENGTH, True, hover, grounded=False),
        "land": core.Clip(LAND_LENGTH, False, land, grounded=False),
        "sleep": core.Clip(SLEEP_LENGTH, True, sleep),
    }


def rig(**overrides):
    """The flier rig at the default proportions, with any of DEFAULTS overridden."""
    unknown = set(overrides) - set(DEFAULTS)
    if unknown:
        raise KeyError(f"flier: unknown proportions {sorted(unknown)}")
    proportions = dict(DEFAULTS)
    proportions.update(overrides)
    joints = _joints(proportions)
    r = core.Rig("flier", joints, {}, list(FEET), proportions)
    r.clips.update(_clips(r))
    return r
