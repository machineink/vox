#!/usr/bin/env python3
"""Orbit: a station 250 km above the planet, the world turning slowly beneath it.

    the Hub          where you arrive from Lanternford's Station Gate: a deck under a glass dome open at its crown,
                     its outer ring glass underfoot (the planet below), the Down Gate (back to
                     the dark sea) on its west side, the Ember Gate (to the islands on the planet
                     Ember) on its east, the Planet Gate (down to Lanternford, the city on the planet) to the north,
                     and the Pale Gate (to the Void's Circle on the planet Lumen) to the south
    the Mast         an antenna mast and dish standing on the truss east of the Hub
    the Truss        a lattice spine running east and west, with a walkway along it
    the Arrays       four pairs of solar wings off the truss, dark cells in metal frames
    the Radiators    white fins standing up and down from the truss near the Hub
    the Habitats     a long module at each end of the truss, lit inside, with window bands
    the Lander       a small ship docked to the north of the Hub, on a short tunnel; its cabin's
                     far end is a doorway down to the Moon (data/worlds/moon)
    the Wheel        a ring corridor round the Hub, crossing the truss east and west, in four
                     quarters: the Greenhouse (north-east, under glass), the Commons (south-east),
                     the Observatory (south-west, a glass floor over the planet) and the Quarters
                     (north-west); four girders reach to it from the dome
    the South Spoke  a corridor from the Hub's south door out to the Wheel
    the Freighter    a cargo ship docked to the Wheel's south side, its hold stacked with crates

From the planet's ground (data/worlds/home) the same station crosses the sky (planet.ron's
`station`, docs/design/sky-station.md), drawn from this plan: the dome, the truss and habitats, the
Wheel, the wings, the lander and the freighter.

The sky (`"sky": "orbit"`) draws the planet below, its rim 15.8° under eye level, and the sun
and stars; the station is all there is in the world. Nothing is under it but a long way down.

    python3 tools/assets/build_orbit.py        # writes data/levels/orbit.json

Coordinates are half-metre units (the file is written at quarter-metre blocks, twice these
numbers, by rescale_level.py); you walk at y = 0 (the decks are at y = -1).
"""
import json
import math
from pathlib import Path

from rescale_level import rescale

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "data" / "levels" / "orbit.json"

boxes = []
cells = []
carved = []  # openings: single blocks go in after boxes, so these are cut from both


def carve(a, b):
    box("air", a, b)
    carved.append((a, b))


def box(block, a, b, **kw):
    boxes.append({"block": block, "from": list(a), "to": list(b), **kw})


def put(x, y, z, block):
    cells.append([x, y, z, block])


def disc(block, cx, cz, y, r):
    box(block, (math.floor(cx - r), y, math.floor(cz - r)), (math.ceil(cx + r), y, math.ceil(cz + r)), round=1.0)


def dome(cx, cz, y0, r):
    """A glass hemisphere one block thick, ribbed with metal every 30 degrees, open where the
    truss comes in (east and west) and where the tunnel leaves (north)."""
    for x in range(math.floor(cx - r - 1), math.ceil(cx + r + 1) + 1):
        for z in range(math.floor(cz - r - 1), math.ceil(cz + r + 1) + 1):
            for y in range(y0, y0 + r + 2):
                d = math.sqrt((x + 0.5 - cx) ** 2 + (y - y0 + 0.5) ** 2 + (z + 0.5 - cz) ** 2)
                if not (r - 0.5 <= d < r + 0.5):
                    continue
                dx, dz = x - cx, z - cz
                # an open oculus at the top, rimmed in metal (nothing may stand over the middle:
                # the world's spawn is the top of whatever is there)
                ring = math.hypot(dx + 0.5, dz + 0.5)
                if ring < 4.5:
                    continue
                if ring < 5.5 and y > y0 + r - 2:
                    put(x, y, z, "metal")
                    continue
                # doorways: the truss east and west, the tunnel north
                if y < y0 + 5 and abs(dz) <= 2 and abs(dx) > r - 3:
                    continue
                if y < y0 + 5 and abs(dx) <= 2 and dz < -(r - 3):
                    continue
                # and the South Spoke's door
                if y < y0 + 5 and abs(dx) <= 2 and dz > r - 3:
                    continue
                a = math.degrees(math.atan2(dz, dx)) % 30
                rib = a < 2.2 or a > 27.8 or y == y0
                put(x, y, z, "metal" if rib else "glass")


def ring_wall(cx, cy, r, z0, z1, along_z=True, window=None):
    """A cylinder one block thick along z, `r` round its axis at (cx, cy); `window(y, z)` picks
    glass for window bands, concrete otherwise; metal caps at both ends."""
    for z in range(z0, z1 + 1):
        for x in range(math.floor(cx - r - 1), math.ceil(cx + r + 1) + 1):
            for y in range(math.floor(cy - r - 1), math.ceil(cy + r + 1) + 1):
                d = math.hypot(x + 0.5 - cx, y + 0.5 - cy)
                end = z in (z0, z1)
                if end and d < r + 0.5:
                    put(x, y, z, "metal")
                elif r - 0.5 <= d < r + 0.5:
                    put(x, y, z, "glass" if window and window(y, z) else "concrete")


def truss(x0, x1):
    """The spine: four metal beams along x with cross bracing every six blocks, and a tiled
    walkway down its middle."""
    lo, hi = min(x0, x1), max(x0, x1)
    for y in (-1, 4):
        for z in (-3, 3):
            box("metal", (lo, y, z), (hi, y, z))
    box("tile", (lo, -1, -2), (hi, -1, 2))
    for x in range(lo, hi + 1, 6):
        box("metal", (x, -1, -3), (x, 4, -3))
        box("metal", (x, -1, 3), (x, 4, 3))
        box("metal", (x, 4, -3), (x, 4, 3))
        # one diagonal per bay, alternating
        for k in range(6):
            y = -1 + k
            put(x + k, y, -3 if (x // 6) % 2 else 3, "metal")
    # lights along the walkway's edge
    for x in range(lo + 3, hi + 1, 12):
        put(x, -1, -2, "lamp")
        put(x, -1, 2, "lamp")


def array_wing(x, side, reach=62):
    """A solar wing off the truss at `x`, reaching out to `side` (+1 south, -1 north) as far as
    `reach`: a mast out from the truss, then a sheet of dark cells in a metal frame."""
    z_in, z_out = 6 * side, reach * side
    zl, zh = min(z_in, z_out), max(z_in, z_out)
    box("metal", (x, 1, 3 * side), (x, 1, z_in))  # the boom
    box("obsidian", (x - 7, 1, zl), (x + 7, 1, zh))  # the cells
    for zz in range(zl, zh + 1, 8):  # the frame
        box("metal", (x - 7, 1, zz), (x + 7, 1, zz))
    box("metal", (x - 8, 1, zl), (x - 8, 1, zh))
    box("metal", (x + 8, 1, zl), (x + 8, 1, zh))


# The Wheel: a ring corridor round the Hub, its walls' middles at these radii (half-metres), its
# floor at y -1 and its roof at y 6
WHEEL_IN, WHEEL_OUT, WHEEL_TOP = 93, 99, 6


def quarter(a):
    """Which quarter of the Wheel the angle `a` (degrees, east 0, south 90: z runs south) is in,
    or None at the four junctions (the truss east and west, the spokes north and south)."""
    a = (a + 360) % 360
    for mid in (0, 90, 180, 270):
        if min(abs(a - mid), 360 - abs(a - mid)) < 9:
            return None
    if a < 90:
        return "commons"
    if a < 180:
        return "observatory"
    if a < 270:
        return "quarters"
    return "greenhouse"


def wheel():
    """The Wheel: floor and roof in an annulus, an inner wall of concrete with a window band, an
    outer wall of glass between metal ribs, lamps in the roof; each quarter's own floor, roof
    and furniture."""
    lo = -(WHEEL_OUT + 1)
    for x in range(lo, -lo + 1):
        for z in range(lo, -lo + 1):
            d = math.hypot(x + 0.5, z + 0.5)
            if not (WHEEL_IN - 0.5 <= d < WHEEL_OUT + 0.5):
                continue
            a = math.degrees(math.atan2(z + 0.5, x + 0.5))
            q = quarter(a)
            inner = d < WHEEL_IN + 0.5
            outer = d >= WHEEL_OUT - 0.5
            # the floor: earth in the Greenhouse, glass across the Observatory's middle
            floor = "tile"
            if q == "greenhouse" and not (inner or outer):
                floor = "dirt"
            elif q == "observatory" and WHEEL_IN + 1.5 <= d < WHEEL_OUT - 1.5:
                floor = "glass"
            put(x, -1, z, floor)
            put(x, -2, z, "metal")
            # the roof: glass over the Greenhouse, lamps every 10 degrees down the middle
            roof = "glass" if q == "greenhouse" and not (inner or outer) else "metal"
            if not (inner or outer) and abs(d - (WHEEL_IN + WHEEL_OUT) / 2) < 0.5 and (a % 10) < 1.2:
                roof = "lamp"
            put(x, WHEEL_TOP, z, roof)
            if inner:
                for y in range(0, WHEEL_TOP):
                    put(x, y, z, "glass" if y in (2, 3) else "concrete")
            elif outer:
                rib = (a % 12) < 1.5
                for y in range(0, WHEEL_TOP):
                    put(x, y, z, "metal" if rib or y in (0, WHEEL_TOP - 1) else "glass")
    # the quarters' furniture, along the middle of the corridor (two blocks clear each side)
    mid = (WHEEL_IN + WHEEL_OUT) / 2
    for deg in range(0, 360, 1):
        q = quarter(deg)
        if q is None:
            continue
        t = math.radians(deg)

        def at(r):
            return round(math.cos(t) * r - 0.5), round(math.sin(t) * r - 0.5)

        if q == "greenhouse":
            # planting beds along both walls, fruit trees every 15 degrees
            for r in (WHEEL_IN + 1, WHEEL_OUT - 1):
                x, z = at(r)
                put(x, 0, z, "moss" if deg % 3 else "leaves")
            if deg % 15 == 7:
                x, z = at(WHEEL_IN + 1)
                put(x, 0, z, "log")
                put(x, 1, z, "log")
                for y in (2, 3, 4):
                    put(x, y, z, "cherry_leaves")
        elif q == "commons" and deg % 12 == 6:
            # tables with benches either side, and a lamp post
            x, z = at(mid)
            put(x, 0, z, "planks")
            for r in (mid - 1.5, mid + 1.5):
                bx, bz = at(r)
                put(bx, 0, bz, "birch_planks")
        elif q == "commons" and deg % 12 == 0:
            x, z = at(WHEEL_OUT - 1)
            put(x, 0, z, "metal")
            put(x, 1, z, "metal")
            put(x, 2, z, "lamp")
        elif q == "observatory" and deg % 20 == 10:
            # telescopes on the inner side, looking out through the floor and the windows
            x, z = at(WHEEL_IN + 1)
            put(x, 0, z, "metal")
            put(x, 1, z, "metal")
            put(x, 2, z, "crystal")
        elif q == "quarters":
            if deg % 6 == 3:
                # bunks against the outer wall, two high
                x, z = at(WHEEL_OUT - 1)
                put(x, 0, z, "spruce_planks")
                put(x, 2, z, "spruce_planks")
            if deg % 6 == 0:
                # lockers on the inner side
                x, z = at(WHEEL_IN + 1)
                put(x, 0, z, "metal")
                put(x, 1, z, "metal")


def girder(deg, r0, r1, y):
    """A lattice girder two blocks square from radius `r0` out to `r1` at angle `deg`."""
    t = math.radians(deg)
    for k in range(r0 * 2, r1 * 2 + 1):
        r = k / 2
        x, z = round(math.cos(t) * r - 0.5), round(math.sin(t) * r - 0.5)
        for dy in (0, 1):
            put(x, y + dy, z, "metal")
        if k % 8 == 0:
            put(x, y + 2, z, "lumen" if k % 32 == 0 else "metal")


def freighter(z0):
    """A cargo ship docked nose-in to the Wheel's south side at `z0`: a long hull with a glass
    bridge at its stern end, crates in its hold, containers strapped along its back and engines
    glowing either side."""
    z1 = z0 + 42
    for z in range(z0, z1):
        t = (z - z0) / (z1 - z0)
        r = 4.0 + 4.0 * min(1.0, t * 4.0) ** 0.5
        for x in range(-9, 10):
            for y in range(-6, 10):
                d = math.hypot((x + 0.5) / r, (y - 1.5) / (r * 0.85))
                if 0.82 <= d < 1.0 or (z in (z0, z1 - 1) and d < 1.0):
                    if z > z1 - 7 and y >= 1:
                        put(x, y, z, "glass")
                    else:
                        put(x, y, z, "pearl" if y > -2 else "metal")
    box("tile", (-4, -1, z0 + 1), (4, -1, z1 - 2))  # the hold's floor
    for z in range(z0 + 6, z1 - 9, 4):  # crates in rows
        for x in (-4, 3):
            box("spruce_planks" if (z // 4) % 2 else "birch_planks", (x, 0, z), (x + 1, 1, z + 2))
    for z in range(z0 + 4, z1 - 8, 5):  # containers along its back
        box(("red_sandstone", "copper_ore", "azurite_ore")[(z // 5) % 3], (-3, 9, z), (2, 11, z + 3))
    for x in (-10, 9):  # engine pods
        box("metal", (x, 0, z0 + 14), (x + 1, 2, z0 + 30))
        box("magma", (x, 0, z0 + 13), (x + 1, 2, z0 + 13))
    for z in range(z0 + 3, z1 - 2, 8):
        put(0, 8, z, "lamp")


def main():
    # ---- the Hub: a tiled middle, then a ring of glass decking out to the dome, so the
    # planet shows under your feet (from eye height its rim is ten blocks out), crossed by
    # metal spokes
    disc("metal", 0, 0, -1, 21.5)
    disc("glass", 0, 0, -1, 20.5)
    disc("metal", 0, 0, -1, 9.5)
    disc("tile", 0, 0, -1, 8.5)
    disc("metal", 0, 0, -1, 2.5)
    disc("metal", 0, 0, -2, 9.5)  # the underside, under the middle only
    for i in range(8):  # the spokes
        a = i / 8 * math.tau + math.tau / 16
        for k in range(10, 21):
            put(round(math.cos(a) * k), -1, round(math.sin(a) * k), "metal")
    for i in range(8):  # lamps set in the tile, round the middle
        a = i / 8 * math.tau
        put(round(math.cos(a) * 6), -1, round(math.sin(a) * 6), "lamp")
    dome(0, 0, -1, 22)
    # the gates, west and east: a metal ring with lights each. The Down Gate (west) is back to
    # the dark sea; the Ember Gate (east, its mirror) is to the islands
    gx = -12
    # its mirror: the frame block that spans [11, 12), so its middle (11.5) mirrors the Down
    # Gate's (-11.5)
    ex = -gx - 1
    for x in (gx, ex):
        for dz, top in ((-5, 14), (4, 14)):
            box("metal", (x, 0, dz), (x, top, dz))
        box("metal", (x, 14, -5), (x, 15, 4))
        for y in (0, 5, 10):
            put(x, y, -5, "lumen")
            put(x, y, 4, "lumen")
    # the Planet Gate, north of the middle and clear of the Lander's tunnel: a metal frame like the
    # others, walked through along z, down to Lanternford, the city on the planet. Its posts stand at x -5 and 4, so
    # the opening (x -4 to 3) is centred on x 0 as the portal is
    pz = -14
    for x in (-5, 4):
        box("metal", (x, 0, pz), (x, 14, pz))
        for y in (0, 5, 10):
            put(x, y, pz, "lumen")
    box("metal", (-5, 14, pz), (4, 15, pz))
    # the Pale Gate, south: the Planet Gate's mirror, to the Void's Circle on the planet Lumen
    sz = 16
    for x in (-5, 4):
        box("metal", (x, 0, sz), (x, 14, sz))
        for y in (0, 5, 10):
            put(x, y, sz, "pearl")
    box("metal", (-5, 14, sz), (4, 15, sz))
    # benches and a console facing the view south
    for x in (-6, 6):
        box("concrete", (x - 2, 0, 9), (x + 2, 0, 10))
    box("metal", (-1, 0, 11), (1, 1, 11))
    box("crystal", (-1, 2, 11), (1, 2, 11))
    # the Mast, on the truss east of the Hub, and its dish
    mx = 46
    box("metal", (mx, 5, 0), (mx, 34, 0))
    box("metal", (mx - 1, 5, -1), (mx + 1, 7, 1))
    for y, r in ((35, 2.4), (36, 4.4), (37, 6.2)):
        disc("pearl", mx, 0, y, r)
    box("metal", (mx, 37, 0), (mx, 42, 0))
    put(mx, 43, 0, "lumen")

    # ---- the Truss, east and west, and what hangs off it
    truss(22, 150)
    truss(-150, -22)
    # the wings: the outer pairs full length, the inner ones short of the Wheel
    for x in (-118, -66, 66, 118):
        reach = 62 if abs(x) > 100 else 48
        array_wing(x, 1, reach)
        array_wing(x, -1, reach)
    for x in (-34, 34):  # radiators: white fins up and down
        box("pearl", (x - 5, 5, 0), (x + 5, 22, 0))
        box("pearl", (x - 5, -20, 0), (x + 5, -2, 0))
        box("metal", (x - 6, -20, 0), (x - 6, 22, 0))

    # ---- the Habitats, one at each end: cylinders along z with window bands, lit inside
    for hx in (-163, 163):
        ring_wall(hx + 0.5, 3.5, 8, -26, 26, window=lambda y, z: y >= 5 and y <= 7 and (z // 4) % 2 == 0)
        box("tile", (hx - 6, -1, -25), (hx + 6, -1, 25))  # the floor
        for z in range(-21, 22, 7):
            put(hx, 11, z, "lamp")  # lights along the ceiling
        # the way in from the truss: a cut through the wall facing it
        side = -1 if hx > 0 else 1
        wx = hx + side * 8
        carve((wx - 1, 0, -2), (wx + 1, 3, 2))
        box("tile", (min(wx, hx + side * 6), -1, -2), (max(wx, hx + side * 6), -1, 2))
        box("tile", (min(wx, 150 * -side), -1, -2), (max(wx, 150 * -side), -1, 2))
        # bunks and tables
        for z in (-18, -9, 9, 18):
            box("planks", (hx - 5, 0, z), (hx - 3, 0, z + 2))
            box("planks", (hx + 3, 0, z), (hx + 5, 0, z + 2))
        box("concrete", (hx - 1, 0, -2), (hx + 1, 1, 2))

    # ---- the Wheel round the Hub, the girders out to it, and where the truss crosses it: a door
    # through each wall onto the walkway, the truss's bracing cut away inside
    wheel()
    for deg in (45, 135, 225, 315):
        girder(deg, 23, WHEEL_IN - 1, 2)
    for x0 in (WHEEL_IN, -WHEEL_OUT):
        carve((x0 - 1, 0, -3), (x0 + WHEEL_OUT - WHEEL_IN + 1, 5, 3))
    # the truss's lamps light the junction from the walkway's edge
    for xs in (1, -1):
        put(xs * (WHEEL_IN - 2), -1, 0, "lamp")
        put(xs * (WHEEL_OUT + 2), -1, 0, "lamp")
    # ---- the South Spoke, from the Hub's south door out to the Wheel, and on through it to the
    # Freighter's tunnel
    box("metal", (-3, -1, 21), (3, 4, WHEEL_IN), hollow=True)
    carve((-2, 0, 20), (2, 3, WHEEL_OUT + 1))
    box("tile", (-2, -1, 21), (2, -1, WHEEL_IN))
    for z in range(26, WHEEL_IN - 2, 8):
        put(0, 4, z, "lamp")
    fz = WHEEL_OUT + 12
    box("metal", (-3, -1, WHEEL_OUT), (3, 4, fz), hollow=True)
    carve((-2, 0, WHEEL_OUT), (2, 3, fz + 1))
    box("tile", (-2, -1, WHEEL_OUT), (2, -1, fz))
    put(0, 4, WHEEL_OUT + 6, "lamp")
    freighter(fz)
    # beacons on the truss's ends, as the sky draws them: red west, green east (lumen is the
    # brightest block there is; their colours are the sky's)
    for x in (-151, 151):
        box("metal", (x, 5, 0), (x, 9, 0))
        put(x, 10, 0, "lumen")

    # ---- the Lander, docked to the north: a tunnel out from the Hub, then the ship
    box("metal", (-3, -1, -40), (3, 4, -22), hollow=True)
    carve((-2, 0, -40), (2, 3, -21))
    box("tile", (-2, -1, -40), (2, -1, -21))
    for z in range(-38, -22, 6):
        put(0, 4, z, "lamp")
    # the ship: a stubby hull pointing north with a glass nose and swept wings
    for z in range(-70, -40):
        t = (z + 70) / 30  # 0 nose .. 1 tail
        r = 2.5 + 4.5 * min(1.0, t * 2.2) ** 0.6
        for x in range(-8, 9):
            for y in range(-6, 9):
                d = math.hypot((x + 0.5) / r, (y - 1 + 0.5) / (r * 0.8))
                if 0.82 <= d < 1.0 or (z in (-41, -70) and d < 1.0):
                    if z < -64 and y >= 0:
                        put(x, y, z, "glass")
                    else:
                        put(x, y, z, "pearl" if y > -2 else "metal")
    for z in range(-56, -42):  # wings
        span = (z + 56) // 2 + 3
        box("pearl", (-6 - span, -1, z), (-6, -1, z))
        box("pearl", (6, -1, z), (6 + span, -1, z))
    box("metal", (-2, -1, -64), (2, -1, -42))  # the cabin floor
    carve((-2, 0, -42), (2, 3, -40))  # the hatch through to the tunnel
    for x in (-3, 3):  # engine glow at the tail
        put(x, 1, -40, "magma")
    # the doorway down to the Moon, at the cabin's far end under the glass nose: a lumen frame
    for x in (-3, 2):
        box("metal", (x, 0, -61), (x, 5, -61))
    box("lumen", (-3, 6, -61), (2, 6, -61))

    level = {
        "name": "Orbit",
        "about": "A station 250 km above the planet, which turns slowly beneath it: the Hub under its "
                 "glass dome (the Down Gate back to the dark sea, the Ember Gate to the islands on the planet Ember, the Planet Gate "
                 "down to Lanternford, the city on the planet, the Pale Gate to the Void's Circle on the planet Lumen; you arrive here through Lanternford's Station Gate), a truss east and west with solar wings and radiators, a habitat at each "
                 "end, a lander docked to the north, whose cabin leads down to the Moon, the Wheel round the Hub "
                 "(a ring corridor in four quarters: the Greenhouse, the Commons, the Observatory and the Quarters), "
                 "the South Spoke out to it, and a freighter docked to its south. Black sky, hard sunlight, stars. "
                 "Made by tools/assets/build_orbit.py.",
        # written in half-metres like the rest: the descent (32000 blocks) and the default's 64 below
        # the station come to -32064 blocks once rescaled; x, z and the top are the default's
        "bounds": {"lo": [-256, -16032, -256], "hi": [256, 96, 256]},
        "world": {
            "biome": "space",
            "sky": "orbit",
            "time": 10.0,
            # the planet below is home (the seed, size and version of data/worlds/home; its numbers are
            # the generator's defaults and its legacy list, the tiles made before version 3, as
            # data/worlds/home/planet.ron has them), and the station hangs over Lanternford's tile: the sky
            # draws that planet's own map and clouds, and the sky changes with the true altitude. Not
            # rescaled: these are tiles, not blocks. A vox-format test keeps them equal to home's.
            # The station's own orbit is home's too, so falling from it you see it overhead.
            "planet_below": {"seed": 7, "size": [200, 200], "version": 3, "over": [39, 154],
                             "params": {"legacy": [[39, 154]],
                                        "station": {"name": "Orbit", "over": [39, 154], "alt_km": 250,
                                                    "period_s": 720, "heading_deg": 60,
                                                    "start_permille": 0, "span_m": 20000}}},
            # falling 8 km from the station: gravity, and the fastest a player falls (m/s, not scaled)
            "falling": {"gravity": 9.81, "terminal": 120},
            # the bottom of the descent (8000 blocks is 2 km at a quarter metre): arrive 2 km up on
            # the landing tile, at the same x and z (the station hangs over Lanternford's origin, the middle
            # of Lantern Square)
            "down": {"url": ":7781", "level": "lanternford", "y": 8000},
            # no air, so no weather: the world server runs no simulation and sends none
            "weather": "none",
            "portals": [
                {"name": "sea", "at": [gx + 0.5, 0, 0], "axis": "x", "size": [8, 14], "level": "sea",
                 "url": ":7783", "arrive": [8.5, 0, 0], "yaw": 270},
                # down to the planet: Lanternford's Station Gate at z 23 (tile blocks), arriving just inside it,
                # at [0, 21, 19] on Lantern Square's paving (written in half-metres: rescale doubles them)
                {"name": "home", "at": [0, 0, pz + 0.5], "axis": "z", "size": [8, 14], "level": "lanternford",
                 "url": ":7781", "arrive": [0, 10.5, 9.5], "yaw": 0},
                # arrive at the islands' Pale Door (x -13.5, its matching point), facing east into the plaza.
                # The islands are a place on the planet Ember (data/worlds/ember), its port 7782 its
                # landing tile, where the islands' y 0 is the tile's 286 (143 in half-metres)
                {"name": "islands", "at": [ex + 0.5, 0, 0], "axis": "x", "size": [8, 14], "level": "islands",
                 "url": ":7782", "arrive": [-13.5, 143, 0], "yaw": 270},
                # to the Void's Circle, a place on the planet Lumen (data/worlds/lumen, port 7785), where
                # the Void's y 0 is the tile's 60 (30 in half-metres); you arrive inside the Circle
                {"name": "lumen", "at": [0, 0, sz + 0.5], "axis": "z", "size": [8, 14], "level": "void",
                 "url": ":7785", "arrive": [0, 30, 3], "yaw": 0},
                # down to the Moon (data/worlds/moon, port 7786): the Lander's Base, whose y 0 is the
                # tile's 316 (158 in half-metres); you arrive on the pad by its Gate, facing south
                {"name": "moon", "at": [0, 0, -60.5], "axis": "z", "size": [4, 5], "level": "moon_base",
                 "url": ":7786", "arrive": [0, 158, -9], "yaw": 180},
            ],
            "hotbar": ["metal", "glass", "concrete", "tile", "pearl", "lamp", "lumen", "obsidian", "crystal"],
        },
        "boxes": boxes,
        "blocks": [c for c in cells if not any(all(a[i] <= c[i] <= b[i] for i in range(3)) for a, b in carved)],
    }
    # drawn in half-metre units; written at quarter-metre blocks (docs/design/block-scale.md)
    level = rescale(level, 2)
    # a waypoint on the deck by the doorway home, where a trip to Orbit arrives, so a player who arrives finds it at once and can come back by it
    # (docs/design/waypoints.md); in final blocks, after the rescale
    level["world"]["waypoints"] = [{"name": "Orbit Deck", "at": [0.5, 0, -14.5], "yaw": 0}]
    OUT.write_text(json.dumps(level, separators=(",", ":")))
    print(f"{OUT}: {len(boxes)} boxes, {len(cells)} blocks, {OUT.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
