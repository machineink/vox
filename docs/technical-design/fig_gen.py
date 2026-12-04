"""Diagrams for the front matter and Part I (procedural generation).

Where a figure shows an algorithm's output (noise, plates, rain shadow, the biome chart, the
space-colonisation tree) it runs a small Python version of the same algorithm, with the
constants quoted in the text, so the picture is a faithful illustration rather than a sketch.
"""

import math

from svg import (Svg, hash01, INK, MUTED, LINE, FAINT, PAPER, GEN, GEN_BG, REN, REN_BG, POR,
                 POR_BG, WARN, WARN_BG, OK, OK_BG, GREY_BG, GOLD, GOLD_BG)


# ---------------------------------------------------------------------------------------------
# Front matter
# ---------------------------------------------------------------------------------------------

def system_overview():
    s = Svg(760, 360, "The parts of Vox and how they talk")
    # player
    s.box(16, 120, 178, 128, "Player's machine", [
        "vox-client (Bevy app)", "around vox-world:", "meshing, shaders, sky,", "portals, far field",
        "native or wasm32 + WebGPU"], fill=REN_BG, stroke=REN)
    # edge
    s.box(240, 22, 180, 92, "Edge Worker", ["apps/edge (Cloudflare)", "serves the site and", "/packs/<hash> from R2",
                                            "refuses /api/world/*, /link"], fill=GREY_BG, stroke=INK)
    s.box(240, 268, 180, 70, "R2 object store", ["signed packs (textures),", "Litestream database copies"],
          fill=GREY_BG, stroke=INK)
    # container
    s.rect(452, 14, 294, 334, fill="#fafafa", stroke=MUTED, dash="5 4", rx=10)
    s.text(599, 34, "one container (behind a Durable Object)", size=11, fill=MUTED)
    s.box(470, 46, 258, 78, "vox-directory", ["accounts, characters, Ed25519 sign-in tokens,",
                                               "travel tickets, raid parties, dungeon instances"],
          fill=GOLD_BG, stroke=GOLD)
    s.rect(470, 146, 258, 190, fill=PAPER, stroke=GEN, rx=8)
    s.text(599, 166, "vox-host: many worlds, one port", size=12, weight="bold", fill=GEN)
    s.text(599, 182, "routed by path /w/<id>/ws", size=10.5, fill=INK)
    s.box(484, 198, 104, 70, "world A", ["vox-server", "one thread owns", "blocks + players"],
          fill=GEN_BG, stroke=GEN, size=11, sub=9.5)
    s.box(610, 198, 104, 70, "world B", ["e.g. the next", "planet tile", "(made on visit)"],
          fill=GEN_BG, stroke=GEN, size=11, sub=9.5)
    s.line(588, 224, 609, 224, stroke=GEN, start=True)
    s.text(599, 288, "neighbour link /w/<id>/link", size=10, fill=GEN)
    s.text(599, 303, "(shared-secret handshake,", size=10, fill=MUTED)
    s.text(599, 317, "edits in a 32 m border)", size=10, fill=MUTED)
    # arrows
    s.line(194, 150, 240, 80, stroke=INK)
    s.label(205, 102, "HTTPS", anchor="end")
    s.line(194, 212, 483, 232, stroke=REN, sw=2)
    s.label(330, 214, "WebSocket /w/<id>/ws (postcard, protocol 17)", fill=REN)
    s.line(420, 68, 469, 80, stroke=INK)
    s.line(536, 198, 536, 125, stroke=GOLD)
    s.label(540, 140, "POST /api/world/travel", anchor="start", fill=GOLD, size=9.5)
    s.label(540, 152, "(localhost + world secret)", anchor="start", fill=MUTED, size=9.5)
    s.line(330, 268, 330, 115, stroke=MUTED, dash="3 3", start=True)
    s.line(452, 300, 421, 300, stroke=MUTED, dash="3 3")
    s.label(436, 292, "backups", fill=MUTED, size=9.5)
    return s.render()


def scale_ladder():
    rows = [
        ("plant voxel", 0.0625, "1/4 block", "plants near the camera"),
        ("block", 0.25, "1 block", "vox_core::BLOCK_M"),
        ("chunk", 8, "32 blocks", "meshing and streaming unit"),
        ("zone", 128, "512 blocks", "storage blob, 16 x 16 chunk columns"),
        ("tile", 256, "1,024 blocks", "one world server; far-field tile"),
        ("region", 4096, "16,384 blocks", "snapshot unit (32 x 32 zones)"),
        ("planet 'home'", 51200, "200 x 200 tiles", "wraps east-west"),
    ]
    s = Svg(760, 300, "Scale ladder")
    x0, x1 = 150, 470
    lo, hi = math.log10(0.03), math.log10(80000)

    def X(m):
        return x0 + (math.log10(m) - lo) / (hi - lo) * (x1 - x0)

    for e in range(-1, 5):
        x = X(10 ** e)
        s.seg(x, 26, x, 262, stroke=FAINT)
        lab = {-1: "0.1 m", 0: "1 m", 1: "10 m", 2: "100 m", 3: "1 km", 4: "10 km"}[e]
        s.text(x, 280, lab, size=10, fill=MUTED)
    s.text(310, 296, "length on a log scale (each grid line is 10x)", size=10, fill=MUTED, italic=True)
    for i, (name, m, blocks, why) in enumerate(rows):
        y = 40 + i * 33
        s.text(140, y + 4, name, size=12, anchor="end", weight="bold")
        s.rect(x0, y - 9, X(m) - x0, 18, fill=GEN_BG, stroke=GEN, rx=3)
        mtxt = f"{m:g} m" if m < 1000 else f"{m / 1000:g} km"
        s.text(X(m) + 6, y + 4, mtxt, size=11, anchor="start", fill=GEN, weight="bold")
        s.text(545, y - 1, blocks, size=10.5, anchor="start")
        s.text(545, y + 12, why, size=9.5, anchor="start", fill=MUTED)
    return s.render()


# ---------------------------------------------------------------------------------------------
# Noise
# ---------------------------------------------------------------------------------------------

def smooth(t):
    return t * t * (3 - 2 * t)


def vnoise1(seed, x, step, period=None):
    i = math.floor(x / step)
    t = (x - i * step) / step
    a, b = i, i + 1
    if period:
        n = period // step
        a, b = a % n, b % n
    va, vb = hash01(seed, a), hash01(seed, b)
    w = smooth(t)
    return va * (1 - w) + vb * w


def value_noise():
    s = Svg(760, 250, "Value noise")
    # left: a lattice cell
    cx, cy, size = 40, 40, 170
    corners = {(0, 0): 0.15, (1, 0): 0.85, (0, 1): 0.55, (1, 1): 0.30}
    n = 24
    for i in range(n):
        for j in range(n):
            u, v = (i + 0.5) / n, (j + 0.5) / n
            su, sv = smooth(u), smooth(v)
            top = corners[(0, 0)] * (1 - su) + corners[(1, 0)] * su
            bot = corners[(0, 1)] * (1 - su) + corners[(1, 1)] * su
            val = top * (1 - sv) + bot * sv
            g = int(245 - val * 170)
            col = f"rgb({g - 40},{g},{g - 20})"
            s.add(f'<rect x="{cx + i * size / n:.1f}" y="{cy + j * size / n:.1f}" width="{size / n + 0.4:.1f}" '
                  f'height="{size / n + 0.4:.1f}" fill="{col}"/>')
    s.rect(cx, cy, size, size, fill="none", stroke=INK, rx=0)
    for (i, j), v in corners.items():
        x, y = cx + i * size, cy + j * size
        s.circle(x, y, 6, fill=GEN, stroke=PAPER, sw=1.5)
        s.label(x + (-14 if i == 0 else 14), y + (-10 if j == 0 else 20), f"{v:.2f}", fill=GEN,
                anchor="end" if i == 0 else "start", size=11)
    s.text(cx + size / 2, 236, "1. a random value at each lattice corner,", size=10.5)
    s.text(cx + size / 2, 249, "blended across the square", size=10.5)
    # middle: smoothstep curve
    gx, gy, gw, gh = 300, 50, 150, 150
    s.rect(gx, gy, gw, gh, fill="none", stroke=LINE, rx=0)
    pts = " ".join(f"{gx + t * gw:.1f},{gy + gh - smooth(t) * gh:.1f}" for t in [k / 40 for k in range(41)])
    s.add(f'<polyline points="{pts}" fill="none" stroke="{GEN}" stroke-width="2.2"/>')
    s.seg(gx, gy + gh, gx + gw, gy, stroke=LINE, dash="4 3")
    s.text(gx + gw / 2, gy - 10, "smoothstep weight", size=11, weight="bold")
    s.text(gx + gw / 2, gy + gh + 16, "t across the cell (0 to 1)", size=10, fill=MUTED)
    s.label(gx + gw - 4, gy + gh - 40, "linear", anchor="end", size=10)
    s.label(gx + 40, gy + 22, "t*t*(3 - 2t)", anchor="start", size=10.5, fill=GEN)
    s.text(gx + gw / 2, 236, "2. the blend eases in and out, so", size=10.5)
    s.text(gx + gw / 2, 249, "cell edges never show as creases", size=10.5)
    # right: integer form
    s.box(500, 40, 245, 170, "In Vox (integers only)", [
        "lattice(seed, octave, x, z):", "splitmix64 hash -> 0..65,536", "",
        "weights in 0..1024:", "t*t*(3*1024 - 2t) / 1024^2", "",
        "terrain::noise, planet::wnoise,", "relief (u32, mirrored in WGSL)"],
        fill=GEN_BG, stroke=GEN, sub=10.5)
    s.text(622, 236, "3. no floats: native, wasm32 and the", size=10.5)
    s.text(622, 249, "GPU produce identical bits", size=10.5)
    return s.render()


def octaves():
    s = Svg(760, 330, "Octaves of noise summed into a height profile")
    seeds = [(1024, 6, "lattice 1,024 blocks (256 m), weight 6", "broad land and sea"),
             (256, 3, "lattice 256 blocks (64 m), weight 3", "hills"),
             (64, 1, "lattice 64 blocks (16 m), weight 1", "roughness")]
    W = 2048
    x0, x1 = 40, 500
    rowh = 62
    total = [0.0] * 401
    for r, (step, w, lab, what) in enumerate(seeds):
        y0 = 20 + r * rowh
        vals = [vnoise1(17 + r, k * W / 400, step) for k in range(401)]
        for k, v in enumerate(vals):
            total[k] += v * w
        pts = " ".join(f"{x0 + k * (x1 - x0) / 400:.1f},{y0 + 46 - v * 40:.1f}" for k, v in enumerate(vals))
        s.add(f'<polyline points="{pts}" fill="none" stroke="{GEN}" stroke-width="1.6"/>')
        s.seg(x0, y0 + 48, x1, y0 + 48, stroke=FAINT)
        s.text(515, y0 + 22, lab, size=10.5, anchor="start")
        s.text(515, y0 + 36, what, size=10, anchor="start", fill=MUTED)
        s.text(x0 - 8, y0 + 30, "+" if r else "", size=16, anchor="end", weight="bold", fill=MUTED)
    y0 = 20 + 3 * rowh + 10
    mx = max(total)
    mn = min(total)
    pts = [(x0 + k * (x1 - x0) / 400, y0 + 90 - (v - mn) / (mx - mn) * 80) for k, v in enumerate(total)]
    sea_y = y0 + 90 - 0.45 * 80
    s.rect(x0, sea_y, x1 - x0, y0 + 92 - sea_y, fill=REN_BG, stroke="none", rx=0)
    s.poly(pts + [(x1, y0 + 92), (x0, y0 + 92)], fill=GEN_BG, stroke=GEN, sw=2)
    s.seg(x0, sea_y, x1, sea_y, stroke=REN, dash="5 3")
    s.text(x0 - 8, y0 + 50, "=", size=16, anchor="end", weight="bold", fill=MUTED)
    s.text(515, y0 + 40, "sum, mapped to -7 m .. +31 m", size=10.5, anchor="start", weight="bold")
    s.text(515, y0 + 54, "(terrain::base_height, atlas worlds)", size=10, anchor="start", fill=MUTED)
    s.text(515, y0 + 68, "sea level: 2 m (8 blocks)", size=10, anchor="start", fill=REN)
    s.text((x0 + x1) / 2, 326, "2,048 blocks (512 m) of one row of the map", size=10, fill=MUTED, italic=True)
    return s.render()


def periodic():
    s = Svg(760, 196, "Periodic noise closes the planet's east-west seam")
    period, step = 1024, 128
    x0, x1 = 40, 720
    span = period * 1.5
    vals = [vnoise1(5, k * span / 500, step, period) for k in range(501)]
    X = lambda u: x0 + u / span * (x1 - x0)
    pts = " ".join(f"{X(k * span / 500):.1f},{120 - v * 70:.1f}" for k, v in enumerate(vals))
    s.rect(X(period), 30, X(span) - X(period), 110, fill=GREY_BG, stroke="none", rx=0)
    s.add(f'<polyline points="{pts}" fill="none" stroke="{GEN}" stroke-width="2"/>')
    for i in range(0, int(span / step) + 1):
        u = i * step
        v = vnoise1(5, u, step, period)
        s.circle(X(u), 120 - v * 70, 3.5, fill=GEN, stroke=PAPER, sw=1)
        s.text(X(u), 156, str(i % (period // step)), size=10, fill=GEN if u < period else MUTED)
    s.seg(X(period), 26, X(period), 146, stroke=WARN, sw=1.6, dash="5 3")
    s.text(X(period), 20, "x = W: the east edge of the map is the west edge", size=10.5, fill=WARN)
    s.text(40, 174, "lattice index, taken modulo W / step: after 8 cells the same corner values come round again,",
           size=10.5, anchor="start", fill=MUTED)
    s.text(40, 188, "so the ground at the seam matches exactly, with no blending", size=10.5, anchor="start", fill=MUTED)
    s.text(X(period * 1.25), 44, "second lap = first lap", size=10.5, fill=MUTED, italic=True)
    return s.render()


# ---------------------------------------------------------------------------------------------
# Planet
# ---------------------------------------------------------------------------------------------

def planet_pipeline():
    s = Svg(760, 440, "The planet generator's layers")
    bands = [
        ("Once per planet: the map", "200 x 200 cells of 256 m, cached; built in about 40-66 ms",
         [("Continents", ["warped noise,", "4 octaves,", "ranked: 35% land"]),
          ("Plates", ["10 Voronoi plates,", "ridges where", "they converge"]),
          ("Plateau", ["noise on W/8,", "up to half the", "continent height"]),
          ("Erosion x12", ["priority flood,", "flow, cut by", "2*sqrt(flow)"]),
          ("Rivers", ["cells with", "flow >= 60", "(cells upstream)"]),
          ("Climate", ["temperature,", "wind-swept moisture,", "coast distance"])],
         GEN, GEN_BG),
        ("Per column (about 70 ns)", "a pure function of (seed, map x, z)",
         [("Blend", ["4 nearest cells,", "smoothstep", "weights"]),
          ("Hills", ["512 m swell +-10 m", "128 m +-3 m,", "x2 on ridges"]),
          ("Bumps", ["16 m lattice", "+-0.75 m", "everywhere"]),
          ("River channel", ["2-16 m wide,", "bed 1-3 m deep,", "banks eased"]),
          ("Water & ice", ["clamp, sea to 2 m,", "ice-cap rows", "at each pole"]),
          ("Biome", ["12 rules on height,", "temperature and", "moisture"])],
         REN, REN_BG),
        ("Per chunk (about 0.28 ms)", "32 x 32 x 32 blocks, made when a world opens or a neighbour asks",
         [("Layers", ["top block,", "'under' for under_m,", "'deep' below"]),
          ("Water", ["water up to", "the column's level;", "snow on ice caps"]),
          ("Fast path", ["chunk under every", "column's under-layer:", "one id, no loop"]),
          ("Places", ["hand-built pieces", "laid over the", "ground (overlay)"]),
          ("Edits", ["stored chunks", "replace generated", "ones on load"]),
          ("Neighbours", ["the same function", "makes chunks past", "the tile's edge"])],
         POR, POR_BG),
    ]
    bw, gap, x0 = 112, 12.5, 16
    for b, (title, sub, boxes, col, bg) in enumerate(bands):
        y = 14 + b * 145
        s.text(x0, y + 12, title, size=13, anchor="start", weight="bold", fill=col)
        s.text(x0 + 8 + len(title) * 8.2, y + 12, sub, size=10.5, anchor="start", fill=MUTED)
        for i, (name, rows) in enumerate(boxes):
            x = x0 + i * (bw + gap)
            s.box(x, y + 24, bw, 86, name, rows, fill=bg, stroke=col, size=11.5, sub=9.5)
            if i:
                s.line(x - gap + 1, y + 67, x - 1, y + 67, stroke=col)
        if b < 2:
            s.line(380, y + 113, 380, y + 142, stroke=MUTED)
    return s.render()


def wrap_topology():
    s = Svg(760, 372, "The planet's shape: a map wrapped into a cylinder")
    x0, y0, side = 70, 30, 300
    k = side / 200
    s.rect(x0, y0, side, side, fill=GEN_BG, stroke=GEN, rx=0)
    for i in range(0, 201, 20):
        s.seg(x0 + i * k, y0, x0 + i * k, y0 + side, stroke="#cfe7e2", sw=0.8)
        s.seg(x0, y0 + i * k, x0 + side, y0 + i * k, stroke="#cfe7e2", sw=0.8)
    ice = 3 * k * 3  # drawn three times thicker than scale so it can be seen
    s.rect(x0, y0, side, ice, fill="#eef4fb", stroke=REN, rx=0, sw=0.8)
    s.rect(x0, y0 + side - ice, side, ice, fill="#eef4fb", stroke=REN, rx=0, sw=0.8)
    s.text(x0 - 8, y0 + 10, "+70°", size=10, anchor="end")
    s.text(x0 - 8, y0 + side / 2 + 4, "0°", size=10, anchor="end")
    s.text(x0 - 8, y0 + side, "-70°", size=10, anchor="end")
    s.text(x0 + side / 2, y0 - 8, "north: ice cap (3 tile rows), no edge beyond", size=10, fill=REN)
    s.text(x0 + side / 2, y0 + side + 16, "south: ice cap, no edge beyond", size=10, fill=REN)
    s.text(x0 + side / 2, y0 + side + 32, "200 tiles x 256 m = 51.2 km a side", size=10.5, weight="bold")
    lx, ly = x0 + 39 * k, y0 + 154 * k
    s.rect(lx - 4, ly - 4, 8, 8, fill=WARN, stroke=PAPER, rx=1)
    s.label(lx + 10, ly + 4, "landing tile (39, 154): the yard", anchor="start", fill=WARN, size=10)
    # wrap arrows: off the east edge, back in at the west edge, on the same row
    wy = y0 + 104
    s.line(x0 + side - 30, wy, x0 + side + 34, wy, stroke=GEN, sw=2)
    s.line(x0 - 34, wy, x0 + 30, wy, stroke=GEN, sw=2)
    s.text(x0 + side + 4, wy - 10, "east off", size=10, anchor="start", fill=GEN)
    s.text(x0 + side + 4, wy + 18, "column 199", size=10, anchor="start", fill=GEN)
    s.text(x0 - 4, wy - 10, "west into", size=10, anchor="end", fill=GEN)
    s.text(x0 - 4, wy + 18, "column 0", size=10, anchor="end", fill=GEN)
    # cylinder
    cx, top, bot, rx, ry = 590, 70, 290, 110, 28
    s.add(f'<path d="M{cx - rx} {top} L{cx - rx} {bot} A{rx} {ry} 0 0 0 {cx + rx} {bot} L{cx + rx} {top}" '
          f'fill="{GEN_BG}" stroke="{GEN}" stroke-width="1.4"/>')
    s.add(f'<ellipse cx="{cx}" cy="{top}" rx="{rx}" ry="{ry}" fill="#eef4fb" stroke="{REN}" stroke-width="1.4"/>')
    s.add(f'<path d="M{cx - rx} {bot} A{rx} {ry} 0 0 1 {cx + rx} {bot}" fill="none" stroke="{GEN}" '
          f'stroke-width="1" stroke-dasharray="4 3"/>')
    for f in (0.25, 0.5, 0.75):
        y = top + (bot - top) * f
        s.add(f'<path d="M{cx - rx} {y} A{rx} {ry} 0 0 0 {cx + rx} {y}" fill="none" stroke="#9fd0c6" '
              f'stroke-width="0.9"/>')
    s.seg(cx + 30, top + ry - 3, cx + 30, bot + ry - 3, stroke=WARN, sw=1.6, dash="4 3")
    s.label(cx + 36, (top + bot) / 2 + 60, "the seam: x = 0 = W", anchor="start", fill=WARN, size=10)
    s.text(cx, 340, "not a sphere: ADR 0008 chose a wrapped map", size=10.5, fill=MUTED)
    s.text(cx, 354, "with polar caps (it reads as a planet at walking scale)", size=10.5, fill=MUTED)
    return s.render()


def plates():
    gx, gy, cell = 76, 38, 9.5
    W, H = gx, gy
    s = Svg(760, 430, "Tectonic plates and the mountain ranges they raise")
    n = 10
    cs = [(hash01(7, i, 1) * W, hash01(7, i, 2) * H) for i in range(n)]
    ms = [((hash01(7, i, 3) * 2 - 1) * 16, (hash01(7, i, 4) * 2 - 1) * 16) for i in range(n)]
    tints = ["#d9ead3", "#d6e4f2", "#f1e2cf", "#e1d9f0", "#f0d9e1", "#d3ebe7", "#ece8c8", "#dedede",
             "#e0eecf", "#ead6ec"]
    reach, full = 3.0, 24.0

    def dist(a, b):
        dx = abs(a[0] - b[0])
        dx = min(dx, W - dx)
        return math.hypot(dx, a[1] - b[1])

    ox, oy = 14, 18
    for j in range(H):
        for i in range(W):
            p = (i + 0.5, j + 0.5)
            d = sorted((dist(p, c), k) for k, c in enumerate(cs))
            (d1, a), (d2, b) = d[0], d[1]
            wig = (vnoise1(9 + j // 4, i, 4) - 0.5) * reach
            border = d2 - d1 + wig
            col = tints[a]
            if border < reach:
                ca, cb = cs[a], cs[b]
                dx = cb[0] - ca[0]
                if dx > W / 2:
                    dx -= W
                if dx < -W / 2:
                    dx += W
                dy = cb[1] - ca[1]
                ln = math.hypot(dx, dy) or 1
                closing = ((ms[a][0] - ms[b][0]) * dx + (ms[a][1] - ms[b][1]) * dy) / ln
                closing = max(0.0, min(full, closing))
                strength = closing * (reach - border) / (full * reach)
                if strength > 0.02:
                    f = min(1.0, strength * 1.6)
                    r = int(240 - f * 120)
                    g = int(232 - f * 150)
                    bb = int(215 - f * 175)
                    col = f"rgb({r},{g},{bb})"
            s.add(f'<rect x="{ox + i * cell:.1f}" y="{oy + j * cell:.1f}" width="{cell + 0.3:.1f}" '
                  f'height="{cell + 0.3:.1f}" fill="{col}"/>')
    own = [[min((dist((i + 0.5, j + 0.5), c), k) for k, c in enumerate(cs))[1] for i in range(W)]
           for j in range(H)]
    for j in range(H):
        for i in range(W):
            if i + 1 < W and own[j][i] != own[j][i + 1]:
                s.seg(ox + (i + 1) * cell, oy + j * cell, ox + (i + 1) * cell, oy + (j + 1) * cell,
                      stroke=MUTED, sw=0.8)
            if j + 1 < H and own[j][i] != own[j + 1][i]:
                s.seg(ox + i * cell, oy + (j + 1) * cell, ox + (i + 1) * cell, oy + (j + 1) * cell,
                      stroke=MUTED, sw=0.8)
    s.rect(ox, oy, W * cell, H * cell, fill="none", stroke=INK, rx=0)
    for k, (c, m) in enumerate(zip(cs, ms)):
        x, y = ox + c[0] * cell, oy + c[1] * cell
        ex = min(max(x + m[0] * 2.2, ox + 4), ox + W * cell - 4)
        ey = min(max(y + m[1] * 2.2, oy + 4), oy + H * cell - 4)
        s.circle(x, y, 4, fill=INK, stroke=PAPER)
        s.line(x, y, ex, ey, stroke=INK, sw=1.6)
    s.text(ox + W * cell / 2, oy + H * cell + 18,
           "dots: plate centres; arrows: plate motion (each component -16..16); brown: ranges where plates close",
           size=10.5, fill=MUTED)
    s.text(ox + W * cell / 2, oy + H * cell + 33,
           "strength = closing speed x (reach - distance from the border) / (24 x reach); "
           "the border wiggles, peaks vary 0.5x to 1x",
           size=10.5, fill=MUTED)
    return s.render()


def erosion():
    s = Svg(760, 280, "Erosion: fill pits, route water, cut channels")
    cx, cy, r = 172, 140, 100
    steps = [("1. fill pits", "priority flood"), ("2. route", "to lowest of 8"),
             ("3. accumulate", "highest cell first"), ("4. cut", "2*sqrt(flow) <= 6 m")]
    for i, (a, b) in enumerate(steps):
        ang = -math.pi / 2 + i * math.pi / 2
        x, y = cx + r * math.cos(ang), cy + r * math.sin(ang)
        s.box(x - 62, y - 24, 124, 48, a, [b], fill=GEN_BG, stroke=GEN, size=11, sub=10)
    for i in range(4):
        a1 = -math.pi / 2 + i * math.pi / 2 + 0.55
        a2 = a1 + math.pi / 2 - 1.1
        x1, y1 = cx + r * math.cos(a1), cy + r * math.sin(a1)
        x2, y2 = cx + r * math.cos(a2), cy + r * math.sin(a2)
        s.path(f"M{x1:.1f} {y1:.1f} A{r} {r} 0 0 1 {x2:.1f} {y2:.1f}", stroke=GEN, sw=1.6, end=True)
    s.text(cx, cy - 2, "x 12", size=13, weight="bold", fill=GEN)
    s.text(cx, cy + 13, "passes", size=10, fill=MUTED)
    # profile
    x0, x1, base = 360, 745, 230
    prof = [70, 66, 60, 52, 40, 32, 38, 50, 44, 30, 22, 26, 20, 14, 10, 6]
    pts = [(x0 + i * (x1 - x0) / (len(prof) - 1), base - h * 2.2) for i, h in enumerate(prof)]
    s.rect(x0 + (x1 - x0) * 13 / 15, base - 12, (x1 - x0) * 2 / 15, 12, fill=REN_BG, stroke="none", rx=0)
    s.poly(pts + [(x1, base), (x0, base)], fill=GEN_BG, stroke=GEN, sw=2)
    # pits filled
    for a, b, lvl in ((4, 7, 51), (9, 11, 45)):
        px = [pts[k] for k in range(a, b + 1)]
        yl = base - lvl * 2.2
        fill = [(px[0][0] + 6, yl)] + [(x, max(y, yl)) for x, y in px[1:-1]] + [(px[-1][0] - 2, yl)]
        s.poly(fill, fill="#cfe0fb", stroke=REN, sw=1, opacity=0.9)
        s.seg(fill[0][0], yl, fill[-1][0], yl, stroke=REN, dash="4 3")
    s.label(x0 + 190, 40, "pits raised to the spill level + 1 block", fill=REN, size=10.5)
    s.label(x0 + 190, 54, "so every land cell has a strictly lower neighbour", fill=MUTED, size=10)
    s.label(x0 + 300, 150, "water runs on to the sea", fill=GEN, size=10.5)
    s.text((x0 + x1) / 2, 258, "a slice through the map: cut never goes below sea + 1 block,", size=10.5,
           fill=MUTED)
    s.text((x0 + x1) / 2, 272, "nor below the downstream cell, so rivers always run downhill", size=10.5,
           fill=MUTED)
    s.text(x1 - 30, base - 18, "sea", size=10, fill=REN)
    return s.render()


def river_section():
    s = Svg(760, 230, "A river channel in cross-section")
    mid, base = 380, 150
    W = 80  # half-width scale for a 32-block-wide channel
    pts = []
    for k in range(-360, 361, 4):
        d = abs(k)
        if d < W / 2:
            y = base + 30
        elif d < 4 * W / 2:
            t = (d - W / 2) / (3 * W / 2)
            y = base - smooth(t) * 30
        else:
            y = base - 30 - (vnoise1(3, k, 60) - 0.5) * 30 * min(1, (d - 2 * W) / (3 * W / 2))
        pts.append((mid + k, y))
    s.rect(mid - W / 2, base, W, 30, fill="#cfe0fb", stroke="none", rx=0)
    s.poly(pts + [(mid + 360, 210), (mid - 360, 210)], fill=GEN_BG, stroke=GEN, sw=2)
    s.seg(mid - W / 2, base, mid + W / 2, base, stroke=REN, sw=1.6)
    s.line(mid - W / 2, 196, mid + W / 2, 196, stroke=INK, start=True)
    s.label(mid, 207, "width = clamp(8 + 2*sqrt(flow), 8, 64) blocks = 2..16 m", size=10.5, fill=INK)
    s.line(mid + W / 2 + 10, base, mid + W / 2 + 10, base + 30, stroke=INK, start=True)
    s.label(mid + W / 2 + 16, base + 20, "bed depth 4 + width/8 blocks", anchor="start", size=10.5)
    s.label(mid, base - 8, "water surface: the map's smooth height - 2 blocks", size=10.5, fill=REN)
    s.line(mid + W / 2, 60, mid + 2 * W, 60, stroke=GEN, start=True)
    s.label(mid + 1.25 * W, 54, "banks eased out to 4 widths", size=10.5, fill=GEN)
    s.line(mid - 2 * W, 60, mid - 3.5 * W, 60, stroke=GEN, start=True)
    s.label(mid - 2.75 * W, 54, "hills fade back in over 3 widths", size=10.5, fill=GEN)
    s.text(mid, 22, "The river follows straight segments from each river cell's centre to its downstream "
                    "cell's centre;", size=10.5, fill=MUTED)
    s.text(mid, 36, "the nearest segment decides, so a river lines up across tile edges with no talking "
                    "between tiles.", size=10.5, fill=MUTED)
    return s.render()


def rain_shadow():
    s = Svg(760, 290, "Moisture swept by the wind, and the rain shadow")
    n = 64
    heights = []
    for i in range(n):
        if i < 16:
            heights.append(-20)
        elif i < 30:
            heights.append(10 + (i - 16) * 26)
        elif i < 34:
            heights.append(360)
        elif i < 42:
            heights.append(360 - (i - 34) * 40)
        else:
            heights.append(30 + 8 * math.sin(i))
    m = 0.0
    ms, rains, rising = [], [], []
    for lap in range(2):
        prev = heights[0]
        for i, h in enumerate(heights):
            rain = 0.0
            if h < 0:
                m = min(1000.0, m + 150)
                m = 1000.0
            else:
                rise = max(0, h - prev)
                rain = m * (15 + min(rise, 400) * 2) / 1000
                m = m - rain + rain / 3
            if lap == 1:
                ms.append(m)
                rains.append(rain)
                rising.append(h >= 0 and h - prev > 0)
            prev = h
    x0, x1, base = 40, 720, 250
    X = lambda i: x0 + i * (x1 - x0) / (n - 1)
    # ground
    pts = [(X(i), base - max(h, -20) * 0.32) for i, h in enumerate(heights)]
    s.rect(x0, base + 2, X(15.5) - x0, 8, fill="#cfe0fb", stroke="none", rx=0)
    s.poly(pts + [(x1, base + 12), (x0, base + 12)], fill=GEN_BG, stroke=GEN, sw=2)
    # moisture curve
    mp = " ".join(f"{X(i):.1f},{110 - v * 0.08:.1f}" for i, v in enumerate(ms))
    s.add(f'<polyline points="{mp}" fill="none" stroke="{REN}" stroke-width="2.2"/>')
    s.text(x0, 22, "moisture carried by the air (0..1000)", size=10.5, anchor="start", fill=REN, weight="bold")
    # rain
    for i, r in enumerate(rains):
        if r > 4 and rising[i]:
            for k in range(int(min(r, 120) / 15) + 1):
                xx = X(i) + (k % 3) * 3 - 3
                yy = 128 + (k * 11) % 40
                s.seg(xx, yy, xx - 3, yy + 8, stroke="#7aa2e8", sw=1.1)
    s.line(x0 + 10, 150, x0 + 110, 150, stroke=INK, sw=2)
    s.label(x0 + 60, 166, "prevailing wind", size=10.5, fill=INK)
    s.label(X(8), base - 22, "sea: air fills up (+150 a cell)", fill=REN, size=10)
    s.label(X(24), base - 128, "windward: rising land", fill=GEN, size=10)
    s.label(X(24), base - 115, "squeezes rain out", fill=GEN, size=10)
    s.label(X(52), base - 40, "leeward: dry (rain shadow)", fill=WARN, size=10.5)
    s.text((x0 + x1) / 2, 284, "rain = m*(15 + 2*min(rise, 400))/1000 on land; a third evaporates back; "
                               "two laps round each wrapped row so the start doesn't matter",
           size=10, fill=MUTED)
    return s.render()


BIOME_COL = {
    "tundra": "#dfe9f2", "jungle": "#2f8f5b", "desert": "#e8d39a", "savanna": "#cdb768",
    "swamp": "#6f8f63", "forest": "#4f9a4a", "meadow": "#a7cf7a", "beach": "#f0e2b6",
    "sea": "#9cc3ee", "deep_ocean": "#4f7fc0", "mountain": "#9b8b78", "alpine": "#c9c3bb",
    "ice_cap": "#f4f7fb",
}


def biome_v2(t, m):
    if t < 0:
        return "tundra"
    if t > 22 and m > 650:
        return "jungle"
    if t > 20 and m < 300:
        return "desert"
    if t > 18 and m < 550:
        return "savanna"
    if m > 700:
        return "swamp"
    if m > 520:
        return "forest"
    return "meadow"


def biome_chart():
    s = Svg(760, 380, "Choosing a biome on the planet")
    x0, y0, w, h = 70, 30, 400, 280
    tmin, tmax = -10, 35
    N = 180
    for j in range(N):
        m = 1000 - (j + 0.5) / N * 1000
        run, start = None, 0
        for i in range(N + 1):
            b = biome_v2(tmin + (i + 0.5) / N * (tmax - tmin), m) if i < N else None
            if b != run:
                if run is not None:
                    s.add(f'<rect x="{x0 + start * w / N:.2f}" y="{y0 + j * h / N:.2f}" '
                          f'width="{(i - start) * w / N + 0.3:.2f}" height="{h / N + 0.3:.2f}" '
                          f'fill="{BIOME_COL[run]}"/>')
                run, start = b, i
    s.rect(x0, y0, w, h, fill="none", stroke=INK, rx=0)
    for t in range(-10, 36, 5):
        x = x0 + (t - tmin) / (tmax - tmin) * w
        s.seg(x, y0 + h, x, y0 + h + 4, stroke=INK)
        s.text(x, y0 + h + 16, f"{t}", size=10)
    for m in range(0, 1001, 250):
        y = y0 + h - m / 1000 * h
        s.seg(x0 - 4, y, x0, y, stroke=INK)
        s.text(x0 - 7, y + 4, f"{m}", size=10, anchor="end")
    s.text(x0 + w / 2, y0 + h + 34, "temperature (°C): latitude, height (-6.5 °C/km), +-4 °C regional noise",
           size=10.5)
    s.text(22, y0 + h / 2, "moisture (0..1000)", size=10.5, rotate=-90)
    labels = [("tundra", -5, 500), ("jungle", 28.5, 830), ("desert", 27.5, 150), ("savanna", 20, 420),
              ("swamp*", 8, 850), ("forest", 8, 610), ("meadow", 8, 260)]
    for name, t, m in labels:
        x = x0 + (t - tmin) / (tmax - tmin) * w
        y = y0 + h - m / 1000 * h
        s.label(x, y + 4, name, fill=INK, size=11)
    # side panel: height rules
    px = 510
    s.text(px, 40, "Checked first, in this order", size=12, anchor="start", weight="bold")
    rules = [("ice_cap", "an ice-cap row (3 rows at each pole)"),
             ("deep_ocean", "under sea, deeper than 10 m"),
             ("sea", "under sea"),
             ("beach", "<= 0.5 m above sea, by the coast"),
             ("tundra", "below 0 °C and under 150 m ..."),
             ("ice_cap", "... or below 0 °C and higher"),
             ("alpine", "over 200 m and below 15 °C"),
             ("mountain", "over 200 m (warm) or over 175 m"),
             ]
    for i, (b, why) in enumerate(rules):
        y = 62 + i * 30
        s.rect(px, y - 12, 22, 22, fill=BIOME_COL[b], stroke=INK, rx=3, sw=0.8)
        s.text(px + 30, y + 0, b.replace("_", " "), size=11, anchor="start", weight="bold")
        s.text(px + 30, y + 13, why, size=9.8, anchor="start", fill=MUTED)
    s.text(px, 318, "then the chart on the left.", size=10.5, anchor="start")
    s.text(px, 334, "* swamp only where the ground is", size=10, anchor="start", fill=MUTED)
    s.text(px, 348, "  under 6 m above sea; else forest.", size=10, anchor="start", fill=MUTED)
    s.text(px, 362, "Desert and beach never on a river.", size=10, anchor="start", fill=MUTED)
    return s.render()


def storage_layers():
    s = Svg(760, 200, "Edits-only storage for planet tiles")
    s.box(40, 112, 330, 64, "Generated ground (never stored)",
          ["Planet::fill + places, re-made on every open", "pure function of seed and position"],
          fill=GEN_BG, stroke=GEN)
    for i in range(6):
        x = 60 + i * 50
        s.rect(x, 40, 40, 40, fill=GOLD_BG if i in (1, 4) else "none", stroke=GOLD if i in (1, 4) else LINE,
               dash=None if i in (1, 4) else "3 3", rx=3)
        if i in (1, 4):
            s.line(x + 20, 82, x + 20, 110, stroke=GOLD)
    s.text(205, 30, "Stored chunks (SQLite): only chunks someone edited", size=11, weight="bold", fill=GOLD)
    s.box(420, 30, 320, 150, "Opening a tile", [
        "1. generate ground and lay places", "2. load stored chunks over it", "   (generated chunks are not dirty)",
        "3. snow and wetness on untouched ground", "   come from the weather catch-up", "",
        "Restore: re-make, then lay the snapshot."], fill=PAPER, stroke=INK, sub=10.5)
    return s.render()


def edge_view():
    s = Svg(760, 440, "Seeing past a tile's edge")
    t = 120
    ox, oy = 30, 30
    for i in range(3):
        for j in range(3):
            x, y = ox + i * t, oy + j * t
            centre = i == 1 and j == 1
            s.rect(x, y, t, t, fill=GEN_BG if centre else "#f6f8f7", stroke=GEN if centre else LINE, rx=0,
                   sw=1.6 if centre else 1)
    s.text(ox + 1.5 * t, oy + 1.5 * t - 30, "this world's", size=10.5, fill=GEN, weight="bold")
    s.text(ox + 1.5 * t, oy + 1.5 * t - 17, "own tile (256 m)", size=10.5, fill=GEN, weight="bold")
    m = t * 32 / 256
    for k in range(4):
        if k == 0:
            s.rect(ox + t - m, oy + t, 2 * m, t, fill=GOLD, stroke="none", rx=0, opacity=0.35)
        if k == 1:
            s.rect(ox + 2 * t - m, oy + t, 2 * m, t, fill=GOLD, stroke="none", rx=0, opacity=0.35)
        if k == 2:
            s.rect(ox + t, oy + t - m, t, 2 * m, fill=GOLD, stroke="none", rx=0, opacity=0.35)
        if k == 3:
            s.rect(ox + t, oy + 2 * t - m, t, 2 * m, fill=GOLD, stroke="none", rx=0, opacity=0.35)
    cx, cy = ox + 1.5 * t + 34, oy + 1.5 * t + 20
    s.circle(cx, cy, t * 128 / 256, fill="none", stroke=REN, sw=1.8, dash="6 3")
    s.circle(cx, cy, 4, fill=REN, stroke=PAPER)
    s.label(cx + 12, cy + 4, "player", anchor="start", fill=REN, size=10)
    s.rect(ox - 12, oy - 12, 3 * t + 24, 3 * t + 24, fill="none", stroke=MUTED, rx=0, dash="2 4")
    # legend
    lx = 440
    items = [
        (GEN_BG, GEN, "Own chunks", "stored edits over generated ground; you can build here"),
        ("none", REN, "Borrowed chunks (layer A)",
         "the server generates the neighbour's ground with Planet::chunk and streams it as ordinary "
         "chunks (4 ms a tick, at most 8,192 kept); you can walk on it but not edit it"),
        (GOLD, GOLD, "Border margin (layer B)",
         "4 chunks (32 m) each side of a shared edge: edited chunks are swapped over the neighbour link "
         "(<= 64 chunks, < 4 MiB a message); read from the neighbour's database every 60 s if no link"),
        ("#f6f8f7", LINE, "Far tiles",
         "256 m octree tiles built off the world thread (2 at once), cached host-wide (256 MB LRU)"),
    ]
    y = 40
    for fill, stroke, name, why in items:
        s.rect(lx, y - 12, 20, 20, fill=fill, stroke=stroke, rx=3, dash="5 3" if fill == "none" else None,
               opacity=0.5 if fill == GOLD else None)
        s.text(lx + 30, y + 3, name, size=11.5, anchor="start", weight="bold")
        words = why.split()
        line, yy = "", y + 19
        for wd in words:
            if len(line) + len(wd) > 44:
                s.text(lx + 30, yy, line, size=10, anchor="start", fill=MUTED)
                yy += 13
                line = wd
            else:
                line = (line + " " + wd).strip()
        s.text(lx + 30, yy, line, size=10, anchor="start", fill=MUTED)
        y = yy + 30
    s.text(ox + 1.5 * t, oy + 3 * t + 34, "dashed circle: 128 m view radius (desktop)", size=10, fill=REN)
    return s.render()


def weather_layers():
    s = Svg(760, 322, "Planet weather: a formula above, a small simulation below")
    # wind bands
    x0, y0, w, h = 34, 30, 250, 240
    bands = [(90, 60, -6, "polar easterly -6 m/s"), (60, 30, 12, "westerly 12 m/s"),
             (30, 0, -8, "trade wind -8 m/s"), (0, -30, -8, ""), (-30, -60, 12, ""), (-60, -90, -6, "")]
    for a, b, v, lab in bands:
        ya = y0 + (90 - a) / 180 * h
        yb = y0 + (90 - b) / 180 * h
        s.rect(x0, ya, w, yb - ya, fill="#eef4fb" if abs(a) >= 60 or abs(b) >= 60 else
               (GEN_BG if abs(a) <= 30 and abs(b) <= 30 else "#f8f6ee"), stroke=LINE, rx=0, sw=0.6)
        ym = (ya + yb) / 2
        if v > 0:
            s.line(x0 + 14, ym, x0 + 14 + v * 7, ym, stroke=INK, sw=1.6)
        else:
            s.line(x0 + 14 - v * 7, ym, x0 + 14, ym, stroke=INK, sw=1.6)
        if lab:
            s.text(x0 + 112, ym + 4, lab, size=9.5, fill=MUTED, anchor="start")
    for lat in (60, 30, 0, -30, -60):
        s.text(x0 - 4, y0 + (90 - lat) / 180 * h + 4, f"{lat}°", size=9.5, anchor="end")
    s.text(x0 + w / 2, y0 + h + 22, "prevailing winds by latitude band", size=10.5, weight="bold")
    s.text(x0 + w / 2, y0 + h + 36, "(eased over 4° at each band edge)", size=10, fill=MUTED)
    # stack
    bx = 336
    s.box(bx, 26, 400, 80, "Planet layer: PlanetWeather::sky(x, z, t)", [
        "pure formula, never stepped or stored: sun (Bhaskara sine), seasons,",
        "6 highs/lows per row drifting with the wind (15% of lows are storms),",
        "geostrophic wind, cloud, rain, snow, lightning"], fill=GEN_BG, stroke=GEN, sub=10)
    s.line(bx + 200, 108, bx + 200, 136, stroke=MUTED)
    s.label(bx + 205, 126, "forcing, every 10 s of weather time", anchor="start", size=10)
    s.box(bx, 138, 400, 80, "Local layer: each tile's fluid simulation", [
        "32 x 10 x 32 cells (8 m x 5 m), ground-following: semi-Lagrangian",
        "advection, buoyancy, projection, moisture (Tetens, Kessler), ground water;",
        "open edges take the planet's air"], fill=REN_BG, stroke=REN, sub=10)
    s.line(bx + 200, 220, bx + 200, 246, stroke=MUTED)
    s.box(bx, 248, 400, 46, "Catch-up on waking", ["walk saved time -> now (<= 1 week) in 600 s steps: "
                                                   "27 ms for a week"], fill=GREY_BG, stroke=INK, sub=10)
    return s.render()


RELIEF_SEED = 25


def relief():
    s = Svg(760, 250, "Ground relief and puddles, drawn by the shader")
    x0, x1, top = 40, 720, 80
    n = 340
    ds = []
    for k in range(n + 1):
        x = k / n * 32.0  # blocks
        sw = vnoise1(RELIEF_SEED, x, 8)  # swales: an 8-block (2 m) lattice
        rg = vnoise1(RELIEF_SEED + 1, x, 2)  # roughness: a 2-block (0.5 m) lattice
        v = (3 * sw + rg) / 4
        d = 0.0 if v < 0.45 else ((v - 0.45) / 0.55) ** 2
        ds.append(d)
    mx = max(ds) or 1
    ds = [d / mx for d in ds]
    depth = 90
    X = lambda k: x0 + k / n * (x1 - x0)
    surf = [(X(k), top + d * depth) for k, d in enumerate(ds)]
    # water at two fills
    for lvl, col, op in ((0.55, "#9cc3ee", 0.55), (0.25, "#4f7fc0", 0.45)):
        yl = top + lvl * depth
        k = 0
        while k <= n:
            if ds[k] > lvl:
                a = k
                while k <= n and ds[k] > lvl:
                    k += 1
                poly = [(X(a), yl)] + [(X(q), top + ds[q] * depth) for q in range(a, k)] + [(X(k - 1), yl)]
                s.poly(poly, fill=col, stroke="none", opacity=op)
            k += 1
    s.poly(surf + [(x1, 200), (x0, 200)], fill="#d9e8cf", stroke=GEN, sw=1.8)
    s.seg(x0, top, x1, top, stroke=LINE, dash="4 3")
    s.text(x0, top - 10, "the mesh's flat block top (unchanged: collision and the wire never see the dips)",
           size=10.5, anchor="start", fill=MUTED)
    s.line(x1 + 10, top, x1 + 10, top + depth, stroke=INK, start=True)
    s.text(x1 + 6, top + depth + 16, "6 cm", size=10.5, anchor="end")
    s.text((x0 + x1) / 2, 224, "32 blocks (8 m) shown, depth exaggerated. Value noise: swales on a 2 m lattice "
                               "(weight 3) + roughness on 0.5 m (weight 1);", size=10.5, fill=MUTED)
    s.text((x0 + x1) / 2, 238, "only values above 0.45 dip, squared into round bowls. Pale: a light shower; "
                               "dark: after steady rain (the weather's ground water).", size=10.5, fill=MUTED)
    return s.render()


def colonise(seed=3):
    rnd = lambda *k: hash01(seed, *k)
    H = 9.0
    crown_from = 0.3
    cx, cy, rx, ry = 0.0, H * 0.62, 3.0, H * 0.38
    pts = []
    k = 0
    while len(pts) < 420 and k < 8000:
        k += 1
        u, v = rnd(k, 1) * 2 - 1, rnd(k, 2) * 2 - 1
        if u * u + v * v > 1:
            continue
        if v > 0.3 and rnd(k, 3) < 0.6:  # lower part thinned (y grows down in v here)
            continue
        pts.append((cx + u * rx, cy - v * ry))
    nodes = [(0.0, 0.0, -1)]
    y = 0.0
    while y < H * crown_from:
        y += 0.25
        nodes.append((0.03 * y, y, len(nodes) - 1))
    step, reach, kill, up = 0.25, 2.2, 0.45, 0.15
    frames = {}
    alive = list(pts)
    for it in range(140):
        pulls = {}
        for p in alive:
            best, bd = None, reach
            for i, nd in enumerate(nodes):
                d = math.hypot(p[0] - nd[0], p[1] - nd[1])
                if d < bd:
                    best, bd = i, d
            if best is not None:
                nd = nodes[best]
                dx, dy = (p[0] - nd[0]) / bd, (p[1] - nd[1]) / bd
                a = pulls.setdefault(best, [0.0, 0.0])
                a[0] += dx
                a[1] += dy
        if not pulls:
            break
        for i, (ax, ay) in sorted(pulls.items()):
            ay += up
            ax += (rnd(it, i, 9) - 0.5) * 0.24
            ln = math.hypot(ax, ay) or 1
            nd = nodes[i]
            nodes.append((nd[0] + ax / ln * step, nd[1] + ay / ln * step, i))
        new = nodes[-len(pulls):]
        alive = [p for p in alive if all(math.hypot(p[0] - n[0], p[1] - n[1]) > kill for n in new)]
        if it == 9:
            frames["early"] = (list(nodes), list(alive))
    frames["done"] = (list(nodes), list(alive))
    return pts, frames


def space_colonisation():
    pts, frames = colonise()
    s = Svg(760, 330, "Growing a broadleaf tree by space colonisation")
    titles = ["1. attraction points", "2. after 10 steps", "3. finished skeleton", "4. pipe model + leaves"]
    sc = 24
    for f in range(4):
        ox = 20 + f * 186
        base = 270
        s.rect(ox, 20, 176, 270, fill="#fbfcfb", stroke=FAINT, rx=6)
        s.text(ox + 88, 308, titles[f], size=11, weight="bold")
        X = lambda x: ox + 88 + x * sc
        Y = lambda y: base - y * sc
        s.seg(ox + 10, base, ox + 166, base, stroke=MUTED)
        if f == 0:
            nodes, alive = [(0, 0, -1)], pts
            for p in pts:
                s.circle(X(p[0]), Y(p[1]), 1.3, fill=GEN, stroke="none")
            s.seg(X(0), Y(0), X(0.08), Y(2.7), stroke="#7a5a3a", sw=2.5)
            continue
        key = {1: "early", 2: "done", 3: "done"}[f]
        nodes, alive = frames[key]
        if f < 3:
            for p in alive:
                s.circle(X(p[0]), Y(p[1]), 1.6, fill=GEN, stroke="none")
        area = [0.0] * len(nodes)
        kids = [0] * len(nodes)
        for i, n in enumerate(nodes):
            if n[2] >= 0:
                kids[n[2]] += 1
        for i in range(len(nodes)):
            if kids[i] == 0:
                area[i] = 1.0
        for i in range(len(nodes) - 1, 0, -1):
            p = nodes[i][2]
            if p >= 0:
                area[p] += area[i]
        for i, n in enumerate(nodes):
            if n[2] < 0:
                continue
            p = nodes[n[2]]
            wdt = 0.9 if f < 3 else max(0.7, math.sqrt(area[i]) * 0.55)
            s.seg(X(p[0]), Y(p[1]), X(n[0]), Y(n[1]), stroke="#7a5a3a", sw=wdt)
        if f == 3:
            for i, n in enumerate(nodes):
                if area[i] <= 2:
                    g = "#4f9a4a" if hash01(5, i) > 0.4 else "#6db35f"
                    s.circle(X(n[0]), Y(n[1]), 4.2, fill=g, stroke="none", opacity=0.85)
    s.text(380, 326, "", size=1)
    return s.render()


def recipe_pipeline():
    s = Svg(760, 250, "From a recipe to blocks in the world")
    steps = [("Author", ["a person or a", "language model"], GREY_BG, INK),
             ("Recipe JSON", ["<= 16 KiB,", "<= 200 ops"], GOLD_BG, GOLD),
             ("Type check", ["closed op list,", "every cap"], GOLD_BG, GOLD),
             ("vox-art eval", ["ops in order,", "seeded Rng only"], GEN_BG, GEN),
             ("Checks", ["<= 1,048,576", "voxel writes"], GEN_BG, GEN),
             ("Level cells", ["<= 32,768", "blocks a build"], GEN_BG, GEN),
             ("World", ["server's Build,", "editor's preview"], REN_BG, REN)]
    bw, gap = 98, 9.5
    for i, (t, rows, bg, col) in enumerate(steps):
        x = 14 + i * (bw + gap)
        s.box(x, 30, bw, 70, t, rows, fill=bg, stroke=col, size=11.5, sub=9.8)
        if i:
            s.line(x - gap + 1, 65, x - 1, 65, stroke=MUTED)
    s.text(380, 126, "The language model never places blocks: it writes data, and Rust interprets it "
                     "(\"the interpreter is the style\").", size=10.5, fill=MUTED)
    lv = ["intent", "layout", "massing", "structure", "dressing"]
    s.text(380, 158, "A world graph's nodes are refined through five detail levels", size=11.5, weight="bold")
    for i, l in enumerate(lv):
        x = 100 + i * 120
        s.box(x, 172, 100, 40, l, [], fill=PAPER, stroke=GEN, size=11.5)
        if i:
            s.line(x - 19, 192, x - 1, 192, stroke=GEN)
    s.text(380, 236, "node kinds: house, tower, wall, road, bridge, well, tree, garden, plaza, village, "
                     "island, other (<= 4,096 nodes, 16,384 links)", size=10, fill=MUTED)
    return s.render()


FIGS = {
    "system": system_overview,
    "scale": scale_ladder,
    "value_noise": value_noise,
    "octaves": octaves,
    "periodic": periodic,
    "planet_pipeline": planet_pipeline,
    "wrap": wrap_topology,
    "plates": plates,
    "erosion": erosion,
    "river": river_section,
    "rain_shadow": rain_shadow,
    "biome_chart": biome_chart,
    "storage": storage_layers,
    "edge_view": edge_view,
    "weather": weather_layers,
    "relief": relief,
    "colonise": space_colonisation,
    "recipe": recipe_pipeline,
}
