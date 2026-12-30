"""What the move files share: faces, common poses, and `move`, which adds one to the list."""
ALL = []


def f(eyes="open", brows="normal", mouth="flat"):
    return frozenset((f"eyes_{eyes}", f"brows_{brows}", f"mouth_{mouth}"))


CALM, SMILE, GLAD = f(), f(mouth="grin"), f("open", "raised", "grin")
JOY, LAUGH, CROSS = f("shut", "raised", "grin"), f("shut", "raised", "open"), f("squint", "angry", "frown")
RAGE, SHOUT, WEEP = f("wide", "angry", "grit"), f("wide", "angry", "open"), f("shut", "worried", "sad")
GLUM, FEAR, SHOCK = f("open", "worried", "sad"), f("wide", "worried", "wavy"), f("wide", "raised", "o")
SMUG, DOZE, HMM = f("squint", "raised", "smirk"), f("shut", "normal", "flat"), f("up", "raised", "flat")
OUCH = f("squint", "worried", "grit")


def move(name, group, keys, face=CALM, hands=None, loop=False, wobble=()):
    """`keys` is [(time, pose)] (pose.py); `face` and `hands` one value or [(from, value)]."""
    line = lambda v, make: [(0.0, make(v))] if not isinstance(v, list) else [(t, make(x)) for t, x in v]
    ALL.append(dict(name=name, group=group, keys=keys, loop=loop, wobble=list(wobble), face=line(face, lambda x: x),
                    hands=line(hands, lambda x: frozenset((f"hand_{x}",)) if x else frozenset())))


def hold(p, a, b, end):
    """Into a pose by `a`, out of it from `b`, standing at `end`."""
    return [(0, {}), (a, p), (b, p), (end, {})]


def still(p, length=2.0):
    """A pose held as a loop; the wobbles give it life."""
    return [(0, p), (length, p)]


def beat(poses, step, **last):
    """A loop: the poses in turn, `step` seconds each, back to the first."""
    return [(round(i * step, 3), p) for i, p in enumerate([*poses, {**poses[0], **last}])]


def show(hand, a, b):
    """A hand shape shown from `a` to `b`."""
    return [(0, None), (a, hand), (b, None)]


HIPS = dict(A=(0.29, 0.1, 0.02), Ap=(1, 0, -0.35))
LHIP = dict(L=(0.29, 0.1, 0.02), Lp=(1, 0, -0.35))
FOLD = dict(R=(-0.06, 0.27, 0.31), L=(-0.1, 0.2, 0.29), Ap=(0.8, -0.7, 0.2))
UP = dict(A=(0.46, 0.96, 0.05), Ap=(1, 0, 0.2))
# from the head's joint
MOUTH, CHIN, BROW, TEMPLE = (0.09, 0.02, 0.42), (0.1, -0.12, 0.42), (0.27, 0.3, 0.38), (0.41, 0.24, 0.1)
SIT = dict(off=(0, -0.45, 0), kR=(-88, 10, 4, 12), kL=(-88, 10, 4, 12))
# thighs out along the floor with the knees' hinges upright, so the shins fold in flat, one over the other
CROSSLEG = dict(off=(0, -0.44, 0), kR=(12, 140, -90, 104), kL=(0, 148, -90, 110))
RISE = dict(hip=(30, 0, 0), off=(0, -0.24, 0), kR=(-90, 0, 0, 100), kL=(-90, 0, 0, 100))


def knees(lean=0, **more):
    """Down on both knees, leaning forward by `lean`."""
    return dict(off=(0, -0.2, -0.05), hip=(lean, 0, 0), kR=(6 - lean, 0, 2, 88), kL=(6 - lean, 0, 2, 88), **more)


def one_knee(lean=0, **more):
    return dict(off=(0, -0.2, 0), hip=(lean, 0, 0), kR=(8 - lean, 0, 2, 86), kL=(-84 - lean, 0, 2, 86), **more)


def prone(**more):
    return dict(off=(0, -0.39, 0), hip=(88, 0, 0), kR=(0, 0, 3, 4), kL=(0, 0, 3, 4), **more)


def supine(**more):
    return dict(off=(0, -0.35, 0), hip=(-88, 0, 0), kR=(0, 0, 4, 4), kL=(0, 0, 4, 4), **more)
