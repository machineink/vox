"""Diagrams for Part II (rendering).

The greedy-merge, quadtree and ray-march figures run small Python versions of the algorithms
the text describes (greedy rectangle merging; an octree's 2D cousin, the quadtree; and the
stepping of a ray through empty nodes) so the pictures behave like the real thing.
"""

import math

from svg import (Svg, hash01, INK, MUTED, LINE, FAINT, PAPER, GEN, GEN_BG, REN, REN_BG, POR,
                 POR_BG, WARN, WARN_BG, OK, OK_BG, GREY_BG, GOLD, GOLD_BG)


def render_frame():
    s = Svg(760, 330, "What happens in one frame")
    s.text(16, 26, "CPU, main thread (each step has a time budget)", size=12.5, anchor="start", weight="bold",
           fill=REN)
    cpu = [("Receive", ["chunks, far tiles,", "entities, weather"]),
           ("Remesh", ["dirty chunks, nearest", "first, <= 8/5/3 ms"]),
           ("Far rings", ["ring chunks from far", "tiles, same budget"]),
           ("Extras", ["plants 2, icicles 2,", "fire 4 builds a frame"]),
           ("Sky & fog", ["sun, fog distance,", "fog volume (High)"]),
           ("Portals", ["mirror cameras,", "door looks"])]
    bw, gap = 116, 9.6
    for i, (t, rows) in enumerate(cpu):
        x = 16 + i * (bw + gap)
        s.box(x, 38, bw, 66, t, rows, fill=REN_BG, stroke=REN, size=11.5, sub=9.6)
        if i:
            s.line(x - gap + 1, 71, x - 1, 71, stroke=REN)
    s.line(380, 108, 380, 140, stroke=MUTED)
    s.label(386, 128, "meshes and uniforms uploaded; draws issued", anchor="start", size=10)
    s.text(16, 160, "GPU, in order", size=12.5, anchor="start", weight="bold", fill=GEN)
    gpu = [("Portal echoes", ["each visible doorway:", "half-size HDR picture"], GEN_BG, GEN, None),
           ("Shadows", ["sun: 3 cascades", "to 70 m (Medium+)"], GEN_BG, GEN, None),
           ("Opaque pass", ["chunks, rings, plants,", "sky dome at depth 0"], GEN_BG, GEN, None),
           ("Far march", ["ray-march the 64-tree", "(off by default)"], PAPER, MUTED, "4 3"),
           ("Transparent", ["water, glass, flame,", "doorways, rain"], GEN_BG, GEN, None),
           ("Post", ["bloom, tonemapping", "(HDR at Medium+)"], GEN_BG, GEN, None)]
    for i, (t, rows, bg, col, dash) in enumerate(gpu):
        x = 16 + i * (bw + gap)
        s.box(x, 172, bw, 66, t, rows, fill=bg, stroke=col, size=11.5, sub=9.6, dash=dash)
        if i:
            s.line(x - gap + 1, 205, x - 1, 205, stroke=GEN)
    # budget bars
    s.text(16, 270, "Meshing budget inside a 16.7 ms frame (60 fps)", size=11.5, anchor="start", weight="bold")
    for i, (name, ms, col) in enumerate([("desktop", 8, REN), ("browser", 5, REN), ("phone", 3, REN)]):
        y = 282 + i * 15
        s.text(90, y + 9, name, size=10, anchor="end")
        s.rect(96, y, 600, 11, fill=GREY_BG, stroke=LINE, rx=2, sw=0.6)
        s.rect(96, y, 600 * ms / 16.7, 11, fill=REN_BG, stroke=REN, rx=2, sw=0.8)
        s.text(102 + 600 * ms / 16.7, y + 9, f"{ms} ms meshing (at least one chunk)", size=9.5, anchor="start",
               fill=REN)
    return s.render()


def palette_store():
    s = Svg(760, 270, "A chunk's paletted storage")
    ids = {0: ("air", "#ffffff"), 1: ("stone", "#9ca3af"), 2: ("grass", "#7cb867"), 3: ("water", "#8bb8ec")}
    grid = [[0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0],
            [2, 2, 0, 0, 0, 0, 0, 2],
            [1, 1, 2, 3, 3, 3, 2, 1],
            [1, 1, 1, 1, 3, 1, 1, 1],
            [1, 1, 1, 1, 1, 1, 1, 1]]
    c = 24
    ox, oy = 24, 46
    for j, row in enumerate(grid):
        for i, v in enumerate(row):
            s.rect(ox + i * c, oy + j * c, c, c, fill=ids[v][1], stroke="#cbd5e1", rx=0, sw=0.7)
            s.text(ox + i * c + c / 2, oy + j * c + 16, str(v), size=10, fill=INK, mono=True)
    s.text(ox + 4 * c, 32, "one slice of a 32 x 32 x 32 chunk", size=10.5, fill=MUTED)
    s.text(ox + 4 * c, oy + 6 * c + 18, "each block stores a small index ...", size=10.5)
    px = 270
    s.text(px + 60, 32, "... into the chunk's palette", size=10.5, fill=MUTED)
    for k, (name, col) in ids.items():
        y = 46 + k * 30
        s.rect(px, y, 120, 26, fill=PAPER, stroke=LINE, rx=3)
        s.rect(px + 4, y + 4, 18, 18, fill=col, stroke="#94a3b8", rx=2, sw=0.6)
        s.text(px + 30, y + 17, f"{k} -> {name}", size=11, anchor="start", mono=True)
    s.text(px + 60, 186, "4 ids -> 2 bits a block", size=11, weight="bold", fill=REN)
    s.text(px + 60, 202, "(1, 2, 4, 8 or 16 bits;", size=10, fill=MUTED)
    s.text(px + 60, 216, "one id: no array at all)", size=10, fill=MUTED)
    qx = 440
    s.text(qx + 150, 32, "indices packed into 64-bit words", size=10.5, fill=MUTED)
    flat = [v for row in grid[2:4] for v in row]
    for i in range(32):
        v = flat[i % len(flat)]
        x = qx + (i % 16) * 19
        y = 46 + (i // 16) * 30
        s.rect(x, y, 19, 24, fill=ids[v][1], stroke="#94a3b8", rx=0, sw=0.6)
        s.text(x + 9.5, y + 16, format(v, "02b"), size=8.5, mono=True)
    s.text(qx + 150, 122, "32 indices of 2 bits fill one u64; an index never straddles two words",
           size=9.5, fill=MUTED)
    s.box(qx, 140, 304, 92, "Measured (chunk-streaming.md)", [
        "the sea level: 136 MB -> 14.5 MB of blocks",
        "the islands: 45 MB -> 5.4 MB",
        "seeding the sea peaked at 1,687 MB -> 142 MB",
        "most chunks: 4-16 KB instead of 64 KB"], fill=REN_BG, stroke=REN, sub=10)
    return s.render()


def culling_ao():
    s = Svg(760, 310, "Hidden faces and corner shading")
    c = 34
    ox, oy = 30, 60
    solid = {(0, 3), (1, 3), (2, 3), (3, 3), (4, 3), (0, 4), (1, 4), (2, 4), (3, 4), (4, 4), (1, 2), (2, 2),
             (2, 1)}
    for (i, j) in solid:
        s.rect(ox + i * c, oy + j * c, c, c, fill="#d6e8cc", stroke="none", rx=0)
    for (i, j) in solid:
        x, y = ox + i * c, oy + j * c
        for (di, dj, x1, y1, x2, y2) in ((0, -1, x, y, x + c, y), (0, 1, x, y + c, x + c, y + c),
                                         (-1, 0, x, y, x, y + c), (1, 0, x + c, y, x + c, y + c)):
            n = (i + di, j + dj)
            out_of_view = not (0 <= n[0] <= 4 and 0 <= n[1] <= 4)
            if n in solid:
                s.seg(x1, y1, x2, y2, stroke="#9ca3af", sw=0.8, dash="3 3")
            elif not out_of_view:
                s.seg(x1, y1, x2, y2, stroke=REN, sw=3)
    s.text(ox + 2.5 * c, 36, "side view of a few blocks", size=10.5, fill=MUTED)
    s.seg(ox, oy + 5 * c + 24, ox + 26, oy + 5 * c + 24, stroke=REN, sw=3)
    s.text(ox + 32, oy + 5 * c + 28, "drawn: the face touches air", size=10.5, anchor="start")
    s.seg(ox, oy + 5 * c + 42, ox + 26, oy + 5 * c + 42, stroke="#9ca3af", sw=1, dash="3 3")
    s.text(ox + 32, oy + 5 * c + 46, "skipped: covered by a solid neighbour", size=10.5, anchor="start")
    # AO
    ax, ay, a = 330, 60, 150
    shades = [1.0, 0.82, 0.68, 0.55]
    corner_occ = {(0, 0): 3, (1, 0): 1, (0, 1): 1, (1, 1): 0}
    n = 30
    for i in range(n):
        for j in range(n):
            u, v = (i + 0.5) / n, (j + 0.5) / n
            top = shades[corner_occ[(0, 0)]] * (1 - u) + shades[corner_occ[(1, 0)]] * u
            bot = shades[corner_occ[(0, 1)]] * (1 - u) + shades[corner_occ[(1, 1)]] * u
            val = top * (1 - v) + bot * v
            g = int(255 * val)
            s.add(f'<rect x="{ax + i * a / n:.1f}" y="{ay + j * a / n:.1f}" width="{a / n + 0.3:.1f}" '
                  f'height="{a / n + 0.3:.1f}" fill="rgb({int(g * 0.72)},{int(g * 0.86)},{int(g * 0.62)})"/>')
    s.rect(ax, ay, a, a, fill="none", stroke=INK, rx=0)
    s.rect(ax - 40, ay - 40, a + 40, 40, fill="#c9d4c0", stroke=LINE, rx=0, opacity=0.6)
    s.rect(ax - 40, ay, 40, a, fill="#c9d4c0", stroke=LINE, rx=0, opacity=0.6)
    s.text(ax + a / 2 - 20, ay - 16, "a wall behind", size=10, fill=MUTED)
    s.text(ax - 20, ay + a / 2, "and to the left", size=10, fill=MUTED, rotate=-90)
    places = {(0, 0): (8, 16, "start"), (1, 0): (8, -6, "start"), (0, 1): (-8, 16, "end"),
              (1, 1): (8, 16, "start")}
    for (i, j), occ in corner_occ.items():
        x, y = ax + i * a, ay + j * a
        s.circle(x, y, 5, fill=INK, stroke=PAPER)
        dx, dy, anc = places[(i, j)]
        s.label(x + dx, y + dy, f"occ {occ}: {shades[occ]}", anchor=anc, fill=INK, size=10)
    s.text(ax + a / 2, ay + a + 40, "top face seen from above", size=10.5, fill=MUTED)
    tx = 540
    s.box(tx, 56, 205, 190, "Corner shading (AO)", [
        "per corner, look at the two side", "neighbours and the diagonal one", "in front of the face:",
        "occ = 3 if both sides are solid,", "else the count of solid ones", "",
        "shade = 1.0, 0.82, 0.68, 0.55", "for occ 0, 1, 2, 3; blended", "across the face by the GPU"],
        fill=REN_BG, stroke=REN, sub=10)
    return s.render()


def greedy_rects(grid):
    H, W = len(grid), len(grid[0])
    used = [[False] * W for _ in range(H)]
    rects = []
    for v in range(H):
        for u in range(W):
            if used[v][u]:
                continue
            t = grid[v][u]
            w = 1
            while u + w < W and not used[v][u + w] and grid[v][u + w] == t and w < 32:
                w += 1
            h = 1
            while v + h < H and h < 32 and all(not used[v + h][u + k] and grid[v + h][u + k] == t
                                               for k in range(w)):
                h += 1
            for dv in range(h):
                for du in range(w):
                    used[v + dv][u + du] = True
            rects.append((u, v, w, h, t))
    return rects


def greedy():
    grid = [list("GGGGGGGGGG"), list("GGGGGGGGGG"), list("GGGDDDGGGG"), list("GGGDDDGGSS"),
            list("GGGGGGGGSS"), list("GGGGGGGGSS")]
    col = {"G": "#9fd08a", "D": "#c4a27a", "S": "#b8bcc4"}
    s = Svg(760, 270, "Greedy merging of faces")
    c = 30
    for panel, ox in ((0, 20), (1, 390)):
        oy = 40
        if panel == 0:
            for j, row in enumerate(grid):
                for i, t in enumerate(row):
                    s.rect(ox + i * c, oy + j * c, c, c, fill=col[t], stroke="#5b6b52", rx=0, sw=0.6)
                    s.seg(ox + i * c, oy + j * c, ox + i * c + c, oy + j * c + c, stroke="#5b6b52", sw=0.4)
            s.text(ox + 5 * c, 28, f"one quad per face: {len(grid) * len(grid[0])} quads, "
                                   f"{len(grid) * len(grid[0]) * 2} triangles", size=11, weight="bold")
        else:
            rects = greedy_rects(grid)
            for (u, v, w, h, t) in rects:
                s.rect(ox + u * c, oy + v * c, w * c, h * c, fill=col[t], stroke="#3b4a33", rx=0, sw=1.4)
                s.seg(ox + u * c, oy + v * c, ox + (u + w) * c, oy + (v + h) * c, stroke="#3b4a33", sw=0.5)
            s.text(ox + 5 * c, 28, f"merged: {len(rects)} quads, {len(rects) * 2} triangles", size=11,
                   weight="bold", fill=REN)
    s.line(330, 130, 384, 130, stroke=REN, sw=2)
    s.text(380, 236, "Widen along the row while the next face matches, then grow downward while every face "
                     "of the next row matches (each up to 32).", size=10.5, fill=MUTED)
    s.text(380, 252, "Faces merge only if tile, material slot, corner shading and 'mood' (char, snow, wet, "
                     "sky) all agree; the texture repeats across the result.", size=10.5, fill=MUTED)
    return s.render()


def face_word():
    s = Svg(760, 210, "The packed vertex: 12 + 4 + 4 = 20 bytes")
    fields = [(0, 3, "face", "0-5", REN_BG), (3, 2, "wet", "0-3", "#e0f2fe"), (5, 1, "shaped", "1/16", GOLD_BG),
              (6, 1, "charged", "lit", "#fef3c7"), (7, 1, "-", "", GREY_BG),
              (8, 8, "corner shade (AO)", "0-255", GEN_BG), (16, 6, "place along u", "blocks", POR_BG),
              (22, 6, "place along v", "blocks", POR_BG), (28, 2, "char", "0-3", "#f3e8e2"),
              (30, 1, "sky", "top", "#e0f2fe"), (31, 1, "snow", "", "#f1f5f9")]
    x0, y0, bw = 22, 74, 22.5
    for start, n, name, rng, bg in fields:
        x = x0 + start * bw
        s.rect(x, y0, n * bw, 46, fill=bg, stroke=INK, rx=0, sw=1)
        if n >= 3:
            s.text(x + n * bw / 2, y0 + 20, name, size=10.5, weight="bold")
            s.text(x + n * bw / 2, y0 + 36, rng, size=9.5, fill=MUTED)
        else:
            short = {"wet": "wet", "shaped": "sh", "charged": "ch", "-": "-", "char": "char", "sky": "sky",
                     "snow": "snow"}[name]
            s.text(x + n * bw / 2, y0 + 28, short, size=8.5, fill=INK)
    for b in range(0, 33, 4):
        s.text(x0 + b * bw, y0 - 6, str(b) if b < 32 else "32", size=9, fill=MUTED)
    s.text(x0, 30, "ATTRIBUTE_BLOCK_FACE: one 32-bit 'face word' per vertex (bit 0 on the left)", size=12,
           anchor="start", weight="bold")
    s.text(x0, 48, "the vertex shader rebuilds the normal, the tangent, the texture place and the shading "
                   "colour from these bits", size=10.5, anchor="start", fill=MUTED)
    s.text(x0, 140, "small fields: bits 3-4 wet level 0-3; 5 shaped block (places in 1/16 block); 6 charged "
                    "(lit); 7 free; 28-29 char level; 30 sky-exposed top; 31 snow", size=9.8, anchor="start",
           fill=MUTED)
    s.rect(x0, 160, 270, 34, fill=REN_BG, stroke=REN, rx=4)
    s.text(x0 + 135, 182, "position: 3 x f32 = 12 bytes", size=11)
    s.rect(x0 + 280, 160, 180, 34, fill=GOLD_BG, stroke=GOLD, rx=4)
    s.text(x0 + 370, 182, "material slot: u32", size=11)
    s.rect(x0 + 470, 160, 160, 34, fill=GREY_BG, stroke=INK, rx=4)
    s.text(x0 + 550, 182, "face word: u32", size=11)
    s.text(x0 + 660, 182, "= 20 B", size=12, anchor="start", weight="bold", fill=REN)
    s.text(x0 + 660, 196, "(Bevy: 64 B)", size=9.5, anchor="start", fill=MUTED)
    return s.render()


def chunk_life():
    s = Svg(760, 200, "The life of a chunk on the client")
    steps = [("Server", ["chunk over", "WebSocket"], GREY_BG, INK),
             ("Dirty set", ["it and its edge", "neighbours"], REN_BG, REN),
             ("Queue", ["nearest first", "(min-heap)"], REN_BG, REN),
             ("Copy", ["34^3 ids: the", "chunk + 1-block rim"], REN_BG, REN),
             ("mesh_cells", ["cull, shade,", "merge"], REN_BG, REN),
             ("4 parts", ["opaque, glass,", "water, flame"], GEN_BG, GEN),
             ("GPU only", ["no CPU copy;", "box for culling"], GEN_BG, GEN)]
    bw, gap = 98, 9.5
    for i, (t, rows, bg, col) in enumerate(steps):
        x = 14 + i * (bw + gap)
        s.box(x, 26, bw, 70, t, rows, fill=bg, stroke=col, size=11.5, sub=9.6)
        if i:
            s.line(x - gap + 1, 61, x - 1, 61, stroke=MUTED)
    rows = [("opaque", "20-byte packed vertex, BlockMaterial (block.wesl); casts shadows"),
            ("glass", "64-byte standard vertex, alpha blend, reflectance 0.6"),
            ("water", "48-byte vertex (no tangent), water.wesl: waves, Fresnel; casts no shadow"),
            ("flame", "two crossed quads 1.45 blocks tall, additive (bloom glows); no shadow")]
    for i, (a, b) in enumerate(rows):
        y = 122 + i * 18
        s.text(150, y, a, size=10.5, anchor="end", weight="bold", fill=GEN)
        s.text(160, y, b, size=10.5, anchor="start")
    return s.render()


def uv_precision():
    s = Svg(760, 230, "Keeping texture coordinates small far from the origin")
    s.box(16, 30, 220, 90, "Naive: UV = world position", [
        "at 25 km from the origin an f32", "has ~2 mm steps: a whole texel", "at 512 px a metre -> textures 'swim'"],
        fill=WARN_BG, stroke=WARN, sub=10)
    s.box(270, 30, 470, 90, "Vox: split each vertex's position (block_vertex.wesl)", [
        "origin = position - place across the face (bits 16-27 of the face word)",
        "uv = fract(origin) + place     (drop whole metres, keep the small part)",
        "-> the same texture continues across merged faces and never swims"],
        fill=REN_BG, stroke=REN, sub=10.5)
    x0, x1, y = 40, 720, 180
    s.seg(x0, y, x1, y, stroke=INK)
    for k in range(5):
        x = x0 + k * (x1 - x0) / 4
        s.seg(x, y - 5, x, y + 5, stroke=INK)
        s.text(x, y + 20, f"{25000 + k} m", size=10, mono=True)
    s.rect(x0 + (x1 - x0) / 4 + 30, y - 22, 4 * 34, 16, fill=GEN_BG, stroke=GEN, rx=2)
    for k in range(4):
        s.seg(x0 + (x1 - x0) / 4 + 30 + k * 34, y - 22, x0 + (x1 - x0) / 4 + 30 + k * 34, y - 6, stroke=GEN,
              sw=0.6)
    s.text(x0 + (x1 - x0) / 4 + 100, y - 28, "a merged face 4 blocks long", size=10, fill=GEN)
    s.text(380, 222, "one photo texture covers 1 m = 4 x 4 blocks; fract() keeps only the position inside "
                     "the current metre", size=10.5, fill=MUTED)
    return s.render()


def fragment_steps():
    s = Svg(760, 300, "What the block fragment shader does for each pixel")
    steps = [("1", "Derivatives first", "dpdx/dpdy of the unwrapped UV, before any branch (WebGPU rule)"),
             ("2", "Material row", "textureLoad the table: tint, bump, relief, soak, metal, glow, layer"),
             ("3", "Parallax", "shift the UV along the view by the height map (depth 0.09, 14 steps)"),
             ("4", "Sample arrays", "colour, normal and data layers with textureSampleGrad"),
             ("5", "Charged glow", "lamps glow x3.0, other powered blocks warm by 0.6"),
             ("6", "Normal map", "slope scaled by bump/1.5 x 0.5 (photo normals sparkled)"),
             ("7", "Wet tops", "darker and smoother from the weather's water"),
             ("8", "Relief, puddles", "per-pixel dips, puddle mirrors, rain rings, ice"),
             ("9", "Char, snow", "soot from fire; snow on sky-open tops and leaves"),
             ("10", "Light + fog", "Bevy PBR lighting, then distance fog and tonemapping")]
    for i, (n, t, d) in enumerate(steps):
        col = i // 5
        row = i % 5
        x = 16 + col * 372
        y = 22 + row * 54
        s.circle(x + 16, y + 20, 14, fill=REN, stroke=PAPER)
        s.text(x + 16, y + 25, n, size=11, fill=PAPER, weight="bold")
        s.text(x + 40, y + 16, t, size=11.5, anchor="start", weight="bold")
        s.text(x + 40, y + 32, d, size=9.8, anchor="start", fill=MUTED)
        if row < 4:
            s.seg(x + 16, y + 35, x + 16, y + 59, stroke=REN, sw=1.2)
    return s.render()


def textures():
    s = Svg(760, 270, "Texture arrays and the material table")
    arrays = [("colour", "RGBA sRGB (alpha: glass)", "#c9b38a"), ("normal", "RG (bumps)", "#9aa6e8"),
              ("data", "R height, G roughness, B glow", "#a6a6a6")]
    for k, (name, what, col) in enumerate(arrays):
        x = 30 + k * 170
        for l in range(6):
            s.rect(x + l * 6, 100 - l * 9, 100, 80, fill=col, stroke=INK, rx=2, sw=0.8, opacity=0.35 + l * 0.1)
        s.text(x + 65, 214, f"{name} array", size=11.5, weight="bold")
        s.text(x + 65, 230, what, size=9.8, fill=MUTED)
    s.text(270, 26, "79 layers each (148 materials: variants share their base's layer)", size=11, fill=INK)
    s.text(270, 42, "one sampler serves all three; mipmaps stop far textures sparkling", size=10, fill=MUTED)
    tx = 505
    s.text(tx + 120, 72, "table texture (Rgba32Float)", size=11, weight="bold", fill=GOLD)
    heads = ["slot", "texel 0", "texel 1", "texel 2"]
    rows = [["0", "tint, bump", "relief, soak, metal, glow", "layer"],
            ["1", "...", "...", "..."], ["...", "", "", ""]]
    cw = [30, 52, 116, 42]
    for r, row in enumerate([heads] + rows):
        x = tx
        for cidx, cell in enumerate(row):
            s.rect(x, 82 + r * 22, cw[cidx], 22, fill=GOLD_BG if r == 0 else PAPER, stroke=GOLD, rx=0, sw=0.7)
            s.text(x + cw[cidx] / 2, 97 + r * 22, cell, size=8.6)
            x += cw[cidx]
    s.text(tx + 120, 186, "one row per material slot, read with", size=10, fill=MUTED)
    s.text(tx + 120, 200, "textureLoad: 12 uniform buffers a stage", size=10, fill=MUTED)
    s.text(tx + 120, 214, "are all used, so per-material numbers", size=10, fill=MUTED)
    s.text(tx + 120, 228, "live in a texture", size=10, fill=MUTED)
    s.text(380, 262, "Packs: KTX2, all mips, zstd; BC7/BC5 (desktop), ASTC 4x4 (phones, Safari), raw RGBA8 "
                     "fallback (Firefox) at 128/256/512/1024 px", size=10.2, fill=INK)
    return s.render()


def rings():
    s = Svg(760, 400, "Level-of-detail rings around the camera")
    cx, cy, scale = 200, 190, 170 / 1024
    radii = [(1024, "#eef2f7", "ring 3: 2 m cells"), (512, "#e3ebf6", "ring 2: 1 m cells"),
             (256, "#d5e2f6", "ring 1: 0.5 m cells"), (128, GEN_BG, "full detail")]
    for r, col, lab in radii:
        s.circle(cx, cy, r * scale, fill=col, stroke=REN if r != 128 else GEN, sw=1.2)
    s.circle(cx, cy, 3.5, fill=INK, stroke=PAPER)
    for r, lab in ((128, "128 m"), (256, "256 m"), (512, "512 m"), (1024, "1,024 m")):
        s.label(cx + r * scale * 0.71 + 3, cy - r * scale * 0.71 - 2, lab, anchor="start", size=9.5, fill=REN)
    s.circle(cx, cy, 1024 * scale + 6, fill="none", stroke=MUTED, dash="2 4")
    s.text(cx, cy + 1024 * scale + 22, "fog thickens to the last ring's edge", size=10, fill=MUTED)
    tx = 420
    s.text(tx, 30, "Desktop profile (view 128 m, 3 rings)", size=12, anchor="start", weight="bold")
    rows = [("0-128 m", "chunks, 0.25 m blocks", "full detail, editable", GEN),
            ("128-256 m", "ring 1, 0.5 m cells", "octree depth 9", REN),
            ("256-512 m", "ring 2, 1 m cells", "octree depth 8", REN),
            ("512-1,024 m", "ring 3, 2 m cells", "octree depth 7", REN)]
    for i, (a, b, c, col) in enumerate(rows):
        y = 56 + i * 40
        s.text(tx, y, a, size=11, anchor="start", weight="bold", fill=col)
        s.text(tx + 96, y, b, size=10.5, anchor="start")
        s.text(tx + 96, y + 14, c, size=9.8, anchor="start", fill=MUTED)
    s.box(tx, 222, 320, 140, "How a ring is drawn", [
        "a ring chunk is 32^3 cells of 2^L blocks", "(level L, read at octree depth 10 - L),",
        "meshed by the same mesh_cells as near chunks,", "inside the same per-frame budget;",
        "each coarser level sits 0.1 m lower so rings", "don't flicker where they overlap; browser:",
        "64 m + 3 rings = 512 m"], fill=REN_BG, stroke=REN, sub=10)
    return s.render()


def terrain_h(x):
    return 28 + 10 * math.sin(x * 0.11) + 6 * math.sin(x * 0.29 + 1) + 3 * math.sin(x * 0.71)


def quadtree(x, y, size, minsize, out):
    """Build a 2D quadtree of a terrain cross-section (y down = deeper): solid below the line."""
    lo = min(terrain_h(x + k * size / 8) for k in range(9))
    hi = max(terrain_h(x + k * size / 8) for k in range(9))
    # in this picture y grows downward; ground where y >= 64 - h
    top, bot = y, y + size
    if bot <= 64 - hi:
        out.append((x, y, size, "air"))
        return
    if top >= 64 - lo:
        out.append((x, y, size, "solid"))
        return
    if size <= minsize:
        mid = terrain_h(x + size / 2)
        out.append((x, y, size, "solid" if y + size / 2 >= 64 - mid else "air"))
        return
    h = size / 2
    for dx, dy in ((0, 0), (h, 0), (0, h), (h, h)):
        quadtree(x + dx, y + dy, h, minsize, out)


def octree_fig():
    s = Svg(760, 330, "An octree, shown in 2D as a quadtree")
    nodes = []
    quadtree(0, 0, 64, 2, nodes)
    ox, oy, k = 24, 30, 4.4
    for (x, y, sz, kind) in nodes:
        s.rect(ox + x * k, oy + y * k, sz * k, sz * k, fill="#9fd08a" if kind == "solid" else PAPER,
               stroke="#7b8794" if kind == "air" else "#4d7c3f", rx=0, sw=0.6)
    s.rect(ox, oy, 64 * k, 64 * k, fill="none", stroke=INK, rx=0, sw=1.2)
    s.text(ox + 32 * k, oy + 64 * k + 18, f"{len(nodes)} leaf nodes instead of {64 * 64 // 4} "
                                          "smallest cells", size=10.5, fill=MUTED)
    s.text(ox, 20, "big empty and big full squares stop early; detail only along the surface",
           size=10, fill=MUTED, anchor="start")
    tx = 340
    s.text(tx, 36, "Far-field tile depths (3D: each step splits a cube into 8)", size=11.5, anchor="start",
           weight="bold")
    ladder = [(0, "256 m", "the tile"), (1, "128 m", ""), (2, "64 m", ""), (3, "32 m", ""), (4, "16 m", ""),
              (5, "8 m", "= one chunk"), (6, "4 m", "phones stop here"), (7, "2 m", "ring 3"),
              (8, "1 m", "ring 2; browser stops"), (9, "0.5 m", "ring 1; desktop (2 x 2 x 2 blocks)")]
    for i, (d, size, note) in enumerate(ladder):
        y = 58 + i * 25
        w = 44 + (9 - d) * 19
        s.rect(tx + 28, y - 12, w, 16, fill=REN_BG, stroke=REN, rx=2, sw=0.8)
        s.text(tx + 20, y, f"d{d}", size=10, anchor="end", mono=True)
        s.text(tx + 34, y, size, size=10, anchor="start", weight="bold", fill=REN)
        if note:
            s.text(tx + 36 + w, y, note, size=9.8, anchor="start", fill=MUTED)
    s.text(tx, 318, "node = representative block (u16) + mask of children (u8); a missing child is air",
           size=10, anchor="start", fill=INK)
    return s.render()


def tree64_fig():
    s = Svg(760, 250, "The 64-tree the GPU ray-marches")
    ox, oy, c = 60, 40, 34
    present = {(0, 2), (1, 2), (2, 2), (3, 2), (0, 3), (1, 3), (2, 3), (3, 3), (2, 1), (3, 1)}
    for j in range(4):
        for i in range(4):
            p = (i, j) in present
            s.rect(ox + i * c, oy + j * c, c, c, fill="#9fd08a" if p else PAPER, stroke=INK, rx=0, sw=0.8)
            s.text(ox + i * c + c / 2, oy + j * c + 21, "1" if p else "0", size=11, mono=True,
                   fill=INK if p else MUTED)
    s.text(ox + 2 * c, 30, "a slice of 4 x 4 x 4 children", size=10, fill=MUTED)
    s.text(ox + 2 * c, oy + 4 * c + 20, "64 children -> a 64-bit mask;", size=10.5)
    s.text(ox + 2 * c, oy + 4 * c + 34, "child i = base + popcount(bits below i)", size=9.5)
    nx = 250
    s.text(nx + 120, 30, "a node is 16 bytes (WGSL has no u64)", size=11, weight="bold")
    for k, (lab, col) in enumerate([("mask_lo u32", REN_BG), ("mask_hi u32", REN_BG), ("base u32", GOLD_BG),
                                    ("block u32", GEN_BG)]):
        s.rect(nx + k * 62, 44, 62, 34, fill=col, stroke=INK, rx=0, sw=0.8)
        s.text(nx + k * 62 + 31, 66, lab, size=9.5)
    s.text(nx + 124, 100, "one node = two octree levels, so the tree", size=10, fill=MUTED)
    s.text(nx + 124, 114, "is half as deep and each step skips more", size=10, fill=MUTED)
    lx = 540
    s.text(lx, 30, "Levels (root = 2 x 2 x 2 far tiles)", size=11, anchor="start", weight="bold")
    for i, (a, b) in enumerate([("512 m", "root"), ("128 m", "level 1"), ("32 m", "level 2"), ("8 m", "level 3"),
                                ("2 m", "level 4"), ("0.5 m", "cells")]):
        y = 52 + i * 22
        s.text(lx + 50, y, a, size=10.5, anchor="end", weight="bold", fill=REN)
        s.text(lx + 60, y, b, size=10, anchor="start", fill=MUTED)
    s.box(nx, 140, 250, 96, "Buffer", ["magic 'RT46', version 1, root grid", "(<= 4,096 roots = 16^3, 8 km),",
                                       "nodes and leaves, nearest roots first;", "<= 64 MB (desktop): inside "
                                       "WebGPU's", "128 MiB storage-binding default"], fill=GREY_BG, stroke=INK,
          sub=9.6)
    s.text(lx, 200, "built on the client from far tiles", size=10, anchor="start", fill=MUTED)
    s.text(lx, 214, "at most once a second, or after 128 m", size=10, anchor="start", fill=MUTED)
    s.text(lx, 228, "of camera movement", size=10, anchor="start", fill=MUTED)
    return s.render()


def find_leaf(nodes, px, py):
    for (x, y, sz, kind) in nodes:
        if x <= px < x + sz and y <= py < y + sz:
            return (x, y, sz, kind)
    return None


def raymarch():
    s = Svg(760, 330, "Ray marching through empty space")
    nodes = []
    quadtree(0, 0, 64, 2, nodes)
    ox, oy, k = 24, 26, 4.4
    for (x, y, sz, kind) in nodes:
        s.rect(ox + x * k, oy + y * k, sz * k, sz * k, fill="#9fd08a" if kind == "solid" else PAPER,
               stroke="#cbd5e1" if kind == "air" else "#4d7c3f", rx=0, sw=0.6)
    s.rect(ox, oy, 64 * k, 64 * k, fill="none", stroke=INK, rx=0)
    px, py = 1.0, 2.0
    dx, dy = 0.92, 0.39
    ln = math.hypot(dx, dy)
    dx, dy = dx / ln, dy / ln
    pts = [(px, py)]
    hit = None
    for _ in range(80):
        leaf = find_leaf(nodes, px + dx * 1e-4, py + dy * 1e-4)
        if leaf is None:
            break
        x, y, sz, kind = leaf
        if kind == "solid":
            hit = (px, py)
            break
        tx = ((x + sz) - px) / dx if dx > 0 else (x - px) / dx
        ty = ((y + sz) - py) / dy if dy > 0 else (y - py) / dy
        t = min(tx, ty) + 1e-3
        px, py = px + dx * t, py + dy * t
        pts.append((px, py))
        if not (0 <= px < 64 and 0 <= py < 64):
            break
    s.path("M" + " L".join(f"{ox + x * k:.1f} {oy + y * k:.1f}" for x, y in pts), stroke=WARN, sw=1.8)
    for x, y in pts[1:]:
        s.circle(ox + x * k, oy + y * k, 3, fill=WARN, stroke=PAPER, sw=0.8)
    if hit:
        s.circle(ox + hit[0] * k, oy + hit[1] * k, 6, fill="none", stroke=WARN, sw=2)
    s.circle(ox + pts[0][0] * k, oy + pts[0][1] * k, 5, fill=INK, stroke=PAPER)
    s.label(ox + 12, oy + 18, "camera", anchor="start", size=10, fill=INK)
    s.text(ox + 32 * k, oy + 64 * k + 18, f"{len(pts) - 1} steps to the hit: big empty squares are crossed in "
                                          "one step", size=10.5, fill=WARN)
    tx = 340
    s.box(tx, 26, 400, 254, "far_march.wgsl, for each pixel", [
        "1. build the pixel's ray from the camera",
        "2. read the depth of the meshes already drawn there;",
        "   if every mesh is nearer than the march starts, stop",
        "3. step through the 4 x 4 x 4 children of each node",
        "   (Amanatides-Woo grid stepping); skip absent children",
        "4. stop descending when a node is smaller than its",
        "   distance x the pixel footprint (the tree is its own",
        "   level of detail), or at a 0.5 m cell",
        "5. colour from the material's average colour (top/side),",
        "   key + fill + rim light, sky/ground ambient, Bevy's fog",
        "6. write only the MSAA samples where the hit is nearer",
        "   than the mesh; loop capped at 512 iterations"], fill=REN_BG, stroke=REN, sub=10)
    s.text(tx + 200, 304, "a CPU twin, tree64::cast_view, runs the same march in tests", size=10, fill=MUTED)
    return s.render()


def bench():
    s = Svg(760, 280, "GPU time: mesh rings against the far march")
    data = [("void floor", 0.74, 9.1), ("islands", 2.65, 5.8), ("sea", 3.10, 5.9), ("sea walk", 2.12, 7.4)]
    x0, y0, h = 70, 30, 190
    mx = 10
    for v in range(0, 11, 2):
        y = y0 + h - v / mx * h
        s.seg(x0, y, 720, y, stroke=FAINT)
        s.text(x0 - 6, y + 4, f"{v}", size=10, anchor="end")
    s.text(20, y0 + h / 2, "ms of GPU per frame", size=10.5, rotate=-90)
    gw = 160
    for i, (name, ringms, march) in enumerate(data):
        gx = x0 + 20 + i * gw
        for j, (val, col, lab) in enumerate(((ringms, GEN, "rings: opaque pass"), (march, WARN, "far_march_pass"))):
            x = gx + j * 56
            bh = val / mx * h
            s.rect(x, y0 + h - bh, 48, bh, fill=col, stroke="none", rx=2, opacity=0.85)
            s.text(x + 24, y0 + h - bh - 5, f"{val:g}", size=10.5, weight="bold", fill=col)
        s.text(gx + 52, y0 + h + 16, name, size=11)
    s.rect(470, 34, 12, 12, fill=GEN, stroke="none", rx=2)
    s.text(488, 44, "rings: whole opaque pass (chunks + rings)", size=10.2, anchor="start")
    s.rect(470, 52, 12, 12, fill=WARN, stroke="none", rx=2)
    s.text(488, 62, "march: the march pass alone", size=10.2, anchor="start")
    s.text(380, 252, "Medians over 500 frames, Radeon 890M (integrated), desktop profile, HDR + 4x MSAA "
                     "(far-bench-2026-11-28.md).", size=10, fill=MUTED)
    s.text(380, 266, "The rings' own CPU cost was under 0.02 ms a frame in steady state; a later depth "
                     "early-out brought the sea march to 4.9 ms.", size=10, fill=MUTED)
    return s.render()


def lighting():
    s = Svg(760, 230, "Where light comes from")
    rows = [("Sun or moon", "one directional light; 3 shadow cascades from 7 m to 70 m (Medium and High)",
             GOLD_BG, GOLD),
            ("Sky light", "the sky without small detail baked to a 64 px cube map (desktop only: needs compute)",
             REN_BG, REN),
            ("Point lights", "the 12 nearest lamps, fires and prop lights", "#fef3c7", GOLD),
            ("Corner shading", "baked into each vertex by the mesher (four shades)", GEN_BG, GEN),
            ("Fog", "distance fog matched to the last ring; under water capped at 22 m, blue-green", GREY_BG, INK),
            ("Fog volume", "High only: 64 x 16 x 64 texels over 64 x 24 x 64 m, 4 rows baked a frame (~0.6 ms)",
             GREY_BG, INK)]
    for i, (a, b, bg, col) in enumerate(rows):
        y = 18 + i * 34
        s.rect(16, y, 150, 28, fill=bg, stroke=col, rx=4)
        s.text(91, y + 18, a, size=11, weight="bold", fill=col)
        s.text(178, y + 18, b, size=10.5, anchor="start")
    return s.render()


FIGS = {
    "frame": render_frame,
    "palette": palette_store,
    "culling": culling_ao,
    "greedy": greedy,
    "face_word": face_word,
    "chunk_life": chunk_life,
    "uv": uv_precision,
    "fragment": fragment_steps,
    "textures": textures,
    "rings": rings,
    "octree": octree_fig,
    "tree64": tree64_fig,
    "raymarch": raymarch,
    "bench": bench,
    "lighting": lighting,
}
