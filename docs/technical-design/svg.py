"""A tiny SVG builder for the technical design's diagrams.

Everything is drawn in a viewBox and scaled to the page width by CSS, so coordinates are
abstract units (roughly pixels at 100% width on A4).
"""

from html import escape

SANS = "DejaVu Sans, Liberation Sans, sans-serif"
MONO = "DejaVu Sans Mono, Liberation Mono, monospace"

INK = "#1f2937"
MUTED = "#6b7280"
LINE = "#9ca3af"
FAINT = "#e5e7eb"
PAPER = "#ffffff"

GEN = "#0f766e"  # generation (teal)
GEN_BG = "#e6f4f1"
REN = "#1d4ed8"  # rendering (blue)
REN_BG = "#e8effd"
POR = "#7c3aed"  # portals (violet)
POR_BG = "#f1ebfd"
WARN = "#c2410c"
WARN_BG = "#fdf0e7"
OK = "#15803d"
OK_BG = "#e9f6ec"
GREY_BG = "#f3f4f6"
GOLD = "#b45309"
GOLD_BG = "#fdf6e3"


class Svg:
    def __init__(self, w, h, title=""):
        self.w, self.h = w, h
        self.title = title
        self.body = []
        self.markers = set()

    # -- primitives -------------------------------------------------------------------------
    def add(self, s):
        self.body.append(s)
        return self

    def rect(self, x, y, w, h, fill=PAPER, stroke=INK, sw=1.2, rx=6, dash=None, opacity=None):
        d = f' stroke-dasharray="{dash}"' if dash else ""
        o = f' fill-opacity="{opacity}"' if opacity is not None else ""
        self.add(
            f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="{rx}" '
            f'fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{d}{o}/>'
        )
        return self

    def circle(self, cx, cy, r, fill=PAPER, stroke=INK, sw=1.2, dash=None, opacity=None):
        d = f' stroke-dasharray="{dash}"' if dash else ""
        o = f' fill-opacity="{opacity}"' if opacity is not None else ""
        self.add(
            f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="{r:.1f}" fill="{fill}" stroke="{stroke}" '
            f'stroke-width="{sw}"{d}{o}/>'
        )
        return self

    def text(self, x, y, s, size=12, anchor="middle", weight="normal", fill=INK, mono=False,
             italic=False, rotate=None):
        fam = MONO if mono else SANS
        st = ' font-style="italic"' if italic else ""
        rot = f' transform="rotate({rotate} {x:.1f} {y:.1f})"' if rotate is not None else ""
        self.add(
            f'<text x="{x:.1f}" y="{y:.1f}" font-family="{fam}" font-size="{size}" '
            f'text-anchor="{anchor}" font-weight="{weight}" fill="{fill}"{st}{rot}>{escape(str(s))}</text>'
        )
        return self

    def lines(self, x, y, rows, size=12, lh=None, anchor="middle", fill=INK, weight="normal",
              mono=False):
        lh = lh or size * 1.3
        for i, r in enumerate(rows):
            self.text(x, y + i * lh, r, size=size, anchor=anchor, fill=fill, weight=weight, mono=mono)
        return self

    def _marker(self, colour):
        mid = "a" + colour.strip("#")
        self.markers.add((mid, colour))
        return mid

    def line(self, x1, y1, x2, y2, stroke=INK, sw=1.4, dash=None, end=True, start=False):
        d = f' stroke-dasharray="{dash}"' if dash else ""
        m = ""
        if end:
            m += f' marker-end="url(#{self._marker(stroke)})"'
        if start:
            m += f' marker-start="url(#{self._marker(stroke)}s)"'
        self.add(
            f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" stroke="{stroke}" '
            f'stroke-width="{sw}"{d}{m}/>'
        )
        return self

    def seg(self, x1, y1, x2, y2, stroke=INK, sw=1.2, dash=None):
        return self.line(x1, y1, x2, y2, stroke=stroke, sw=sw, dash=dash, end=False)

    def path(self, d, stroke=INK, sw=1.4, fill="none", dash=None, end=False, opacity=None):
        ds = f' stroke-dasharray="{dash}"' if dash else ""
        m = f' marker-end="url(#{self._marker(stroke)})"' if end else ""
        o = f' fill-opacity="{opacity}"' if opacity is not None else ""
        self.add(f'<path d="{d}" stroke="{stroke}" stroke-width="{sw}" fill="{fill}"{ds}{m}{o}/>')
        return self

    def poly(self, pts, fill=PAPER, stroke=INK, sw=1.2, opacity=None, closed=True):
        p = " ".join(f"{x:.1f},{y:.1f}" for x, y in pts)
        o = f' fill-opacity="{opacity}"' if opacity is not None else ""
        tag = "polygon" if closed else "polyline"
        self.add(f'<{tag} points="{p}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{o}/>')
        return self

    # -- composites -------------------------------------------------------------------------
    def box(self, x, y, w, h, title, rows=(), fill=PAPER, stroke=INK, size=12, sub=10.5,
            mono_rows=False, title_fill=None, rx=6, sw=1.3, dash=None):
        self.rect(x, y, w, h, fill=fill, stroke=stroke, rx=rx, sw=sw, dash=dash)
        n = len(rows)
        tl = size * 1.25
        sl = sub * 1.3
        total = tl + n * sl
        ty = y + h / 2 - total / 2 + size * 0.95
        self.text(x + w / 2, ty, title, size=size, weight="bold", fill=title_fill or stroke)
        for i, r in enumerate(rows):
            self.text(x + w / 2, ty + tl + i * sl, r, size=sub, fill=INK, mono=mono_rows)
        return self

    def label(self, x, y, s, size=10.5, fill=MUTED, anchor="middle", bg=True, italic=False):
        if bg:
            w = len(str(s)) * size * 0.58 + 6
            ax = {"middle": x - w / 2, "start": x - 3, "end": x - w + 3}[anchor]
            self.add(
                f'<rect x="{ax:.1f}" y="{y - size:.1f}" width="{w:.1f}" height="{size * 1.35:.1f}" '
                f'fill="{PAPER}" fill-opacity="0.9" rx="2"/>'
            )
        return self.text(x, y, s, size=size, fill=fill, anchor=anchor, italic=italic)

    def render(self):
        defs = []
        for mid, col in sorted(self.markers):
            defs.append(
                f'<marker id="{mid}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" '
                f'markerHeight="7" orient="auto"><path d="M0,1 L10,5 L0,9 z" fill="{col}"/></marker>'
            )
            defs.append(
                f'<marker id="{mid}s" viewBox="0 0 10 10" refX="1" refY="5" markerWidth="7" '
                f'markerHeight="7" orient="auto"><path d="M10,1 L0,5 L10,9 z" fill="{col}"/></marker>'
            )
        t = f"<title>{escape(self.title)}</title>" if self.title else ""
        return (
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {self.w} {self.h}" '
            f'role="img" class="fig-svg" style="max-width:{self.w}px">{t}<defs>{"".join(defs)}</defs>'
            + "".join(self.body)
            + "</svg>"
        )


def hash01(*xs):
    """A small deterministic hash to 0..1 (splitmix64's finaliser over the inputs)."""
    z = 0x9E3779B97F4A7C15
    for x in xs:
        z = (z ^ (x & 0xFFFFFFFFFFFFFFFF)) & 0xFFFFFFFFFFFFFFFF
        z = (z + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
        z ^= z >> 31
    return (z >> 11) / float(1 << 53)
