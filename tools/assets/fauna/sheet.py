"""The contact sheet of the animal rigs (animals.md section 2): every clip of every rig, drawn as
a side view and a front view at four moments, so a reviewer can see a pose reads before any
species is built on it. PIL and numpy only; `render(rigs, path)` writes one PNG.

Views are orthographic. The side view is seen from the animal's right (the viewer at -X, looking
along +X): screen right is +Z (the head on the right), up is +Y, and -X is nearest. The front
view is seen from in front (the viewer at +Z, looking along -Z): screen right is +X (the animal's
left, on the viewer's right), up is +Y, and +Z is nearest. Each part is the convex hull of its
eight projected corners, painted far to near by the depth of its centre, so nearer parts cover
farther ones.
"""
import io

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from . import core

CELL = 140  # px, one view of one moment; one scale per rig fits the whole rig in it
PAD = 6
LABEL_W = 230
FRAME_GAP = 18  # between the four moments of a row
VIEW_GAP = 8  # between the side and front views of one moment
HEADER_H = 22
MARGIN = 12
FRACTIONS = (0.0, 0.25, 0.5, 0.75)
FRACTION_LABELS = ("0", "1/4", "1/2", "3/4")
# The file must stay under the review limit (2 MiB). A palette costs little on flat shapes, so
# it is used only when the full-colour PNG is too big.
LIMIT = 2 * 1024 * 1024


def _project(view, pts):
    """(screen x, screen y, depth) for an Nx3 array of model-space points; depth grows toward
    the viewer. Side: the viewer is at -X, so depth is -X. Front: the viewer is at +Z, so depth
    is +Z. The screen right is +Z for the side view and +X for the front view (see the module
    docstring)."""
    pts = np.asarray(pts, float)
    if view == "side":
        return pts[:, 2], pts[:, 1], -pts[:, 0]
    return pts[:, 0], pts[:, 1], pts[:, 2]


def _hull(points):
    """Convex hull (Andrew's monotone chain) of 2D points, counter-clockwise."""
    pts = sorted(set(points))
    if len(pts) < 3:
        return pts

    def cross(o, a, b):
        return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])

    lower, upper = [], []
    for p in pts:
        while len(lower) >= 2 and cross(lower[-2], lower[-1], p) <= 0:
            lower.pop()
        lower.append(p)
    for p in reversed(pts):
        while len(upper) >= 2 and cross(upper[-2], upper[-1], p) <= 0:
            upper.pop()
        upper.append(p)
    return lower[:-1] + upper[:-1]


def _moments(rig, clip):
    """The corners of every part at the four moments of one clip: a list of {joint: 8x3}."""
    return [core.corners(rig, clip.pose(f * clip.length_s)) for f in FRACTIONS]


def _rig_scale(all_moments):
    """(pixels per metre, {view: centre x in metres}, base height) for one rig.

    The scale fits the widest view and the tallest pose into one cell. Each view is centred on
    its own horizontal extent over the whole rig, so the animal does not jump between moments.
    The ground (y = 0) is always inside the cell.
    """
    centres = {}
    span_x = 0.0
    ys = [0.0]
    for view in ("side", "front"):
        xs = []
        for moment in all_moments:
            for corners in moment.values():
                sx, sy, _ = _project(view, corners)
                xs.extend(sx.tolist())
                ys.extend(sy.tolist())
        if not xs:
            centres[view] = 0.0
            continue
        lo, hi = min(xs), max(xs)
        centres[view] = (lo + hi) / 2
        span_x = max(span_x, hi - lo)
    span_y = max(ys) - min(ys)
    fit = CELL - 2 * PAD
    scale = min(fit / max(span_x, 1e-9), fit / max(span_y, 1e-9))
    return scale, centres, max(ys)


def _draw_part_views(draw, origin, view, scale, centre_x, base_y, corner_sets, colours):
    """Paint the parts of one view at one moment, far to near."""
    parts = []
    for name, corners in corner_sets.items():
        sx, sy, depth = _project(view, corners)
        pts = [(origin[0] + CELL / 2 + (x - centre_x) * scale, base_y - y * scale)
               for x, y in zip(sx, sy)]
        parts.append((float(depth.mean()), name, pts))
    if not parts:
        return
    depths = [p[0] for p in parts]
    dmin, dmax = min(depths), max(depths)
    span = dmax - dmin
    for depth, name, pts in sorted(parts, key=lambda p: p[0]):
        t = (depth - dmin) / span if span > 1e-9 else 0.5
        base = np.array(colours.get(name, (150, 150, 150)), float)
        fill = tuple(int(v) for v in np.clip(base * (0.6 + 0.4 * t), 0, 255))
        edge = tuple(int(v) for v in np.clip(base * 0.4, 0, 255))
        hull = _hull([(float(x), float(y)) for x, y in pts])
        if len(hull) >= 3:
            draw.polygon(hull, fill=fill, outline=edge)
        elif len(hull) == 2:
            draw.line(hull, fill=edge, width=1)
        elif hull:
            draw.point(hull[0], fill=edge)


def _encode(img):
    """Full-colour PNG, or a 256-colour palette PNG if the full one is over the limit."""
    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    if buf.tell() <= LIMIT:
        return buf.getvalue()
    buf = io.BytesIO()
    img.quantize(colors=256).save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def render(rigs, path):
    """Write the contact sheet of `rigs` to `path` (PNG). Returns (width, height) in pixels."""
    font = ImageFont.load_default()
    blocks = []
    for rig in rigs:
        clip_names = list(rig.clips)
        moments = {name: _moments(rig, rig.clips[name]) for name in clip_names}
        everything = [m for ms in moments.values() for m in ms]
        scale, centres, top = _rig_scale(everything) if everything else (1.0, {"side": 0.0, "front": 0.0}, 0.0)
        blocks.append((rig, clip_names, moments, scale, centres, top))

    x0 = MARGIN + LABEL_W
    frame_w = 2 * CELL + VIEW_GAP
    width = x0 + len(FRACTIONS) * frame_w + (len(FRACTIONS) - 1) * FRAME_GAP + MARGIN
    height = MARGIN
    for rig, clip_names, _, _, _, _ in blocks:
        height += HEADER_H + HEADER_H + len(clip_names) * (CELL + 8) + MARGIN
    height = max(height, 2 * MARGIN + HEADER_H)

    img = Image.new("RGB", (width, height), (255, 255, 255))
    draw = ImageDraw.Draw(img)
    y = MARGIN
    for rig, clip_names, moments, scale, centres, top in blocks:
        draw.text((MARGIN, y + 4), f"{rig.name}  (1 m = {scale:.0f} px; each view is one cell)", fill=(0, 0, 0), font=font)
        y += HEADER_H
        for i, fraction in enumerate(FRACTION_LABELS):
            fx = x0 + i * (frame_w + FRAME_GAP)
            for k, view in enumerate(("side", "front")):
                draw.text((fx + k * (CELL + VIEW_GAP), y + 4), f"{fraction} {view}", fill=(60, 60, 60), font=font)
        y += HEADER_H
        colours = {j.name: j.colour for j in rig.joints}
        for name in clip_names:
            clip = rig.clips[name]
            kind = "loop" if clip.loops else "once"
            draw.text((MARGIN, y + CELL // 2 - 6), f"{rig.name} {name}\n{clip.length_s:g} s, {kind}",
                      fill=(0, 0, 0), font=font, spacing=4)
            base_y = y + PAD + top * scale
            for i in range(len(FRACTIONS)):
                fx = x0 + i * (frame_w + FRAME_GAP)
                for k, view in enumerate(("side", "front")):
                    cx = fx + k * (CELL + VIEW_GAP)
                    draw.rectangle([cx, y, cx + CELL - 1, y + CELL - 1], outline=(220, 220, 220))
                    draw.line([(cx + PAD, base_y), (cx + CELL - PAD, base_y)], fill=(170, 170, 170), width=1)
                    _draw_part_views(draw, (cx, y), view, scale, centres[view], base_y,
                                     moments[name][i], colours)
            y += CELL + 8
        y += MARGIN
    img = img.crop((0, 0, width, max(y, 1)))
    data = _encode(img)
    with open(path, "wb") as f:
        f.write(data)
    return img.size
