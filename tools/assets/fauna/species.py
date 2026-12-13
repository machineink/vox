"""The first animals (animals.md phase A0): a species is a rig's proportions and a colour for each
part, built into `assets/models/<name>.glb` so an agent def's `"look": {"character": "<name>"}` finds it.

They play the rig's clips unchanged (`idle`, `walk`, `eat`, ... in lower case; the client matches
`Idle` and `Walk` without regard to case). Proportions are in metres, as the rigs' defaults are;
a part is coloured by its joint's name, or by the longest prefix of it that the table names
(`Hind` colours all six hind-leg parts), then a left part is a little darker so the legs read.
"""
from . import biped, core, quad

LEFT_DARKER = 14

# The clips a species does not play. Cattle and sheep lie down but do not hop; the sit folds the
# hind legs and the shake rolls the body, and both need more leg for the body than they have.
NO_CLIPS = {"cow": ("sit", "hop", "shake"), "sheep": ("sit", "hop", "shake")}

# name: (rig module, proportions, colours by joint name or prefix)
SPECIES = {
    # A white and black dairy cow: black chest and rump patches over a white body, pink muzzle.
    "cow": (quad, {
        "body_length": 1.5, "body_width": 0.7, "body_height": 0.65,
        "leg_upper": 0.35, "leg_lower": 0.35, "foot": 0.06,
        "neck_length": 0.3, "head_width": 0.36, "head_height": 0.38, "head_length": 0.46,
        "jaw": 0.1, "ear": 0.12, "tail_length": 0.7,
    }, {
        "Body": (236, 234, 228), "Chest": (52, 50, 52), "Neck": (236, 234, 228),
        "Head": (236, 234, 228), "Jaw": (226, 170, 170), "Ear": (52, 50, 52),
        "Tail": (52, 50, 52), "Hind": (236, 234, 228), "Front": (236, 234, 228),
        "HindFoot": (70, 62, 58), "FrontFoot": (70, 62, 58),
    }),
    # A woolly sheep: a thick cream body on short dark legs, a dark face.
    "sheep": (quad, {
        "body_length": 1.1, "body_width": 0.75, "body_height": 0.7,
        "leg_upper": 0.21, "leg_lower": 0.21, "foot": 0.05,
        "neck_length": 0.2, "head_width": 0.26, "head_height": 0.28, "head_length": 0.34,
        "jaw": 0.08, "ear": 0.1, "tail_length": 0.2,
    }, {
        "Body": (232, 226, 210), "Chest": (238, 232, 216), "Neck": (232, 226, 210),
        "Head": (92, 80, 72), "Jaw": (84, 72, 66), "Ear": (80, 68, 62), "Tail": (232, 226, 210),
        "Hind": (84, 74, 68), "Front": (84, 74, 68),
    }),
    # A hen: white feathers, a yellow beak and orange legs.
    "chicken": (biped, {
        "body_length": 0.4, "body_width": 0.26, "body_height": 0.28,
        "thigh": 0.1, "shin": 0.1, "neck_length": 0.12, "head": 0.12, "beak": 0.06,
        "tail": 0.14, "wing_height": 0.16, "wing_length": 0.26,
    }, {
        "Body": (244, 242, 236), "Neck": (244, 242, 236), "Head": (250, 248, 242),
        "Beak": (236, 176, 52), "Tail": (226, 222, 212), "Wing": (230, 226, 216),
        "Thigh": (226, 150, 60), "Shin": (226, 150, 60), "Foot": (226, 150, 60),
    }),
}


def _colour(table, name):
    """The colour for joint `name`: the longest key that is it or a prefix of it."""
    keys = [k for k in table if name.startswith(k)]
    base = table[max(keys, key=len)] if keys else (150, 150, 150)
    if name.endswith("_L"):
        base = tuple(max(0, c - LEFT_DARKER) for c in base)
    return base


def rig(name):
    """The species' rig: its module's rig at its proportions, every part in its colours."""
    mod, proportions, colours = SPECIES[name]
    r = mod.rig(**proportions)
    for clip in NO_CLIPS.get(name, ()):
        del r.clips[clip]
    for j in r.joints:
        j.colour = _colour(colours, j.name)
    return r


def build(models_dir):
    """{path: bytes}: each species as `<models_dir>/<name>.glb`."""
    return {models_dir / f"{name}.glb": core.glb_bytes(rig(name)) for name in SPECIES}
