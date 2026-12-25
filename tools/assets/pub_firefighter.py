"""Pub's two firefighter outfits for build_animals.py: `pub_firefighter` and `pub_xmas_firefighter`.

Both are fully clothed, ordinary workwear. Firefighter: turnout trousers held up by red braces over
a T-shirt, a red helmet with the number 23 on its front shield, black boots with reflective
stripes, a hose coil on his back. Christmas firefighter: the same with a Santa-trimmed helmet (white
fur band, a pom-pom), string lights round the helmet and across his chest, a green T-shirt, and a
wrapped present he spins on one finger like a basketball.

Each has 25 clips of its own, and a golden halo with an aura of light in two of them. Everything
here is a function of the builder's helpers, passed in as `B` (build_animals), so this file stays
free of a circular import:

    pub_firefighter.dress(B, xmas)        -> the colours the body, arm and leg painters use
    pub_firefighter.helmet(B, head, xmas) -> puts the helmet (and the Christmas trim) on Pub's head
    pub_firefighter.extras(B, parts, xmas) -> the hose coil, string lights: voxels added to the body
    pub_firefighter.props(B, xmas)        -> the props the clips show
    pub_firefighter.clips(B, xmas)        -> the 25 clips (name, seconds, pose, face, props)
"""
import math

# ---- palette
RED, RED_DK, GOLD, GOLD_DK = (196, 34, 36), (150, 24, 28), (236, 192, 66), (196, 152, 44)
WHITE, BLACK, STEEL, SILVER = (240, 238, 232), (30, 28, 32), (170, 176, 184), (212, 216, 220)
TAN, TAN_DK = (200, 160, 84), (166, 128, 64)
GREEN, GREEN_DK = (34, 112, 66), (24, 80, 46)
FUR, FUR_DK = (244, 244, 240), (220, 222, 224)
BULBS = [(255, 70, 60), (255, 214, 70), (70, 200, 255), (90, 230, 110)]
HALO, HALO_LT = (255, 206, 74), (255, 240, 170)
ZERO = (0, 0, 0)


def dress(B, xmas):
    """The painters standard_body wants (torso, arm, leg), for Pub's build, in the outfit."""
    skin, tee = (150, 96, 64), (GREEN if xmas else WHITE)

    def torso(t):
        t.paint(lambda x, y, z: True, tee)
        t.paint(lambda x, y, z: y <= 4, TAN)                                  # turnout trousers
        t.paint(lambda x, y, z: y == 0, TAN_DK)
        # a black belt with a gold buckle
        t.paint(lambda x, y, z: y == 5, BLACK)
        t.paint(lambda x, y, z: y == 5 and z == 3 and -1 <= x <= 0, GOLD)
        # red braces: two straps over the shoulders, front and back, from the waist to the top
        for x0 in (-4, 2):
            t.paint(lambda x, y, z, x0=x0: y >= 5 and x0 <= x <= x0 + 1, RED)
        t.paint(lambda x, y, z: y >= 5 and z == 3 and x in (-4, 3), RED_DK)    # the strap's edges
        # a name patch on the tee's left chest, and a reflective stripe across the trousers
        t.paint(lambda x, y, z: y == 2, SILVER)
        t.paint(lambda x, y, z: z == 3 and y == 4 and x in (-2, -1, 0, 1), TAN_DK)   # a fly

    def arm(side, ua, la):
        ua.paint(lambda x, y, z: True, skin)
        ua.paint(lambda x, y, z: y >= -2, tee)                                # short sleeves
        ua.paint(lambda x, y, z: y == -2, (GREEN_DK if xmas else (216, 214, 208)))
        la.paint(lambda x, y, z: True, skin)
        la.paint(lambda x, y, z: y <= -4, BLACK)                              # gloves
        la.paint(lambda x, y, z: y == -4, GOLD)                               # with a gold cuff

    def leg(side, ul, ll):
        ul.paint(lambda x, y, z: True, TAN)
        ul.paint(lambda x, y, z: y == -3, SILVER)                            # reflective band above the knee
        ll.paint(lambda x, y, z: True, TAN)
        ll.paint(lambda x, y, z: y == -4, SILVER)                            # the shin's band
        ll.paint(lambda x, y, z: y <= -3, BLACK)                              # boots, up to the calf
        ll.paint(lambda x, y, z: y == -3 or (y == -5 and z >= 2), GOLD)       # the boots' reflective stripes (shaft and toe)
        ll.paint(lambda x, y, z: y == -6, (50, 46, 50))                       # soles
    return torso, arm, leg


# ---------------------------------------------------------------------------------------------- helmet
def _digit_rows(d):
    f = {"2": ["01110", "10001", "00001", "00010", "00100", "01000", "11111"],
         "3": ["11110", "00001", "00001", "01110", "00001", "00001", "11110"]}
    return f[d]


def helmet(B, h, xmas):
    """A red helmet on Pub's bald head (1.25 cm voxels; head units: x -28..27, y up to 44, z the
    face on +z). Dome, a comb along the top, a brim all round that runs out into a long back flap,
    and a front shield with the number 23."""
    base = 33                                                                    # the brim's height: above his brows
    R = 1.0
    cells = {}
    # the dome: an ellipsoid from the brim up
    for x in range(-34, 34):
        for y in range(base - 2, base + 26):
            for z in range(-32, 32):
                u, w, v = (x + 0.5) / 31.0, (z + 0.5) / 29.0, (y - base + 0.5) / 22.0
                if u * u + w * w + v * v <= R and y >= base - 1:
                    cells[(x, y, z)] = RED if (x * 3 + y * 5 + z * 7) % 23 else RED_DK
    # the comb: a raised ridge from front to back
    for z in range(-27, 4):
        top = max(y for (x, y, zz) in cells if zz == z and x == 0) if any(k[2] == z and k[0] == 0 for k in cells) else None
        if top is not None:
            for x in (-2, -1, 0, 1):
                for dy in (1, 2, 3):
                    cells[(x, top + dy, z)] = RED_DK if dy == 3 else RED
    # the brim: an oval ring (y base-3..base-1), and a long back flap sloping down behind
    for x in range(-40, 40):
        for z in range(-46, 38):
            u, w = (x + 0.5) / 37.0, (z + 0.5) / (33.0 if z >= 0 else 34.0)
            if u * u + w * w <= 1.0 and (u * u + w * w >= 0.45 or True):
                for y in (base - 3, base - 2):
                    cells[(x, y, z)] = RED_DK
    for z in range(-46, -12):
        drop = int((-z - 12) * 0.30)                                            # the flap slopes down towards the back
        wide = 36 - (-z - 12) * 0.28
        for x in range(-40, 40):
            if abs(x + 0.5) <= wide:
                for y in (base - 3 - drop, base - 2 - drop):
                    cells[(x, y, z)] = RED_DK
    # a gold band round the dome's foot
    for (x, y, z), c in list(cells.items()):
        if base - 1 <= y <= base and (x * x / 31.0 ** 2 + z * z / 29.0 ** 2) > 0.6:
            cells[(x, y, z)] = GOLD
    # the front shield: a shaped plate on the dome's front, gold frame, black field, white 23
    def zfront(y):
        v = (y - base + 0.5) / 22.0
        return int(29.0 * math.sqrt(max(0.0, 1.0 - v * v)))
    shield = {}
    for y in range(base + 2, base + 20):
        half = 15 if y < base + 16 else 15 - (y - base - 16) * 3                 # a pointed top
        for x in range(-half, half):
            zf = zfront(y)
            if zf <= 4:
                continue
            for z in range(zf - 2, zf + 3):
                shield[(x, y, z)] = GOLD
    # the field and the digits (x runs left as the viewer's right: columns go -x to +x)
    rows, cols, sc = 7, 5, 2
    gx0, top = -12, base + 17                                                      # the glyphs' left edge (the viewer's +x is to the right)
    field = {k for k in shield if abs(k[0] + 0.5) < 12.5 and base + 3 <= k[1] <= base + 17 and abs(k[0] + 0.5) < 12.5 - max(0, k[1] - base - 14) * 2}
    for k in field:
        shield[k] = BLACK
    for gi, ch in enumerate("23"):
        for r, line in enumerate(_digit_rows(ch)):
            for c, bit in enumerate(line):
                if bit != "1":
                    continue
                for dx in range(sc):
                    for dy in range(sc):
                        vx = gx0 + gi * (cols * sc + 3) + c * sc + dx
                        vy = top - r * sc - dy
                        for k in [k for k in shield if k[0] == vx and k[1] == vy]:
                            shield[k] = WHITE
    cells.update(shield)
    if xmas:
        # a white fur band round the brim and a pom-pom on the comb's tip
        for (x, y, z), c in list(cells.items()):
            if y in (base - 3, base - 2) and not (z < -12 and y < base - 3 - 0):
                cells[(x, y, z)] = FUR if (x + z) % 3 else FUR_DK
            if y == base - 1 and (x * x / 31.0 ** 2 + z * z / 29.0 ** 2) > 0.7 and z > -20:
                cells[(x, y, z)] = FUR if (x + z) % 2 else FUR_DK
        for x in range(-8, 8):
            for y in range(base + 20, base + 34):
                for z in range(-14, 2):
                    if (x + 0.5) ** 2 + (y - base - 27.0) ** 2 + (z + 6.5) ** 2 <= 49:
                        cells[(x, y, z)] = FUR if (x + y + z) % 4 else FUR_DK
        # string lights round the dome
        for k in range(24):
            a = 2 * math.pi * k / 24
            v = 0.52
            x, y, z = int(31 * math.cos(a) * math.sqrt(1 - v * v)), int(base + 22 * v) + 1, int(29 * math.sin(a) * math.sqrt(1 - v * v))
            cells[(x, y, z)] = (20, 60, 30)
            if k % 2 == 0:
                col = BULBS[(k // 2) % 4]
                for dx, dz in ((0, 0), (1, 0), (0, 1), (1, 1)):
                    cells[(x + dx + (1 if x > 0 else -2), y, z + dz + (1 if z > 0 else -2))] = col
    h.v.update(cells)


# ---------------------------------------------------------------------------------------------- body extras
def extras(B, p, xmas):
    """A hose coil on his back, and (Christmas) a string of lights across the chest."""
    t = p["Hips"]
    coil = (214, 54, 50)
    for r in (2, 3, 4, 5):                                                        # a flat coil, three turns, on the back
        for ang in range(0, 360, 8):
            a = math.radians(ang)
            x, y = int(round(-0.5 + r * math.cos(a))), int(round(6.5 + r * math.sin(a)))
            for z in (-4, -5):
                t.v[(x, y, z)] = coil if (r + z) % 2 else RED_DK
    t.box(-1, 1, 5, 8, -6, -5, GOLD)                                              # the coupling
    if xmas:
        wire = (20, 60, 30)
        pts = [(-4, 11), (-3, 9), (-2, 7), (-1, 6), (0, 6), (1, 7), (2, 9), (3, 11)]
        for i, (x, y) in enumerate(pts):
            t.v[(x, y, 4)] = wire
            if i % 2 == 0:
                t.v[(x, y - 1, 4)] = BULBS[(i // 2) % 4]


# ---------------------------------------------------------------------------------------------- props
def _ring(v, r, y0, y1, c, thick=0.9, cx=0.0, cz=0.0):
    R = int(r) + 2
    for x in range(-R, R):
        for z in range(-R, R):
            d = math.hypot(x + 0.5 - cx, z + 0.5 - cz)
            if r - thick <= d <= r + thick:
                for y in range(y0, y1):
                    v.v[(x, y, z)] = c


def props(B, xmas):
    """name, parent, at, rot, vox: shown only by the clips that name them."""
    Vox = B.Vox
    P = []
    GRIP = B.GRIP

    def add(name, parent, at, vox, rot=(0, 0, 0), off=(0, 0, 0)):
        P.append(dict(name=name, parent=parent, at=at, rot=rot, off=off, vox=vox))

    # ---- the nozzle in his right hand, and its spray (two frames, so the water flickers)
    noz = Vox().box(-1, 1, -3, 1, -1, 1, GOLD).box(-1, 1, -5, -3, -1, 1, STEEL).box(-2, 2, -6, -5, -2, 2, GOLD_DK).box(0, 1, 1, 6, 0, 1, (214, 54, 50))
    noz.box(-1, 1, 1, 3, -1, 1, (214, 54, 50))
    add("nozzle", "LowerArm_R", GRIP, noz)
    for k in (0, 1):
        sp = Vox()
        for i in range(16):
            r = 1 + i // 5
            for x in range(-r, r + 1):
                for z in range(-r, r + 1):
                    if (x + z + i + k) % 3 != 0 and x * x + z * z <= r * r + 1:
                        sp.v[(x, -7 - i, z)] = (140, 196, 240, 140) if (i + x + k) % 4 else (230, 244, 255, 170)
        add(f"spray{k}", "LowerArm_R", GRIP, sp)
    # ---- the extinguisher (a cylinder standing up when the forearm points forward) and its foam
    ext = Vox()
    for x in range(-2, 2):
        for y in range(-3, 1):
            if math.hypot(x + 0.5, y + 1.0) <= 2.2:
                for z in range(-8, 3):
                    ext.v[(x, y, z)] = RED if z != -8 else BLACK
    ext.box(-1, 1, -2, 0, 3, 5, BLACK).box(-1, 1, -2, 0, 3, 5, BLACK)
    ext.box(-1, 1, -6, -2, 4, 5, BLACK).box(-1, 1, -9, -6, 4, 6, BLACK)             # the horn, forward along -y
    ext.paint(lambda x, y, z: z == -2, GOLD)                                        # a label band
    add("ext", "LowerArm_R", (0.0, -0.22, 0.0), ext)
    for k in (0, 1):
        fm = Vox()
        for i in range(14):
            r = 1 + i // 3
            for x in range(-r, r + 1):
                for z in range(-r, r + 1):
                    if (x * 3 + z * 5 + i + k) % 4 != 0 and x * x + z * z <= r * r + 1:
                        fm.v[(x, -11 - i, z + 5)] = (246, 246, 250, 200) if (x + i + k) % 3 else (214, 224, 236, 170)
        add(f"foam{k}", "LowerArm_R", (0.0, -0.22, 0.0), fm)
    # ---- the fire axe: handle along the forearm, red head with a steel blade facing the swing (-z)
    ax = Vox().box(0, 1, -17, 5, 0, 1, TAN_DK).box(0, 1, 2, 5, 0, 1, TAN_DK)
    ax.box(-1, 2, -18, -12, -1, 2, RED).box(-1, 2, -19, -11, -4, -1, STEEL).box(0, 1, -17, -12, 2, 5, STEEL)
    add("axe", "LowerArm_R", GRIP, ax)
    # ---- the ladder, standing in front of him on the rig (so his hips rise past it)
    lad = Vox()
    for y in range(0, 40):
        for x in (-4, 3):
            lad.v[(x, y, 0)] = TAN_DK
            lad.v[(x, y, 1)] = TAN_DK
        if y % 3 == 1:
            lad.box(-4, 4, y, y + 1, 0, 1, SILVER)
    add("ladder", "Rig", (0.0, 0.0, 0.30), lad, off=(0, 0, 0))
    # ---- the pole
    pole = Vox().box(-1, 1, 0, 44, -1, 1, GOLD)
    pole.paint(lambda x, y, z: y % 6 == 0, GOLD_DK)
    add("pole", "Rig", (0.0, 0.0, 0.24), pole)
    # ---- a door he breaks open: shut, then swung and splintered
    def door(angle):
        d = Vox()
        for x in range(-9, 9):
            for y in range(0, 38):
                for t_ in range(0, 2):
                    px, pz = x + 0.5, t_
                    ca, sa = math.cos(math.radians(angle)), math.sin(math.radians(angle))
                    rx, rz = (px + 9) * ca - pz * sa - 9, (px + 9) * sa + pz * ca
                    d.v[(int(round(rx)), y, int(round(rz)))] = (122, 82, 50) if (x + 9) % 4 else (96, 62, 38)
        d.box(6, 7, 17, 19, 2, 3, GOLD)
        return d
    add("door0", "Rig", (0.0, 0.0, 0.62), door(0))
    add("door1", "Rig", (0.0, 0.0, 0.62), door(58))
    # ---- the hose loop he winds, and the line he hauls
    loop = Vox()
    for r in (2, 3, 4):
        for ang in range(0, 360, 7):
            a = math.radians(ang)
            loop.v[(int(round(-0.5 + r * math.cos(a))), 0, int(round(-0.5 + r * math.sin(a))))] = (214, 54, 50)
            loop.v[(int(round(-0.5 + r * math.cos(a))), 1, int(round(-0.5 + r * math.sin(a))))] = (214, 54, 50) if r != 3 else RED_DK
    add("hoseloop", "Hips", (0.0, 0.14, 0.26), loop, rot=(0, 0, 0))
    line = Vox()
    for i in range(0, 26):                                                        # from his hands down to the ground, sagging
        y = int(round(19 * (1 - i / 25.0) ** 1.6))
        line.box(-1, 1, y, y + 2, 5 + i, 7 + i, (214, 54, 50)).box(-1, 1, y, y + 1, 5 + i, 7 + i, RED_DK)
    add("hoseline", "Rig", (0.0, 0.0, 0.20), line)
    # ---- a fire hydrant and the wrench
    hyd = Vox()
    for x in range(-4, 4):
        for z in range(-4, 4):
            if math.hypot(x + 0.5, z + 0.5) <= 3.6:
                for y in range(0, 12):
                    hyd.v[(x, y, z)] = RED
                if math.hypot(x + 0.5, z + 0.5) <= 3.0:
                    hyd.v[(x, 12, z)] = RED_DK
    hyd.box(-5, 5, 5, 8, -1, 1, RED_DK).box(-1, 1, 12, 14, -1, 1, GOLD).box(-4, 4, 0, 1, -4, 4, STEEL)
    add("hydrant", "Rig", (0.0, 0.0, 0.52), hyd)
    wr = Vox().box(0, 1, -16, 4, 0, 1, STEEL).box(-4, 5, -17, -15, 0, 1, STEEL)
    wr.box(-2, 3, -19, -16, -1, 2, STEEL)
    add("wrench", "LowerArm_R", GRIP, wr)
    # ---- the radio
    rad = Vox().box(-1, 2, -5, 1, -1, 1, BLACK).box(0, 1, 1, 6, 0, 1, BLACK).box(-1, 2, -4, -2, 1, 2, GOLD).box(-1, 2, -1, 0, 1, 2, (90, 220, 120))
    add("radio", "LowerArm_R", GRIP, rad, rot=(0, 0, 0))
    # ---- a bell on a cord, over his head: two frames (swung left, swung right)
    for k, ang in ((0, -22), (1, 22)):
        b = Vox()
        for y in range(0, 7):
            r = 5 - y * 0.55
            for x in range(-6, 6):
                for z in range(-6, 6):
                    if math.hypot(x + 0.5, z + 0.5) <= r:
                        ca, sa = math.cos(math.radians(ang)), math.sin(math.radians(ang))
                        b.v[(int(round((x + 0.5) * ca - (y - 7) * sa - 0.5)), int(round((x + 0.5) * sa + (y - 7) * ca + 7)), z)] = GOLD if y > 0 else GOLD_DK
        b.box(-1, 1, 7, 12, -1, 1, (120, 90, 60))
        add(f"bell{k}", "Rig", (0.0, 1.78, 0.16), b)
    # ---- the shoulder coil
    sc = Vox()
    for r in (2, 3, 4) if not xmas else ():
        for ang in range(0, 360, 7):
            a = math.radians(ang)
            sc.v[(int(round(-0.5 + r * math.cos(a))), int(round(-0.5 + r * math.sin(a))), 0)] = (214, 54, 50)
            sc.v[(int(round(-0.5 + r * math.cos(a))), int(round(-0.5 + r * math.sin(a))), 1)] = RED_DK
    if not xmas:
        add("shoulder_coil", "Hips", (-0.30, 0.56, 0.0), sc, rot=(0, 90, 0))
    # ---- the halo with its aura: a ring and sparkles over his head (four frames, turning), and a
    # glow on the ground and pillars of light round him
    for k in range(4):
        v = Vox(4)
        for ang in range(0, 360, 2):
            a = math.radians(ang)
            for rr in (21.0, 22.0, 23.0, 24.0, 25.0):
                x, z = int(round(rr * math.cos(a) - 0.5)), int(round(rr * math.sin(a) - 0.5))
                for y in (0, 1, 2, 3):
                    v.v[(x, y, z)] = HALO if (rr in (22.0, 23.0, 24.0) and y in (1, 2)) else GOLD_DK
        for i in range(6):
            a = 2 * math.pi * (i / 6 + k / 24.0)
            cx, cz = 33 * math.cos(a), 33 * math.sin(a)
            cy = 5 + 5 * math.sin(a * 2 + k)
            for dx, dy, dz in [(0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1), (0, 2, 0), (0, -2, 0), (2, 0, 0), (-2, 0, 0)]:
                v.v[(int(round(cx)) + dx, int(round(cy)) + dy, int(round(cz)) + dz)] = HALO_LT if (dx, dy, dz) == (0, 0, 0) else HALO
        add(f"halo{k}", "Head", (0.0, 0.86, 0.0), v, rot=(-8, 0, 0))
    for k in range(2):
        au = Vox(2)
        for ang in range(0, 360, 3):
            a = math.radians(ang)
            for rr in (24, 25, 26) if k == 0 else (26, 27, 28):
                au.v[(int(round(rr * math.cos(a) - 0.5)), 0, int(round(rr * math.sin(a) - 0.5)))] = (255, 214, 90, 150)
        for i in range(10):
            a = 2 * math.pi * (i / 10 + k * 0.05)
            cx, cz = 27 * math.cos(a), 27 * math.sin(a)
            for y in range(1, 60 + (i % 3) * 14):
                if True:
                    au.v[(int(round(cx)), y, int(round(cz)))] = (255, 226, 130, 95 + (y % 3) * 16)
        add(f"aura{k}", "Rig", (0.0, 0.01, 0.0), au)
    # ---- the present (Christmas): six turns of a wrapped box, so it seems to spin
    if xmas:
        paper, ribbon = RED, GOLD
        for k in range(6):
            ang = math.radians(k * 15.0)
            ca, sa = math.cos(ang), math.sin(ang)
            v = Vox(4)
            for x in range(-12, 12):
                for y in range(-12, 12):
                    for z in range(-12, 12):
                        px, py, pz = x + 0.5, y + 0.5, z + 0.5
                        ox, oz = px * ca + pz * sa, -px * sa + pz * ca              # back into the box's own frame
                        ax_, ay_, az_ = abs(ox), abs(py), abs(oz)
                        inside = ax_ <= 8 and ay_ <= 7 and az_ <= 8
                        bow = (abs(py - 9.0) <= 2.2 and (abs(ox) <= 2 or abs(ox - 0) <= 6.5) and az_ <= 1.6 and ax_ <= 6.5) or \
                              (abs(py - 9.0) <= 2.2 and abs(oz) <= 6.5 and ax_ <= 1.6 and az_ <= 6.5)
                        if inside:
                            band = (ax_ <= 1.8) or (az_ <= 1.8)
                            v.v[(x, y, z)] = ribbon if band else (paper if (x + y + z) % 5 else (170, 24, 28))
                        elif bow:
                            v.v[(x, y, z)] = ribbon if (x + z) % 2 else GOLD_DK
            add(f"present{k}", "LowerArm_R", (0.0, -0.37, 0.0), v)
    return P


# ---------------------------------------------------------------------------------------------- clips
def clips(B, xmas):
    osc, env, face = B.osc, B.env, B.face
    C = []

    def clip(name, dur, pose, fc, pr=lambda t: ()):
        C.append((name, dur, pose, fc, pr))

    def ease(t, a, b):
        u = min(1.0, max(0.0, (t - a) / (b - a)))
        return u * u * (3 - 2 * u)

    def flick(t, p0, p1):
        return p0 if int(t / 0.07) % 2 == 0 else p1

    # 1. Hose spray ------------------------------------------------------------------------------
    def hose(t):
        k = env(t, 0.0, 2.6, 0.3)
        sweep = osc(t, 1.3, 15) * env(t, 0.4, 2.3, 0.2)
        return {"UpperArm_R": (-75 * k, sweep, -6 + 15 * k), "LowerArm_R": (-14 - 10 * k, 0, 0), "UpperArm_L": (-60 * k, sweep, 6 - 20 * k),
                "LowerArm_L": (-14 - 30 * k, 0, 0), "Hips": (8 * k, sweep * 0.6, 0), "UpperLeg_L": (-25 * k, 0, 0), "LowerLeg_L": (20 * k, 0, 0),
                "UpperLeg_R": (20 * k, 0, 0), "Head": (-6 * k, 0, 0), "_hip": (0, -0.03 * k, 0)}
    clip("Hose spray", 2.6, hose, lambda t: face("eyes_squint", "brows_angry", "mouth_grit"),
         lambda t: {"nozzle", flick(t, "spray0", "spray1")} if 0.35 < t < 2.3 else {"nozzle"})

    # 2. Hose sweep: a wide, low arc, legs braced -----------------------------------------------
    def sweep_clip(t):
        k = env(t, 0.0, 3.2, 0.3)
        s = osc(t, 3.2, 38) * env(t, 0.2, 3.0, 0.25)
        return {"UpperArm_R": (-62 * k, s, -6 + 10 * k), "LowerArm_R": (-14 - 14 * k, 0, 0), "UpperArm_L": (-50 * k, s, 6 - 22 * k),
                "LowerArm_L": (-14 - 34 * k, 0, 0), "Hips": (12 * k, s * 0.7, 0), "Head": (-8 * k, -s * 0.4, 0),
                "UpperLeg_L": (-14 * k, 0, 10 * k), "UpperLeg_R": (-14 * k, 0, -10 * k), "LowerLeg_L": (22 * k, 0, 0), "LowerLeg_R": (22 * k, 0, 0),
                "_hip": (0, -0.07 * k, 0)}
    clip("Hose sweep", 3.2, sweep_clip, lambda t: face("eyes_squint", "brows_angry", "mouth_grit"),
         lambda t: {"nozzle", flick(t, "spray0", "spray1")} if 0.25 < t < 3.0 else {"nozzle"})

    # 3. Extinguisher blast -----------------------------------------------------------------------
    def extp(t):
        k = env(t, 0.0, 2.4, 0.3)
        s = osc(t, 0.8, 8) * env(t, 0.6, 2.1, 0.2)
        return {"UpperArm_R": (-80 * k, s, -6 + 6 * k), "LowerArm_R": (-14 - 12 * k, 0, 0), "UpperArm_L": (-60 * k, 0, 6 - 22 * k),
                "LowerArm_L": (-14 - 44 * k, 0, 0), "Hips": (6 * k, s * 0.5, 0), "Head": (-4 * k, 0, 0), "UpperLeg_L": (-16 * k, 0, 0), "LowerLeg_L": (14 * k, 0, 0)}
    clip("Extinguisher blast", 2.4, extp, lambda t: face("eyes_squint", "brows_angry", "mouth_grit"),
         lambda t: {"ext", flick(t, "foam0", "foam1")} if 0.5 < t < 2.0 else {"ext"})

    # 4. Helmet tip -------------------------------------------------------------------------------
    def tip(t):
        reach = env(t, 0.1, 2.0, 0.35)
        bow = env(t, 0.6, 1.5, 0.25)
        return {"UpperArm_R": (-150 * reach, 0, -6 - 12 * reach), "LowerArm_R": (-14 - 72 * reach, 0, 0), "Head": (12 * bow - 3 * reach, 0, 0),
                "Hips": (7 * bow, 0, 0), "UpperArm_L": (4, 0, 6 + 6 * reach)}
    clip("Helmet tip", 2.2, tip, lambda t: face("eyes_shut" if 0.7 < t < 1.6 else "eyes_open", "brows_raised", "mouth_grin"), lambda t: {"hand_palm"} if 0.5 < t < 1.8 else ())

    # 5. Salute -----------------------------------------------------------------------------------
    def salute(t):
        k = env(t, 0.1, 2.0, 0.3)
        return {"UpperArm_R": (-30 * k, 0, -6 - 80 * k), "LowerArm_R": (-14 - 120 * k, 0, 0), "Head": (-5 * k, 0, 0), "Hips": (-2 * k, 0, 0),
                "UpperArm_L": (4, 0, 6 + 4 * k), "UpperLeg_L": (0, 0, 3 * k), "UpperLeg_R": (0, 0, -3 * k)}
    clip("Salute", 2.0, salute, lambda t: face("eyes_open", "brows_normal", "mouth_flat") if 0.2 < t < 1.7 else face("eyes_open", "brows_raised", "mouth_smirk"), lambda t: {"hand_palm"} if 0.3 < t < 1.8 else ())

    # 6. Ladder climb: hips rise past the ladder, hands and feet alternate -----------------------
    def climb(t):
        k = env(t, 0.0, 3.6, 0.25)
        up = ease(t, 0.0, 1.8) - ease(t, 1.8, 3.6)
        ph = 2 * math.pi * (t / 0.9)
        a = math.sin(ph) * k
        return {"UpperArm_L": (-140 + 28 * a, 0, 6 + 2 * k), "UpperArm_R": (-140 - 28 * a, 0, -6 - 2 * k), "LowerArm_L": (-14 - 20 * k, 0, 0), "LowerArm_R": (-14 - 20 * k, 0, 0),
                "UpperLeg_L": (-50 * max(0.0, -a) * k - 6, 0, 0), "UpperLeg_R": (-50 * max(0.0, a) * k - 6, 0, 0), "LowerLeg_L": (60 * max(0.0, -a) * k, 0, 0),
                "LowerLeg_R": (60 * max(0.0, a) * k, 0, 0), "Hips": (10 * k, 0, 0), "Head": (-14 * k, 0, 0), "_hip": (0, 0.32 * up, 0.01)}
    clip("Ladder climb", 3.6, climb, lambda t: face("eyes_up", "brows_normal", "mouth_grit"), lambda t: {"ladder"})

    # 7. Pole slide ---------------------------------------------------------------------------------
    def pole(t):
        k = env(t, 0.0, 2.6, 0.2)
        drop = ease(t, 0.3, 1.9)
        land = env(t, 1.8, 2.5, 0.12)
        return {"UpperArm_L": (-62 * k, 0, 6 - 24 * k), "UpperArm_R": (-62 * k, 0, -6 + 24 * k), "LowerArm_L": (-14 - 56 * k, 0, 0), "LowerArm_R": (-14 - 56 * k, 0, 0),
                "UpperLeg_L": (-30 * k - 30 * land, 0, 4 * k), "UpperLeg_R": (-30 * k - 30 * land, 0, -4 * k), "LowerLeg_L": (40 * k + 50 * land, 0, 0), "LowerLeg_R": (40 * k + 50 * land, 0, 0),
                "Head": (-8 * k, 0, 0), "Hips": (-6 * k + 10 * land, 0, 0), "_hip": (0, 0.55 * (1 - drop) * k - 0.08 * land, 0.0)}
    clip("Pole slide", 2.6, pole, lambda t: face("eyes_wide" if t < 1.8 else "eyes_shut", "brows_raised", "mouth_o" if t < 1.8 else "mouth_grin"), lambda t: {"pole"})

    # 8. Axe swing --------------------------------------------------------------------------------------
    def axe(t):
        k = env(t, 0.0, 2.4, 0.2)
        wind = env(t, 0.1, 0.9, 0.25)
        hit = env(t, 0.85, 1.5, 0.1)
        ua = (-170 * wind) * (1 - ease(t, 0.8, 1.0)) + (-80 * hit) * ease(t, 0.8, 1.0) - 0 * k
        la = -14 - 40 * wind * (1 - ease(t, 0.8, 1.0)) - 10 * hit
        return {"UpperArm_R": (ua, 0, -6 + 8 * wind), "LowerArm_R": (la, 0, 0), "UpperArm_L": (ua * 0.9, 0, 6 - 8 * wind), "LowerArm_L": (la, 0, 0),
                "Hips": (-12 * wind + 26 * hit * ease(t, 0.8, 1.0), 0, 0), "Head": (-6 * wind + 12 * hit, 0, 0), "UpperLeg_L": (-10 * hit, 0, 0), "LowerLeg_L": (10 * hit, 0, 0),
                "UpperLeg_R": (12 * hit, 0, 0)}
    clip("Axe swing", 2.4, axe, lambda t: face("eyes_squint", "brows_angry", "mouth_grit" if t < 0.9 else "mouth_open"), lambda t: {"axe"})

    # 9. Door breach: a boot to the door, which flies open ---------------------------------------
    def breach(t):
        coil = env(t, 0.1, 0.8, 0.2)
        kick = env(t, 0.7, 1.4, 0.1)
        rec = env(t, 1.3, 2.4, 0.3)
        return {"UpperLeg_R": (-30 * coil - 70 * kick, 0, 0), "LowerLeg_R": (70 * coil - 55 * kick, 0, 0), "Hips": (-10 * coil + 4 * kick + 6 * rec, 0, 0),
                "UpperArm_L": (-30 * kick, 0, 6 + 40 * kick), "UpperArm_R": (-30 * kick, 0, -6 - 40 * kick), "LowerArm_L": (-14 - 30 * coil, 0, 0), "LowerArm_R": (-14 - 30 * coil, 0, 0),
                "Head": (-4 * kick, 0, 0), "_hip": (0, 0, -0.06 * coil + 0.05 * kick)}
    clip("Door breach", 2.6, breach, lambda t: face("eyes_wide" if 0.7 < t < 1.4 else "eyes_squint", "brows_angry", "mouth_open" if 0.7 < t < 1.2 else "mouth_grit"),
         lambda t: {"door0"} if t < 0.95 else ({"door1"} if t < 2.2 else ()))

    # 10. Coil the hose ------------------------------------------------------------------------------
    def coilp(t):
        k = env(t, 0.0, 3.0, 0.3)
        c = osc(t, 0.8, 1.0)
        return {"UpperArm_L": (-48 * k + 12 * c * k, 0, 6 - 6 * k), "UpperArm_R": (-48 * k - 12 * c * k, 0, -6 + 6 * k), "LowerArm_L": (-14 - 58 * k + 16 * c * k, 0, 0),
                "LowerArm_R": (-14 - 58 * k - 16 * c * k, 0, 0), "Hips": (14 * k, osc(t, 1.6, 4) * k, 0), "Head": (14 * k, osc(t, 1.6, 6) * k, 0)}
    clip("Coil the hose", 3.0, coilp, lambda t: face("eyes_open", "brows_normal", "mouth_smirk"), lambda t: {"hoseloop"})

    # 11. Pull the line: hand over hand, leaning back --------------------------------------------
    def pull(t):
        k = env(t, 0.0, 3.0, 0.3)
        a = osc(t, 0.8, 1.0)
        return {"UpperArm_L": (-70 * k + 24 * a * k, 0, 6 - 8 * k), "UpperArm_R": (-70 * k - 24 * a * k, 0, -6 + 8 * k), "LowerArm_L": (-14 - 36 * k - 28 * a * k, 0, 0),
                "LowerArm_R": (-14 - 36 * k + 28 * a * k, 0, 0), "Hips": (-14 * k, 0, 0), "Head": (6 * k, 0, 0), "UpperLeg_L": (-26 * k, 0, 6 * k), "UpperLeg_R": (22 * k, 0, -6 * k),
                "LowerLeg_L": (24 * k, 0, 0), "_hip": (0, -0.05 * k, -0.05 * k)}
    clip("Pull the line", 3.0, pull, lambda t: face("eyes_squint", "brows_angry", "mouth_grit"), lambda t: {"hoseline"})

    # 12. Hydrant wrench ---------------------------------------------------------------------------------
    def wrench(t):
        k = env(t, 0.0, 3.0, 0.3)
        s = osc(t, 1.0, 28) * k
        return {"UpperArm_R": (-62 * k + s * 0.4, 0, -6 + 14 * k), "LowerArm_R": (-14 - 34 * k + s, 0, 0), "UpperArm_L": (-40 * k, 0, 6 - 10 * k), "LowerArm_L": (-14 - 40 * k, 0, 0),
                "Hips": (34 * k, 0, 0), "Head": (-24 * k, 0, 0), "UpperLeg_L": (-30 * k, 0, 0), "UpperLeg_R": (-30 * k, 0, 0), "LowerLeg_L": (46 * k, 0, 0), "LowerLeg_R": (46 * k, 0, 0),
                "_hip": (0, -0.14 * k, 0.06 * k)}
    clip("Hydrant wrench", 3.0, wrench, lambda t: face("eyes_squint", "brows_angry", "mouth_grit"), lambda t: {"hydrant", "wrench"})

    # 13. Radio check ----------------------------------------------------------------------------------------
    def radio(t):
        k = env(t, 0.0, 2.6, 0.3)
        return {"UpperArm_R": (-60 * k, 0, -6 - 22 * k), "LowerArm_R": (-14 - 108 * k, 0, 0), "Head": (0, 10 * k, -6 * k), "Hips": (0, 0, 2 * k),
                "UpperArm_L": (4, 0, 6 + 4 * k)}
    clip("Radio check", 2.6, radio, lambda t: face("eyes_open" if (t % 1.3) < 1.1 else "eyes_squint", "brows_normal",
                                                    ("mouth_open" if (t % 0.3) < 0.15 else "mouth_flat") if 0.4 < t < 2.2 else "mouth_flat"), lambda t: {"radio"})

    # 14. Point and shout ---------------------------------------------------------------------------------------
    def point(t):
        k = env(t, 0.0, 2.2, 0.25)
        return {"UpperArm_R": (-90 * k, 0, -6 - 40 * k), "LowerArm_R": (-14, 0, 0), "UpperArm_L": (-120 * k, 0, 6 + 10 * k), "LowerArm_L": (-14 - 100 * k, 0, 0),
                "Head": (-4 * k, -24 * k, 0), "Hips": (0, -14 * k, 0), "UpperLeg_L": (-10 * k, 0, 0), "LowerLeg_L": (10 * k, 0, 0)}
    clip("Point and shout", 2.2, point, lambda t: face("eyes_wide", "brows_angry", "mouth_open" if (t % 0.4) < 0.25 else "mouth_o"), lambda t: {"hand_point"} if t > 0.25 else ())

    # 15. All clear: two flat hands sweep out from crossed ------------------------------------------
    def clear(t):
        a = env(t, 0.0, 0.8, 0.3)
        b = ease(t, 0.7, 1.4)
        k = env(t, 0.0, 2.4, 0.3)
        return {"UpperArm_L": (-52 * k, 0, 6 - 30 * a * (1 - b) + 54 * b * k), "UpperArm_R": (-52 * k, 0, -6 + 30 * a * (1 - b) - 54 * b * k),
                "LowerArm_L": (-14 - 40 * k, 0, 0), "LowerArm_R": (-14 - 40 * k, 0, 0), "Head": (0, osc(t, 1.6, 8) * k, 0)}
    clip("All clear", 2.4, clear, lambda t: face("eyes_open", "brows_normal", "mouth_smirk"), lambda t: {"hand_palm"})

    # 16. Thumbs up ----------------------------------------------------------------------------------------
    def thumb(t):
        k = env(t, 0.0, 2.0, 0.25)
        bob = osc(t, 0.5, 6) * env(t, 0.5, 1.7, 0.15)
        return {"UpperArm_R": (-62 * k + bob, 0, -6 - 8 * k), "LowerArm_R": (-14 - 68 * k, 0, 0), "Head": (0, 0, -6 * k), "Hips": (0, 0, 2 * k),
                "UpperArm_L": (4, 0, 6 + 2 * k)}
    clip("Thumbs up", 2.0, thumb, lambda t: face("eyes_shut" if 0.9 < t < 1.2 else "eyes_open", "brows_raised", "mouth_grin"), lambda t: {"hand_thumb"} if t > 0.2 else ())

    # 17. Flex: a double biceps, chest out ----------------------------------------------------------------
    def flex(t):
        k = env(t, 0.0, 2.4, 0.3)
        p = osc(t, 0.4, 2) * env(t, 0.6, 2.0, 0.2)
        return {"UpperArm_L": (-20 * k, 0, 6 + 74 * k), "UpperArm_R": (-20 * k, 0, -6 - 74 * k), "LowerArm_L": (-14 - 94 * k + p * 3, 0, 0), "LowerArm_R": (-14 - 94 * k + p * 3, 0, 0),
                "Hips": (-4 * k, 0, 0), "Head": (-4 * k, 0, 0), "UpperLeg_L": (0, 0, 8 * k), "UpperLeg_R": (0, 0, -8 * k), "_hip": (0, -0.015 * k, 0)}
    clip("Flex", 2.4, flex, lambda t: face("eyes_squint", "brows_angry", "mouth_grit" if t < 1.6 else "mouth_grin"))

    # 18. Fist pump --------------------------------------------------------------------------------------------
    def fist(t):
        k = env(t, 0.0, 1.8, 0.2)
        p = abs(osc(t, 0.7, 1.0)) * env(t, 0.2, 1.6, 0.15)
        return {"UpperArm_R": (-130 * k - 24 * p, 0, -6 - 10 * k), "LowerArm_R": (-14 - 40 * k, 0, 0), "Hips": (-4 * p, 0, 0), "Head": (-8 * k, 0, 0),
                "UpperLeg_L": (-8 * p, 0, 0), "UpperLeg_R": (4 * p, 0, 0), "_hip": (0, 0.03 * p, 0), "UpperArm_L": (4, 0, 6 + 8 * k)}
    clip("Fist pump", 1.8, fist, lambda t: face("eyes_shut" if (t % 0.7) > 0.5 else "eyes_open", "brows_raised", "mouth_open" if (t % 0.7) > 0.5 else "mouth_grin"))

    # 19. Wipe brow ----------------------------------------------------------------------------------------------
    def wipe(t):
        k = env(t, 0.0, 2.6, 0.3)
        w = osc(t, 0.9, 1.0) * env(t, 0.5, 2.2, 0.2)
        return {"UpperArm_R": (-60 * k, 0, -6 - 40 * k + 6 * w), "LowerArm_R": (-14 - 112 * k + 8 * w, 0, 0), "Hips": (10 * k, 0, 0), "Head": (14 * k, 4 * w, 0),
                "UpperArm_L": (-10 * k, 0, 6 + 8 * k), "UpperLeg_L": (-6 * k, 0, 0), "LowerLeg_L": (8 * k, 0, 0)}
    clip("Wipe brow", 2.6, wipe, lambda t: face("eyes_shut" if 0.3 < t < 2.2 else "eyes_open", "brows_worried", "mouth_pout" if t < 2.2 else "mouth_smirk"))

    # 20. Look around: a hand over the eyes ------------------------------------------------------------------
    def look(t):
        k = env(t, 0.0, 3.0, 0.3)
        return {"UpperArm_R": (-62 * k, 0, -6 - 30 * k), "LowerArm_R": (-14 - 112 * k, 0, 0), "Head": (-4 * k, osc(t, 3.0, 44) * k, 0), "Hips": (0, osc(t, 3.0, 14) * k, 0),
                "UpperArm_L": (4, 0, 6 + 4 * k)}
    clip("Look around", 3.0, look, lambda t: face("eyes_left" if int(t / 0.8) % 2 == 0 else "eyes_right", "brows_normal", "mouth_flat"), lambda t: {"hand_palm"})

    # 21. Sound the alarm: pulling a bell cord ---------------------------------------------------------------
    def alarm(t):
        k = env(t, 0.0, 2.8, 0.25)
        pull_ = abs(osc(t, 0.8, 1.0)) * env(t, 0.3, 2.6, 0.15)
        return {"UpperArm_L": (-165 * k + 40 * pull_, 0, 6 + 4 * k), "LowerArm_L": (-14 - 10 * k + 40 * pull_, 0, 0), "UpperArm_R": (-60 * k, 0, -6 - 20 * k - 10 * pull_),
                "LowerArm_R": (-14 - 40 * k, 0, 0), "Head": (-14 * k, 0, 0), "Hips": (3 * pull_, 0, 0), "_hip": (0, -0.03 * pull_, 0)}
    clip("Sound the alarm", 2.8, alarm, lambda t: face("eyes_wide", "brows_raised", "mouth_open"), lambda t: {"bell1"} if int(t / 0.4) % 2 else {"bell0"})

    # 22. Cheer -------------------------------------------------------------------------------------------------------
    def cheer(t):
        k = env(t, 0.0, 2.2, 0.2)
        hop = abs(osc(t, 0.6, 1.0)) * k
        w = osc(t, 0.6, 14) * k
        return {"UpperArm_L": (-20 * k, 0, 6 + 150 * k + w), "UpperArm_R": (-20 * k, 0, -6 - 150 * k + w), "LowerArm_L": (-14 - 16 * k, 0, 0), "LowerArm_R": (-14 - 16 * k, 0, 0),
                "Head": (-12 * k, 0, 0), "_hip": (0, 0.1 * hop, 0), "UpperLeg_L": (-10 * hop, 0, 0), "UpperLeg_R": (-10 * hop, 0, 0), "LowerLeg_L": (14 * hop, 0, 0), "LowerLeg_R": (14 * hop, 0, 0)}
    clip("Cheer", 2.2, cheer, lambda t: face("eyes_shut", "brows_raised", "mouth_open" if (t % 0.6) < 0.35 else "mouth_grin"))

    # 23. Hero stance: fists on hips, chest out, the halo and its aura ------------------------------------
    def hero(t):
        k = env(t, 0.0, 3.4, 0.35)
        s = osc(t, 2.0, 1.5) * k
        return {"UpperArm_L": (6 * k, 0, 6 + 28 * k), "UpperArm_R": (6 * k, 0, -6 - 28 * k), "LowerArm_L": (-14 - 46 * k, 0, 0), "LowerArm_R": (-14 - 46 * k, 0, 0),
                "Head": (-6 * k + s, 0, 0), "Hips": (-3 * k, osc(t, 3.0, 4) * k, 0), "UpperLeg_L": (0, 0, 7 * k), "UpperLeg_R": (0, 0, -7 * k), "_hip": (0, -0.01 * k + 0.006 * s, 0)}
    clip("Hero stance", 3.4, hero, lambda t: face("eyes_open", "brows_raised", "mouth_smirk"),
         lambda t: {f"halo{int(t / 0.12) % 4}", f"aura{int(t / 0.35) % 2}"})

    # 24. Victory dance: a two-step with a pointing arm, the halo shining ---------------------------------
    def dance(t):
        k = env(t, 0.0, 4.0, 0.3)
        b = osc(t, 0.5, 1.0)
        c = osc(t, 0.5, 1.0, 0.25)
        return {"UpperArm_R": (-30 * k, 0, -6 - 130 * max(0.0, b) * k), "UpperArm_L": (-30 * k, 0, 6 + 130 * max(0.0, -b) * k), "LowerArm_R": (-14 - 20 * k, 0, 0),
                "LowerArm_L": (-14 - 20 * k, 0, 0), "Hips": (0, 12 * b * k, 6 * c * k), "Head": (-6 * k, -10 * b * k, 0),
                "UpperLeg_L": (-30 * max(0.0, -c) * k, 0, 0), "LowerLeg_L": (40 * max(0.0, -c) * k, 0, 0), "UpperLeg_R": (-30 * max(0.0, c) * k, 0, 0),
                "LowerLeg_R": (40 * max(0.0, c) * k, 0, 0), "_hip": (0, 0.05 * abs(c) * k, 0)}
    clip("Victory dance", 4.0, dance, lambda t: face("eyes_shut" if (t % 1.0) > 0.7 else "eyes_open", "brows_raised", "mouth_grin" if (t % 0.5) > 0.25 else "mouth_open"),
         lambda t: {f"halo{int(t / 0.12) % 4}", f"aura{int(t / 0.25) % 2}"})

    # 25. Christmas: the present on one finger, spinning like a basketball; else: the hose carry -------------
    if xmas:
        def present(t):
            k = env(t, 0.0, 3.6, 0.35)
            w = osc(t, 1.2, 5) * k
            return {"UpperArm_R": (-150 * k + w, 0, -6 - 4 * k), "LowerArm_R": (-14 - 26 * k, 0, 0), "UpperArm_L": (-18 * k, 0, 6 + 30 * k), "LowerArm_L": (-14 - 30 * k, 0, 0),
                    "Head": (-18 * k, 0, 0), "Hips": (-2 * k, osc(t, 2.4, 5) * k, 0), "UpperLeg_L": (0, 0, 4 * k), "UpperLeg_R": (0, 0, -4 * k)}
        clip("Present spin", 3.6, present, lambda t: face("eyes_up" if (t % 1.6) < 0.8 else "eyes_open", "brows_raised", "mouth_grin"),
             lambda t: {f"present{int(t / 0.05) % 6}", "hand_point"} if 0.35 < t < 3.3 else {"hand_point"})
    else:
        def carry(t):
            k = env(t, 0.0, 3.0, 0.3)
            s = osc(t, 0.8, 1.0)
            return {"UpperArm_L": (-60 * k, 0, 6 + 6 * k), "LowerArm_L": (-14 - 100 * k, 0, 0), "UpperArm_R": (-30 * s * k, 0, -6), "LowerArm_R": (-14 - 12 * k, 0, 0),
                    "UpperLeg_L": (-34 * s * k, 0, 0), "UpperLeg_R": (34 * s * k, 0, 0), "LowerLeg_L": (30 * max(0.0, s) * k, 0, 0), "LowerLeg_R": (30 * max(0.0, -s) * k, 0, 0),
                    "Hips": (4 * k, osc(t, 0.8, 4) * k, osc(t, 0.8, 3) * k), "_hip": (0, abs(osc(t, 0.4, 0.02)) * k, 0)}
        clip("Hose carry", 3.0, carry, lambda t: face("eyes_open", "brows_normal", "mouth_smirk"), lambda t: {"shoulder_coil"})
    return C
