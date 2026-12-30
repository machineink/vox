"""Greetings, and saying yes, no and I don't know."""
from .base import *  # noqa: F403

G = "Greetings"
WAVE = dict(R=(0.52, 0.86, 0.12), Rp=(1, -0.2, -0.3), head=(-4, 0, -6))
move("Wave", G, hold(WAVE, 0.3, 1.5, 1.9), SMILE, show("palm", 0.15, 1.7), wobble=[("R", 0, 0.13, 2.2, 0.3, 1.5)])
move("Big wave", G, hold({**UP, "head": (-10, 0, 0)}, 0.3, 1.9, 2.3), GLAD, show("palm", 0.15, 2.1),
     wobble=[("A", 0, 0.16, 1.7, 0.3, 1.9), ("jump", 0, 0.04, 1.7, 0.3, 1.9, 0.25), ("hip", 2, 5, 0.85, 0.3, 1.9)])
OFFER = dict(R=(0.4, 0.34, 0.36), head=(-4, 0, 4))
move("Greet", G, [(0, {}), (0.35, dict(hip=(8, 0, 0), head=(12, 0, 0), R=(0.34, 0.28, 0.4))), (0.7, OFFER), (1.3, OFFER), (1.6, {})], SMILE, show("palm", 0.2, 1.45))
OPEN = dict(A=(0.68, 0.42, 0.24), Ap=(0.3, -1, -0.3))
move("Welcome", G, [(0, {}), (0.3, dict(A=(0.12, 0.3, 0.38))), (0.75, {**OPEN, "head": (-6, 0, 0), "hip": (-4, 0, 0)}), (1.7, {**OPEN, "head": (4, 0, 0), "hip": (4, 0, 0)}), (2.1, {})], GLAD, show("palm", 0.3, 1.95))
BOW = dict(hip=(48, 0, 0), off=(0, -0.01, -0.12), head=(16, 0, 0), R=(-0.02, 0.2, 0.28), L=(0.32, 0.12, -0.2))
move("Bow", G, hold(BOW, 0.5, 1.1, 1.6), [(0, SMILE), (0.3, DOZE), (1.3, SMILE)])
LOW = dict(hip=(54, 0, 0), off=(0, -0.1, -0.16), head=(10, 0, 0), L=(0.55, 0.45, -0.22), fR=(0.02, 0, -0.26), fL=(0, 0, 0.1))
move("Grand bow", G, [(0, {}), (0.4, dict(R=(0.62, 0.8, 0.1), Rp=(1, 0, 0), head=(-6, -8, 0), fR=(0.02, 0, -0.18))), (1.0, {**LOW, "R": (0.1, 0.12, 0.4)}), (1.6, {**LOW, "R": (0.56, 0.12, 0.3)}), (2.2, {})], [(0, SMUG), (0.8, DOZE), (1.8, SMUG)])
move("Curtsey", G, hold(dict(off=(0, -0.13, 0), hip=(12, 0, 0), head=(14, 0, 5), A=(0.5, 0.06, 0.06), fR=(-0.12, 0, -0.18)), 0.5, 1.1, 1.6), [(0, SMILE), (0.4, JOY), (1.3, SMILE)])
SALUTE = dict(RH=BROW, Rp=(1, -0.1, 0), hip=(-3, 0, 0), L=(0.34, 0.0, 0.0))
move("Salute", G, [(0, {}), (0.25, SALUTE), (1.2, SALUTE), (1.4, dict(R=(0.4, 0.4, 0.42))), (1.7, {})], f("open", "angry"), show("palm", 0.15, 1.35))
HAT = dict(Rp=(1, -0.3, 0.2))
move("Tip hat", G, [(0, {}), (0.35, {**HAT, "RH": (0.26, 0.42, 0.42), "head": (6, 0, 0)}), (0.7, {**HAT, "RH": (0.26, 0.38, 0.44), "head": (20, 0, 4), "hip": (8, 0, 0)}), (1.1, {**HAT, "RH": (0.26, 0.42, 0.42), "head": (2, 0, 0)}), (1.5, {})],
     [(0, SMILE), (0.55, f("shut", "normal", "smirk")), (1.0, SMILE)])
move("Beckon", G, hold(dict(R=(0.36, 0.42, 0.42), Rp=(0.6, -1, 0), head=(-4, 0, 6), hip=(3, 0, 0)), 0.3, 1.7, 2.1), SMILE, show("palm", 0.2, 1.9),
     wobble=[("R", 1, 0.09, 1.8, 0.3, 1.7), ("R", 2, 0.09, 1.8, 0.3, 1.7, 0.5)])
SEND = dict(Rp=(0.6, -1, 0), hip=(6, 0, 0))
move("Blow a kiss", G, [(0, {}), (0.35, dict(RH=MOUTH, head=(6, 0, 0))), (0.65, dict(RH=MOUTH, head=(6, 0, 0))), (1.0, {**SEND, "R": (0.24, 0.52, 0.5), "head": (-8, 0, 6)}), (1.6, {**SEND, "R": (0.3, 0.5, 0.48), "head": (-8, 0, 8)}), (2.0, {})],
     [(0, SMILE), (0.3, f("shut", "normal", "o")), (1.0, JOY)], show("palm", 0.3, 1.85))

G = "Yes and no"
move("Nod", G, hold({}, 0.1, 1.0, 1.1), SMILE, wobble=[("head", 0, 15, 2.2, 0.05, 1.05)])
move("Shake head", G, hold({}, 0.1, 1.2, 1.3), f("shut", "normal", "frown"), wobble=[("head", 1, 26, 1.8, 0.05, 1.25)])
SHRUG = dict(A=(0.6, 0.34, 0.24), Ap=(0.2, -1, -0.1))
move("Shrug", G, [(0, {}), (0.3, {**SHRUG, "head": (-2, 0, 12)}), (0.95, {**SHRUG, "head": (-2, 0, -4)}), (1.3, {})], f("up", "raised", "frown"), show("palm", 0.15, 1.15), wobble=[("A", 1, 0.03, 1.6, 0.3, 0.95)])
move("Thumbs up", G, hold(dict(R=(0.26, 0.42, 0.44), Rp=(0.8, -1, 0), head=(-3, 0, 8), hip=(4, 6, 0)), 0.25, 1.3, 1.6), GLAD, show("thumb", 0.15, 1.45), wobble=[("R", 1, 0.03, 2, 0.25, 0.75)])
move("Raise hand", G, hold(dict(R=(0.46, 0.97, 0.06), Rp=(1, 0, 0), L=(0.02, 0.3, 0.3), hip=(0, 0, 5), head=(-8, 0, 0)), 0.3, 1.8, 2.1), GLAD, show("palm", 0.15, 1.95), wobble=[("jump", 0, 0.025, 2.4, 0.6, 1.6)])
AIM = dict(R=(0.24, 0.5, 0.52), Rp=(1, -0.6, 0), hip=(6, 12, 0), fL=(0, 0, 0.1))
move("Point", G, [(0, {}), (0.18, dict(R=(0.34, 0.4, 0.1), hip=(0, -10, 0))), (0.35, AIM), (1.3, AIM), (1.7, {})], f("squint"), show("point", 0.15, 1.5))
move("Tut", G, hold({**LHIP, "R": (0.34, 0.6, 0.38), "Rp": (0.8, -1, 0), "head": (4, 0, 6)}, 0.3, 1.6, 1.95), f("squint", "angry", "pout"), show("point", 0.2, 1.8),
     wobble=[("R", 0, 0.08, 2, 0.3, 1.6), ("head", 1, 8, 2, 0.3, 1.6, 0.5)])
PALM = dict(Rp=(0.7, -1, 0.2))
move("Facepalm", G, [(0, {}), (0.3, {**PALM, "RH": (0.08, 0.26, 0.4), "head": (12, 0, 0)}), (1.5, {**PALM, "RH": (0.08, 0.24, 0.4), "head": (26, 0, 0), "hip": (6, 0, 0)}), (2.0, {})], f("shut", "worried", "frown"), show("palm", 0.2, 1.8), wobble=[("head", 1, 7, 1.4, 0.6, 1.5)])
move("Shush", G, hold(dict(RH=(0.04, 0.02, 0.5), Rp=(1, -0.8, 0.2), head=(8, 0, 0), hip=(7, 0, 0)), 0.3, 1.3, 1.6), f("squint", "raised", "o"), show("point", 0.2, 1.45))
READY, SNAP = dict(R=(0.38, 0.62, 0.34), Rp=(1, -0.6, 0), head=(0, 0, 4)), dict(R=(0.46, 0.5, 0.36), Rp=(1, -0.6, 0), head=(-4, 0, -4))
move("Snap fingers", G, [(0, {}), (0.25, READY), (0.5, READY), (0.6, SNAP), (1.0, SNAP), (1.3, {})], [(0, HMM), (0.55, GLAD)], show("point", 0.55, 1.1))
move("Fingers crossed", G, hold(dict(A=(0.3, 0.6, 0.34), Ap=(1, -0.6, 0), off=(0, -0.03, 0), head=(-6, 0, 0)), 0.3, 1.8, 2.1), f("shut", "worried", "grit"), show("point", 0.2, 1.95), wobble=[("A", 1, 0.02, 5, 0.3, 1.8), ("off", 1, 0.012, 5, 0.3, 1.8)])
move("Applaud", G, hold(dict(A=(0.07, 0.42, 0.42), Ap=(1, -0.6, 0), head=(-4, 0, 0)), 0.25, 2.0, 2.3), GLAD, show("palm", 0.15, 2.15), wobble=[("A", 0, 0.07, 3.6, 0.25, 2.0), ("head", 0, 4, 1.8, 0.25, 2.0)])
move("Slow clap", G, hold(dict(A=(0.1, 0.3, 0.42), Ap=(1, -0.6, 0), head=(4, 0, 4)), 0.3, 2.7, 3.0), f("squint"), show("palm", 0.2, 2.85), wobble=[("A", 0, 0.1, 1.1, 0.3, 2.7)])
move("Raise eyebrow", G, hold({**FOLD, "head": (4, 14, 8), "hip": (0, -6, 0)}, 0.35, 1.6, 2.0), [(0, CALM), (0.3, f("squint", "raised"))])
move("Roll eyes", G, [(0, {}), (0.3, dict(head=(-6, -10, -6))), (0.7, dict(head=(-16, 0, 0))), (1.1, dict(head=(-4, 14, 8), off=(0, -0.02, 0))), (1.6, {})], [(0, f("left")), (0.35, f("up", "raised", "frown")), (0.85, f("right", "normal", "frown")), (1.2, f("shut", "normal", "frown"))])
move("Wink", G, hold(dict(head=(2, 10, 10), hip=(2, 4, 0)), 0.3, 0.9, 1.2), [(0, SMILE), (0.35, f("squint", "raised", "smirk")), (0.65, SMILE)], show("point", 0.25, 0.95))
