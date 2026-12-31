"""The races: people of the MUDs' race tables (docs/design/humanoids.md), in plain blocks. Each is a body from
body.py, clothes painted on it, and a head. The names are ordinary words; the looks are ours."""
from build_animals import Vox

from .body import BIG, GIANT, SLIM, SMALL, STANDARD, STOUT, TINY
from . import people

GOLD, IRON, STEEL, LEATHER, DARK, BONE = (222, 176, 64), (112, 116, 126), (176, 182, 192), (116, 76, 44), (62, 44, 32), (232, 224, 200)


def shade(c, x, y, z, by=0.10):
    """One of a few shades of a colour, by place, so hair and fur are not flat."""
    k = 1 + by * (((x * x * 3 + y * 5 + z * z * 11 + x * y * 7 + y * z * 3) % 5) - 2) / 2
    return tuple(int(min(255, max(0, v * k))) for v in c)


def dark(c, k=0.75):
    return tuple(int(v * k) for v in c)


class Figure:
    """A body in blocks: every part from its joint, as big as the body's proportions say."""

    def __init__(self, body, skin, top=None, legs=None, boots=None, sleeves=True, gloves=None, belt=None):
        self.body, self.skin, self.b = body, skin, 0.05 * (0.5 if body is TINY else 1)
        n = lambda v: int(round(v / self.b))
        w, back, front = (n(v) for v in body.trunk)
        self.w, self.z0, self.z1 = w, -back, front
        self.waist, self.neck = n(body.waist), n(body.neck)
        a, l = n(2 * body.arm_half), n(2 * body.leg)
        self.arm, self.leg = (-((a + 1) // 2), a // 2), (-((l + 1) // 2), l // 2)
        top, legs = top or skin, legs or skin
        boots = boots or skin
        p = self.p = {}
        p["Hips"] = Vox().box(-w, w, 0, self.waist, -back, front, top).box(-w, w, 0, max(1, self.waist // 2), -back, front, legs).box(-w + 1, w - 1, self.waist, self.waist + 2, -back + 1, front - 1, top)
        if belt:
            y = max(1, self.waist // 2)
            p["Hips"].box(-w, w, y, y + 1, -back, front, belt).box(-1, 1, y, y + 1, front, front + 1, GOLD)
        p["Chest"] = Vox().box(-w, w, 0, self.neck, -back, front, top)
        a0, a1 = self.arm
        l0, l1 = self.leg
        up, fore, hand, thigh, shin, ankle = (n(v) for v in (body.upper, body.fore, body.hand, body.thigh, body.shin, body.ankle))
        for s in "LR":
            p[f"UpperArm_{s}"] = Vox().box(a0, a1, -up, 1, a0, a1, top)
            p[f"LowerArm_{s}"] = Vox().box(a0, a1, -fore, 0, a0, a1, top if sleeves else skin)
            p[f"Hand_{s}"] = Vox().box(a0, a1, -hand, 0, a0, a1, gloves or skin)
            p[f"UpperLeg_{s}"] = Vox().box(l0, l1, -thigh, 0, l0, l1, legs)
            p[f"LowerLeg_{s}"] = Vox().box(l0, l1, -shin, 0, l0, l1, boots if boots != skin else legs)
            p[f"Foot_{s}"] = Vox().box(l0, l1, -ankle, 0, l0, n(body.foot[1]) - (1 if l % 2 else 0), boots)
        self.shift = {**{f"{k}_{s}": 0.5 * (a % 2) for k in ("UpperArm", "LowerArm", "Hand") for s in "LR"}, **{f"{k}_{s}": 0.5 * (l % 2) for k in ("UpperLeg", "LowerLeg", "Foot") for s in "LR"}}
        self.tail_at = None

    def paint(self, part, where, c):
        """Recolours blocks of a part, or of a part on both sides."""
        for nm in ([part] if part in self.p else [f"{part}_L", f"{part}_R"]):
            for k in self.p[nm].v:
                if where(*k):
                    self.p[nm].v[k] = c(*k) if callable(c) else c
        return self

    def front(self, part, where, c):
        return self.paint(part, lambda x, y, z: z == self.z1 - 1 and where(x, y), c)

    def coat(self, c, by=0.10, parts=None):
        """Mottles a colour over every part that has it."""
        for nm in parts or self.p:
            self.paint(nm, lambda x, y, z, v=self.p[nm].v: v[(x, y, z)] == c, lambda x, y, z: shade(c, x, y, z, by))
        return self

    def skirt(self, c, n=2, out=0):
        """Cloth over the tops of the legs."""
        for s in "LR":
            l0, l1 = self.leg
            self.p[f"UpperLeg_{s}"].box(l0 - out, l1 + out, -n, 0, l0 - out, l1 + out, c)
        return self

    def shoulders(self, c, n=2):
        """Armour or fur standing off the shoulders."""
        a0, a1 = self.arm
        for s in "LR":
            self.p[f"UpperArm_{s}"].box(a0 - (s == "R"), a1 + (s == "L"), -n + 1, 2, a0 - 1, a1 + 1, c)
        return self

    def tail(self, c, long=6, tip=None):
        v = Vox().box(-1, 1, 0, 2, -2, 0, c)
        for i in range(long):
            v.box(-1, 1, -i // 2, 2 - i // 2, -3 - i, -2 - i, tip if tip and i >= long - 2 else c)
        self.p["Tail"], self.tail_at = v, (0.0, 0.10, -self.body.trunk[1])
        return self


def head(skin, w=6, top=9, deep=6, jaw=-2):
    h = Vox().box(-w, w, jaw, top, -deep, deep, skin)
    return h.bevel(-w, w, jaw, top, -deep, deep, "top")


def hair(h, c, w=6, top=9, deep=6, fringe=1, back=0, side=3, by=0.12, crown=1):
    """Hair on a head: over the crown, `fringe` rows down the forehead, down to `side` over the ears and `back` behind."""
    v = Vox().box(-w, w, top - 1, top + crown, -deep - 1, deep, c).box(-w, w, back, top, -deep - 1, -deep, c)
    v.box(-w - 1, -w, side, top, -deep, 2, c).box(w, w + 1, side, top, -deep, 2, c)
    if fringe:
        v.box(-w, w, top - fringe, top, deep, deep + 1, c)
    v.bevel(-w, w, back, top + crown, -deep - 1, deep, "top")
    for (x, y, z), k in v.v.items():
        h.v[(x, y, z)] = shade(k, x, y, z, by)
    return h


def ears(h, c, w=6, long=3, y=4, up=1, thick=2):
    """Pointed ears, `long` blocks out and rising by `up` a block."""
    for i in range(long):
        n = max(1, thick - i // 2)
        for s in (-1, 1):
            x = s * (w + i) if s > 0 else -w - i - 1
            h.box(x, x + 1, y + i * up, y + i * up + n, -1, 1, c)
    return h


def nose(h, c, w=1, tall=2, out=1, y=2, deep=6):
    return h.box(-w, w, y, y + tall, deep, deep + out, c)


def beard(h, c, w=6, long=4, deep=6, out=1):
    """A beard round the mouth, which stays clear."""
    v = Vox().box(-w, w, -2 - long // 2, 0, deep - 2, deep + out, c).box(-w + 2, w - 2, -2 - long, -2 - long // 2, deep - 1, deep + out, c)
    v.box(-w - 0, -w + 2, 0, 4, deep, deep + out, c).box(w - 2, w, 0, 4, deep, deep + out, c)
    for (x, y, z), k in v.v.items():
        h.v[(x, y, z)] = shade(k, x, y, z, 0.14)
    return h


def horns(h, c, w=5, top=9, long=4, out=1, z=0):
    for s in (-1, 1):
        for i in range(long):
            x = s * (w + min(i, 2) * out) - (1 if s < 0 else 0)
            h.box(x - (s < 0), x + 1 + (s > 0), top + i - 1, top + i, z - 1, z + 1, shade(c, 0, i, 0, 0.2))
    return h


def tusks(h, deep=6, x=2, tall=2):
    for s in (-x - 1, x):
        h.box(s, s + 1, 0, tall, deep, deep + 1, BONE)
    return h


def wings(f, c, edge, span=7, tall=6):
    """Thin wings on the back, as parts of their own."""
    for s, sign in (("L", 1), ("R", -1)):
        v = Vox()
        for x in range(span):
            for y in range(-tall + x // 2, tall - abs(x - 3)):
                v.v[(sign * x - (sign < 0), y, 0)] = edge if x == span - 1 or y in (-tall + x // 2, tall - abs(x - 3) - 1) else (*c, 150)
        f.p[f"Wing_{s}"] = v
    return f


# ---- the races: each gives its figure, and what is said of it

def dwarf():
    s = people.dwarf()
    f = Figure(STOUT, (214, 158, 122))
    f.p, f.shift = s["parts"], {}
    return f, "Dwarf", "A dwarf: broad, short in the leg, long in the arm, and mostly red beard. Green tunic, wide belt, studded bracers, iron-toed boots."


def recolour(f, pairs):
    """Swaps colours over a whole figure."""
    for v in f.p.values():
        for k, c in v.v.items():
            v.v[k] = pairs.get(tuple(c), c)
    return f


def hill_dwarf():
    f, *_ = dwarf()
    recolour(f, {(168, 78, 32): (206, 168, 86), (196, 104, 46): (226, 192, 112), (128, 54, 24): (170, 132, 62), (56, 92, 74): (148, 70, 48), (42, 70, 58): (112, 52, 38), (214, 158, 122): (232, 182, 146), (200, 128, 100): (222, 150, 120)})
    h = f.p["Head"]
    h.box(-7, 7, 7, 9, -6, 6, IRON).box(-6, 6, 9, 11, -5, 5, IRON).box(-1, 1, 7, 9, 6, 7, GOLD)
    return f, "Hill dwarf", "A hill dwarf in a miner's iron cap: straw-blond beard in two braids, a rust-red tunic and a wide belt."


def deep_dwarf():
    f, *_ = dwarf()
    recolour(f, {(168, 78, 32): (206, 208, 214), (196, 104, 46): (228, 230, 236), (128, 54, 24): (160, 164, 176), (56, 92, 74): (62, 58, 84), (42, 70, 58): (46, 42, 66), (214, 158, 122): (128, 126, 142), (200, 128, 100): (112, 108, 128), (122, 80, 46): (72, 72, 84), (84, 54, 32): (48, 48, 58), (222, 176, 64): (120, 196, 200)})
    return f, "Deep dwarf", "A deep dwarf from far under the hills: ash-grey skin, a white beard, dark steel and pale blue studs."


def elf_like(skin, tunic, trim, hose, boots, locks, hair_back=-3, ear=4, circlet=None, cloak=None):
    f = Figure(SLIM, skin, tunic, hose, boots, belt=dark(LEATHER))
    f.front("Chest", lambda x, y: x in (-1, 0), trim).paint("LowerArm", lambda x, y, z: y >= -1 or y == -4, trim).skirt(tunic, 3)
    f.paint("UpperLeg", lambda x, y, z: y == -3, trim).front("Chest", lambda x, y: y >= 5 and abs(x + 0.5) < 2, skin)
    if cloak:
        f.p["Chest"].box(-4, 4, -4, 7, -4, -3, cloak).box(-4, 4, 6, 7, -4, 3, cloak)
    h = nose(hair(head(skin), locks, back=hair_back, side=4), dark(skin, 0.93), 1, 2, 1)
    h.box(-7, -6, -2, 4, -5, -2, locks).box(6, 7, -2, 4, -5, -2, locks)
    ears(h, skin, long=ear, y=3)
    if circlet:
        h.box(-6, 6, 8, 9, 6, 7, circlet).box(-1, 1, 7, 9, 6, 8, (120, 200, 230))
    f.p["Head"] = h
    return f


def elf():
    return elf_like((236, 196, 164), (72, 120, 62), (196, 170, 90), (106, 84, 58), (92, 62, 40), (214, 170, 84)), "Elf", "A wood elf: long pointed ears, honey-blond hair, a green tunic with gold edging and soft boots."


def high_elf():
    return elf_like((246, 220, 198), (236, 234, 240), GOLD, (150, 156, 190), (206, 208, 220), (226, 228, 236), -5, 5, GOLD, (84, 104, 176)), "High elf", "A high elf: silver hair to the shoulders, a gold circlet with a blue stone, white robes and a blue cloak."


def dark_elf():
    f = elf_like((92, 80, 116), (44, 38, 54), (150, 60, 160), (34, 30, 42), (28, 24, 32), (232, 232, 240), -4, 4, None, (74, 30, 84))
    return f, "Dark elf", "A dark elf: dusk-violet skin, white hair, black leather laced with purple."


def sea_elf():
    f = elf_like((120, 190, 186), (36, 96, 128), (170, 226, 214), (30, 74, 104), (120, 190, 186), (40, 122, 108), -4, 3)
    fin = (86, 214, 190)
    f.p["Head"].box(-1, 1, 9, 12, -6, 3, fin)
    for s in "LR":
        f.p[f"LowerArm_{s}"].box(-1, 0, -4, 0, -3, -2, fin)
        f.p[f"LowerLeg_{s}"].box(-1, 0, -4, 0, -3, -2, fin)
    f.front("Chest", lambda x, y: (x + y) % 3 == 0 and y < 5, (52, 122, 150))
    return f, "Sea elf", "A sea elf: green-blue skin, weed-green hair with a crest, and fins at the wrists and calves."


def halfling():
    skin, curls = (232, 184, 148), (122, 74, 38)
    f = Figure(SMALL, skin, (236, 226, 200), (108, 84, 52), None, belt=DARK)
    f.paint("Chest", lambda x, y, z: abs(x + 0.5) > 2 or z < 2, (150, 104, 48)).front("Chest", lambda x, y: x == 0 and y % 2 == 0, GOLD)
    f.paint("LowerLeg", lambda x, y, z: True, skin).paint("LowerLeg", lambda x, y, z: y == -1, (108, 84, 52)).paint("Foot", lambda x, y, z: y == -1, curls)
    h = nose(hair(head(skin), curls, fringe=2, back=2, side=4, by=0.3), (222, 160, 128), 1, 2, 1)
    for x, y, z in ((-5, 10, 3), (-2, 10, 5), (2, 10, 2), (4, 10, -3), (-4, 10, -4), (0, 10, -1)):
        h.box(x, x + 2, y, y + 1, z - 1, z + 1, shade(curls, x, y, z, 0.3))
    f.p["Head"] = ears(h, skin, long=2, y=3)
    return f, "Halfling", "A halfling: curly brown hair, bare hairy feet, a mustard waistcoat with brass buttons and rolled-up trousers."


def gnome():
    skin, white = (236, 178, 146), (238, 238, 240)
    f = Figure(SMALL, skin, (52, 96, 164), (92, 70, 52), DARK, belt=DARK, gloves=None)
    f.skirt((52, 96, 164), 1).paint("LowerArm", lambda x, y, z: y == -3, (220, 190, 90))
    h = beard(nose(head(skin), (226, 140, 116), 1, 2, 2), white, long=4)
    h.box(-7, 7, 7, 9, -7, 7, (188, 44, 40))
    for i, w in enumerate((6, 5, 4, 3, 2, 2, 1)):
        h.box(-w, w, 9 + i, 10 + i, -w - i // 3, w - i // 3, (206, 52, 46) if i % 2 else (188, 44, 40))
    f.p["Head"] = ears(h, skin, long=2, y=3)
    return f, "Gnome", "A gnome: a tall red cap, a white beard, a big nose and a blue smock belted at the middle."


def goblin():
    skin = (112, 152, 62)
    f = Figure(SMALL, skin, (118, 82, 52), (74, 58, 44), None, sleeves=False, belt=dark(LEATHER))
    f.paint("Chest", lambda x, y, z: x > 1 and y > 1, skin).paint("UpperArm_L", lambda *_: True, skin).paint("LowerLeg", lambda x, y, z: True, skin).paint("LowerArm", lambda x, y, z: y == -3, (160, 134, 96))
    f.coat((118, 82, 52), 0.25).shoulders(IRON, 1)
    h = head(skin)
    nose(h, dark(skin, 0.88), 1, 2, 3, 2).box(-1, 1, 1, 2, 7, 9, dark(skin, 0.88))
    h.box(-1, 1, 9, 12, -3, 2, (40, 36, 34))
    f.p["Head"] = tusks(ears(h, skin, long=6, y=3, up=0, thick=4), x=3, tall=1)
    return f, "Goblin", "A goblin: moss-green, huge ears, a long nose, a scrap of black hair and a patched leather jerkin with one iron shoulder."


def kobold():
    skin, belly = (164, 78, 48), (222, 170, 110)
    f = Figure(SMALL, skin, None, None, None, belt=dark(LEATHER))
    f.coat(skin, 0.22).front("Chest", lambda x, y: abs(x + 0.5) < 3, belly).front("Hips", lambda x, y: abs(x + 0.5) < 3 and y > 1, belly)
    f.p["Chest"].box(-4, 4, 4, 5, -3, 3, (90, 104, 60)).box(-4, 4, 3, 4, 2, 4, (90, 104, 60))
    h = head(skin)
    h.box(-3, 3, -2, 2, 6, 10, skin).box(-3, 3, -2, 0, 6, 10, belly).box(-2, -1, 2, 3, 8, 9, dark(skin, 0.6)).box(1, 2, 2, 3, 8, 9, dark(skin, 0.6))
    horns(h, BONE, 3, 9, 3, 0, -3)
    for i in range(5):
        h.box(-1, 1, 9 - (i > 3), 10, 4 - 2 * i, 5 - 2 * i, (222, 120, 60))
    f.p["Head"] = h
    f.mouth = (0, -0.04, 0.20)
    return f.tail(skin, 7), "Kobold", "A kobold: rust-red scales, a snout, two small horns, a crest down its back, a long tail and a green neckerchief."


def pixie():
    skin, leaf = (250, 214, 190), (118, 184, 84)
    f = Figure(TINY, skin, leaf, leaf, (90, 140, 66), sleeves=False)
    f.skirt((236, 130, 170), 1, 1).front("Chest", lambda x, y: y == 4, (236, 130, 170))
    h = nose(hair(head(skin), (240, 120, 160), fringe=2, back=-2, side=0), dark(skin, 0.92), 1, 1, 1, 2)
    h.box(-3, 3, 10, 11, -3, 3, (255, 240, 180)).box(-1, 1, 11, 12, -1, 1, (255, 210, 90))
    f.p["Head"] = ears(h, skin, long=3, y=3)
    return wings(f, (190, 236, 250), (120, 200, 230)), "Pixie", "A pixie the size of a boot: pink hair with a flower in it, a leaf dress and clear blue wings. Always off the ground."


def sprite():
    skin = (150, 200, 240)
    f = Figure(TINY, skin, (60, 90, 170), (60, 90, 170), None, sleeves=False)
    f.front("Chest", lambda x, y: (x + y) % 2 == 0, (240, 230, 140))
    h = nose(hair(head(skin), (250, 250, 255), fringe=1, back=2, side=5, crown=2), dark(skin, 0.9), 1, 1, 1, 2)
    h.box(-3, -2, 11, 14, 2, 3, (60, 90, 170)).box(2, 3, 11, 14, 2, 3, (60, 90, 170)).box(-4, -2, 14, 16, 2, 4, (250, 236, 130)).box(2, 4, 14, 16, 2, 4, (250, 236, 130))
    f.p["Head"] = ears(h, skin, long=4, y=3)
    return wings(f, (250, 240, 170), (236, 200, 90)), "Sprite", "A night sprite: sky-blue, white hair, two glowing feelers and firefly-yellow wings. Always off the ground."


def human():
    skin, locks = (222, 170, 132), (84, 54, 34)
    f = Figure(STANDARD, skin, (150, 44, 44), (74, 72, 84), (76, 52, 36), belt=DARK)
    f.front("Chest", lambda x, y: abs(x + 0.5) < 1 and y > 2, (232, 224, 206)).paint("LowerArm", lambda x, y, z: True, LEATHER).paint("LowerArm", lambda x, y, z: y in (-1, -3), dark(LEATHER)).skirt((150, 44, 44), 2)
    f.p["Head"] = nose(hair(head(skin, 7, 10), locks, 7, 10, back=1, side=4), dark(skin, 0.94), 1, 3, 1)
    return f, "Human", "A traveller: brown hair, a red wool tunic, leather bracers and boots that have seen some road."


def half_elf():
    skin, locks = (228, 184, 150), (146, 62, 34)
    f = Figure(STANDARD, skin, (58, 104, 112), (92, 80, 64), LEATHER, belt=DARK)
    f.p["Chest"].box(-5, 5, 5, 7, -4, 4, (78, 60, 44)).box(-5, 5, -4, 7, -4, -3, (78, 60, 44))
    f.skirt((58, 104, 112), 3).paint("LowerArm", lambda x, y, z: y >= -1, (200, 176, 110))
    h = nose(hair(head(skin, 7, 10), locks, 7, 10, back=-2, side=3), dark(skin, 0.94), 1, 2, 1)
    f.p["Head"] = ears(h, skin, 7, 3, 3)
    return f, "Half-elf", "A half-elf: short pointed ears, auburn hair, a teal tunic and a brown travelling cloak."


def vampire():
    skin, black, red = (222, 220, 228), (30, 26, 32), (156, 24, 40)
    f = Figure(STANDARD, skin, (44, 38, 48), black, black)
    f.front("Chest", lambda x, y: abs(x + 0.5) < 2, (240, 238, 240)).front("Chest", lambda x, y: x in (-1, 0) and 3 < y < 6, red)
    f.p["Chest"].box(-6, 6, -4, 7, -5, -3, black).box(-5, 5, -4, 6, -4, -3, red).box(-7, -5, 4, 9, -5, 0, black).box(5, 7, 4, 9, -5, 0, black).box(-6, -5, 5, 9, -4, 0, red).box(5, 6, 5, 9, -4, 0, red)
    h = nose(hair(head(skin, 7, 10), (26, 24, 30), 7, 10, fringe=1, back=2, side=4), dark(skin, 0.94), 1, 3, 1)
    h.box(-1, 1, 8, 9, 6, 7, (26, 24, 30)).box(-2, -1, 0, 1, 6, 7, (250, 250, 250)).box(1, 2, 0, 1, 6, 7, (250, 250, 250))
    f.p["Head"] = ears(h, skin, 7, 2, 4)
    return f, "Vampire", "A vampire: chalk-pale, a widow's peak, two small fangs, evening dress and a red-lined black cape with a high collar."


def satyr():
    skin, fur = (206, 150, 106), (110, 72, 44)
    f = Figure(STANDARD, skin, skin, fur, (52, 42, 38), sleeves=False)
    f.coat(fur, 0.25).paint("LowerLeg", lambda x, y, z: True, lambda x, y, z: shade(fur, x, y, z, 0.25)).paint("Hips", lambda x, y, z: y == 2 and (x + z) % 2, fur)
    f.front("Chest", lambda x, y: x == y - 3 or x == y - 4, LEATHER)
    h = horns(nose(hair(head(skin, 7, 10), (86, 56, 34), 7, 10, fringe=2, back=1, side=5, by=0.3), dark(skin, 0.9), 1, 2, 1), (196, 178, 140), 4, 10, 4, 1, 2)
    h.box(-2, 2, -5, -2, 5, 7, (86, 56, 34))
    f.p["Head"] = ears(h, skin, 7, 3, 3, 0)
    return f.tail(fur, 1), "Satyr", "A satyr: ridged horns, a pointed beard, shaggy goat's legs and dark hooves, and a strap for his pipes."


def lizardfolk():
    skin, belly = (74, 128, 88), (196, 204, 140)
    f = Figure(STANDARD, skin, None, None, None, belt=LEATHER)
    f.coat(skin, 0.22).front("Chest", lambda x, y: abs(x + 0.5) < 3, belly).front("Hips", lambda x, y: abs(x + 0.5) < 3 and y > 2, belly)
    f.p["Hips"].box(-2, 2, -3, 2, 4, 5, (150, 60, 50)).box(-2, 2, -3, 2, -4, -3, (150, 60, 50))
    f.shoulders(BONE, 1)
    h = head(skin, 7, 9)
    h.box(-4, 4, -2, 2, 6, 11, skin).box(-4, 4, -2, 0, 6, 11, belly).box(-3, -2, 2, 3, 9, 10, dark(skin, 0.5)).box(2, 3, 2, 3, 9, 10, dark(skin, 0.5))
    for i in range(6):
        h.box(-1, 1, 9, 11 - (i > 3), 4 - 2 * i, 5 - 2 * i, (214, 120, 52))
    for k in list(h.v):
        if h.v[k] == skin:
            h.v[k] = shade(skin, *k, 0.2)
    f.p["Head"] = h
    f.mouth = (0, -0.04, 0.25)
    return f.tail(skin, 9), "Lizardfolk", "One of the lizardfolk: green scales, a long jaw, an orange crest, bone shoulder plates and a heavy tail."


def birdfolk():
    skin, pale, beak = (74, 98, 150), (232, 228, 214), (232, 168, 52)
    f = Figure(STANDARD, skin, None, None, None)
    f.coat(skin, 0.25).front("Chest", lambda x, y: abs(x + 0.5) < 3, pale).front("Hips", lambda x, y: abs(x + 0.5) < 3, pale)
    f.paint("LowerLeg", lambda *_: True, beak).paint("Foot", lambda *_: True, beak).paint("Hand", lambda *_: True, beak)
    for s in "LR":
        for n, long in (("UpperArm", 6), ("LowerArm", 5)):
            f.p[f"{n}_{s}"].box(-1, 0, -long + 1, 0, -5, -2, dark(skin, 0.7)).box(-1, 0, -long + 1, -long + 2, -5, -2, pale)
    f.p["Chest"].box(-5, 5, 4, 5, -3, 4, (178, 58, 58))
    h = head(skin, 7, 10)
    h.box(-7, 7, -2, 1, -6, 6, pale)
    h.box(-2, 2, 0, 3, 6, 9, beak).box(-1, 1, 1, 3, 9, 11, beak).box(-2, 2, -1, 0, 6, 8, dark(beak, 0.8))
    for i, (x, t) in enumerate(((-2, 12), (0, 14), (2, 12))):
        h.box(x - 1, x + 1, 10, t, -4 - i % 2, -1, (178, 58, 58) if i % 2 else dark(skin, 0.7))
    for k in list(h.v):
        if h.v[k] == skin:
            h.v[k] = shade(skin, *k, 0.2)
    f.p["Head"] = h
    f.mouth = (0, -0.16, 0.0)
    return f.tail(dark(skin, 0.7), 4, pale), "Birdfolk", "One of the birdfolk: slate-blue feathers, a hooked yellow beak, a red crest and flight feathers down the arms."


def demon():
    skin, black = (176, 40, 40), (38, 30, 34)
    f = Figure(STANDARD, skin, skin, black, black, sleeves=False, belt=(90, 76, 60))
    f.coat(skin, 0.18).shoulders(black, 2).paint("LowerArm", lambda x, y, z: y >= -2, black)
    f.front("Chest", lambda x, y: (x + 0.5) ** 2 + (y - 4) ** 2 < 3, (250, 150, 40)).paint("Hand", lambda x, y, z: y == -2, black)
    h = nose(head(skin, 7, 10), dark(skin, 0.85), 1, 2, 1)
    h.box(-7, 7, 9, 10, -6, 5, black)
    horns(h, (54, 44, 46), 5, 10, 5, 1, 2)
    h.box(-1, 1, -4, -2, 5, 7, black)
    f.p["Head"] = tusks(ears(h, skin, 7, 3, 4), x=2, tall=1)
    return f.tail(skin, 9, black), "Demon", "A demon: ember-red, long dark horns, black plate on the shoulders, a glowing mark on the chest and a barbed tail."


def skeleton():
    bone, gap, rag = BONE, (44, 38, 40), (86, 66, 74)
    f = Figure(STANDARD, bone, gap, gap, bone, sleeves=False)
    f.paint("Chest", lambda x, y, z: y % 2 == 1 or x in (-1, 0), lambda x, y, z: shade(bone, x, y, z, 0.12)).paint("Hips", lambda x, y, z: x in (-1, 0) or y == 0 or (y == 1 and abs(x + 0.5) < 4), bone)
    v = f.p["Chest"].v
    for k in [k for k in v if k[1] % 2 == 0 and k[0] not in (-1, 0) and (abs(k[0] + 0.5) > 4 or k[2] in (-3, 3))]:
        del v[k]
    for n in ("UpperArm", "LowerArm", "UpperLeg", "LowerLeg"):
        for s in "LR":
            q = f.p[f"{n}_{s}"]
            ys = [k[1] for k in q.v]
            lo, hi = min(ys), max(ys)
            leg = "Leg" in n
            for k in list(q.v):
                q.v[k] = shade(bone, *k, 0.12)
                if lo < k[1] < hi and (k[0] in ((-2, 1) if leg else (-2, 0)) or k[2] in ((-2, 1) if leg else (-2, 0))):
                    del q.v[k]                                                # thin between the joints
    f.skirt(rag, 1)
    f.p["Hips"].box(-5, 5, 0, 2, -3, 4, rag).box(-2, 2, -3, 0, 4, 5, rag)
    h = Vox().box(-7, 7, 2, 10, -6, 6, bone).box(-5, 5, -2, 2, -3, 6, bone)
    h.bevel(-7, 7, 2, 10, -6, 6, "top")
    for x0 in (-5, 1):
        h.box(x0, x0 + 4, 3, 7, 5, 6, gap)
    h.box(-1, 1, 2, 4, 5, 6, gap)
    for k in list(h.v):
        if h.v[k] == bone:
            h.v[k] = shade(bone, *k, 0.10)
    f.p["Head"] = h
    return f, "Skeleton", "A skeleton: bare ribs, thin limbs, deep eye sockets and a rag for decency."


def skeleton_archer():
    f, *_ = skeleton()
    hood = (74, 86, 60)
    f.p["Head"].box(-8, 8, 8, 11, -7, 5, hood).box(-8, -7, -1, 9, -7, 5, hood).box(7, 8, -1, 9, -7, 5, hood).box(-8, 8, -1, 9, -8, -6, hood)
    f.p["Head"].bevel(-8, 8, -1, 11, -8, 5, "top")
    f.p["Chest"].box(-5, 5, 5, 7, -4, 4, hood).box(1, 4, -2, 8, -7, -4, LEATHER)
    for x in (1, 2, 3):
        f.p["Chest"].box(x, x + 1, 8, 10 + x % 2, -6, -5, (226, 214, 190))                     # arrows in a quiver
    f.paint("LowerArm_L", lambda x, y, z: True, LEATHER)
    return f, "Skeleton archer", "A skeleton with a bow arm: a moss-green hood, a quiver of arrows and one leather bracer."


def crypt_lord():
    f, *_ = skeleton()
    robe, trim = (76, 40, 96), GOLD
    f.p["Chest"].box(-6, 6, 4, 8, -4, 5, robe).box(-6, 6, 4, 5, -4, 5, trim).box(-6, 6, -4, 5, -5, -3, robe).box(-6, 6, -4, -3, -5, -3, trim)
    f.p["Hips"].box(-5, 5, 0, 3, -3, 4, robe).box(-2, 2, -5, 1, 4, 5, robe).box(-2, 2, -5, -4, 4, 5, trim)
    f.shoulders(IRON, 3)
    h = f.p["Head"]
    h.box(-7, 7, 9, 11, -6, 6, trim).cut(-5, 5, 10, 11, -4, 4)
    for x in (-7, -4, -1, 2, 5):
        h.box(x, x + 2, 11, 13 + (x == -1), 4, 6, trim)
    h.box(-1, 1, 10, 11, 6, 7, (90, 220, 170))
    for x0 in (-5, 1):
        h.box(x0 + 1, x0 + 3, 4, 6, 4, 5, (90, 220, 170))                                      # cold fire far back in the sockets
    return f, "Crypt Lord", "The lord of the crypt: a crowned skeleton in a gold-hemmed purple mantle and iron shoulders, with cold green fire in his eyes."


def brute(body, skin, top, legs, boots, **k):
    f = Figure(body, skin, top, legs, boots, sleeves=False, **k)
    return f


def orc():
    skin = (96, 126, 78)
    f = brute(BIG, skin, (84, 66, 54), (66, 56, 50), (52, 42, 36), belt=(140, 110, 70))
    f.shoulders(IRON, 3).paint("LowerArm", lambda x, y, z: y in (-1, -5), IRON).front("Chest", lambda x, y: y in (3, 6) and x % 3 == 0, STEEL).skirt((84, 66, 54), 2)
    f.p["Chest"].box(-8, 8, 6, 8, -6, 5, (112, 92, 74))
    h = nose(head(skin, 7, 9), dark(skin, 0.88), 2, 2, 1)
    h.box(-7, 7, 6, 8, 6, 7, dark(skin, 0.9)).box(-6, 6, -3, -1, 3, 7, skin).box(-2, 2, 9, 12, -6, 3, (32, 30, 30)).box(-1, 1, 4, 10, -8, -6, (32, 30, 30))
    f.p["Head"] = tusks(ears(h, skin, 7, 3, 3, 1), x=3, tall=3)
    return f, "Orc", "An orc: grey-green, heavy jaw and tusks, a black crest of hair, studded leather and iron shoulders."


def ogre():
    skin = (206, 164, 112)
    f = brute(BIG, skin, skin, (112, 84, 56), skin)
    f.p["Hips"].box(-8, 8, 1, 5, 5, 7, skin)
    f.p["Chest"].box(-7, 7, 0, 3, 5, 7, skin)
    f.front("Chest", lambda x, y: x in (y - 5, y - 4), (96, 66, 42)).skirt((112, 84, 56), 4).coat((112, 84, 56), 0.3).paint("UpperLeg", lambda x, y, z: y < -4, skin).paint("LowerLeg", lambda *_: True, skin)
    f.paint("LowerArm", lambda x, y, z: y in (-1, -2), (96, 66, 42))
    h = nose(head(skin, 7, 9), (196, 138, 96), 2, 3, 2)
    h.box(-7, 7, 6, 8, 6, 8, dark(skin, 0.92)).box(-7, 7, -4, -1, 0, 7, skin).box(-1, 1, 9, 12, -1, 1, (70, 48, 34))
    f.p["Head"] = tusks(ears(h, skin, 7, 2, 3, 0, 3), x=4, tall=2)
    return f, "Ogre", "An ogre: a great belly, one tuft of hair, a flat brow and a hide kilt with a strap over the shoulder."


def troll():
    skin, moss = (92, 112, 118), (86, 122, 60)
    f = brute(BIG, skin, skin, (74, 62, 52), skin)
    f.coat(skin, 0.25).skirt((74, 62, 52), 3).paint("LowerLeg", lambda *_: True, lambda x, y, z: shade(skin, x, y, z, 0.25)).paint("UpperLeg", lambda x, y, z: y < -3, lambda x, y, z: shade(skin, x, y, z, 0.25))
    f.paint("Chest", lambda x, y, z: y >= 6 and (x * 3 + z * 5) % 4 < 2, moss).paint("UpperArm", lambda x, y, z: y >= -1 and (x + z) % 2 == 0, moss)
    h = head(skin, 7, 9)
    h.box(-2, 2, 1, 4, 6, 10, dark(skin, 0.9)).box(-7, 7, 6, 8, 6, 8, dark(skin, 0.85)).box(-6, 6, -4, -1, 1, 7, skin)
    for i in range(-6, 6, 2):
        h.box(i, i + 1, 9, 11 + (i % 4 == 0), -4, 2, moss)
    for k in list(h.v):
        if h.v[k] == skin:
            h.v[k] = shade(skin, *k, 0.2)
    f.p["Head"] = tusks(ears(h, skin, 7, 5, 2, 0, 3), x=4, tall=2)
    return f, "Troll", "A troll: stone-grey hide, moss on its back and head, a long nose, and arms that nearly touch the floor."


def minotaur():
    fur, pale = (104, 66, 44), (196, 160, 124)
    f = brute(BIG, fur, fur, (150, 48, 40), (46, 38, 36), belt=GOLD)
    f.coat(fur, 0.25).skirt((150, 48, 40), 4).paint("LowerLeg", lambda *_: True, lambda x, y, z: shade(fur, x, y, z, 0.25)).paint("UpperLeg", lambda x, y, z: y < -4, lambda x, y, z: shade(fur, x, y, z, 0.25))
    f.paint("LowerArm", lambda x, y, z: y < -2, GOLD).paint("LowerArm", lambda x, y, z: y == -4, dark(GOLD))
    h = head(fur, 7, 9)
    h.box(-4, 4, -3, 3, 6, 10, pale).box(-3, -2, 1, 2, 10, 11, (40, 28, 26)).box(2, 3, 1, 2, 10, 11, (40, 28, 26)).box(-1, 1, 0, 1, 10, 11, GOLD).box(-3, 3, 8, 11, 2, 7, dark(fur, 0.6))
    for s in (-1, 1):
        a, b = sorted((s * 7, s * 11))
        h.box(a, b, 6, 8, -1, 1, BONE)
        a, b = sorted((s * 10, s * 12))
        h.box(a, b, 8, 12, -1, 1, BONE)
        a, b = sorted((s * 7, s * 10))
        h.box(a, b, 3, 5, -2, 0, fur)
    for k in list(h.v):
        if h.v[k] == fur:
            h.v[k] = shade(fur, *k, 0.2)
    f.p["Head"] = h
    f.mouth = (0, -0.10, 0.20)
    return f.tail(fur, 5, dark(fur, 0.6)), "Minotaur", "A minotaur: a bull's head with wide horns and a gold ring, a red kilt, gold wristbands and hooves."


def gnoll():
    fur, spot, pale = (186, 146, 88), (92, 64, 42), (226, 204, 160)
    f = brute(BIG, fur, fur, (92, 74, 58), fur, belt=DARK)
    spots = lambda x, y, z: (x * 7 + y * 13 + z * 5) % 9 < 2
    for n in ("Chest", "Hips", "UpperArm", "LowerArm", "UpperLeg", "LowerLeg"):
        f.paint(n, spots, spot)
    f.front("Chest", lambda x, y: abs(x + 0.5) < 4, pale).skirt((92, 74, 58), 3).shoulders((120, 96, 72), 2).paint("Foot", lambda x, y, z: y == -3, spot)
    h = head(fur, 7, 9)
    h.box(-3, 3, -2, 3, 6, 11, pale).box(-2, 2, 2, 4, 9, 12, (40, 32, 30)).box(-1, 1, 9, 12, -7, 5, spot)
    for x in (-7, 4):
        h.box(x, x + 3, 9, 13, -2, 0, fur).box(x + 1, x + 2, 9, 12, 0, 1, (150, 96, 80))
    for k in list(h.v):
        if h.v[k] == fur and spots(*k):
            h.v[k] = spot
    f.p["Head"] = h
    f.mouth = (0, -0.05, 0.25)
    return f.tail(fur, 5, spot), "Gnoll", "A gnoll: spotted hyena's fur, a dark mane, round ears, a long muzzle and a hide kilt."


def giant(skin, top, legs, boots, locks, trim, eyes=None):
    f = brute(GIANT, skin, top, legs, boots, belt=trim)
    f.skirt(top, 4, 0).shoulders(trim, 3).paint("LowerArm", lambda x, y, z: y >= -3, boots)
    f.p["Chest"].box(-9, 9, 8, 10, -6, 7, trim)
    h = nose(hair(head(skin, 7, 10), locks, 7, 10, back=-3, side=0, by=0.2), dark(skin, 0.92), 1, 3, 1)
    beard(h, locks, 7, 7)
    f.p["Head"] = h
    return f


def frost_giant():
    f = giant((164, 200, 226), (92, 118, 150), (66, 78, 104), (222, 230, 238), (236, 244, 252), (238, 240, 244))
    f.front("Chest", lambda x, y: x % 4 == 0 and y < 8, (200, 224, 240))
    h = f.p["Head"]
    for x, t in ((-6, 13), (-3, 15), (-1, 17), (2, 15), (5, 13)):
        h.box(x, x + 2, 10, t, 3, 5, (190, 232, 250, 200))
    return f, "Frost giant", "A frost giant: ice-blue skin, a white beard, a crown of icicles and white fur at the shoulders."


def fire_giant():
    f = giant((74, 54, 54), (60, 48, 50), (46, 38, 42), (40, 34, 38), (250, 122, 30), (150, 60, 34))
    crack = (252, 150, 44)
    for n in ("Chest", "Hips", "UpperArm", "LowerArm", "UpperLeg", "LowerLeg"):
        f.paint(n, lambda x, y, z: (x * 5 + y * 3 + z * 7) % 13 == 0, crack)
    h = f.p["Head"]
    for x, t in ((-5, 12), (-2, 14), (1, 13), (4, 12)):
        h.box(x, x + 2, 10, t, -3, 3, (252, 180, 60) if x % 2 else (240, 96, 26))
    return f, "Fire giant", "A fire giant: skin like cooling rock with embers showing through, and a beard and hair of flame."


# id -> its maker, its pose and what it is called
ALL = {f.__name__: f for f in (dwarf, hill_dwarf, deep_dwarf, elf, high_elf, dark_elf, sea_elf, halfling, gnome, goblin, kobold, pixie, sprite,
                               human, half_elf, vampire, satyr, lizardfolk, birdfolk, demon, skeleton, skeleton_archer, crypt_lord, orc, ogre, troll, minotaur, gnoll, frost_giant, fire_giant)}
