#!/usr/bin/env python3
"""Lanternford: the walled city that is the first place on the planet Home (it took the yard's place).

A square city 1 km across (4080 blocks, a quarter of a metre each), laid out the way Smaug's
New Darkhaven is (a walled rectangle, a ring road inside the wall, an inner ring of four streets,
an avenue north to south crossing a street east to west at a central square, a cathedral, a
castle, guild halls, a street of shops, a thieves' alley, an academy for newcomers, an inn and a
tavern, gates out to the land round it, and a harbour). Every name here is Lanternford's own.

    Lantern Square        (0, 0)          where you come down from the station: the Station
                                          Gate (the doorway up to orbit), four fountains, lamps
    Spire Avenue          north-south     through the square, from the Crown Gate to the
                                          Barrow Gate
    Sunrise Street        east-west       through the square, from the Greenwood Gate to the
                                          Crossroads Gate
    Oath Street, Verdict Street, Kestrel Row, Harrier Row
                                          the inner ring, 256 m out from the square
    The Ringway           inside the wall
    Cathedral of the Dawn north-west      the temple and its grave garden
    The Barrow Stone      (-176, -176)    the Crypt's gate, in the square's north-west lawn
    Warden's Keep         north-east      the castle
    Academy of First Steps east           the newcomers' hall, beside Sunrise Street
    The Tipsy Kettle, The Sleeping Gull, the Moot Hall
                          south-west      the tavern, the inn and the town hall
    Copper Street         south           sixteen shops
    Cutpurse Lane         south-west      the Quickhands' alley
    Eight guild halls     round the inner ring
    The Harbour           north-east      a basin behind the Sea Arch, piers, boats, a lighthouse
    Homes                 everywhere else houses round courtyards, on streets 64 m apart

    python3 tools/assets/build_city.py      # writes data/levels/lanternford.json

Then `cargo run -p vox-convert -- --all` makes data/worlds/lanternford, the place home's
world.ron sets into tile (39, 154).

Coordinates are blocks, a quarter of a metre each (this file is drawn at the final scale, not
rescaled): x east, z south (-z is north), y up. The ground's top is y -1, so you stand at y 0.
The planet's ground under the city is flattened to its floor (home's world.ron: `floor: -1`), and
the city lays its paving, lawns and the harbour's water on that. A place cannot dig, so the harbour
is a walled basin at street level, its water 0.75 m deep. The output is deterministic: a fixed seed
and a fixed order.

Scale: a block is 0.25 m and the city's people stand 1.65 to 1.85 m (7 blocks). Doors are 2.25 m
(houses) to 3 m (halls), a storey is 3 m, counters and bars are 1 m, tables 0.75 m, seats and beds
0.5 m, steps 0.5 m (a walker steps up 0.525 m).
Internally every box here is half-open, [lo, hi), and it is written inclusive, as the level format
has it.
"""
import json
import math
import random
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "data" / "levels" / "lanternford.json"

RNG = random.Random(20261231)

# ---------------------------------------------------------------- the plan's numbers

HALF = 2040            # the wall's outer face: the city is [-HALF, HALF) each way
WALL = 8               # the wall's thickness
WALL_H = 48            # the wall's height above the ground (12 m)
RING_W = 24            # the Ringway inside the wall
INNER = HALF - WALL    # the wall's inner face
CELL = 256             # streets every 64 m: line k is at k * CELL
GROUND = -8            # the lowest block the city lays
TOP = -1               # the ground's top
SQUARE = 96            # Lantern Square is [-SQUARE, SQUARE) each way

# the main streets: a line's position and its width
AVENUE_W = 24
INNER_LINE = 4 * CELL  # the inner ring's lines, at +-1024
INNER_W = 20
MINOR_W = 12

BOXES = []


def emit(block, x0, y0, z0, x1, y1, z1, **extra):
    """One box in the file: half-open [x0, x1) etc., written inclusive. A plain box too big for the
    format is cut up (see `box`)."""
    if x1 <= x0 or y1 <= y0 or z1 <= z0:
        return
    if not extra and math.dist((x0, y0, z0), (x1, y1, z1)) >= 790:
        box(block, x0, y0, z0, x1, y1, z1)
        return
    b = {"block": block, "from": [x0, y0, z0], "to": [x1 - 1, y1 - 1, z1 - 1]}
    b.update(extra)
    BOXES.append(b)


def _write(block, x0, y0, z0, x1, y1, z1, **extra):
    b = {"block": block, "from": [x0, y0, z0], "to": [x1 - 1, y1 - 1, z1 - 1]}
    b.update(extra)
    BOXES.append(b)


def box(block, x0, y0, z0, x1, y1, z1, **extra):
    """A box of any size, cut into pieces the level format takes (at most 200 m corner to corner):
    at most 384 blocks along x and z and 256 up. A hollow or round box is not cut, so it must
    be under that limit itself."""
    x0, x1 = sorted((x0, x1))
    y0, y1 = sorted((y0, y1))
    z0, z1 = sorted((z0, z1))
    if extra:
        assert math.dist((x0, y0, z0), (x1, y1, z1)) < 790, (block, x0, y0, z0, x1, y1, z1)
        _write(block, x0, y0, z0, x1, y1, z1, **extra)
        return
    S, SY = 384, 256
    for xa in range(x0, x1, S):
        for za in range(z0, z1, S):
            for ya in range(y0, y1, SY):
                _write(block, xa, ya, za, min(xa + S, x1), min(ya + SY, y1), min(za + S, z1))


def ring(block, x0, y0, z0, x1, y1, z1, thick=1):
    """The four walls of a box with no top or bottom: a garden wall, a fence, a basin's rim."""
    t = thick
    box(block, x0, y0, z0, x1, y1, z0 + t)
    box(block, x0, y0, z1 - t, x1, y1, z1)
    box(block, x0, y0, z0 + t, x0 + t, y1, z1 - t)
    box(block, x1 - t, y0, z0 + t, x1, y1, z1 - t)


def air(x0, y0, z0, x1, y1, z1):
    box("air", x0, y0, z0, x1, y1, z1)


def pick(seq):
    return seq[RNG.randrange(len(seq))]


# ---------------------------------------------------------------- claims: which cell holds what

# cells are [i * CELL, (i + 1) * CELL) on x (and j on z), i from -8 to 7; the outermost ones meet
# the Ringway and the wall
CELLS = range(-8, 8)
CLAIM = {}  # (i, j) -> name


def claim(name, i0, i1, j0, j1):
    for i in range(i0, i1 + 1):
        for j in range(j0, j1 + 1):
            assert (i, j) not in CLAIM, (name, i, j, CLAIM.get((i, j)))
            CLAIM[(i, j)] = name


claim("square", -1, 0, -1, 0)
claim("cathedral", -3, -2, -3, -2)
claim("keep", 1, 2, -3, -2)
# the Academy, the inn and tavern and Copper Street's shops stand on the landing tile (the 256 m
# round the square, cells -2 to 1), so the folk who deal in coins share one trigger's purses
claim("academy", 1, 1, 0, 0)
claim("hostelry", -2, -2, 0, 0)
claim("market", -2, 1, 1, 1)
claim("harbour", 5, 7, -8, -6)
claim("park_w", -6, -5, -6, -5)
claim("park_e", 4, 5, 4, 5)
claim("practice", 2, 2, 0, 0)
GUILDS = [
    # (claim, cell, name, block, banner cloth)
    ("guild_light", (-4, -4), "Hall of the Lightkeepers", "marble", "cloth_yellow"),
    ("guild_shadow", (3, -4), "Hall of the Shadowmenders", "smooth_basalt", "cloth_purple"),
    ("guild_grove", (-4, 3), "Hall of the Grovekeepers", "moss_stone_bricks", "cloth_green"),
    ("guild_shield", (3, 3), "Hall of the Shieldbearers", "stone_bricks", "cloth_red"),
    ("guild_way", (-4, -1), "Hall of the Wayfinders", "spruce_planks", "cloth_lime"),
    ("guild_rune", (3, -1), "Hall of the Runewrights", "etched_stone", "cloth_blue"),
    ("guild_quick", (-2, 3), "Hall of the Quickhands", "worn_stone_bricks", "cloth_black"),
    ("guild_star", (0, -4), "Hall of the Stargazers", "limestone", "cloth_light_blue"),
]
for g, (i, j), *_ in GUILDS:
    claim(g, i, i, j, j)


def cell_rect(i, j):
    return i * CELL, (i + 1) * CELL, j * CELL, (j + 1) * CELL


def claim_rect(name):
    cells = [k for k, v in CLAIM.items() if v == name]
    i0, i1 = min(c[0] for c in cells), max(c[0] for c in cells)
    j0, j1 = min(c[1] for c in cells), max(c[1] for c in cells)
    return i0 * CELL, (i1 + 1) * CELL, j0 * CELL, (j1 + 1) * CELL


def line_width(k):
    """The width of street line k (at k * CELL), or 0 where there is none (past the inner ring's
    wall, the Ringway takes over)."""
    if k == 0:
        return AVENUE_W
    if abs(k) == 4:
        return INNER_W
    if abs(k) >= 8:
        return 0
    return MINOR_W


def usable(i, j):
    """A cell's ground between its streets (and inside the Ringway)."""
    x0, x1, z0, z1 = cell_rect(i, j)
    x0 = max(x0 + (line_width(i) + 1) // 2, -INNER + RING_W)
    x1 = min(x1 - (line_width(i + 1) + 1) // 2, INNER - RING_W)
    z0 = max(z0 + (line_width(j) + 1) // 2, -INNER + RING_W)
    z1 = min(z1 - (line_width(j + 1) + 1) // 2, INNER - RING_W)
    return x0, x1, z0, z1


# ---------------------------------------------------------------- ground, wall and streets

HARBOUR_BASIN = (1296, INNER + WALL, -INNER - WALL, -1560)  # x0, x1, z0, z1: through the Sea Arch
BASIN_Y = TOP      # the basin's water lies on the ground, 3 blocks (0.75 m) deep
BASIN_TOP = TOP + 3
QUAY = TOP + 4     # the quay's top: a block above the water


def ground():
    # everything but the basin: grass on the flattened ground
    bx0, bx1, bz0, bz1 = HARBOUR_BASIN
    for (x0, x1, z0, z1) in [
        (-HALF, HALF, -HALF, bz0),
        (-HALF, HALF, bz1, HALF),
        (-HALF, bx0, bz0, bz1),
        (bx1, HALF, bz0, bz1),
    ]:
        box("grass", x0, TOP, z0, x1, TOP + 1, z1)
    # the basin: a quay wall of stone round it, a sand bed, water on it
    box("stone_bricks", bx0 - 4, TOP, bz0, bx0, QUAY, bz1)
    box("stone_bricks", bx0 - 4, TOP, bz1, bx1, QUAY, bz1 + 4)
    box("sand", bx0, TOP, bz0, bx1, TOP + 1, bz1)
    box("water", bx0, BASIN_Y + 1, bz0, bx1, BASIN_TOP, bz1)


def pave(block, x0, x1, z0, z1, edge=None):
    box(block, x0, TOP, z0, x1, TOP + 1, z1)
    if edge:
        # a kerb of another stone on the long sides
        if x1 - x0 >= z1 - z0:
            box(edge, x0, TOP, z0, x1, TOP + 1, z0 + 1)
            box(edge, x0, TOP, z1 - 1, x1, TOP + 1, z1)
        else:
            box(edge, x0, TOP, z0, x0 + 1, TOP + 1, z1)
            box(edge, x1 - 1, TOP, z0, x1, TOP + 1, z1)


def street_block(k):
    if k == 0:
        return "cobblestone", "polished_stone"
    if abs(k) == 4:
        return "cobblestone", "stone_bricks"
    return "gravel", "cobblestone"


def same_claim(a, b):
    return a in CLAIM and b in CLAIM and CLAIM[a] == CLAIM[b]


def in_basin(x0, x1, z0, z1):
    bx0, bx1, bz0, bz1 = HARBOUR_BASIN
    return x0 < bx1 and x1 > bx0 - 4 and z0 < bz1 + 4 and z1 > bz0


def streets():
    lo, hi = -INNER + RING_W, INNER - RING_W
    # lines of x (running north-south)
    for k in range(-7, 8):
        w = line_width(k)
        x0, x1 = k * CELL - w // 2, k * CELL + (w + 1) // 2
        block, edge = street_block(k)
        for j in CELLS:
            if same_claim((k - 1, j), (k, j)):
                continue
            z0, z1 = max(j * CELL - (MINOR_W + 1) // 2, lo), min((j + 1) * CELL + (MINOR_W + 1) // 2, hi)
            if z1 <= z0 or in_basin(x0, x1, z0, z1):
                continue
            pave(block, x0, x1, z0, z1, edge)
    # lines of z (running east-west)
    for k in range(-7, 8):
        w = line_width(k)
        z0, z1 = k * CELL - w // 2, k * CELL + (w + 1) // 2
        block, edge = street_block(k)
        for i in CELLS:
            if same_claim((i, k - 1), (i, k)):
                continue
            x0, x1 = max(i * CELL - (MINOR_W + 1) // 2, lo), min((i + 1) * CELL + (MINOR_W + 1) // 2, hi)
            if x1 <= x0 or in_basin(x0, x1, z0, z1):
                continue
            pave(block, x0, x1, z0, z1, edge)
    # the main lines go on through their claims (the avenue and Sunrise Street through the square)
    pave("cobblestone", -AVENUE_W // 2, AVENUE_W // 2, lo, hi, "polished_stone")
    pave("cobblestone", lo, hi, -AVENUE_W // 2, AVENUE_W // 2, "polished_stone")
    # the Ringway, a band of cobblestone inside the wall
    r0, r1 = -INNER, INNER
    for (x0, x1, z0, z1) in [
        (r0, r1, r0, r0 + RING_W),
        (r0, r1, r1 - RING_W, r1),
        (r0, r0 + RING_W, r0 + RING_W, r1 - RING_W),
        (r1 - RING_W, r1, r0 + RING_W, r1 - RING_W),
    ]:
        for (a0, a1, c0, c1) in split_out_basin(x0, x1, z0, z1):
            pave("cobblestone", a0, a1, c0, c1)


def split_out_basin(x0, x1, z0, z1):
    """The rectangle, less the harbour basin and its quay (the basin is a rectangle in one corner)."""
    bx0, bx1, bz0, bz1 = HARBOUR_BASIN
    bx0 -= 4
    bz1 += 4
    if not (x0 < bx1 and x1 > bx0 and z0 < bz1 and z1 > bz0):
        return [(x0, x1, z0, z1)]
    out = []
    if x0 < bx0:
        out.append((x0, min(x1, bx0), z0, z1))
    if z1 > bz1:
        out.append((max(x0, bx0), x1, max(z0, bz1), z1))
    return [r for r in out if r[1] > r[0] and r[3] > r[2]]


GATES = {
    # name: (side, along): the gate's centre on its wall
    "Crown Gate": ("n", 0),
    "Barrow Gate": ("s", 0),
    "Greenwood Gate": ("w", 0),
    "Crossroads Gate": ("e", 0),
}
GATE_W = 40
GATE_H = 56
SEA_ARCH = (1520, 1744)  # x range of the arch over the harbour's way out, in the north wall


def wall_segment(x0, x1, z0, z1):
    box("stone_bricks", x0, GROUND, z0, x1, WALL_H, z1)


def walls():
    # four sides; gates and the sea arch cut afterwards
    wall_segment(-HALF, HALF, -HALF, -HALF + WALL)            # north
    wall_segment(-HALF, HALF, HALF - WALL, HALF)              # south
    wall_segment(-HALF, -HALF + WALL, -HALF + WALL, HALF - WALL)  # west
    wall_segment(HALF - WALL, HALF, -HALF + WALL, HALF - WALL)    # east
    # a worn top course, and merlons on the outer edge every 8 blocks
    for (x0, x1, z0, z1, along_x, outer) in [
        (-HALF, HALF, -HALF, -HALF + WALL, True, -HALF),
        (-HALF, HALF, HALF - WALL, HALF, True, HALF - 2),
        (-HALF, -HALF + WALL, -HALF, HALF, False, -HALF),
        (HALF - WALL, HALF, -HALF, HALF, False, HALF - 2),
    ]:
        box("worn_stone_bricks", x0, WALL_H - 2, z0, x1, WALL_H, z1)
        if along_x:
            for x in range(x0, x1, 8):
                emit("worn_stone_bricks", x, WALL_H, outer, x + 4, WALL_H + 6, outer + 2)
        else:
            for z in range(z0, z1, 8):
                emit("worn_stone_bricks", outer, WALL_H, z, outer + 2, WALL_H + 6, z + 4)
    # towers: the corners and every 512 blocks along each wall
    spots = set()
    for a in range(-HALF + 24, HALF - 23, 512):
        spots.add((a, -HALF + 20))
        spots.add((a, HALF - 20))
        spots.add((-HALF + 20, a))
        spots.add((HALF - 20, a))
    for c in [(-HALF + 20, -HALF + 20), (HALF - 20, -HALF + 20), (-HALF + 20, HALF - 20), (HALF - 20, HALF - 20)]:
        spots.add(c)
    gate_spots = gate_centres()
    for (cx, cz) in sorted(spots):
        if any(abs(cx - gx) < 120 and abs(cz - gz) < 120 for gx, gz in gate_spots):
            continue
        if SEA_ARCH[0] - 48 < cx < SEA_ARCH[1] + 48 and cz < 0 and abs(cz + HALF) < 40:
            continue
        tower(cx, cz, 40, WALL_H + 28)
    for name, (side, along) in GATES.items():
        gate(name, side, along)
    sea_arch()


def gate_centres():
    out = []
    for side, along in GATES.values():
        if side == "n":
            out.append((along, -HALF + WALL // 2))
        elif side == "s":
            out.append((along, HALF - WALL // 2))
        elif side == "w":
            out.append((-HALF + WALL // 2, along))
        else:
            out.append((HALF - WALL // 2, along))
    return out


def tower(cx, cz, size, height, block="stone_bricks", cap="worn_stone_bricks"):
    h = size // 2
    x0, x1, z0, z1 = cx - h, cx + h, cz - h, cz + h
    box(block, x0, GROUND, z0, x1, height, z1, hollow=True, thick=3)
    # floors inside every 16, a door at the wall walk
    for y in range(16, height - 4, 16):
        box("spruce_planks", x0 + 3, y, z0 + 3, x1 - 3, y + 1, z1 - 3)
    box("worn_stone_bricks", x0 - 2, height, z0 - 2, x1 + 2, height + 2, z1 + 2)
    for x in range(x0 - 2, x1 + 2, 8):
        emit(cap, x, height + 2, z0 - 2, x + 4, height + 8, z0)
        emit(cap, x, height + 2, z1, x + 4, height + 8, z1 + 2)
    for z in range(z0 - 2, z1 + 2, 8):
        emit(cap, x0 - 2, height + 2, z, x0, height + 8, z + 4)
        emit(cap, x1, height + 2, z, x1 + 2, height + 8, z + 4)
    # arrow slits
    for y in range(8, height - 8, 16):
        for (ax0, ax1, az0, az1) in [(cx - 1, cx + 1, z0, z0 + 3), (cx - 1, cx + 1, z1 - 3, z1),
                                     (x0, x0 + 3, cz - 1, cz + 1), (x1 - 3, x1, cz - 1, cz + 1)]:
            air(ax0, y, az0, ax1, y + 6, az1)
    # a lantern on top
    emit("lantern", cx, height + 2, cz, cx + 1, height + 3, cz + 1)


def gate(name, side, along):
    """A gatehouse: two towers either side of an opening through the wall, the portcullis drawn
    up into the arch, lamps, and the road running out."""
    hw = GATE_W // 2
    if side in "ns":
        zw0 = -HALF if side == "n" else HALF - WALL
        zw1 = zw0 + WALL
        air(along - hw, 0, zw0 - 1, along + hw, GATE_H, zw1 + 1)
        # the arch's lintel and the portcullis's teeth showing under it
        box("worn_stone_bricks", along - hw, GATE_H, zw0, along + hw, GATE_H + 4, zw1)
        for x in range(along - hw + 2, along + hw - 1, 4):
            emit("metal", x, GATE_H - 6, zw0 + 3, x + 1, GATE_H, zw0 + 4)
        for cx in (along - hw - 24, along + hw + 24):
            tower(cx, zw0 + WALL // 2, 44, WALL_H + 36)
        pave("cobblestone", along - hw, along + hw, zw0 - 1, zw1 + 1)
        # lamps at the gate's sides, inside
        zi = zw1 + 4 if side == "n" else zw0 - 5
        for x in (along - hw - 3, along + hw + 2):
            lamp_post(x, zi)
    else:
        xw0 = -HALF if side == "w" else HALF - WALL
        xw1 = xw0 + WALL
        air(xw0 - 1, 0, along - hw, xw1 + 1, GATE_H, along + hw)
        box("worn_stone_bricks", xw0, GATE_H, along - hw, xw1, GATE_H + 4, along + hw)
        for z in range(along - hw + 2, along + hw - 1, 4):
            emit("metal", xw0 + 3, GATE_H - 6, z, xw0 + 4, GATE_H, z + 1)
        for cz in (along - hw - 24, along + hw + 24):
            tower(xw0 + WALL // 2, cz, 44, WALL_H + 36)
        pave("cobblestone", xw0 - 1, xw1 + 1, along - hw, along + hw)
        xi = xw1 + 4 if side == "w" else xw0 - 5
        for z in (along - hw - 3, along + hw + 2):
            lamp_post(xi, z)
    GATE_LOG.append(name)


GATE_LOG = []


def sea_arch():
    """The harbour's way out under the north wall: an arch with the portcullis half down over the
    water, and two squat towers."""
    x0, x1 = SEA_ARCH
    air(x0, BASIN_Y + 1, -HALF - 1, x1, 36, -HALF + WALL + 1)
    box("water", x0, BASIN_Y + 1, -HALF, x1, BASIN_TOP, -HALF + WALL)
    box("worn_stone_bricks", x0, 36, -HALF, x1, 40, -HALF + WALL)
    for x in range(x0 + 2, x1 - 1, 6):
        emit("metal", x, 14, -HALF + 3, x + 1, 36, -HALF + 4)
    emit("metal", x0, 14, -HALF + 3, x1, 16, -HALF + 4)
    for cx in (x0 - 26, x1 + 26):
        tower(cx, -HALF + WALL // 2, 48, WALL_H + 24)


# ---------------------------------------------------------------- small things


def lamp_post(x, z, height=14):
    emit("metal", x, 0, z, x + 1, height, z + 1)
    emit("metal", x - 1, height, z - 1, x + 2, height + 1, z + 2)
    emit("lantern", x, height + 1, z, x + 1, height + 2, z + 1)


def tree(x, z, kind=None):
    kind = kind or pick(["oak", "oak", "birch", "spruce", "cherry"])
    h = RNG.randint(16, 26)
    log, leaves = {
        "oak": ("log", "leaves"),
        "birch": ("birch_log", "birch_leaves"),
        "spruce": ("spruce_log", "spruce_leaves"),
        "cherry": ("cherry_log", "cherry_leaves"),
    }[kind]
    emit(log, x - 1, 0, z - 1, x + 1, h, z + 1)
    r = RNG.randint(7, 11)
    if kind == "spruce":
        for k, y in enumerate(range(h // 3, h + 6, 3)):
            rr = max(2, r - k)
            emit(leaves, x - rr, y, z - rr, x + rr, y + 3, z + rr)
    else:
        box(leaves, x - r, h - r // 2, z - r, x + r, h + r, z + r, round=1.05)


def well(x, z):
    ring("cobblestone", x - 4, 0, z - 4, x + 4, 4, z + 4)
    emit("water", x - 3, -3, z - 3, x + 3, 3, z + 3)
    for (px, pz) in [(x - 4, z - 4), (x + 3, z + 3)]:
        emit("log", px, 4, pz, px + 1, 14, pz + 1)
    emit("spruce_planks", x - 5, 14, z - 5, x + 5, 15, z + 5)


def bench(x, z, along_x=True):
    if along_x:
        emit("planks", x, 1, z, x + 8, 2, z + 2)
        emit("log", x, 0, z, x + 1, 1, z + 2)
        emit("log", x + 7, 0, z, x + 8, 1, z + 2)
    else:
        emit("planks", x, 1, z, x + 2, 2, z + 8)
        emit("log", x, 0, z, x + 2, 1, z + 1)
        emit("log", x, 0, z + 7, x + 2, 1, z + 8)


def fountain(cx, cz, r=14):
    ring("polished_stone", cx - r, 0, cz - r, cx + r, 3, cz + r)
    emit("water", cx - r + 1, 0, cz - r + 1, cx + r - 1, 2, cz + r - 1)
    emit("marble", cx - 2, 0, cz - 2, cx + 2, 14, cz + 2)
    emit("marble", cx - 5, 14, cz - 5, cx + 5, 16, cz + 5)
    emit("water", cx - 1, 16, cz - 1, cx + 1, 18, cz + 1)
    emit("lantern", cx, 18, cz, cx + 1, 19, cz + 1)


def crates(x, z, n=3):
    for k in range(n):
        s = RNG.randint(3, 5)
        emit(pick(["planks", "spruce_planks", "straw_bale"]), x + k * 6, 0, z, x + k * 6 + s, s, z + s)


def boat(x, z, length=56, along_x=False):
    """A small sailing boat on the basin: a hull of planks, a mast and a sail."""
    w = 14
    if along_x:
        x0, x1, z0, z1 = x, x + length, z, z + w
    else:
        x0, x1, z0, z1 = x, x + w, z, z + length
    y = BASIN_TOP - 1
    box("spruce_planks", x0 + 2, y - 1, z0 + 2, x1 - 2, y, z1 - 2)
    ring("spruce_planks", x0, y, z0, x1, y + 4, z1)
    emit("planks", x0 + 1, y + 1, z0 + 1, x1 - 1, y + 2, z1 - 1)
    cx, cz = (x0 + x1) // 2, (z0 + z1) // 2
    emit("log", cx, y + 2, cz, cx + 1, y + 44, cz + 1)
    if along_x:
        emit("cloth_white", cx - 16, y + 12, cz + 1, cx + 16, y + 40, cz + 2)
    else:
        emit("cloth_white", cx + 1, y + 12, cz - 16, cx + 2, y + 40, cz + 16)


# ---------------------------------------------------------------- houses

WALLS = ["stucco_white", "stucco_white", "stucco_yellow", "stucco_light_grey", "bricks", "planks",
         "spruce_planks", "stone_bricks", "sandstone_bricks", "limestone", "stucco_brown"]
ROOFS = ["slate", "slate", "spruce_planks", "bricks", "walnut_planks", "red_sandstone", "tuff"]
FRAMES = ["log", "spruce_log", "walnut_log", "stone"]
FLOORS = ["planks", "spruce_planks", "birch_planks", "cherry_planks", "walnut_planks"]
BEDS = ["cloth_red", "cloth_blue", "cloth_green", "cloth_white", "cloth_yellow", "cloth_purple"]


def gable_roof(x0, x1, z0, z1, y, block, ridge_x):
    """A stepped gable roof: layers two blocks high, each two in from the last on the two slopes,
    over-hanging the walls by two. `ridge_x` runs the ridge along x (so the slopes face north and
    south)."""
    k = 0
    while True:
        if ridge_x:
            a0, a1 = z0 - 2 + 2 * k, z1 + 2 - 2 * k
            if a1 - a0 < 2:
                break
            emit(block, x0 - 2, y + 2 * k, a0, x1 + 2, y + 2 * k + 2, a1)
        else:
            a0, a1 = x0 - 2 + 2 * k, x1 + 2 - 2 * k
            if a1 - a0 < 2:
                break
            emit(block, a0, y + 2 * k, z0 - 2, a1, y + 2 * k + 2, z1 + 2)
        k += 1
    return y + 2 * k


def windows(x0, x1, z0, z1, ys, skip=None, glass="glass", t=1):
    """Windows 4 wide, every 12 blocks, on each wall, at each height in `ys` (the sill), through a
    wall `t` thick."""
    for y in ys:
        for x in range(x0 + 8, x1 - 10, 12):
            if not (skip and skip[0] == "z" and skip[1] - 8 <= x <= skip[1] + 8):
                emit(glass, x, y, z0, x + 4, y + 6, z0 + t)
            if not (skip and skip[0] == "z1" and skip[1] - 8 <= x <= skip[1] + 8):
                emit(glass, x, y, z1 - t, x + 4, y + 6, z1)
        for z in range(z0 + 8, z1 - 10, 12):
            if not (skip and skip[0] == "x" and skip[1] - 8 <= z <= skip[1] + 8):
                emit(glass, x0, y, z, x0 + t, y + 6, z + 4)
            if not (skip and skip[0] == "x1" and skip[1] - 8 <= z <= skip[1] + 8):
                emit(glass, x1 - t, y, z, x1, y + 6, z + 4)


def door(face, x0, x1, z0, z1, at, w=6, h=12, frame="log", t=1):
    """A doorway through the wall on `face` ("n", "s", "w", "e"), `t` thick, its left edge at `at`
    along it; a frame round it and a step out."""
    if face in "ns":
        zf = z0 if face == "n" else z1 - t
        air(at, 0, zf, at + w, h, zf + t)
        emit(frame, at - 1, 0, zf, at, h + 1, zf + t)
        emit(frame, at + w, 0, zf, at + w + 1, h + 1, zf + t)
        emit(frame, at - 1, h, zf, at + w + 1, h + 1, zf + t)
        zs = zf - 2 if face == "n" else zf + t
        emit("cobblestone", at - 1, TOP, zs, at + w + 1, TOP + 1, zs + 2)
    else:
        xf = x0 if face == "w" else x1 - t
        air(xf, 0, at, xf + t, h, at + w)
        emit(frame, xf, 0, at - 1, xf + t, h + 1, at)
        emit(frame, xf, 0, at + w, xf + t, h + 1, at + w + 1)
        emit(frame, xf, h, at - 1, xf + t, h + 1, at + w + 1)
        xs = xf - 2 if face == "w" else xf + t
        emit("cobblestone", xs, TOP, at - 1, xs + 2, TOP + 1, at + w + 1)


def house(x0, x1, z0, z1, face):
    """A house filling [x0, x1) x [z0, z1), its door on `face`: walls, a timber frame, windows, one or
    two storeys, a stepped roof, sometimes a chimney, and a few things inside (a bed, a table, a
    lantern, a hearth)."""
    wall = pick(WALLS)
    roofb = pick(ROOFS)
    frame = pick(FRAMES)
    floor = pick(FLOORS)
    storeys = 2 if RNG.random() < 0.45 else 1
    # a storey is 3 m (12 blocks): a character stands 1.75 to 1.85 m (7 to 7.5 blocks), so a room
    # is a little over half as tall again as its people, and the upper floor is 0.25 m thick
    STOREY = 12
    h = STOREY * storeys + 2
    box(wall, x0, TOP, z0, x1, h, z1, hollow=True)
    emit("cobblestone", x0, TOP, z0, x1, TOP + 1, z1)
    emit(floor, x0 + 1, TOP, z0 + 1, x1 - 1, TOP + 1, z1 - 1)
    for (px, pz) in [(x0, z0), (x1 - 1, z0), (x0, z1 - 1), (x1 - 1, z1 - 1)]:
        emit(frame, px, 0, pz, px + 1, h, pz + 1)
    emit(frame, x0, h - 1, z0, x1, h, z0 + 1)
    emit(frame, x0, h - 1, z1 - 1, x1, h, z1)
    if storeys == 2:
        emit(frame, x0, STOREY, z0, x1, STOREY + 1, z0 + 1)
        emit(frame, x0, STOREY, z1 - 1, x1, STOREY + 1, z1)
        # the upper floor, with a hole for a stair of 0.5 m steps (two blocks: a character steps 0.525 m)
        emit(floor, x0 + 1, STOREY, z0 + 1, x1 - 1, STOREY + 1, z1 - 1)
        air(x1 - 6, STOREY, z1 - 10, x1 - 1, STOREY + 1, z1 - 1)
        for k in range(STOREY // 2):
            emit(floor, x1 - 6, 2 * k, z1 - 10 + k, x1 - 1, 2 * k + 1, z1 - 9 + k)
    ys = [4] + ([STOREY + 4] if storeys == 2 else [])
    mid_x, mid_z = (x0 + x1) // 2 - 3, (z0 + z1) // 2 - 3
    skip = {"n": ("z", mid_x), "s": ("z1", mid_x), "w": ("x", mid_z), "e": ("x1", mid_z)}[face]
    windows(x0, x1, z0, z1, ys, skip=skip)
    # a door 2.25 m high (9 blocks): a character's head clears it by 0.4 m
    door(face, x0, x1, z0, z1, mid_x if face in "ns" else mid_z, h=9, frame=frame)
    top = gable_roof(x0, x1, z0, z1, h, roofb, ridge_x=(x1 - x0) >= (z1 - z0))
    if RNG.random() < 0.6:
        cx = x0 + 4 if RNG.random() < 0.5 else x1 - 8
        cz = (z0 + z1) // 2
        emit("bricks", cx, 0, cz - 2, cx + 4, top + 4, cz + 2)
    # inside: a bed, a table with two stools, a lantern on it, a chest (a crate)
    bx = x0 + 2
    bed = pick(BEDS)
    emit("planks", bx, 0, z0 + 2, bx + 6, 1, z0 + 10)
    emit(bed, bx, 1, z0 + 2, bx + 6, 2, z0 + 10)
    emit("cloth_white", bx, 2, z0 + 2, bx + 6, 3, z0 + 4)
    tx, tz = (x0 + x1) // 2 - 3, (z0 + z1) // 2 - 2
    if face not in "ns":
        tx += 6
    emit(floor, tx, 2, tz, tx + 8, 3, tz + 5)
    emit(frame, tx, 0, tz, tx + 1, 2, tz + 1)
    emit(frame, tx + 7, 0, tz + 4, tx + 8, 2, tz + 5)
    emit(frame, tx + 7, 0, tz, tx + 8, 2, tz + 1)
    emit(frame, tx, 0, tz + 4, tx + 1, 2, tz + 5)
    emit("lantern", tx + 4, 3, tz + 2, tx + 5, 4, tz + 3)
    emit("spruce_planks", tx - 4, 0, tz + 1, tx - 1, 2, tz + 4)
    emit("spruce_planks", tx + 9, 0, tz + 1, tx + 12, 2, tz + 4)
    emit("walnut_planks", x1 - 6, 0, z0 + 2, x1 - 2, 3, z0 + 5)


def courtyard(x0, x1, z0, z1):
    """The middle of a block of houses: a garden with a tree or a well and some beds of flowers."""
    emit("grass", x0, TOP, z0, x1, TOP + 1, z1)
    cx, cz = (x0 + x1) // 2, (z0 + z1) // 2
    r = RNG.random()
    if r < 0.4:
        well(cx, cz)
    elif r < 0.8:
        tree(cx, cz)
    else:
        emit("water", cx - 6, TOP - 1, cz - 4, cx + 6, TOP + 1, cz + 4)
    # a low wall of hedges round it
    ring("leaves", x0 + 2, 0, z0 + 2, x1 - 2, 3, z1 - 2)
    air(cx - 2, 0, z0 + 2, cx + 2, 3, z0 + 3)
    air(cx - 2, 0, z1 - 3, cx + 2, 3, z1 - 2)
    # flower beds
    for _ in range(3):
        fx, fz = RNG.randint(x0 + 6, x1 - 10), RNG.randint(z0 + 6, z1 - 10)
        emit(pick(["cloth_red", "cloth_yellow", "cloth_pink", "cloth_purple"]), fx, 0, fz, fx + 4, 1, fz + 2)


def residential(i, j):
    """A city block of houses round a courtyard: a 3 x 3 grid of plots, the eight round the edge
    with doors on their street, the middle a garden."""
    x0, x1, z0, z1 = usable(i, j)
    if x1 - x0 < 60 or z1 - z0 < 60:
        return 0
    if in_basin(x0, x1, z0, z1):
        return 0
    n = 3 if min(x1 - x0, z1 - z0) >= 150 else 2
    xs = [x0 + (x1 - x0) * k // n for k in range(n + 1)]
    zs = [z0 + (z1 - z0) * k // n for k in range(n + 1)]
    built = 0
    for a in range(n):
        for b in range(n):
            px0, px1, pz0, pz1 = xs[a], xs[a + 1], zs[b], zs[b + 1]
            edge = a in (0, n - 1) or b in (0, n - 1)
            if n == 3 and not edge:
                courtyard(px0 + 2, px1 - 2, pz0 + 2, pz1 - 2)
                continue
            # the face toward the street: the nearest outer side
            faces = []
            if b == 0:
                faces.append("n")
            if b == n - 1:
                faces.append("s")
            if a == 0:
                faces.append("w")
            if a == n - 1:
                faces.append("e")
            face = pick(faces)
            pw, pd = px1 - px0, pz1 - pz0
            w = min(pw - 8, RNG.randint(36, 60))
            d = min(pd - 8, RNG.randint(36, 60))
            if w < 24 or d < 24:
                continue
            # set the house against its street, with a front garden of 3
            if face == "n":
                hx0, hz0 = px0 + (pw - w) // 2, pz0 + 3
            elif face == "s":
                hx0, hz0 = px0 + (pw - w) // 2, pz1 - 3 - d
            elif face == "w":
                hx0, hz0 = px0 + 3, pz0 + (pd - d) // 2
            else:
                hx0, hz0 = px1 - 3 - w, pz0 + (pd - d) // 2
            house(hx0, hx0 + w, hz0, hz0 + d, face)
            built += 1
            # a fence-like hedge at the back, a tree sometimes
            if RNG.random() < 0.35:
                tx = RNG.randint(px0 + 6, px1 - 7)
                tz = RNG.randint(pz0 + 6, pz1 - 7)
                if not (hx0 - 12 < tx < hx0 + w + 12 and hz0 - 12 < tz < hz0 + d + 12):
                    tree(tx, tz)
    return built


# ---------------------------------------------------------------- the street furniture


def street_lamps():
    """Lamp posts along the main streets every 48 blocks, and on the minor ones every 96."""
    lo, hi = -INNER + RING_W + 8, INNER - RING_W - 8
    for k in range(-7, 8):
        w = line_width(k)
        step = 48 if w >= INNER_W else 96
        off = w // 2 + 2
        for a in range(lo, hi, step):
            if -SQUARE - 8 < a < SQUARE + 8 and abs(k) <= 0:
                continue
            for (x, z) in [(k * CELL - off - 1, a), (a, k * CELL - off - 1)]:
                i, j = x // CELL, z // CELL
                if (i, j) in CLAIM and CLAIM[(i, j)] not in ("square",):
                    continue
                if in_basin(x - 2, x + 2, z - 2, z + 2):
                    continue
                lamp_post(x, z)


# ---------------------------------------------------------------- landmarks (the shells; the
# interiors are in their own functions below)


def square():
    """Lantern Square: polished stone, four fountains, the Station Gate in the middle (the doorway
    up to orbit), benches, lamps, trees in planters and a ring of market stalls."""
    s = SQUARE
    pave("stone_bricks", -s, s, -s, s)
    # a pattern of polished rings
    for r in (s - 8, s // 2, 20):
        for (a0, a1, b0, b1) in [(-r, r, -r, -r + 2), (-r, r, r - 2, r), (-r, -r + 2, -r, r), (r - 2, r, -r, r)]:
            emit("polished_stone", a0, TOP, b0, a1, TOP + 1, b1)
    for (fx, fz) in [(-56, -56), (56, -56), (-56, 56), (56, 56)]:
        fountain(fx, fz)
    # the Station Gate: a marble arch round the doorway at z 23 (16 wide, 32 high), facing north-south
    emit("marble", -12, 0, 21, -8, 36, 25)
    emit("marble", 8, 0, 21, 12, 36, 25)
    emit("marble", -12, 32, 21, 12, 36, 25)
    emit("gold_block", -14, 36, 21, 14, 38, 25)
    emit("lantern", -1, 38, 22, 1, 39, 24)
    emit("polished_stone", -16, TOP, 17, 16, TOP + 1, 29)
    for (x, z) in [(-20, -20), (19, -20), (-20, 19), (19, 19), (-88, 0), (87, 0), (0, -88), (0, 87)]:
        lamp_post(x, z, 18)
    for (x, z) in [(-40, -12), (32, -12), (-40, 10), (32, 10)]:
        bench(x, z)
    for (x, z) in [(-88, -88), (88, -88), (-88, 88), (88, 88)]:
        emit("cobblestone", x - 5, 0, z - 5, x + 5, 2, z + 5)
        tree(x, z, "cherry")
    # market stalls round the square's edge, beyond it, in the four cells
    stall_colours = ["cloth_red", "cloth_yellow", "cloth_blue", "cloth_green", "cloth_orange", "cloth_purple"]
    for (x, z) in [(-232, -120), (-128, -236), (140, -200), (200, -140), (-200, 140), (-150, 200), (140, 200), (200, 140)]:
        stall(x, z, pick(stall_colours))
    # lawns and trees in the square's cells
    for (x0, x1, z0, z1) in [(-240, -110, -240, -110), (110, 240, -240, -110), (-240, -110, 110, 240), (110, 240, 110, 240)]:
        emit("grass", x0, TOP, z0, x1, TOP + 1, z1)
        for _ in range(4):
            tree(RNG.randint(x0 + 10, x1 - 10), RNG.randint(z0 + 10, z1 - 10))
    pave("cobblestone", -256 + 6, 256 - 6, -110, -100)
    pave("cobblestone", -256 + 6, 256 - 6, 100, 110)
    pave("cobblestone", -110, -100, -256 + 6, 256 - 6)
    pave("cobblestone", 100, 110, -256 + 6, 256 - 6)


def stall(x, z, cloth):
    emit("spruce_planks", x, 0, z, x + 16, 4, z + 8)
    for (px, pz) in [(x, z), (x + 15, z), (x, z + 7), (x + 15, z + 7)]:
        emit("spruce_log", px, 4, pz, px + 1, 12, pz + 1)
    emit(cloth, x - 1, 12, z - 1, x + 17, 13, z + 9)
    crates(x + 1, z + 1, 2)


# the level's interiors, triggers and NPCs are filled in by the functions in the next section;
# each landmark returns nothing, it draws


def cathedral():
    x0, x1, z0, z1 = claim_rect("cathedral")
    # the close: grass, a path, yews, the grave garden to the west
    emit("grass", x0 + 6, TOP, z0 + 6, x1 - 6, TOP + 1, z1 - 6)
    cx = (x0 + x1) // 2 + 64
    # the church: a nave along z, 96 wide and 240 long, its door to the south
    nx0, nx1, nz0, nz1 = cx - 48, cx + 48, z0 + 120, z0 + 360
    pave("polished_stone", cx - 12, cx + 12, nz1, z1 - 6)
    box("limestone", nx0, TOP - 2, nz0, nx1, 72, nz1, hollow=True, thick=3)
    emit("polished_stone", nx0 + 3, TOP, nz0 + 3, nx1 - 3, TOP + 1, nz1 - 3)
    # buttresses every 24
    for z in range(nz0 + 12, nz1 - 6, 24):
        emit("stone_bricks", nx0 - 6, 0, z, nx0, 56, z + 4)
        emit("stone_bricks", nx1, 0, z, nx1 + 6, 56, z + 4)
        # tall windows of coloured glass between
        g = pick(["glass_blue", "glass_red", "glass_yellow", "glass_purple"])
        emit(g, nx0, 12, z + 8, nx0 + 3, 60, z + 16)
        emit(g, nx1 - 3, 12, z + 8, nx1, 60, z + 16)
    # the roof: stepped slate, the ridge along z
    gable_roof(nx0, nx1, nz0, nz1, 72, "slate", ridge_x=False)
    # the transept across the nave, near the north end
    tz0, tz1 = nz0 + 30, nz0 + 90
    box("limestone", nx0 - 48, TOP - 2, tz0, nx1 + 48, 64, tz1, hollow=True, thick=3)
    air(nx0 + 3, 0, tz0, nx1 - 3, 63, tz0 + 3)
    air(nx0 + 3, 0, tz1 - 3, nx1 - 3, 63, tz1)
    air(nx0, 0, tz0 + 3, nx0 + 3, 63, tz1 - 3)
    air(nx1 - 3, 0, tz0 + 3, nx1, 63, tz1 - 3)
    emit("polished_stone", nx0 - 45, TOP, tz0 + 3, nx1 + 45, TOP + 1, tz1 - 3)
    gable_roof(nx0 - 48, nx1 + 48, tz0, tz1, 64, "slate", ridge_x=True)
    emit("glass_purple", nx0 - 48, 16, tz0 + 20, nx0 - 45, 52, tz1 - 20)
    emit("glass_purple", nx1 + 45, 16, tz0 + 20, nx1 + 48, 52, tz1 - 20)
    # the west front's bell tower and spire, over the south door
    sx0, sx1, sz0, sz1 = cx - 24, cx + 24, nz1 - 48, nz1 + 4
    box("limestone", sx0, TOP - 2, sz0, sx1, 160, sz1, hollow=True, thick=3)
    for y in range(40, 160, 40):
        emit("spruce_planks", sx0 + 3, y, sz0 + 3, sx1 - 3, y + 1, sz1 - 3)
    for y in (120, 136):
        air(cx - 6, y, sz0, cx + 6, y + 12, sz1)
        air(sx0, y, (sz0 + sz1) // 2 - 6, sx1, y + 12, (sz0 + sz1) // 2 + 6)
    emit("gold_block", cx - 4, 124, (sz0 + sz1) // 2 - 4, cx + 4, 132, (sz0 + sz1) // 2 + 4)
    for k in range(0, 24):
        r = 24 - k
        emit("slate", cx - r, 160 + 4 * k, (sz0 + sz1) // 2 - r, cx + r, 164 + 4 * k, (sz0 + sz1) // 2 + r)
    emit("gold_block", cx - 1, 256, (sz0 + sz1) // 2 - 1, cx + 1, 272, (sz0 + sz1) // 2 + 1)
    # the great door
    air(cx - 8, 0, sz1 - 4, cx + 8, 28, sz1)
    air(cx - 8, 0, nz1 - 48, cx + 8, 28, nz1 - 44)
    emit("walnut_log", cx - 9, 0, sz1 - 1, cx - 8, 29, sz1)
    emit("walnut_log", cx + 8, 0, sz1 - 1, cx + 9, 29, sz1)
    emit("walnut_log", cx - 9, 28, sz1 - 1, cx + 9, 29, sz1)
    # yews along the path
    for z in range(nz1 + 14, z1 - 10, 24):
        tree(cx - 24, z, "spruce")
        tree(cx + 24, z, "spruce")
    grave_garden(x0 + 8, cx - 104, z0 + 40, z1 - 40)
    return (cx, nz0, nz1, nx0, nx1)


CRYPT_GATE_AT = None  # set by grave_garden: where the Crypt's gate stands, in the city's blocks


def grave_garden(x0, x1, z0, z1):
    """The grave garden west of the cathedral: a low wall, rows of headstones, yews, and the
    Crypt's gate at its middle (the gate itself is its own place, crypt_gate)."""
    global CRYPT_GATE_AT
    ring("moss_cobblestone", x0, 0, z0, x1, 4, z1)
    emit("moss", x0 + 1, TOP, z0 + 1, x1 - 1, TOP + 1, z1 - 1)
    air(x1 - 1, 0, (z0 + z1) // 2 - 4, x1, 4, (z0 + z1) // 2 + 4)
    cx, cz = (x0 + x1) // 2, (z0 + z1) // 2
    for x in range(x0 + 10, x1 - 10, 14):
        for z in range(z0 + 10, z1 - 10, 16):
            if abs(x - cx) < 28 and abs(z - cz) < 28:
                continue
            emit(pick(["stone", "granite", "tuff", "slate"]), x, 0, z, x + 4, RNG.randint(4, 8), z + 1)
    for (x, z) in [(x0 + 6, z0 + 6), (x1 - 8, z0 + 6), (x0 + 6, z1 - 8), (x1 - 8, z1 - 8)]:
        tree(x, z, "spruce")
    # a mausoleum at the middle
    box("moss_stone_bricks", cx - 16, TOP, cz - 12, cx + 16, 24, cz + 12, hollow=True)
    gable_roof(cx - 16, cx + 16, cz - 12, cz + 12, 24, "slate", ridge_x=True)
    air(cx - 4, 0, cz + 11, cx + 4, 14, cz + 12)


# the Generated Crypt's doorway (planet.ron `entrances`, at (200, 40) on the landing tile: the planet
# stands it on the ground there) and the city's waypoint shrine (its own place, way_lanternford):
# each gets a clear paved pad in the square's cells
CRYPT_DOOR_AT = (200, 40)
SHRINE_AT = (-176, 176)


def pads():
    for (cx, cz, r, block) in [(*CRYPT_DOOR_AT, 10, "moss_cobblestone"), (*SHRINE_AT, 14, "cobblestone")]:
        air(cx - r, 0, cz - r, cx + r, 48, cz + r)
        pave(block, cx - r, cx + r, cz - r, cz + r)
        for (x, z) in [(cx - r + 1, cz - r + 1), (cx + r - 2, cz + r - 2)]:
            lamp_post(x, z, 10)


def barrow_stone():
    """The Barrow Stone: a small walled garden of yews in Lantern Square's north-west lawn, round the
    Crypt's gate (its own place, crypt_gate, set over this pad; it faces south, so you walk north
    into it). It stands on the landing tile, near where you come down, as the yard's gate did."""
    global CRYPT_GATE_AT
    cx, cz = -176, -176
    air(cx - 30, 0, cz - 30, cx + 30, 48, cz + 30)
    emit("moss", cx - 30, TOP, cz - 30, cx + 30, TOP + 1, cz + 30)
    ring("moss_cobblestone", cx - 30, 0, cz - 30, cx + 30, 4, cz + 30)
    air(cx - 6, 0, cz + 29, cx + 6, 4, cz + 30)
    pave("moss_cobblestone", cx - 12, cx + 12, cz - 8, cz + 30)
    for (x, z) in [(cx - 22, cz - 22), (cx + 22, cz - 22), (cx - 22, cz + 18), (cx + 22, cz + 18)]:
        tree(x, z, "spruce")
    for (x, z) in [(cx - 16, cz + 24), (cx + 15, cz + 24)]:
        lamp_post(x, z, 10)
    CRYPT_GATE_AT = (cx, cz)


def keep():
    x0, x1, z0, z1 = claim_rect("keep")
    cx, cz = (x0 + x1) // 2, (z0 + z1) // 2
    # the curtain wall, with towers at the corners and a gatehouse to the south
    c0, c1, d0, d1 = x0 + 24, x1 - 24, z0 + 24, z1 - 24
    ring("granite", c0, 0, d0, c1, 40, d1, thick=6)
    for (tx, tz) in [(c0, d0), (c1, d0), (c0, d1), (c1, d1)]:
        tower(tx, tz, 36, 64, "granite", "granite")
    air(cx - 12, 0, d1 - 6, cx + 12, 28, d1)
    for (tx) in (cx - 28, cx + 28):
        tower(tx, d1 - 3, 24, 52, "granite", "granite")
    pave("cobblestone", cx - 12, cx + 12, d1 - 6, z1 - 6)
    emit("grass", c0 + 6, TOP, d0 + 6, c1 - 6, TOP + 1, d1 - 6)
    pave("cobblestone", cx - 10, cx + 10, cz + 40, d1 - 6)
    # the keep itself: 128 x 96, four storeys, a great hall on the ground floor
    kx0, kx1, kz0, kz1 = cx - 64, cx + 64, cz - 64, cz + 40
    box("stone_bricks", kx0, TOP - 2, kz0, kx1, 104, kz1, hollow=True, thick=3)
    for y in (32, 56, 80):
        emit("spruce_planks", kx0 + 3, y, kz0 + 3, kx1 - 3, y + 1, kz1 - 3)
    emit("polished_stone", kx0 + 3, TOP, kz0 + 3, kx1 - 3, TOP + 1, kz1 - 3)
    for x in range(kx0 - 2, kx1 + 2, 8):
        emit("worn_stone_bricks", x, 104, kz0 - 2, x + 4, 112, kz0)
        emit("worn_stone_bricks", x, 104, kz1, x + 4, 112, kz1 + 2)
    for z in range(kz0 - 2, kz1 + 2, 8):
        emit("worn_stone_bricks", kx0 - 2, 104, z, kx0, 112, z + 4)
        emit("worn_stone_bricks", kx1, 104, z, kx1 + 2, 112, z + 4)
    emit("stone_bricks", kx0, 103, kz0, kx1, 104, kz1)
    for (tx, tz) in [(kx0, kz0), (kx1, kz0), (kx0, kz1), (kx1, kz1)]:
        tower(tx, tz, 28, 128, "stone_bricks", "worn_stone_bricks")
    windows(kx0, kx1, kz0, kz1, [12, 40, 64, 88], t=3)
    air(cx - 8, 0, kz1 - 3, cx + 8, 24, kz1)
    # banners over the door
    emit("cloth_blue", cx - 20, 30, kz1, cx - 12, 60, kz1 + 1)
    emit("cloth_blue", cx + 12, 30, kz1, cx + 20, 60, kz1 + 1)
    return (kx0, kx1, kz0, kz1)


def hall(x0, x1, z0, z1, wall, roof, h=28, face="n", frame="log", door_w=10):
    """A big public building: walls, a timber frame, windows, a door on `face`, a stepped roof."""
    box(wall, x0, TOP - 1, z0, x1, h, z1, hollow=True, thick=2)
    emit("cobblestone", x0, TOP, z0, x1, TOP + 1, z1)
    for (px, pz) in [(x0, z0), (x1 - 1, z0), (x0, z1 - 1), (x1 - 1, z1 - 1)]:
        emit(frame, px, 0, pz, px + 1, h, pz + 1)
    # sills at 1 m; a tall hall has a second row higher up
    ys = [4] if h < 24 else [4, h // 2 + 2]
    windows(x0, x1, z0, z1, ys, t=2)
    at = (x0 + x1) // 2 - door_w // 2 if face in "ns" else (z0 + z1) // 2 - door_w // 2
    # a public door 3 m high (12 blocks), or less under a low roof
    door(face, x0, x1, z0, z1, at, w=door_w, h=min(12, h - 4), frame=frame, t=2)
    gable_roof(x0, x1, z0, z1, h, roof, ridge_x=(x1 - x0) >= (z1 - z0))


def academy():
    x0, x1, z0, z1 = claim_rect("academy")
    emit("grass", x0 + 6, TOP, z0 + 6, x1 - 6, TOP + 1, z1 - 6)
    # the hall faces Sunrise Street (north); its practice yard is behind it
    hx0, hx1, hz0, hz1 = x0 + 40, x1 - 40, z0 + 24, z0 + 136
    hall(hx0, hx1, hz0, hz1, "sandstone_bricks", "red_sandstone", h=40, face="n", frame="acacia_log", door_w=12)
    emit("acacia_planks", hx0 + 2, TOP, hz0 + 2, hx1 - 2, TOP + 1, hz1 - 2)
    pave("polished_stone", (hx0 + hx1) // 2 - 10, (hx0 + hx1) // 2 + 10, z0 + 6, hz0)
    # a clock tower in the middle of its front
    cx = (hx0 + hx1) // 2
    box("sandstone_bricks", cx - 12, 40, hz0, cx + 12, 96, hz0 + 24, hollow=True)
    emit("gold_block", cx - 4, 76, hz0 - 1, cx + 4, 84, hz0)
    gable_roof(cx - 12, cx + 12, hz0, hz0 + 24, 96, "red_sandstone", ridge_x=True)
    # the practice yard: sand, targets of straw
    yx0, yx1, yz0, yz1 = x0 + 40, x1 - 40, hz1 + 12, z1 - 10
    emit("sand", yx0, TOP, yz0, yx1, TOP + 1, yz1)
    ring("acacia_planks", yx0, 0, yz0, yx1, 4, yz1)
    for x in range(yx0 + 16, yx1 - 10, 32):
        emit("straw_bale", x, 0, yz0 + 40, x + 3, 7, yz0 + 42)
        emit("cloth_red", x, 4, yz0 + 39, x + 3, 6, yz0 + 40)
    return (hx0, hx1, hz0, hz1, yx0, yx1, yz0, yz1)


def hostelry():
    """South of Sunrise Street, west of the avenue: the Tipsy Kettle, the Sleeping Gull, the Moot Hall,
    side by side, their doors on the street."""
    x0, x1, z0, z1 = claim_rect("hostelry")
    emit("grass", x0 + 6, TOP, z0 + 6, x1 - 6, TOP + 1, z1 - 6)
    out = {}
    w = (x1 - x0 - 48) // 3
    specs = [
        # walls 5 m, 8 m (two floors of 4 m) and 7 m: rooms taller than a house's for a public building
        ("tavern", "spruce_planks", "slate", "spruce_log", 20),
        ("inn", "stucco_white", "walnut_planks", "walnut_log", 32),
        ("moot", "stone_bricks", "slate", "stone", 28),
    ]
    for k, (name, wall, roof, frame, h) in enumerate(specs):
        bx0 = x0 + 12 + k * (w + 12)
        bx1 = bx0 + w
        bz0, bz1 = z0 + 24, z0 + 24 + 120
        hall(bx0, bx1, bz0, bz1, wall, roof, h=h, face="n", frame=frame)
        emit("planks" if name != "moot" else "polished_stone", bx0 + 2, TOP, bz0 + 2, bx1 - 2, TOP + 1, bz1 - 2)
        pave("cobblestone", (bx0 + bx1) // 2 - 8, (bx0 + bx1) // 2 + 8, z0 + 6, bz0)
        out[name] = (bx0, bx1, bz0, bz1, h)
        # a sign over the door
        sign = {"tavern": "copper_block", "inn": "cloth_blue", "moot": "gold_block"}[name]
        emit(sign, (bx0 + bx1) // 2 - 6, 13, bz0 - 2, (bx0 + bx1) // 2 + 6, 16, bz0 - 1)
    return out


SHOPS = [
    # (key, name, wall, awning, sign block)
    ("scrolls", "The Inked Page", "stucco_yellow", "cloth_yellow", "birch_planks"),
    ("potions", "Bubble and Vial", "stucco_green", "cloth_lime", "glass_green"),
    ("charms", "The Glimmering Charm", "stucco_purple", "cloth_purple", "crystal"),
    ("jeweller", "Facet and Filigree", "marble", "cloth_white", "diamond_block"),
    ("courier", "Swift Wing Couriers", "stucco_light_blue", "cloth_light_blue", "spruce_planks"),
    ("quills", "Quill and Vellum", "stucco_white", "cloth_black", "birch_planks"),
    ("butcher", "The Honest Cleaver", "bricks", "cloth_red", "walnut_planks"),
    ("baker", "The Warm Loaf", "stucco_orange", "cloth_orange", "straw_bale"),
    ("dairy", "Meadowsweet Dairy", "stucco_white", "cloth_light_blue", "birch_planks"),
    ("smith", "The Ringing Anvil", "stone_bricks", "cloth_grey", "iron_block"),
    ("armourer", "Plate and Mail", "granite", "cloth_grey", "iron_block"),
    ("weapons", "The Keen Edge", "stone_bricks", "cloth_red", "iron_block"),
    ("tailor", "Needle and Thread", "stucco_pink", "cloth_pink", "cloth_magenta"),
    ("pets", "Whiskers and Wings", "stucco_lime", "cloth_green", "straw_bale"),
    ("art", "The Gilded Frame", "stucco_blue", "cloth_blue", "gold_block"),
    ("curios", "Oddments and Curios", "stucco_brown", "cloth_brown", "copper_block"),
]
COPPER_Z = CELL + CELL // 2  # Copper Street runs through the middle of the market's row, at z 384


def market():
    """Copper Street (z 384, through the middle of the market's cells) with eight shops on each side
    of it, four either side of the avenue."""
    x0, x1, _, _ = claim_rect("market")
    pave("cobblestone", x0 + 6, x1 - 6, COPPER_Z - 12, COPPER_Z + 12, "copper_block")
    out = []
    k = 0
    for side in ("n", "s"):
        for half in (-1, 1):
            if half < 0:
                a0, a1 = x0 + 12, -AVENUE_W // 2 - 12
            else:
                a0, a1 = AVENUE_W // 2 + 12, x1 - 12
            slot = (a1 - a0) // 4
            for n in range(4):
                sx0 = a0 + n * slot + 8
                sx1 = sx0 + slot - 16
                if side == "n":
                    sz1 = COPPER_Z - 16
                    sz0 = sz1 - 96
                    face = "s"
                else:
                    sz0 = COPPER_Z + 16
                    sz1 = sz0 + 96
                    face = "n"
                key, name, wall, awning, sign = SHOPS[k]
                k += 1
                # a shop is 5 m to the eaves (20 blocks): one tall storey
                hall(sx0, sx1, sz0, sz1, wall, pick(ROOFS), h=20, face=face, frame="walnut_log", door_w=8)
                emit("spruce_planks", sx0 + 2, TOP, sz0 + 2, sx1 - 2, TOP + 1, sz1 - 2)
                # an awning over the door and the shop's sign
                cx = (sx0 + sx1) // 2
                if face == "s":
                    emit(awning, sx0 + 4, 13, sz1, sx1 - 4, 14, sz1 + 8)
                    emit(sign, cx - 6, 15, sz1, cx + 6, 18, sz1 + 1)
                else:
                    emit(awning, sx0 + 4, 13, sz0 - 8, sx1 - 4, 14, sz0)
                    emit(sign, cx - 6, 15, sz0 - 1, cx + 6, 18, sz0)
                out.append((key, name, sx0, sx1, sz0, sz1, face))
    # lamps down the street
    for x in range(x0 + 24, x1 - 20, 48):
        if abs(x) < 30:
            continue
        lamp_post(x, COPPER_Z - 14)
        lamp_post(x, COPPER_Z + 13)
    # the market rows' back yards: grass and trees
    for (z0, z1) in [(CELL + 8, COPPER_Z - 112), (COPPER_Z + 112, 2 * CELL - 8)]:
        if z1 - z0 > 8:
            emit("grass", x0 + 6, TOP, z0, x1 - 6, TOP + 1, z1)
    return out


def guild_hall(cell, name, block, cloth):
    i, j = cell
    x0, x1, z0, z1 = usable(i, j)
    # a courtyard wall round the cell, the hall in it, a banner pole at the front
    emit("grass", x0, TOP, z0, x1, TOP + 1, z1)
    ring(block, x0 + 4, 0, z0 + 4, x1 - 4, 8, z1 - 4)
    # which side faces the city's middle: the door goes there
    face = "s" if j < 0 else "n"
    cx = (x0 + x1) // 2
    if face == "s":
        air(cx - 8, 0, z1 - 5, cx + 8, 8, z1 - 3)
    else:
        air(cx - 8, 0, z0 + 3, cx + 8, 8, z0 + 5)
    hx0, hx1, hz0, hz1 = x0 + 36, x1 - 36, z0 + 40, z1 - 40
    hall(hx0, hx1, hz0, hz1, block, "slate", h=44, face=face, frame="stone", door_w=12)
    emit("polished_stone", hx0 + 2, TOP, hz0 + 2, hx1 - 2, TOP + 1, hz1 - 2)
    bz = hz1 + 12 if face == "s" else hz0 - 14
    for bx in (cx - 24, cx + 24):
        emit("metal", bx, 0, bz, bx + 1, 40, bz + 1)
        emit(cloth, bx + 1, 22, bz, bx + 9, 40, bz + 1)
    if face == "s":
        pave("polished_stone", cx - 8, cx + 8, hz1, z1 - 4)
    else:
        pave("polished_stone", cx - 8, cx + 8, z0 + 4, hz0)
    return (name, hx0, hx1, hz0, hz1, face, cloth)


def cutpurse_lane():
    """A narrow crooked lane off Kestrel Row to the Quickhands' hall, through the cells west of it."""
    z = 3 * CELL + 128
    x0, x1 = -4 * CELL + 10, -2 * CELL - 6
    for k, x in enumerate(range(x0, x1, 32)):
        dz = (k % 3) * 4 - 4
        pave("gravel", x, x + 34, z + dz - 4, z + dz + 4)
    return z


def harbour():
    bx0, bx1, bz0, bz1 = HARBOUR_BASIN
    # the quay: a stone walk round the basin's west and south sides, with bollards
    pave("stone_bricks", bx0 - 28, bx0 - 4, bz0 + 8, bz1 + 28)
    pave("stone_bricks", bx0 - 28, bx1, bz1 + 4, bz1 + 28)
    for z in range(bz0 + 16, bz1, 32):
        emit("log", bx0 - 6, 0, z, bx0 - 4, 3, z + 2)
    # steps up onto the quay's edge (two 0.5 m steps, as a walker climbs)
    emit("stone_bricks", bx0 - 8, TOP + 1, bz0 + 8, bx0 - 4, QUAY - 2, bz1)
    # piers out into the basin, on log posts
    piers = []
    for k, z in enumerate(range(bz0 + 80, bz1 - 40, 96)):
        length = 200 + (k % 2) * 80
        emit("spruce_planks", bx0, QUAY - 1, z, bx0 + length, QUAY, z + 12)
        for x in range(bx0 + 8, bx0 + length, 16):
            emit("spruce_log", x, BASIN_Y, z, x + 1, QUAY - 1, z + 1)
            emit("spruce_log", x, BASIN_Y, z + 11, x + 1, QUAY - 1, z + 12)
        emit("metal", bx0 + length - 2, QUAY, z + 1, bx0 + length - 1, QUAY + 14, z + 2)
        emit("lantern", bx0 + length - 2, QUAY + 14, z + 1, bx0 + length - 1, QUAY + 15, z + 2)
        piers.append((z, length))
        boat(bx0 + 24 + (k * 40) % 120, z + 18, 56, along_x=True)
    # a lighthouse on the basin's north-east corner, inside the wall
    lx, lz = bx1 - 40, bz0 + 40
    emit("stone_bricks", lx - 20, BASIN_Y, lz - 20, lx + 20, QUAY, lz + 20)
    for k in range(0, 8):
        r = 14 - k // 2
        box("stucco_white" if k % 2 == 0 else "stucco_red", lx - r, k * 16, lz - r, lx + r, k * 16 + 16, lz + r, hollow=True)
    emit("glass_yellow", lx - 8, 128, lz - 8, lx + 8, 140, lz + 8)
    emit("lamp", lx - 3, 130, lz - 3, lx + 3, 136, lz + 3)
    emit("slate", lx - 10, 140, lz - 10, lx + 10, 144, lz + 10)
    # warehouses along the quay's south side
    for x in range(bx0 + 20, bx1 - 120, 140):
        hall(x, x + 110, bz1 + 40, bz1 + 120, "spruce_planks", "slate", h=30, face="n", frame="spruce_log", door_w=16)
        crates(x + 10, bz1 + 30, 4)
    return piers


def park(name):
    x0, x1, z0, z1 = claim_rect(name)
    x0, x1, z0, z1 = x0 + 8, x1 - 8, z0 + 8, z1 - 8
    emit("grass", x0, TOP, z0, x1, TOP + 1, z1)
    cx, cz = (x0 + x1) // 2, (z0 + z1) // 2
    # a pond with a little bridge
    box("water", cx - 60, TOP - 3, cz - 36, cx + 60, TOP + 1, cz + 36)
    emit("planks", cx - 4, 0, cz - 40, cx + 4, 1, cz + 40)
    # paths in a cross
    pave("gravel", x0, cx - 60, cz - 4, cz + 4)
    pave("gravel", cx + 60, x1, cz - 4, cz + 4)
    pave("gravel", cx - 4, cx + 4, z0, cz - 36)
    pave("gravel", cx - 4, cx + 4, cz + 36, z1)
    for _ in range(40):
        tx, tz = RNG.randint(x0 + 10, x1 - 10), RNG.randint(z0 + 10, z1 - 10)
        if abs(tx - cx) < 72 and abs(tz - cz) < 48:
            continue
        if abs(tx - cx) < 10 or abs(tz - cz) < 10:
            continue
        tree(tx, tz)
    for (x, z) in [(cx - 80, cz - 10), (cx + 72, cz + 8), (cx - 20, cz - 60), (cx + 12, cz + 52)]:
        bench(x, z)


def practice_ground():
    x0, x1, z0, z1 = usable(2, 0)
    emit("sand", x0, TOP, z0, x1, TOP + 1, z1)
    ring("spruce_planks", x0 + 4, 0, z0 + 4, x1 - 4, 5, z1 - 4)
    air((x0 + x1) // 2 - 6, 0, z0 + 4, (x0 + x1) // 2 + 6, 5, z0 + 5)
    for k in range(6):
        x = x0 + 20 + k * 36
        emit("straw_bale", x, 0, z1 - 40, x + 3, 7, z1 - 38)
        emit("cloth_white", x, 3, z1 - 41, x + 3, 7, z1 - 40)
        emit("cloth_red", x + 1, 4, z1 - 42, x + 2, 6, z1 - 41)


# ---------------------------------------------------------------- furniture and interiors

# where the people of the city stand, for the NPCs and the triggers (filled in by the interiors):
# name -> {"at": [x, y, z], "yaw": degrees, "room": [x0, z0, x1, z1]}
SPOTS = {}


def spot(name, x, z, yaw, room=None, y=0):
    SPOTS[name] = {"at": [x, y, z], "yaw": yaw, "room": room}


def table(x0, z0, x1, z1, top="spruce_planks", leg="spruce_log", h=2):
    emit(top, x0, h, z0, x1, h + 1, z1)
    for (px, pz) in [(x0, z0), (x1 - 1, z0), (x0, z1 - 1), (x1 - 1, z1 - 1)]:
        emit(leg, px, 0, pz, px + 1, h, pz + 1)


def stool(x, z, block="spruce_planks"):
    emit(block, x, 0, z, x + 2, 2, z + 2)


def chair_row(x0, x1, z, block="spruce_planks"):
    for x in range(x0, x1, 4):
        stool(x, z, block)


def rug(x0, z0, x1, z1, cloth):
    emit(cloth, x0, TOP, z0, x1, TOP + 1, z1)


def pillar(x, z, h, block="polished_stone", size=4):
    emit(block, x, 0, z, x + size, h, z + size)


def chandelier(x, z, ceiling, drop=8):
    emit("metal", x, ceiling - drop, z, x + 1, ceiling, z + 1)
    emit("metal", x - 3, ceiling - drop - 1, z - 3, x + 4, ceiling - drop, z + 4)
    for (dx, dz) in [(-3, -3), (3, -3), (-3, 3), (3, 3)]:
        emit("lantern", x + dx, ceiling - drop, z + dz, x + dx + 1, ceiling - drop + 1, z + dz + 1)


BOOKS = ["cloth_red", "cloth_blue", "cloth_green", "cloth_brown", "cloth_purple", "cloth_black", "cloth_yellow"]


def shelves(x0, z0, x1, z1, h, goods=None, frame="walnut_planks"):
    """A shelf against a wall, [x0, x1) x [z0, z1) (one of the two sides 2 thick), boards every 5
    blocks up to `h`, each row of goods a run of blocks picked from `goods` (books by default)."""
    goods = goods or BOOKS
    emit(frame, x0, 0, z0, x1, h, z1)
    along_x = (x1 - x0) >= (z1 - z0)
    for y in range(1, h - 1, 5):
        if along_x:
            x = x0 + 1
            while x < x1 - 1:
                n = RNG.randint(2, 5)
                emit(pick(goods), x, y, z0, min(x + n, x1 - 1), y + 3, z1)
                x += n + RNG.randint(0, 1)
        else:
            z = z0 + 1
            while z < z1 - 1:
                n = RNG.randint(2, 5)
                emit(pick(goods), x0, y, z, x1, y + 3, min(z + n, z1 - 1))
                z += n + RNG.randint(0, 1)


def inside(x0, x1, z0, z1, t):
    return x0 + t, x1 - t, z0 + t, z1 - t


def toward(face, a0, a1, frac):
    """A coordinate `frac` of the way into a room from its door's side: `face` is where the door
    is, `a0`/`a1` the room's z (or x) range."""
    if face in "nw":
        return a0 + int((a1 - a0) * frac)
    return a1 - int((a1 - a0) * frac)


def temple_inside(cat):
    cx, nz0, nz1, nx0, nx1 = cat
    ix0, ix1, iz0, iz1 = nx0 + 3, nx1 - 3, nz0 + 3, nz1 - 48
    # columns down both sides of the nave, a red carpet up the middle to the altar
    for z in range(iz0 + 96, iz1 - 8, 24):
        pillar(ix0 + 12, z, 68)
        pillar(ix1 - 16, z, 68)
    rug(cx - 6, iz0 + 24, cx + 6, iz1, "cloth_red")
    rug(cx - 8, iz0 + 24, cx - 6, iz1, "gold_block")
    rug(cx + 6, iz0 + 24, cx + 8, iz1, "gold_block")
    # pews: rows either side of the carpet
    for z in range(iz0 + 100, iz1 - 12, 10):
        for (a0, a1) in [(ix0 + 20, cx - 12), (cx + 12, ix1 - 20)]:
            emit("walnut_planks", a0, 0, z, a1, 2, z + 3)
            emit("walnut_planks", a0, 2, z + 2, a1, 5, z + 3)
    # the chancel: three steps of marble up to the altar under the crossing's lanterns
    for k in range(3):
        emit("marble", ix0 + 4 + 6 * k, k, iz0 + 2, ix1 - 4 - 6 * k, k + 1, iz0 + 28 - 4 * k)
    emit("marble", cx - 12, 3, iz0 + 6, cx + 12, 6, iz0 + 12)
    emit("gold_block", cx - 12, 6, iz0 + 6, cx + 12, 7, iz0 + 12)
    emit("cloth_white", cx - 10, 3, iz0 + 12, cx + 10, 6, iz0 + 13)
    for dx in (-10, 9):
        emit("gold_block", cx + dx, 7, iz0 + 8, cx + dx + 1, 10, iz0 + 9)
        emit("lantern", cx + dx, 10, iz0 + 8, cx + dx + 1, 11, iz0 + 9)
    # a great window of gold glass behind the altar
    emit("glass_yellow", cx - 16, 16, nz0, cx + 16, 64, nz0 + 3)
    # the font by the door, candles, chandeliers
    emit("marble", cx - 4, 0, iz1 - 16, cx + 4, 4, iz1 - 8)
    emit("water", cx - 3, 3, iz1 - 15, cx + 3, 4, iz1 - 9)
    for z in range(iz0 + 40, iz1 - 20, 48):
        chandelier(cx, z, 69, 14)
    for z in range(iz0 + 104, iz1 - 8, 24):
        emit("lantern", ix0 + 13, 20, z - 2, ix0 + 14, 21, z - 1)
        emit("lantern", ix1 - 14, 20, z - 2, ix1 - 13, 21, z - 1)
    # the transept's chapels: a bench and a shrine each side
    tz = nz0 + 60
    for (sx, d) in [(nx0 - 40, 1), (nx1 + 36, -1)]:
        emit("marble", sx, 0, tz - 6, sx + 4, 8, tz + 6)
        emit("lantern", sx + 1, 8, tz - 1, sx + 3, 9, tz + 1)
        bench(sx + 8 * d if d > 0 else sx - 10, tz - 14, along_x=False)
    spot("priestess", cx + 16, iz0 + 20, 180, [ix0, iz0, ix1, iz0 + 40], y=2)
    spot("cathedral_door", cx, nz1 + 8, 0, None)


def tavern_inside(x0, x1, z0, z1, h):
    ix0, ix1, iz0, iz1 = inside(x0, x1, z0, z1, 2)
    # the bar across the back, with barrels behind it and a shelf of bottles
    bz = iz1 - 20
    emit("walnut_planks", ix0 + 8, 0, bz, ix1 - 8, 3, bz + 3)
    emit("copper_block", ix0 + 8, 3, bz, ix1 - 8, 4, bz + 3)
    for x in range(ix0 + 4, ix1 - 6, 8):
        emit("spruce_log", x, 0, iz1 - 6, x + 4, 4, iz1 - 2)
    shelves(ix0 + 8, iz1 - 2, ix1 - 8, iz1, 12, ["glass_green", "glass_brown", "glass_red", "glass_yellow"])
    chair_row(ix0 + 10, ix1 - 10, bz - 4, "walnut_planks")
    # tables with stools
    for x in range(ix0 + 8, ix1 - 16, 22):
        for z in range(iz0 + 12, bz - 16, 20):
            table(x, z, x + 10, z + 6, "spruce_planks", "spruce_log")
            emit("lantern", x + 5, 3, z + 3, x + 6, 4, z + 4)
            for (sx, sz) in [(x - 3, z + 2), (x + 11, z + 2), (x + 4, z - 3), (x + 4, z + 7)]:
                stool(sx, sz)
    # the hearth on the west wall, lit by a lamp, not fire (fire spreads to the planks)
    emit("bricks", ix0, 0, (iz0 + iz1) // 2 - 8, ix0 + 4, 20, (iz0 + iz1) // 2 + 8)
    air(ix0 + 1, 0, (iz0 + iz1) // 2 - 4, ix0 + 4, 6, (iz0 + iz1) // 2 + 4)
    emit("lamp", ix0 + 1, 0, (iz0 + iz1) // 2 - 3, ix0 + 3, 2, (iz0 + iz1) // 2 + 3)
    for x in range((ix0 + ix1) // 2 - 20, (ix0 + ix1) // 2 + 21, 20):
        chandelier(x, (iz0 + iz1) // 2, h - 2, 8)
    spot("barkeep", (ix0 + ix1) // 2, bz + 8, 180, [ix0, bz - 12, ix1, iz1])


def inn_inside(x0, x1, z0, z1, h):
    ix0, ix1, iz0, iz1 = inside(x0, x1, z0, z1, 2)
    up = 16
    # the ground floor: a front desk, a lounge with a rug and chairs, a stair up the east wall
    dz = iz0 + 24
    emit("walnut_planks", ix0 + 6, 0, dz, ix0 + 30, 4, dz + 3)
    shelves(ix0 + 6, dz + 10, ix0 + 30, dz + 12, 10, ["gold_block", "iron_block", "copper_block"])
    lx = (ix0 + 34 + ix1 - 10) // 2
    rug(ix0 + 34, iz0 + 30, ix1 - 10, iz0 + 70, "cloth_blue")
    table(lx - 6, iz0 + 44, lx + 6, iz0 + 54, "cherry_planks", "cherry_log")
    for (sx, sz) in [(lx - 10, iz0 + 48), (lx + 8, iz0 + 48), (lx - 1, iz0 + 40), (lx - 1, iz0 + 56)]:
        stool(sx, sz, "cloth_blue")
    # the upper floor with rooms, reached by a stair
    emit("walnut_planks", ix0, up, iz0, ix1, up + 1, iz1)
    air(ix1 - 8, up, iz0 + 20, ix1, up + 1, iz0 + 20 + up + 4)
    for k in range(up // 2 + 1):
        emit("walnut_planks", ix1 - 8, 2 * k - 1, iz0 + 20 + 2 * k, ix1, 2 * k + 1, iz0 + 22 + 2 * k)
    rooms = 0
    rw = 24
    for x in range(ix0 + 2, ix1 - 12 - rw, rw + 2):
        for (ra, rb, far) in [(iz0 + 2, iz0 + 36, iz0 + 2), (iz1 - 36, iz1 - 2, iz1 - 14)]:
            ring("stucco_white", x, up + 1, ra, x + rw, h - 2, rb)
            # its door onto the corridor in the middle
            dz0 = rb - 1 if ra < (iz0 + iz1) // 2 else ra
            air(x + 8, up + 1, dz0, x + 14, up + 13, dz0 + 1)
            bz0 = ra + 2 if ra < (iz0 + iz1) // 2 else rb - 14
            emit("planks", x + 2, up + 1, bz0, x + 8, up + 2, bz0 + 8)
            emit(pick(BEDS), x + 2, up + 2, bz0, x + 8, up + 3, bz0 + 8)
            emit("lantern", x + rw - 4, up + 1, bz0 + 2, x + rw - 3, up + 2, bz0 + 3)
            rooms += 1
    for x in range(ix0 + 20, ix1 - 10, 32):
        chandelier(x, (iz0 + iz1) // 2, up, 6)
        chandelier(x, (iz0 + iz1) // 2, h - 2, 6)
    spot("innkeeper", ix0 + 18, dz + 6, 180, [ix0, iz0, ix0 + 40, dz + 12])
    return rooms


def moot_inside(x0, x1, z0, z1, h):
    ix0, ix1, iz0, iz1 = inside(x0, x1, z0, z1, 2)
    cx = (ix0 + ix1) // 2
    # a long council table, chairs down both sides, the reeve's seat at the head, banners
    table(cx - 8, iz0 + 24, cx + 8, iz1 - 30, "walnut_planks", "walnut_log", 2)
    for z in range(iz0 + 26, iz1 - 32, 6):
        emit("walnut_planks", cx - 13, 0, z, cx - 10, 2, z + 3)
        emit("walnut_planks", cx - 13, 2, z, cx - 12, 4, z + 3)
        emit("walnut_planks", cx + 10, 0, z, cx + 13, 2, z + 3)
        emit("walnut_planks", cx + 12, 2, z, cx + 13, 4, z + 3)
    emit("polished_stone", cx - 16, 0, iz1 - 24, cx + 16, 2, iz1 - 2)
    emit("gold_block", cx - 3, 2, iz1 - 14, cx + 3, 4, iz1 - 10)
    emit("gold_block", cx - 3, 4, iz1 - 11, cx + 3, 10, iz1 - 10)
    for x in range(ix0 + 8, ix1 - 8, 16):
        emit(pick(["cloth_red", "cloth_blue", "cloth_yellow"]), x, 14, iz1 - 1, x + 6, 30, iz1)
    for z in range(iz0 + 30, iz1 - 20, 30):
        chandelier(cx, z, h - 2, 10)
    spot("reeve", cx, iz1 - 16, 0, [ix0, iz0, ix1, iz1], y=2)


SHOP_GOODS = {
    "scrolls": ["birch_planks", "cloth_white", "cloth_yellow"],
    "potions": ["glass_green", "glass_red", "glass_blue", "glass_purple"],
    "charms": ["crystal", "emerald_block", "azurite_block"],
    "jeweller": ["gold_block", "diamond_block", "emerald_block", "azurite_block"],
    "courier": ["planks", "cloth_brown", "straw_bale"],
    "quills": ["cloth_white", "cloth_black", "birch_planks"],
    "butcher": ["cloth_red", "cloth_pink", "clay_red"],
    "baker": ["straw_bale", "sandstone", "clay_orange"],
    "dairy": ["cloth_white", "clay_white", "cloth_yellow"],
    "smith": ["iron_block", "metal", "coal_block"],
    "armourer": ["iron_block", "metal", "cloth_grey"],
    "weapons": ["iron_block", "metal", "walnut_log"],
    "tailor": ["cloth_red", "cloth_blue", "cloth_green", "cloth_pink", "cloth_purple"],
    "pets": ["straw_bale", "leaves", "cloth_brown"],
    "art": ["cloth_blue", "cloth_yellow", "gold_block", "cloth_red"],
    "curios": ["crystal", "copper_block", "glass_purple", "gold_block"],
}


def shop_inside(key, name, x0, x1, z0, z1, face):
    ix0, ix1, iz0, iz1 = inside(x0, x1, z0, z1, 2)
    goods = SHOP_GOODS[key]
    # the counter across the room, two thirds of the way in, with a gap at one end
    cz = toward(face, iz0, iz1, 0.62)
    emit("walnut_planks", ix0 + 2, 0, cz, ix1 - 10, 4, cz + 3)
    emit(pick(goods), ix0 + 8, 4, cz, ix0 + 11, 5, cz + 3)
    emit("lantern", ix1 - 14, 4, cz + 1, ix1 - 13, 5, cz + 2)
    # shelves on the back wall and the side walls behind the counter
    if face == "n":
        shelves(ix0 + 2, iz1 - 2, ix1 - 2, iz1, 12, goods)
        keeper_z, yaw, room = cz + 8, 0, [ix0, cz - 16, ix1, iz1]
    else:
        shelves(ix0 + 2, iz0, ix1 - 2, iz0 + 2, 12, goods)
        keeper_z, yaw, room = cz - 6, 180, [ix0, iz0, ix1, cz + 19]
    # wares on display by the door: two tables
    dz = toward(face, iz0, iz1, 0.2)
    for x in (ix0 + 6, ix1 - 20):
        table(x, dz - 3, x + 14, dz + 3, "spruce_planks", "spruce_log")
        emit(pick(goods), x + 2, 3, dz - 2, x + 5, 4, dz + 1)
        emit(pick(goods), x + 8, 3, dz - 2, x + 11, 5, dz + 1)
    chandelier((ix0 + ix1) // 2, (iz0 + iz1) // 2, 18, 6)
    spot(f"shop_{key}", (ix0 + ix1) // 2, keeper_z, yaw, room)


def guild_inside(name, x0, x1, z0, z1, face, cloth, key):
    ix0, ix1, iz0, iz1 = inside(x0, x1, z0, z1, 2)
    cx = (ix0 + ix1) // 2
    # a dais at the back with the master's seat, banners, a round table, shelves of the craft
    back0, back1 = (iz1 - 24, iz1) if face == "n" else (iz0, iz0 + 24)
    emit("polished_stone", ix0 + 10, 0, back0, ix1 - 10, 2, back1)
    seat_z = back1 - 10 if face == "n" else back0 + 6
    emit("gold_block" if key == "guild_light" else "walnut_planks", cx - 3, 2, seat_z, cx + 3, 4, seat_z + 3)
    emit(cloth, cx - 3, 4, seat_z + (2 if face == "n" else 0), cx + 3, 10, seat_z + (3 if face == "n" else 1))
    rug(cx - 20, (iz0 + iz1) // 2 - 20, cx + 20, (iz0 + iz1) // 2 + 20, cloth)
    table(cx - 10, (iz0 + iz1) // 2 - 10, cx + 10, (iz0 + iz1) // 2 + 10, "spruce_planks", "spruce_log", 2)
    for (sx, sz) in [(cx - 14, (iz0 + iz1) // 2), (cx + 12, (iz0 + iz1) // 2), (cx, (iz0 + iz1) // 2 - 14), (cx, (iz0 + iz1) // 2 + 12)]:
        stool(sx, sz)
    shelves(ix0, iz0 + 8, ix0 + 2, iz1 - 8, 14)
    shelves(ix1 - 2, iz0 + 8, ix1, iz1 - 8, 14)
    # training dummies for the fighters, a star map for the stargazers, a crystal for the runewrights
    if key in ("guild_shield", "guild_quick", "guild_way"):
        for k in range(3):
            x = ix0 + 12 + k * 14
            emit("straw_bale", x, 0, (iz0 + iz1) // 2 - 4, x + 3, 7, (iz0 + iz1) // 2 - 1)
    if key == "guild_star":
        emit("cloth_blue", cx - 16, 10, back1 - 1 if face == "n" else back0, cx + 16, 34, back1 if face == "n" else back0 + 1)
        zs = back1 - 2 if face == "n" else back0 + 1
        for _ in range(12):
            sx, sy = RNG.randint(cx - 15, cx + 14), RNG.randint(11, 33)
            emit("gold_block", sx, sy, zs, sx + 1, sy + 1, zs + 1)
    if key == "guild_rune":
        emit("crystal", cx - 2, 2, seat_z - 10 if face == "n" else seat_z + 10, cx + 2, 12, (seat_z - 10 if face == "n" else seat_z + 10) + 4)
    chandelier(cx, (iz0 + iz1) // 2, 42, 12)
    master_z = back0 + 14 if face == "n" else back1 - 14
    spot(f"master_{key}", cx + 8, master_z, 0 if face == "n" else 180, [ix0, iz0, ix1, iz1], y=2)


def academy_inside(ac):
    hx0, hx1, hz0, hz1, yx0, yx1, yz0, yz1 = ac
    ix0, ix1, iz0, iz1 = inside(hx0, hx1, hz0, hz1, 2)
    cx = (ix0 + ix1) // 2
    # an entrance hall by the door: the greeting desk and a map of the city on the wall
    emit("acacia_planks", cx - 16, 0, iz0 + 20, cx + 16, 4, iz0 + 23)
    emit("clay_white", ix0 + 5, 7, iz0, ix0 + 39, 31, iz0 + 1)
    # the map: the wall (grey), the square (gold), the two main streets (brown)
    mx0, mz0 = ix0 + 6, 8
    emit("cloth_grey", mx0, mz0, iz0 + 2, mx0 + 32, mz0 + 22, iz0 + 3)
    emit("cloth_green", mx0 + 1, mz0 + 1, iz0 + 2, mx0 + 31, mz0 + 21, iz0 + 3)
    emit("cloth_brown", mx0 + 15, mz0 + 1, iz0 + 2, mx0 + 17, mz0 + 21, iz0 + 3)
    emit("cloth_brown", mx0 + 1, mz0 + 10, iz0 + 2, mx0 + 31, mz0 + 12, iz0 + 3)
    emit("gold_block", mx0 + 14, mz0 + 9, iz0 + 2, mx0 + 18, mz0 + 13, iz0 + 3)
    emit("cloth_blue", mx0 + 26, mz0 + 16, iz0 + 2, mx0 + 31, mz0 + 21, iz0 + 3)
    # the lecture room: rows of desks facing a blackboard on the far wall, a lectern
    for z in range(iz0 + 36, iz1 - 24, 10):
        for x in range(ix0 + 12, ix1 - 16, 16):
            table(x, z, x + 10, z + 4, "acacia_planks", "acacia_log")
            stool(x + 4, z + 5, "acacia_planks")
            emit(pick(BOOKS), x + 2, 3, z + 1, x + 4, 4, z + 3)
    emit("cloth_black", cx - 30, 8, iz1 - 1, cx + 30, 28, iz1)
    emit("cloth_white", cx - 20, 20, iz1 - 2, cx - 8, 21, iz1 - 1)
    emit("walnut_planks", cx - 2, 0, iz1 - 14, cx + 2, 4, iz1 - 12)
    emit("walnut_planks", cx - 3, 4, iz1 - 15, cx + 3, 5, iz1 - 11)
    shelves(ix0, iz0 + 30, ix0 + 2, iz1 - 4, 14)
    shelves(ix1 - 2, iz0 + 30, ix1, iz1 - 4, 14)
    for x in range(ix0 + 30, ix1 - 20, 40):
        for z in range(iz0 + 30, iz1 - 10, 40):
            chandelier(x, z, 38, 10)
    spot("headmistress", cx, iz0 + 28, 0, [ix0, iz0, ix1, iz0 + 34])
    spot("lecturer", cx + 8, iz1 - 8, 0, [ix0, iz0 + 34, ix1, iz1])
    spot("trainer", (yx0 + yx1) // 2, yz0 + 24, 180, [yx0, yz0, yx1, yz1])
    spot("academy_door", cx, hz0 - 6, 180, [cx - 24, hz0 - 20, cx + 24, hz0 + 24])


def keep_inside(kp):
    kx0, kx1, kz0, kz1 = kp
    ix0, ix1, iz0, iz1 = inside(kx0, kx1, kz0, kz1, 3)
    cx = (ix0 + ix1) // 2
    # the great hall: the warden's throne on a dais to the north, two long tables, banners
    emit("polished_stone", cx - 24, 0, iz0, cx + 24, 3, iz0 + 20)
    emit("gold_block", cx - 5, 3, iz0 + 4, cx + 5, 7, iz0 + 10)
    emit("gold_block", cx - 5, 7, iz0 + 4, cx + 5, 18, iz0 + 6)
    emit("cloth_blue", cx - 20, 8, iz0, cx - 12, 30, iz0 + 1)
    emit("cloth_blue", cx + 12, 8, iz0, cx + 20, 30, iz0 + 1)
    rug(cx - 6, iz0 + 20, cx + 6, iz1, "cloth_blue")
    for tx in (cx - 40, cx + 24):
        table(tx, iz0 + 30, tx + 16, iz1 - 14, "walnut_planks", "walnut_log", 2)
        for z in range(iz0 + 32, iz1 - 16, 6):
            stool(tx - 4, z, "walnut_planks")
            stool(tx + 18, z, "walnut_planks")
    for z in range(iz0 + 30, iz1 - 10, 24):
        chandelier(cx - 32, z, 31, 8)
        chandelier(cx + 32, z, 31, 8)
    spot("warden", cx + 10, iz0 + 12, 180, [ix0, iz0, ix1, iz1], y=3)
    spot("guard_keep", cx + 18, kz1 + 8, 180, None)


def interiors(info):
    temple_inside(info["cathedral"])
    ho = info["hostelry"]
    tavern_inside(*ho["tavern"])
    rooms = inn_inside(*ho["inn"])
    moot_inside(*ho["moot"])
    for (key, name, sx0, sx1, sz0, sz1, face) in info["shops"]:
        shop_inside(key, name, sx0, sx1, sz0, sz1, face)
    for (g, _cell, _n, _b, _c), (name, hx0, hx1, hz0, hz1, face, cloth) in zip(GUILDS, info["guilds"]):
        guild_inside(name, hx0, hx1, hz0, hz1, face, cloth, g)
    academy_inside(info["academy"])
    keep_inside(info["keep"])
    return rooms


# ---------------------------------------------------------------- the people of the city

# The city's people are agents (docs/design/ai-navigation.md): their files are written to
# data/levels/lanternford.agents/ (vox-convert copies them into the world folder), and each is placed
# in `world.agents` at its spot. Everyone is a cat character (no real-person likenesses); each stands
# 1.75 to 1.85 m, the height the buildings above are measured for.

# (spot, def id, name, character, kind, leash in metres, extra)
#   kind: shop (sells its stock, buys what players carry), keeper (the inn and the tavern: a shop too),
#   guild, giver (a one-off gift), warden (the Crypt's quest), sage (talks), guard
PEOPLE = [
    ("headmistress", "headmistress", "Headmistress Orla", "cat_office", "giver", 1.5,
     {"gift": "coin_copper:20", "flag": "purse", "hello": "Welcome to the Academy of First Steps! Every newcomer gets a purse from me.",
      "give": "Here: twenty coins. Copper Street is south of the square.", "after": "Spent your purse yet? Copper Street has everything."}),
    ("lecturer", "lecturer", "Master Pim", "cat_scientist", "sage", 2.0,
     {"hello": "The Station Gate in the square goes up to the station. Every street here leads to a gate.",
      "more": "Four gates, four roads: the Crown to the harbour, the Barrow south, the Greenwood west, the Crossroads east."}),
    ("trainer", "trainer", "Sergeant Brask", "cat_knight", "giver", 6.0,
     {"gift": "coin_copper:5", "flag": "drilled", "hello": "Stand up straight! A drill in my yard earns a newcomer a few coins.",
      "give": "Good drill. Five coins, and don't spend them on cider.", "after": "You've had your drill. Go and see the city."}),
    ("priestess", "priestess", "Sister Maren", "cat_wizard", "giver", 2.0,
     {"gift": "healing_potion:1", "flag": "blessed", "hello": "The Dawn keeps you, traveller. Will you take a blessing?",
      "give": "Take this flask of the Dawn's water. It mends what hurts.", "after": "Go in light."}),
    ("barkeep", "barkeep", "Dunstan the barkeep", "cat_barista", "keeper", 2.5,
     {"hello": "Welcome to the Tipsy Kettle! Cider, stew, or a seat by the hearth?", "stock": {"bread": 12, "cheese": 6, "pie": 6, "milk": 10}}),
    ("innkeeper", "innkeeper", "Hetty the innkeeper", "cat_sweater", "keeper", 1.5,
     {"hello": "The Sleeping Gull has clean beds and a quiet stair. What can I do for you?", "stock": {"bread": 8, "candle": 12, "egg": 10}}),
    ("reeve", "reeve", "Reeve Aldous", "cat_royal", "sage", 1.5,
     {"hello": "The Moot Hall sits when the bell rings. Mind the city's peace while you are here.",
      "more": "Lanternford has stood behind its wall a thousand years. The keep watches the harbour; the cathedral watches us all."}),
    ("warden", "keep_warden", "Warden Ysolde", "cat_hero", "sage", 3.0,
     {"hello": "The Keep watches the harbour and the Crown Gate. Nothing passes unseen.",
      "more": "Stay out of Cutpurse Lane after dark, and keep to the Ringway if you walk the wall."}),
    ("guard_keep", "keep_guard", "Keep guard", "cat_knight", "guard", 2.0, {}),
    ("shop_scrolls", "scribe", "Quillon the scribe", "cat_detective", "shop", 2.0,
     {"hello": "Scrolls, paper and maps of the city, all in a good hand.", "stock": {"paper": 20, "ink": 8, "map_scroll": 3}}),
    ("shop_potions", "herbalist", "Mother Bramble", "cat_gardener", "shop", 2.0,
     {"hello": "Tonics, draughts and a healing flask for the brave.", "stock": {"mushroom": 10, "honey": 4, "healing_potion": 6}}),
    ("shop_charms", "charmseller", "Tindra the charm-seller", "cat_lucky", "shop", 2.0,
     {"hello": "A charm for luck, a bead for love, a whistle for a lost dog.", "stock": {"bell": 2, "whistle": 6, "amulet": 1}}),
    ("shop_jeweller", "jeweller", "Garnet the jeweller", "cat_royal", "shop", 2.0,
     {"hello": "Rings and stones, cut in Lanternford. Look, don't lick.", "stock": {"gem_red": 2, "gem_blue": 2, "ring": 3}}),
    ("shop_courier", "courier", "Swift the courier", "cat_explorer", "shop", 2.0,
     {"hello": "Letters to the harbour, parcels to the keep, and the gear for a long road.", "stock": {"rope": 6, "basket": 4, "compass": 2}}),
    ("shop_quills", "stationer", "Vellum the stationer", "cat_office", "shop", 2.0,
     {"hello": "Quills, ink and fine books, for the scholar in you.", "stock": {"paper": 20, "candle": 10, "book": 4}}),
    ("shop_butcher", "butcher", "Hock the butcher", "cat_chef", "shop", 2.0,
     {"hello": "Fresh this morning, all of it. The sausages are a secret recipe.", "stock": {"egg": 12, "meat": 10, "salt": 6}}),
    ("shop_baker", "baker", "Bryn the baker", "cat_chef", "shop", 2.0,
     {"hello": "Honey loaves, currant buns, and a pie if you're quick.", "stock": {"bread": 20, "pie": 6, "flour": 8}}),
    ("shop_dairy", "dairymaid", "Milla the dairymaid", "cat_pajamas", "shop", 2.0,
     {"hello": "Milk from the Greenwood farms, and the best cheese this side of the wall.", "stock": {"egg": 10, "cheese": 8, "milk": 12}}),
    ("shop_smith", "smith", "Anvil Tom", "cat_firefighter", "shop", 2.0,
     {"hello": "Buckles mended, tools made. Mind the sparks.", "stock": {"hoe": 2, "pickaxe": 2, "hammer": 3}}),
    ("shop_armourer", "armourer", "Corra the armourer", "cat_knight", "shop", 2.0,
     {"hello": "Leather and iron, fitted while you wait.", "stock": {"leather": 6, "ingot_iron": 4, "key": 2}}),
    ("shop_weapons", "bladesmith", "Edric the bladesmith", "cat_ninja", "shop", 2.0,
     {"hello": "A keen edge for a keen traveller. Swords, bows, and arrows by the score.", "stock": {"knife": 4, "iron_sword": 2, "hunting_bow": 2}}),
    ("shop_tailor", "tailor", "Pinna the tailor", "cat_ballerina", "shop", 2.0,
     {"hello": "Cloaks and scarves, cut to your size. Stand still, please.", "stock": {"wool": 10, "cloth": 8, "thread": 12}}),
    ("shop_pets", "menagerie", "Fenn of the menagerie", "cat_cowboy", "shop", 2.0,
     {"hello": "Seed for the pigeons, a lead for your dog, and a kitten to visit.", "stock": {"wheat_seed": 20, "feather": 10, "lead": 4}}),
    ("shop_art", "painter", "Lumi the painter", "cat_painter", "shop", 2.0,
     {"hello": "A little painting of the harbour? Or a sketch of you, quickly?", "stock": {"paper": 10, "ink": 6, "glass_bottle": 6}}),
    ("shop_curios", "magpie", "Old Magpie", "cat_pirate", "shop", 2.0,
     {"hello": "Oddments and curios! I buy anything shiny, and most things that aren't.", "stock": {"cup": 4, "jug": 3, "lantern": 2}}),
    ("master_guild_light", "lightkeeper", "Lightkeeper Aurel", "cat_wizard", "guild", 2.0, {"guild": "the Lightkeepers"}),
    ("master_guild_shadow", "shadowmender", "Shadowmender Vex", "cat_ninja", "guild", 2.0, {"guild": "the Shadowmenders"}),
    ("master_guild_grove", "grovekeeper", "Grovekeeper Fern", "cat_gardener", "guild", 2.0, {"guild": "the Grovekeepers"}),
    ("master_guild_shield", "shieldbearer", "Shieldbearer Holt", "cat_knight", "guild", 2.0, {"guild": "the Shieldbearers"}),
    ("master_guild_way", "wayfinder", "Wayfinder Rook", "cat_explorer", "guild", 2.0, {"guild": "the Wayfinders"}),
    ("master_guild_rune", "runewright", "Runewright Isolde", "cat_scientist", "guild", 2.0, {"guild": "the Runewrights"}),
    ("master_guild_quick", "quickhand", "Quickhand Nim", "cat_detective", "guild", 2.0, {"guild": "the Quickhands"}),
    ("master_guild_star", "stargazer", "Stargazer Ondine", "cat_astronaut", "guild", 2.0, {"guild": "the Stargazers"}),
]

# townsfolk who walk about in the open: (def id, name, character, x, z, leash in metres)
TOWNSFOLK = [
    ("lamplighter", "Pell the lamplighter", "cat", 60, -40, 12),
    ("flowerseller", "Wren the flower-seller", "cat_gardener", -30, 60, 10),
    ("tobin", "Old Tobin", "cat_sweater", 20, 70, 8),
    ("crier", "Town crier Bellamy", "cat_rockstar", 0, -140, 14),
    ("juggler", "Juggling Jory", "cat_dj", -120, 0, 12),
    ("captain", "Captain Sorrel", "cat_sailor", 1280, -1600, 5),
    ("netmender", "Nell the net-mender", "cat_pirate", 1280, -1760, 5),
]
TOWNSFOLK_SAY = {
    "lamplighter": "Every lamp in the city, every evening. That's my round.",
    "flowerseller": "Flowers for the Sister's altar? The parks have the best blossom.",
    "tobin": "When I was young the harbour froze over one winter. Copper Street's the place to spend a coin.",
    "crier": "Hear ye! The Academy of First Steps welcomes newcomers, east along Sunrise Street!",
    "juggler": "Watch this! ...oops. A coin for the juggler? No? Fair.",
    "captain": "The Sea Arch opens at high tide. Fair winds, friend.",
    "netmender": "Mind the nets. The lighthouse has burned every night for a hundred years.",
}
# gate guards, one inside each gate: (x, z)
GATE_GUARDS = [(30, HALF - 60), (-30, -HALF + 60), (HALF - 60, 30), (-HALF + 60, -30)]
# the Crypt's warden (the crypt_heart quest's giver, data/quests.json): in Lantern Square, a few steps
# from where you come down, as the yard's warden stood beside you
WARDEN_AT = (28, 36)

AGENTS_DIR = ROOT / "data" / "levels" / "lanternford.agents"

WALKER = {"profile": "walker", "version": 1, "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
          "swims": False, "opens_doors": True, "flags": {"flame": "never", "liquid": "never", "burning": "never", "slow": 2.0},
          "tags": {"burnable": 1.2}, "blocks": {"cobblestone": 0.6, "gravel": 0.7, "mud": 4.0},
          "search": {"radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2}, "smooth": True}

# brains: a shopkeeper behind its counter (refills its purse), someone who stands and greets, a
# townsperson who ambles about, and a guard
BRAINS = {
    "counter": {"brain": "counter", "version": 1, "root": {"selector": [
        {"guard": {"player_near": 4}, "do": {"sequence": [{"face": "nearest_player"}, {"succeed": {"cooldown": 40, "do": {"say": "shop_greet"}}}, {"wait": 1}]}},
        {"guard": {"blackboard": ["item_coin_copper", "<", 400]}, "do": {"sequence": [{"add": ["item_coin_copper", 20]}, {"wait": 10}]}},
        {"sequence": [{"wander": 1.5}, {"wait": 8}]}]}},
    "stand": {"brain": "stand", "version": 1, "root": {"selector": [
        {"guard": {"player_near": 4}, "do": {"sequence": [{"face": "nearest_player"}, {"succeed": {"cooldown": 40, "do": {"say": "hello"}}}, {"wait": 1}]}},
        {"sequence": [{"wander": 1.5}, {"wait": 10}]}]}},
    "amble": {"brain": "amble", "version": 1, "root": {"selector": [
        {"guard": {"player_near": 3}, "do": {"sequence": [{"face": "nearest_player"}, {"succeed": {"cooldown": 45, "do": {"say": "hello"}}}, {"wait": 2}]}},
        {"sequence": [{"wander": 8}, {"random": [{"wait": 4}, {"wait": 9}], "weights": [2, 1]}]}]}},
    "watch": {"brain": "watch", "version": 1, "root": {"selector": [
        {"guard": {"blackboard": ["hostile", "==", True]}, "do": {"sequence": [{"face": "nearest_player"}, {"succeed": {"cooldown": 10, "do": {"say": "halt"}}}, {"follow": "nearest_player", "distance": 2}]}},
        {"guard": {"player_near": 4}, "do": {"sequence": [{"face": "nearest_player"}, {"succeed": {"cooldown": 30, "do": {"say": "guard_greet"}}}, {"wait": 1}]}},
        {"sequence": [{"wander": 4}, {"wait": 6}]}]}},
}

LINES = {
    "shop_greet": "Come in, come in! Have a look round.",
    "hello": "Good day to you!",
    "halt": "Stop right there. The watch has a word for you.",
    "guard_greet": "Keep to the streets and we'll get along.",
}


def shop_dialogue(did, hello):
    return {"dialogue": did, "version": 1, "start": ["night", "again", "hello"], "nodes": {
        "hello": {"line": hello, "do": [{"remember": "met"}],
                  "choices": [{"text": "Let's trade.", "do": [{"shop": "open"}]}, {"text": "Bye."}]},
        "again": {"if": {"flag": "met"}, "line": "Back again? Good, good.",
                  "choices": [{"text": "Let's trade.", "do": [{"shop": "open"}]}, {"text": "Just looking."}]},
        "night": {"if": {"hours": [22, 6]}, "line": "Shut for the night, I'm afraid. Come back with the sun.",
                  "choices": [{"text": "Goodnight."}]}}}


def giver_dialogue(did, x):
    item = x["gift"]
    return {"dialogue": did, "version": 1, "start": ["after", "hello"], "nodes": {
        "hello": {"line": x["hello"], "choices": [{"text": "Yes, please.", "next": "give"}, {"text": "Not now."}]},
        "give": {"line": x["give"], "do": [{"give_item": item}, {"remember": x["flag"]}], "choices": [{"text": "Thank you!"}]},
        "after": {"if": {"flag": x["flag"]}, "line": x["after"], "choices": [{"text": "I will."}]}}}


def sage_dialogue(did, x):
    return {"dialogue": did, "version": 1, "start": ["hello"], "nodes": {
        "hello": {"line": x["hello"], "choices": [{"text": "Tell me more.", "next": "more"}, {"text": "Thank you."}]},
        "more": {"line": x["more"], "choices": [{"text": "Thank you."}]}}}


def guild_dialogue(did, guild, flag):
    return {"dialogue": did, "version": 1, "start": ["member", "hello"], "nodes": {
        "hello": {"line": f"Welcome to the hall of {guild}. We take anyone willing to learn.",
                  "choices": [{"text": "I would like to join.", "next": "join"}, {"text": "Just looking."}]},
        "join": {"line": f"Then you are one of {guild} from today. Wear it well.", "do": [{"remember": flag}],
                 "choices": [{"text": "I will."}]},
        "member": {"if": {"flag": flag}, "line": f"Welcome back to the hall of {guild}, friend.", "choices": [{"text": "Good to be back."}]}}}


GUARD_TALK = {"dialogue": "guard_talk", "version": 1, "start": ["night", "hello"], "nodes": {
    "hello": {"line": "Evening, traveller. I keep the gate and the peace, in that order.",
              "choices": [{"text": "What are the rules here?", "next": "rules"}, {"text": "Bye."}]},
    "night": {"if": {"hours": [21, 5]}, "line": "Late to be out. Keep your voice down near the houses.", "choices": [{"text": "Goodnight."}]},
    "rules": {"line": "Trade on Copper Street, build only where you may, and leave the lanterns lit.", "choices": [{"text": "Fair enough."}]}}}


def townsfolk_dialogue(did, line):
    return {"dialogue": did, "version": 1, "start": ["hello"], "nodes": {"hello": {"line": line, "choices": [{"text": "Good day."}]}}}


def warden_dialogue():
    """The crypt_heart quest's giver (data/quests.json `giver: warden`), at the Barrow Stone."""
    door = "the Generated Crypt's doorway, in the square east of the Station Gate"
    return {"dialogue": "warden", "version": 1,
            "start": ["done", "handin", "waiting_enter", "waiting_boss", "waiting_exit", "hello"], "nodes": {
                "done": {"if": {"quest_done": "crypt_heart"}, "line": "The Crypt is quiet now. Thank you."},
                "handin": {"if": {"quest_step": "crypt_heart:return"}, "line": "You have it!",
                           "choices": [{"text": "I have it.", "do": [{"quest_advance": "crypt_heart"}], "next": "paid"}]},
                "paid": {"line": "150 coins and the ring are yours. They will be in your bag."},
                "waiting_enter": {"if": {"quest_step": "crypt_heart:enter"}, "line": f"Go through {door}. Bring me its Heart."},
                "waiting_boss": {"if": {"quest_step": "crypt_heart:boss"}, "line": f"The Crypt Lord still holds the Heart. Back through {door}."},
                "waiting_exit": {"if": {"quest_step": "crypt_heart:exit"}, "line": "You have the Heart: leave the Generated Crypt by its doorway and bring the Heart to me."},
                "hello": {"line": "I keep the peace in Lantern Square. The Crypt's lord keeps a Heart that is not his.",
                          "choices": [{"text": "Any work?", "next": "offer"}]},
                "offer": {"line": f"Go through {door}. Take the Heart and bring it to me.",
                          "choices": [{"text": "I will do it.", "do": [{"start_quest": "crypt_heart"}]}]}}}


def agents():
    """Writes the city's agent files and returns its placed agents."""
    defs, dialogues, placed = [], {}, []

    def person(did, name, character, brain, dialogue, roles=None, blackboard=None):
        d = {"id": did, "name": name, "look": {"character": character}, "profile": "walker", "brain": brain,
             "dialogue": dialogue, "speed": 1.2}
        if roles:
            d["roles"] = roles
        if blackboard:
            d["blackboard"] = blackboard
        defs.append(d)

    def place(did, at, leash, factions=True):
        placed.append({"def": did, "at": [at[0], at[1], at[2]], "leash_m": leash,
                       **({"params": {"factions": ["lanternford"]}} if factions else {})})

    for key, did, name, character, kind, leash, x in PEOPLE:
        sp = SPOTS[key]
        at = [sp["at"][0] + 0.5, sp["at"][1], sp["at"][2] + 0.5]
        if kind in ("shop", "keeper"):
            bb = {"item_coin_copper": 400, **{f"item_{k}": n for k, n in x["stock"].items()}}
            dialogues[f"shop_{did}"] = shop_dialogue(f"shop_{did}", x["hello"])
            person(did, name, character, "counter", f"shop_{did}", roles=["shopkeeper"], blackboard=bb)
        elif kind == "giver":
            dialogues[did] = giver_dialogue(did, x)
            person(did, name, character, "stand", did)
        elif kind == "sage":
            dialogues[did] = sage_dialogue(did, x)
            person(did, name, character, "stand", did)
        elif kind == "guild":
            dialogues[did] = guild_dialogue(did, x["guild"], f"joined_{did}")
            person(did, name, character, "stand", did)
        elif kind == "guard":
            person(did, name, character, "watch", "guard_talk", roles=["guard"])
        place(did, at, leash)
    dialogues["guard_talk"] = GUARD_TALK
    person("gate_guard", "Gate guard", "cat_knight", "watch", "guard_talk", roles=["guard"])
    for (x, z) in GATE_GUARDS:
        place("gate_guard", [x + 0.5, 0, z + 0.5], 5.0)
    for did, name, character, x, z, leash in TOWNSFOLK:
        dialogues[did] = townsfolk_dialogue(did, TOWNSFOLK_SAY[did])
        person(did, name, character, "amble", did)
        place(did, [x + 0.5, 0, z + 0.5], leash)
    dialogues["warden"] = warden_dialogue()
    person("warden", "Warden of the Barrow", "cat_hero", "stand", "warden")
    place("warden", [WARDEN_AT[0] + 0.5, 0, WARDEN_AT[1] + 0.5], 2.0)

    # the folder, written whole each time
    import shutil
    if AGENTS_DIR.exists():
        shutil.rmtree(AGENTS_DIR)
    for sub in ("brains", "profiles", "dialogue"):
        (AGENTS_DIR / sub).mkdir(parents=True, exist_ok=True)
    write = lambda path, obj: path.write_text(json.dumps(obj, indent=1) + "\n")
    write(AGENTS_DIR / "defs.json", {"version": 1, "agents": defs})
    write(AGENTS_DIR / "lines.json", {"version": 1, "lines": LINES})
    write(AGENTS_DIR / "profiles" / "walker.json", WALKER)
    for name, b in BRAINS.items():
        write(AGENTS_DIR / "brains" / f"{name}.json", b)
    for name, d in dialogues.items():
        write(AGENTS_DIR / "dialogue" / f"{name}.json", d)
    files = 3 + len(BRAINS) + len(dialogues)
    assert files <= 64 and len(defs) <= 64, (files, len(defs))
    return placed


def triggers():
    """Two boxes that greet newcomers (lanternford.scripts/welcome.luau): one where you come down into
    Lantern Square, one at the Academy's door."""
    ad = SPOTS["academy_door"]["room"]
    return [
        {"name": "welcome", "script": "welcome", "fn": "on_enter", "watch": {"box": {"from": [-24, 0, 10], "to": [23, 12, 30]}},
         "on": ["enter"],
         "params": {"message": "Welcome to Lanternford! New here? The Academy of First Steps is east along Sunrise Street."}},
        {"name": "academy door", "script": "welcome", "fn": "on_enter",
         "watch": {"box": {"from": [ad[0], 0, ad[1]], "to": [ad[2] - 1, 12, ad[3] - 1]}}, "on": ["enter"],
         "params": {"message": "The Academy of First Steps. Headmistress Orla, at the desk inside, has a purse for every newcomer."}},
    ]


# ---------------------------------------------------------------- the level


def build():
    ground()
    streets()
    walls()
    square()
    barrow_stone()
    pads()
    cat = cathedral()
    kp = keep()
    ac = academy()
    ho = hostelry()
    shops = market()
    guilds = [guild_hall(cell, name, block, cloth) for (_, cell, name, block, cloth) in GUILDS]
    lane_z = cutpurse_lane()
    piers = harbour()
    park("park_w")
    park("park_e")
    practice_ground()
    houses = 0
    for i in CELLS:
        for j in CELLS:
            if (i, j) in CLAIM:
                continue
            houses += residential(i, j)
    street_lamps()
    info = {"cathedral": cat, "keep": kp, "academy": ac, "hostelry": ho, "shops": shops,
            "guilds": guilds, "lane_z": lane_z, "piers": piers, "houses": houses}
    info["inn_rooms"] = interiors(info)
    return info


def main():
    info = build()
    level = {
        "name": "Lanternford",
        "about": (
            "Lanternford, the walled city that is the first place on the planet Home: 1 km across, "
            "a wall with four gates (the Crown, Barrow, Greenwood and Crossroads gates), the Ringway "
            "inside it, an inner ring of four streets, Spire Avenue and Sunrise Street crossing at "
            "Lantern Square, where you come down from the station; the Cathedral of the Dawn and its "
            "grave garden, the Barrow Stone (the Crypt's gate), the Warden's Keep, the Academy of First Steps, the "
            "Tipsy Kettle, the Sleeping Gull and the Moot Hall, sixteen shops on Copper Street, "
            "eight guild halls, Cutpurse Lane, the Harbour behind the Sea Arch, two parks and "
            f"{info['houses']} houses. Blocks are a quarter of a metre; (0, 0, 0) is the middle of "
            "Lantern Square, -z is north. The doorway at z 23 goes up to the station, orbit, to "
            "its Planet Gate. Made by tools/assets/build_city.py."
        ),
        "world": {
            "biome": "meadow",
            "sky": "earth",
            "time": 17.6,
            "relief": {"amount": 1.0},
            "clouds": 0.25,
            "agents": agents(),
            "triggers": triggers(),
            "portals": [
                {
                    "name": "station",
                    "at": [0, 0, 23.0],
                    "axis": "z",
                    "size": [16, 32],
                    "level": "orbit",
                    "url": ":7784",
                    "arrive": [0, 0, -23.0],
                    "yaw": 180,
                }
            ],
        },
        # the city's own bounds (a level's default is smaller): the wall's square, from the ground
        # it lays to above the cathedral's spire
        "bounds": {"lo": [-HALF, GROUND - 8, -HALF], "hi": [HALF, 320, HALF]},
        "boxes": BOXES,
    }
    with OUT.open("w") as f:
        f.write("{\n")
        for key in ("name", "about", "world", "bounds"):
            f.write(f" {json.dumps(key)}: {json.dumps(level[key])},\n")
        f.write(' "boxes": [\n')
        for n, b in enumerate(BOXES):
            f.write("  " + json.dumps(b, separators=(",", ":")) + (",\n" if n + 1 < len(BOXES) else "\n"))
        f.write(" ]\n}\n")
    print(f"{OUT}: {len(BOXES)} boxes, {info['houses']} houses, {OUT.stat().st_size // 1024} KB; "
          f"the Crypt's gate at {CRYPT_GATE_AT}")
    write_echo(level)
    return info


# The part of the city a doorway into it shows (crates/vox-world/src/portals.rs, `echo_text`): the
# boxes within ECHO_R of where you arrive from the station, Limbo and the Void (0, 21, 19). A
# portal's echo reads this rather than the whole 8 MB level, which the browser would fetch and
# parse on its one thread. ECHO_R is past the largest echo radius (64 m, 256 blocks) and its
# margin, so the echo is the same as one cut from the whole level.
ECHO = OUT.with_suffix(".echo")
ECHO_AT = (0, 19)
ECHO_R = 384


def write_echo(level):
    lo = (ECHO_AT[0] - ECHO_R, ECHO_AT[1] - ECHO_R)
    hi = (ECHO_AT[0] + ECHO_R, ECHO_AT[1] + ECHO_R)

    def near(b):
        return (min(b["from"][0], b["to"][0]) <= hi[0] and max(b["from"][0], b["to"][0]) >= lo[0]
                and min(b["from"][2], b["to"][2]) <= hi[1] and max(b["from"][2], b["to"][2]) >= lo[1])

    boxes = [b for b in BOXES if near(b)]
    echo = {"name": level["name"], "world": level["world"], "bounds": level["bounds"],
            "echo": {"lo": [lo[0], lo[1]], "hi": [hi[0], hi[1]]}}
    with ECHO.open("w") as f:
        f.write("{\n")
        for key in ("name", "world", "bounds", "echo"):
            f.write(f" {json.dumps(key)}: {json.dumps(echo[key])},\n")
        f.write(' "boxes": [\n')
        for n, b in enumerate(boxes):
            f.write("  " + json.dumps(b, separators=(",", ":")) + (",\n" if n + 1 < len(boxes) else "\n"))
        f.write(" ]\n}\n")
    print(f"{ECHO}: {len(boxes)} boxes, {ECHO.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
