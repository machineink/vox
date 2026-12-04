"""Diagrams for Part III (portals and travel between worlds)."""

import math

from svg import (Svg, INK, MUTED, LINE, FAINT, PAPER, GEN, GEN_BG, REN, REN_BG, POR, POR_BG, WARN,
                 WARN_BG, OK, OK_BG, GREY_BG, GOLD, GOLD_BG)


class Seq:
    """A small sequence-diagram helper: lanes, messages, notes and frames."""

    def __init__(self, s, lanes, top=20, bottom=None):
        self.s = s
        self.x = {}
        self.top = top
        for name, x, col in lanes:
            self.x[name] = x
            s.box(x - 68, top, 136, 34, name, [], fill=GREY_BG if col == INK else PAPER, stroke=col, size=11.5)
        self.lanes = lanes
        self.bottom = bottom or s.h - 10

    def lifelines(self):
        for name, x, col in self.lanes:
            self.s.seg(x, self.top + 34, x, self.bottom, stroke=LINE, sw=1, dash="4 4")

    def msg(self, a, b, y, text, col=INK, dash=None, sub=None):
        x1, x2 = self.x[a], self.x[b]
        self.s.line(x1 + (4 if x2 > x1 else -4), y, x2 + (-4 if x2 > x1 else 4), y, stroke=col, sw=1.5,
                    dash=dash)
        mid = (x1 + x2) / 2
        self.s.label(mid, y - 5, text, fill=col, size=10.2)
        if sub:
            self.s.text(mid, y + 13, sub, size=9.3, fill=MUTED)

    def note(self, lane, y, rows, col=MUTED, w=200, anchor="right"):
        x = self.x[lane]
        bx = x + 8 if anchor == "right" else x - 8 - w
        h = 8 + 13 * len(rows)
        self.s.rect(bx, y, w, h, fill="#fffdf5", stroke=GOLD, rx=3, sw=0.8)
        for i, r in enumerate(rows):
            self.s.text(bx + 6, y + 15 + i * 13, r, size=9.5, anchor="start", fill=INK)

    def frame(self, y1, y2, label, x1=8, x2=None):
        x2 = x2 or self.s.w - 8
        self.s.rect(x1, y1, x2 - x1, y2 - y1, fill="none", stroke=MUTED, rx=4, sw=0.9, dash="5 3")
        self.s.rect(x1, y1, len(label) * 6.2 + 12, 16, fill=GREY_BG, stroke=MUTED, rx=2, sw=0.8)
        self.s.text(x1 + 6, y1 + 12, label, size=9.5, anchor="start", weight="bold", fill=INK)


def doorway_geometry():
    s = Svg(760, 300, "A doorway's geometry")
    # top-down
    ox, oy = 200, 150
    s.rect(30, 30, 340, 240, fill="#fbfbfd", stroke=FAINT, rx=6)
    s.text(200, 22, "seen from above (axis \"z\": you walk north or south through it)", size=10.5, fill=MUTED)
    s.rect(ox - 92, oy - 4, 184, 8, fill=POR, stroke="none", rx=2)
    s.circle(ox, oy, 5, fill=PAPER, stroke=INK, sw=1.5)
    s.label(ox + 10, oy - 10, "at (middle of the sill)", anchor="start", size=10, fill=INK)
    s.line(ox, oy, ox, oy + 70, stroke=REN, sw=1.8)
    s.label(ox + 6, oy + 66, "normal (+z)", anchor="start", size=10, fill=REN)
    s.line(ox, oy, ox + 140, oy, stroke=GEN, sw=1.5)
    s.label(ox + 140, oy + 16, "across (+x)", anchor="end", size=10, fill=GEN)
    s.line(ox - 92, oy + 22, ox + 92, oy + 22, stroke=MUTED, start=True)
    s.label(ox, oy + 36, "width = size[0]", size=10)
    s.rect(40, oy + 44, 320, 84, fill=REN_BG, stroke="none", rx=4, opacity=0.6)
    s.rect(40, 40, 320, 100, fill=POR_BG, stroke="none", rx=4, opacity=0.6)
    s.text(ox, 64, "side -1  (side_of(p) < 0)", size=11, fill=POR, weight="bold")
    s.text(ox, 252, "side +1  (side_of(p) > 0)", size=11, fill=REN, weight="bold")
    s.text(ox, 266, "side_of(p) = (p - at) . normal", size=10, fill=MUTED, mono=True)
    # elevation
    ex, base = 410, 236
    wpx, hpx = 150, 170
    s.text(ex + 75, 22, "seen from the front", size=10.5, fill=MUTED)
    s.rect(ex, base - hpx, wpx, hpx, fill=POR_BG, stroke=POR, rx=0, sw=2)
    s.seg(ex - 30, base, ex + wpx + 30, base, stroke=INK, sw=2)
    s.seg(ex - 20, base + 18, ex + wpx + 20, base + 18, stroke=GOLD, dash="4 3")
    s.seg(ex - 20, base - hpx + 18, ex + wpx + 20, base - hpx + 18, stroke=GOLD, dash="4 3")
    s.text(ex + wpx + 26, base + 22, "feet >= sill - 0.5 m", size=9.8, anchor="start", fill=GOLD)
    s.text(ex + wpx + 26, base - hpx + 22, "feet <= top - 0.5 m", size=9.8, anchor="start", fill=GOLD)
    s.line(ex - 14, base, ex - 14, base - hpx, stroke=MUTED, start=True)
    s.text(ex - 20, base - hpx / 2, "height = size[1]", size=10, rotate=-90)
    s.text(ex + wpx / 2, base + 40, "sizes 0.5 m to 32 m a side; default 2 x 3 m", size=10, fill=MUTED)
    # stick figure
    fx = ex + wpx / 2
    s.circle(fx, base - 112, 10, fill=PAPER, stroke=INK)
    s.seg(fx, base - 102, fx, base - 52, stroke=INK, sw=2)
    s.seg(fx, base - 52, fx - 14, base, stroke=INK, sw=2)
    s.seg(fx, base - 52, fx + 14, base, stroke=INK, sw=2)
    s.seg(fx - 20, base - 88, fx + 20, base - 88, stroke=INK, sw=2)
    return s.render()


def frame_mapping():
    s = Svg(760, 280, "Where you come out: the doorway's frame")
    for k, (x, name, col, bg) in enumerate(((30, "world A", POR, POR_BG), (420, "world B", REN, REN_BG))):
        s.rect(x, 30, 310, 200, fill=bg, stroke=col, rx=8, opacity=0.5)
        s.text(x + 155, 50, name, size=12, weight="bold", fill=col)
    # doorway A, horizontal
    ax, ay = 185, 150
    s.rect(ax - 60, ay - 4, 120, 8, fill=POR, stroke="none", rx=2)
    s.circle(ax, ay, 4, fill=PAPER, stroke=INK)
    s.text(ax, ay + 22, "at", size=10.5)
    px, py = ax - 30, ay + 40
    s.circle(px, py, 5, fill=WARN, stroke=PAPER)
    s.text(px - 10, py + 4, "P", size=11, anchor="end", weight="bold", fill=WARN)
    s.line(px, py, px, py - 60, stroke=WARN, dash="3 3")
    s.text(px - 8, py - 14, "walking north", size=9.5, anchor="end", fill=WARN)
    # doorway B, vertical (turned 90°)
    bx, by = 575, 140
    s.rect(bx - 4, by - 60, 8, 120, fill=REN, stroke="none", rx=2)
    s.circle(bx, by, 4, fill=PAPER, stroke=INK)
    s.text(bx + 14, by + 4, "arrive", size=10.5, anchor="start")
    qx, qy = bx - 40, by - 30
    s.circle(qx, qy, 5, fill=WARN, stroke=PAPER)
    s.text(qx, qy + 20, "P'", size=11, weight="bold", fill=WARN)
    s.line(qx, qy, qx - 60, qy, stroke=WARN, dash="3 3")
    s.path(f"M{px + 30} {py - 10} C 330 90, 420 90, {qx - 12} {qy - 8}", stroke=WARN, sw=1.4, dash="5 3", end=True)
    s.text(380, 250, "P' = arrive + rotate_y(turn) . (P - at)       turn = yaw - base - (pi if coming from side -1)",
           size=10.5, mono=True)
    s.text(380, 268, "a step left of the sill stays a step left; speed and facing turn with you; base = 0 for "
                     "axis z, pi/2 for axis x", size=10, fill=MUTED)
    return s.render()


def echo_render():
    s = Svg(760, 330, "How a doorway shows the other world")
    titles = ["1. the main camera", "2. the echo scene, 6 km away", "3. the doorway samples the picture"]
    for k in range(3):
        x = 16 + k * 250
        s.rect(x, 26, 232, 236, fill="#fbfbfd", stroke=FAINT, rx=6)
        s.text(x + 116, 284, titles[k], size=11.5, weight="bold")
    # panel 1: camera and doorway in world A
    x = 16
    s.rect(x + 100, 70, 80, 8, fill=POR, stroke="none", rx=2)
    s.text(x + 94, 78, "doorway", size=10, fill=POR, anchor="end")
    cx, cy = x + 70, 210
    s.poly([(cx, cy), (cx + 60, cy - 160), (cx + 150, cy - 130)], fill=REN_BG, stroke=REN, opacity=0.5)
    s.circle(cx, cy, 7, fill=REN, stroke=PAPER)
    s.text(cx, cy + 24, "camera C (you)", size=10, fill=REN)
    # panel 2: echo scene
    x = 266
    s.rect(x + 20, 40, 192, 120, fill=GEN_BG, stroke=GEN, rx=4)
    s.text(x + 116, 58, "destination meshed around", size=9.8, fill=GEN)
    s.text(x + 116, 71, "the arrival point, own layer,", size=9.8, fill=GEN)
    s.text(x + 116, 84, "own sky dome, sun and fog", size=9.8, fill=GEN)
    s.poly([(x + 116, 110), (x + 96, 150), (x + 136, 150)], fill="#9fd08a", stroke=GEN)
    cx2, cy2 = x + 110, 214
    s.poly([(cx2, cy2), (cx2 + 40, cy2 - 110), (cx2 + 100, cy2 - 90)], fill=GEN_BG, stroke=GEN, opacity=0.5)
    s.circle(cx2, cy2, 7, fill=GEN, stroke=PAPER)
    s.text(cx2, cy2 + 24, "mirror camera C' = carry(C)", size=10, fill=GEN)
    s.text(x + 116, 252, "near plane pushed to the doorway", size=9.5, fill=MUTED)
    # panel 3: composite
    x = 516
    s.rect(x + 20, 46, 192, 150, fill=PAPER, stroke=INK, rx=2)
    s.rect(x + 76, 86, 80, 110, fill=GEN_BG, stroke=POR, rx=0, sw=2)
    s.poly([(x + 116, 120), (x + 100, 150), (x + 132, 150)], fill="#9fd08a", stroke=GEN)
    s.text(x + 116, 66, "the screen", size=10, fill=MUTED)
    s.text(x + 116, 214, "pixel (x, y) of the doorway reads", size=9.8)
    s.text(x + 116, 227, "pixel (x, y) of C' 's picture:", size=9.8)
    s.text(x + 116, 240, "it looks like a hole", size=9.8)
    s.line(240, 140, 270, 140, stroke=MUTED)
    s.line(490, 140, 520, 140, stroke=MUTED)
    s.text(380, 308, "the picture is HDR, half the window's size; it fades in from 34 m and is solid by 10 m; "
                     "echoes don't contain doorways", size=10.2, fill=MUTED)
    s.text(380, 322, "once the destination is prepared (make before break), the echo is rebuilt from its live "
                     "chunks at most once a second", size=10.2, fill=MUTED)
    return s.render()


def door_states():
    s = Svg(760, 300, "Door states: what a doorway leads to right now")
    nodes = {"Unknown": (90, 150, GREY_BG, INK), "Open": (330, 60, OK_BG, OK),
             "Waking": (330, 150, GOLD_BG, GOLD), "Unlinked": (330, 240, "#eef0f3", MUTED),
             "Restricted": (560, 240, WARN_BG, WARN)}
    for name, (x, y, bg, col) in nodes.items():
        s.box(x - 62, y - 22, 124, 44, name, [], fill=bg, stroke=col, size=12)
    s.line(152, 140, 268, 70, stroke=INK)
    s.label(200, 92, "Running", size=10)
    s.line(152, 150, 268, 150, stroke=INK)
    s.label(210, 144, "Starting / Stopped", size=10)
    s.line(152, 160, 268, 236, stroke=INK)
    s.label(206, 214, "Absent", size=10)
    s.line(330, 128, 330, 83, stroke=GOLD)
    s.label(336, 108, "host reports Running", anchor="start", size=10, fill=GOLD)
    s.line(330, 172, 330, 217, stroke=GOLD)
    s.label(336, 200, "gone, or 90 s", anchor="start", size=10, fill=GOLD)
    s.path("M152 170 C 200 300, 480 300, 500 260", stroke=INK, sw=1.4, end=True)
    s.label(330, 286, "party / full / sign-in", size=10)
    s.text(560, 60, "walk through", size=11, weight="bold", fill=OK, anchor="start")
    s.text(560, 75, "(Open and Unknown let you)", size=10, anchor="start", fill=MUTED)
    s.text(420, 150, "held at the sill up to 90 s,", size=10, anchor="start", fill=GOLD)
    s.text(420, 164, "freed if you walk 3 m away", size=10, anchor="start", fill=GOLD)
    s.text(630, 176, "bumped back 0.5 m", size=10, fill=WARN)
    s.text(630, 190, "with a line of text", size=10, fill=WARN)
    s.text(380, 18, "The server checks doorways within 24 m every second and sends a state only when it "
                    "changes; it never describes other worlds.", size=10, fill=MUTED)
    return s.render()


def state_swatches():
    s = Svg(760, 150, "How each state looks")
    looks = [("Open", "the other world, full colour,", "heat-haze bands, thin rim", "#9fd08a", OK),
             ("Waking", "rings rippling from the centre,", "quickening the longer it waits", "#f3d38a", GOLD),
             ("Unlinked", "still, cold grey, fine static,", "violet rim", "#c9ccd3", MUTED),
             ("Restricted", "amber, slow pulse,", "picture faint", "#f2b98c", WARN),
             ("Not loaded", "a pale glow", "", "#eef2f7", REN)]
    for i, (name, a, b, fill, col) in enumerate(looks):
        x = 16 + i * 149
        s.rect(x + 34, 14, 72, 80, fill=fill, stroke=col, rx=3, sw=2.4)
        if name == "Waking":
            for r in (10, 20, 30):
                s.circle(x + 70, 54, r, fill="none", stroke=GOLD, sw=1)
        if name == "Unlinked":
            for k in range(30):
                yy = 18 + (k * 7) % 72
                xx = x + 38 + (k * 13) % 64
                s.seg(xx, yy, xx + 3, yy, stroke="#9ca3af", sw=1)
        s.text(x + 70, 112, name, size=11, weight="bold", fill=col)
        s.text(x + 70, 126, a, size=9.2, fill=MUTED)
        s.text(x + 70, 138, b, size=9.2, fill=MUTED)
    return s.render()


def crossing_sequence():
    s = Svg(760, 664, "Walking through a doorway to another server")
    sq = Seq(s, [("Client", 90, REN), ("World A (origin)", 290, POR), ("Directory", 480, GOLD),
                 ("World B", 670, GEN)], top=14, bottom=654)
    sq.lifelines()
    y = 80
    sq.frame(y - 14, y + 98, "about 3 s before")
    sq.msg("World A (origin)", "Client", y + 14, "Prepare { url, frame, packs }", col=POR)
    sq.msg("Client", "World B", y + 44, "Watch: read-only watcher link", col=REN, dash="5 3",
           sub="streams chunks round where you'll arrive")
    sq.note("World A (origin)", y + 64, ["and wakes B if it sleeps"], w=150)
    sq.note("Client", 184, ["crossed the plane inside the", "opening (1 s cooldown)"], w=170, anchor="right")
    sq.msg("Client", "World A (origin)", 232, "Through { portal, side: +-1, motion }", col=REN)
    sq.note("World A (origin)", 242, ["checks its own last trusted position:", "within the doorway, <= 1.5 m",
                                      "from the plane; motion made sane;", "arrive = carry(at, side),",
                                      "frame = door.frame(side)"], w=200)
    sq.msg("World A (origin)", "Directory", 332, "POST /api/world/travel", col=POR,
           sub="{ world, account, to, arrive, motion } + world secret")
    sq.note("Directory", 354, ["resolves 'to'; random nonce;", "signs Ticket: this world only,",
                               "60 s, arrive + motion"], w=180, anchor="left")
    sq.msg("Directory", "World A (origin)", 424, "{ url, ticket, packs }", col=GOLD)
    sq.msg("World A (origin)", "Client", 456, "Travel { url, ticket, arrive, motion, frame, packs }",
           col=POR)
    sq.note("Client", 474, ["carry the scene through the frame;", "drop link A; dial B"], w=180)
    sq.msg("Client", "World B", 528, "Hello { protocol, name, avatar, token: ticket }", col=REN)
    sq.note("World B", 538, ["verify signature + domain,", "world id, expiry; nonce", "used once only"],
            w=150, anchor="left")
    sq.msg("World B", "Client", 604, "Welcome, chunks, entities, Ready: you stand at 'arrive'", col=GEN)
    sq.frame(620, 650, "if no answer: 5 s -> 'The way is closed'; no welcome in 20 s -> back to "
                       "world A where you were")
    return s.render()


def token_ticket():
    s = Svg(760, 250, "Two kinds of signed pass")
    s.box(20, 20, 340, 150, "Sign-in token  v1.<claims>.<sig>", [
        "Ed25519, signed by the directory", "names you and your character",
        "valid 24 hours, on any world (no audience)", "", "sent only to the host you signed in on"],
        fill=GOLD_BG, stroke=GOLD, sub=10.5)
    s.box(400, 20, 340, 150, "Travel ticket  t1.<ticket>.<sig>", [
        "signed over 'vox ticket\\0' + body, so it can", "never pass as a token",
        "one named world, once (random nonce), 60 s", "fixes the arrival point (and motion)",
        "safe to send to a world on another host"], fill=POR_BG, stroke=POR, sub=10.5)
    s.text(380, 196, "Worlds hold only the directory's public key and check both offline. A hacked client "
                     "cannot choose where it arrives:", size=10.5, fill=INK)
    s.text(380, 212, "the origin server computes 'arrive' from its own trusted position and the directory "
                     "signs it into the ticket.", size=10.5, fill=INK)
    s.text(380, 236, "Open gaps: the day-long token works on any world; guests get no tickets, so a guest's "
                     "first position is still taken on trust.", size=10, fill=MUTED)
    return s.render()


def make_before_break():
    s = Svg(760, 250, "Make before break: the destination is loaded before you leave")
    x0, x1 = 60, 720
    T = lambda t: x0 + (t + 4) / 12 * (x1 - x0)
    for t in range(-4, 9):
        s.seg(T(t), 186, T(t), 192, stroke=MUTED)
        s.text(T(t), 206, f"{t:+d} s" if t else "0", size=9.5, fill=MUTED)
    s.seg(x0, 186, x1, 186, stroke=MUTED)
    s.text(x0 - 8, 70, "link A", size=11, anchor="end", weight="bold", fill=POR)
    s.rect(x0, 58, T(0.6) - x0, 20, fill=POR_BG, stroke=POR, rx=3)
    s.text((x0 + T(0.6)) / 2, 72, "player link to the world you're in", size=10, fill=POR)
    s.text(x0 - 8, 120, "link B", size=11, anchor="end", weight="bold", fill=GEN)
    s.rect(T(-3), 108, T(0.4) - T(-3), 20, fill=PAPER, stroke=GEN, rx=3, dash="4 3")
    s.text((T(-3) + T(0.4)) / 2, 122, "watcher: chunks stream in", size=10, fill=GEN)
    s.rect(T(0.4), 108, x1 - T(0.4), 20, fill=GEN_BG, stroke=GEN, rx=3)
    s.text((T(0.4) + x1) / 2, 122, "player link (ticket admitted)", size=10, fill=GEN)
    for t, lab, col in ((-3, "Prepare (ETA <= 3 s)", POR), (0, "Through -> Travel", REN)):
        s.seg(T(t), 36, T(t), 186, stroke=col, dash="3 3")
        s.label(T(t), 30, lab, fill=col, size=10)
    s.rect(T(0.4), 146, T(6.4) - T(0.4), 16, fill=GOLD_BG, stroke=GOLD, rx=3)
    s.text((T(0.4) + T(6.4)) / 2, 158, "walk on borrowed ground up to 6 s", size=9.8, fill=GOLD)
    s.text(380, 232, "ETA = distance / closing speed (at least a 3.2 m/s walk once moving); Prepare is not "
                     "repeated within 15 s; the watcher is kept 20 s", size=10, fill=MUTED)
    s.text(380, 246, "and holds at most 8,192 chunks; a whole-chunk shift (a tile edge) re-keys the old "
                     "meshes in place instead of rebuilding them", size=10, fill=MUTED)
    return s.render()


def client_states():
    s = Svg(760, 220, "The client's side of a crossing")
    st = [("Idle", 70, 90, GREY_BG, INK), ("Preparing", 220, 90, GEN_BG, GEN), ("Asked", 370, 90, REN_BG, REN),
          ("Hopping", 520, 90, POR_BG, POR), ("Arrived", 670, 90, OK_BG, OK)]
    for n, x, y, bg, col in st:
        s.box(x - 55, y - 20, 110, 40, n, [], fill=bg, stroke=col, size=12)
    labs = ["Prepare", "walk through", "Travel", "Welcome / Ready"]
    for i in range(4):
        x1, x2 = st[i][1] + 55, st[i + 1][1] - 55
        s.line(x1, 90, x2, 90, stroke=INK)
        s.label((x1 + x2) / 2, 62, labs[i], size=9.6)
    s.path("M370 112 C 370 152, 76 152, 76 112", stroke=WARN, sw=1.4, end=True)
    s.label(223, 145, "no answer in 5 s: 'The way is closed'", fill=WARN, size=10)
    s.path("M520 112 C 520 206, 64 206, 64 112", stroke=WARN, sw=1.2, dash="4 3", end=True)
    s.label(292, 196, "'Can't reach' or no welcome in 20 s: back to the old world", fill=WARN, size=10)
    s.path("M384 70 C 384 24, 340 24, 352 68", stroke=GOLD, sw=1.2, end=True)
    s.label(392, 34, "Waking: held at the sill <= 95 s", anchor="start", fill=GOLD, size=10)
    return s.render()


def edge_crossing():
    s = Svg(760, 230, "Crossing a tile edge")
    for k, (x, name) in enumerate(((60, "tile (i, j)"), (380, "tile (i+1, j)"))):
        s.rect(x, 40, 320, 130, fill=GEN_BG if k == 0 else "#f6f8f7", stroke=GEN, rx=0)
        s.text(x + 160, 30, name, size=11.5, weight="bold", fill=GEN)
        s.text(x + 4, 186, "-512", size=9.5, anchor="start", mono=True, fill=MUTED)
        s.text(x + 316, 186, "+512", size=9.5, anchor="end", mono=True, fill=MUTED)
    s.circle(372, 105, 6, fill=WARN, stroke=PAPER)
    s.label(366, 88, "x = +510", anchor="end", fill=WARN, size=10)
    s.circle(396, 105, 6, fill=WARN, stroke=PAPER)
    s.label(402, 128, "x = -508 (a metre inside)", anchor="start", fill=WARN, size=10)
    s.line(372, 105, 392, 105, stroke=WARN)
    s.seg(380, 36, 380, 176, stroke=INK, sw=1.6, dash="5 3")
    s.text(380, 210, "within 0.5 m of an open edge the client sends Through { portal: \"edge:east\" }; the "
                     "server accepts within 1.5 m.", size=10.2)
    s.text(380, 224, "Frame::moved([-1024, 0, 0]): shifted, never turned; y = the next tile's ground + 1 "
                     "block; the planet wraps x, not z.", size=10.2, fill=MUTED)
    return s.render()


def fall_column():
    s = Svg(760, 420, "Falling from orbit to the planet")
    x = 160
    s.rect(x - 40, 30, 80, 300, fill="#0f172a", stroke=INK, rx=4)
    for k in range(30):
        s.circle(x - 34 + (k * 23) % 70, 36 + (k * 37) % 120, 0.9, fill=PAPER, stroke="none")
    s.rect(x - 40, 180, 80, 150, fill="#7aa7e0", stroke="none", rx=0, opacity=0.6)
    marks = [(30, "station, 250 km (y = 0)"), (95, "above 100 km: orbit sky"),
             (150, "re-entry glow 120 -> 40 km"), (230, "below 20 km: earth sky"),
             (300, "Prepare ~3 s (~1,440 blocks) above the bottom"), (330, "bottom: 2 km  (edge:down, 40 m slack)")]
    for y, lab in marks:
        s.seg(x + 40, y, x + 60, y, stroke=INK)
        s.text(x + 66, y + 4, lab, size=10.5, anchor="start")
    s.text(x, 352, "orbit world: 32,000 blocks (8 km) of", size=10, fill=MUTED)
    s.text(x, 366, "fall stand for 250 km -> 2 km", size=10, fill=MUTED)
    s.text(x, 380, "(log scale: alt = 250 x (2/250)^t)", size=10, fill=MUTED)
    s.line(490, 322, 554, 126, stroke=POR, sw=1.6, dash="5 3")
    s.text(484, 200, "ticket + Travel:", size=10, anchor="end", fill=POR)
    s.text(484, 214, "same speed, straight down", size=10, anchor="end", fill=POR)
    hx = 600
    s.rect(hx - 40, 60, 80, 280, fill="#cfe3f7", stroke=INK, rx=4)
    s.rect(hx - 40, 300, 80, 40, fill="#9fd08a", stroke=GEN, rx=0)
    s.text(hx, 50, "home's landing tile", size=11, weight="bold", fill=GEN)
    s.seg(hx + 40, 120, hx + 60, 120, stroke=INK)
    s.text(hx + 44, 112, "arrive 2 km up", size=10, anchor="start")
    s.text(hx + 44, 136, "(y = 8,000)", size=10, anchor="start", fill=MUTED)
    s.seg(hx + 40, 300, hx + 60, 300, stroke=INK)
    s.text(hx + 44, 316, "ground", size=10, anchor="start")
    s.text(hx, 362, "9.81 m/s^2 up to 120 m/s in orbit (about 73 s);", size=10, fill=MUTED)
    s.text(hx, 376, "carried speed capped at 70 m/s by Motion::sane;", size=10, fill=MUTED)
    s.text(hx, 390, "about 33 s more to the ground", size=10, fill=MUTED)
    return s.render()


def handshake():
    s = Svg(760, 300, "The neighbour link's handshake")
    sq = Seq(s, [("Dialler (lower id)", 200, GEN), ("Listener", 560, GEN)], top=14, bottom=290)
    sq.lifelines()
    sq.msg("Dialler (lower id)", "Listener", 76, "Hail::Hello { protocol: 2, from, nonce_d }", col=GEN)
    sq.msg("Listener", "Dialler (lower id)", 112, "Answer::Challenge { world, nonce_l, proof(nonce_d) }", col=GEN)
    sq.msg("Dialler (lower id)", "Listener", 148, "Hail::Proof { proof(nonce_l) }", col=GEN)
    sq.msg("Listener", "Dialler (lower id)", 184, "Answer::Linked", col=GEN)
    sq.msg("Dialler (lower id)", "Listener", 220, "Ping / Pong every 5 s; Border (edited chunks) both ways",
           col=GEN, dash="4 3")
    s.rect(40, 240, 680, 46, fill=GOLD_BG, stroke=GOLD, rx=4)
    s.text(380, 258, "proof = BLAKE3 keyed hash, key = derive_key(\"vox.fail neighbour link v1\", world secret),",
           size=10.2, mono=False)
    s.text(380, 276, "over side tag + nonce + both ids; compared in constant time; the secret never travels",
           size=10.2)
    return s.render()


def gateway():
    s = Svg(760, 230, "Today, and the proposed gateway")
    s.text(190, 22, "today (built)", size=12, weight="bold", fill=INK)
    s.box(30, 80, 100, 50, "client", [], fill=REN_BG, stroke=REN)
    s.box(250, 40, 100, 44, "world A", [], fill=POR_BG, stroke=POR)
    s.box(250, 130, 100, 44, "world B", [], fill=GEN_BG, stroke=GEN)
    s.line(130, 96, 249, 64, stroke=POR)
    s.line(130, 114, 249, 150, stroke=GEN, dash="4 3")
    s.text(190, 200, "a new WebSocket per crossing", size=10.2, fill=MUTED)
    s.text(190, 214, "(watcher first, then player)", size=10.2, fill=MUTED)
    s.seg(380, 20, 380, 220, stroke=FAINT)
    s.text(570, 22, "proposed (gateway.md, ADR 0005 step 3)", size=12, weight="bold", fill=INK)
    s.box(400, 80, 90, 50, "client", [], fill=REN_BG, stroke=REN)
    s.box(530, 70, 100, 70, "gateway", ["in vox-host,", "one socket"], fill=GOLD_BG, stroke=GOLD, sub=9.6)
    s.box(660, 40, 84, 44, "world A", ["slot 0"], fill=POR_BG, stroke=POR, size=11, sub=9.5)
    s.box(660, 130, 84, 44, "world B", ["slot 1"], fill=GEN_BG, stroke=GEN, size=11, sub=9.5)
    s.line(490, 105, 529, 105, stroke=GOLD, sw=2.4, start=True)
    s.line(630, 92, 659, 66, stroke=POR)
    s.line(630, 120, 659, 150, stroke=GEN)
    s.text(570, 196, "a crossing swaps slots over the same socket;", size=10.2, fill=MUTED)
    s.text(570, 210, "resume tokens (MAC'd with the world secret) survive drops", size=10.2, fill=MUTED)
    return s.render()


def dungeon_seq():
    s = Svg(760, 346, "Entering a dungeon as a raid party")
    sq = Seq(s, [("Client", 80, REN), ("World", 250, POR), ("Directory", 440, GOLD), ("vox-host", 640, GEN)],
             top=14, bottom=336)
    sq.lifelines()
    sq.msg("Client", "World", 74, "Through { portal: crypt door }", col=REN)
    sq.msg("World", "Directory", 106, "POST /api/world/travel { to: \"dungeon:crypt\" }", col=POR)
    sq.note("Directory", 118, ["raid party? else 403", "<= 3 copies an hour, else 429", "party's live copy? reuse"],
            w=178, anchor="left")
    sq.msg("Directory", "vox-host", 196, "POST /api/host/instance { id: crypt-<12 hex>, minutes }", col=GOLD,
           sub="world secret; a 410 means gone: make afresh")
    sq.msg("vox-host", "Directory", 238, "made (in memory, 1 h)", col=GEN)
    sq.msg("Directory", "World", 270, "ticket for crypt-<hex>, url /w/<id>/ws", col=GOLD)
    sq.msg("World", "Client", 302, "Travel { ... }  (no Prepare: needs a ticket)", col=POR)
    return s.render()


FIGS = {
    "doorway": doorway_geometry,
    "frame_map": frame_mapping,
    "echo": echo_render,
    "door_states": door_states,
    "swatches": state_swatches,
    "crossing": crossing_sequence,
    "token": token_ticket,
    "mbb": make_before_break,
    "client_states": client_states,
    "edge": edge_crossing,
    "fall": fall_column,
    "handshake": handshake,
    "gateway": gateway,
    "dungeon": dungeon_seq,
}
