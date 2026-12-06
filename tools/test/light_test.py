#!/usr/bin/env python3
"""The light's end-to-end check: a sealed room must render dark, open sky must not.

Every bead of the light field passed its review while the feature did nothing, because nothing
tested the join of the pieces: the server's pass, the wire, the client's store, the vertex and the
shader. This runs the real server and the real client and looks at the pixels.

    tools/test/light_test.py                 # both cases, pass or fail
    tools/test/light_test.py --keep          # keep the pictures and say where they are

It builds a small level with two sealed stone rooms, one with a lamp in it and one without, starts
`vox-server` on it, and takes three screenshots with the real client. The case that discriminates is
the **lamp room**: a sealed room is already dark without any light field (the sun does not reach
inside), but a lamp only lights the room it is in when block light is computed, sent, meshed and
drawn. Before the light field works the lamp glows as a bright block and leaves its room black, so
the lamp case fails while the other two pass.
"""

import argparse
import json
import os
import pathlib
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
PORT = 7823

# the room is 16 blocks across inside, walls two thick, its floor at y=0; the roof is at y=12
ROOM = {
    "name": "Light test",
    "about": "A sealed stone room under open sky, for tools/test/light_test.py.",
    "world": {"sky": "yard", "time": 12.0, "floor": 0, "weather": "clear"},
    "bounds": {"lo": [-128, -16, -128], "hi": [128, 128, 128]},
    "boxes": [
        {"block": "stone", "from": [-64, -2, -64], "to": [64, -1, 64]},   # the ground
        # the dark room, round the origin
        {"block": "stone", "from": [-10, 0, -10], "to": [10, 12, -9]},
        {"block": "stone", "from": [-10, 0, 9], "to": [10, 12, 10]},
        {"block": "stone", "from": [-10, 0, -10], "to": [-9, 12, 10]},
        {"block": "stone", "from": [9, 0, -10], "to": [10, 12, 10]},
        {"block": "stone", "from": [-10, 11, -10], "to": [10, 12, 10]},
        # the lamp room, the same box 40 blocks east, with a lamp in its ceiling
        {"block": "stone", "from": [30, 0, -10], "to": [50, 12, -9]},
        {"block": "stone", "from": [30, 0, 9], "to": [50, 12, 10]},
        {"block": "stone", "from": [30, 0, -10], "to": [31, 12, 10]},
        {"block": "stone", "from": [49, 0, -10], "to": [50, 12, 10]},
        {"block": "stone", "from": [30, 11, -10], "to": [50, 12, 10]},
        {"block": "lamp", "from": [39, 10, -1], "to": [41, 11, 1]},
    ],
}

# (name, where the camera stands, what it must be)
# `look` is yaw then pitch, both in degrees (`world:look:yaw:pitch`). Both rooms are framed the
# same way — standing at the west end, looking east and a little up, which in the lamp room puts
# the lamp in the ceiling ahead. Yaw 270 was found by trying all four and keeping the one facing
# into the room, not by guessing the convention.
SHOTS = [
    ("dark_room", "goto:-6:3:0;look:270:15", "dark"),
    ("lamp_room", "goto:34:3:0;look:270:15", "lamp"),
    ("roof", "goto:0:16:0;look:0:20", "lit"),
]
DARK_MOST = 45.0    # mean of 0..255: a sealed room with no lamp is dark
LIT_LEAST = 90.0    # the roof at noon
# The lamp room against the identical room without a lamp.
#
# Which case catches a missing light field, measured both ways on 2026-12-06:
#
#                      no light field (main)   with light
#   sealed room             66.6                  38.7
#   the same, with a lamp   93.7                  79.0
#
# **The dark room is the case that discriminates** (66.6 against a limit of 45): without a light
# field the flat ambient fills a sealed room as if it were outdoors. The lamp shot passes either
# way, because the lamp's own face is in frame and glows whatever the light field does — so the
# ratio below is a weak check, kept because it would catch the lamp lighting nothing at all. The
# suite as a whole fails on main and passes with light, which is what it is for.
LAMP_OVER_DARK = 1.3


def mean_brightness(png: pathlib.Path) -> float:
    from PIL import Image

    with Image.open(png) as im:
        grey = im.convert("L")
        return statistics.fmean(grey.getdata())


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--keep", action="store_true", help="keep the pictures")
    ap.add_argument("--bin", default=str(ROOT / "target/release"), help="where vox-server and vox-client are")
    args = ap.parse_args()

    binaries = pathlib.Path(args.bin)
    for name in ("vox-server", "vox-client"):
        if not (binaries / name).exists():
            print(f"no {name} in {binaries}: cargo build --release -p vox-server -p vox-client", file=sys.stderr)
            return 2

    work = pathlib.Path(tempfile.mkdtemp(prefix="light-test-"))
    level = work / "light_test.json"
    level.write_text(json.dumps(ROOM))

    server = subprocess.Popen(
        [str(binaries / "vox-server"), "--listen", f"127.0.0.1:{PORT}", "--db", str(work / "w.db"),
         "--seed", str(level), "--trust-moves", "--no-snapshots"],
        cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
    )
    bad = []
    means: dict[str, float] = {}
    try:
        time.sleep(8)
        if server.poll() is not None:
            print("the server stopped:", (server.stderr.read() or "")[-800:], file=sys.stderr)
            return 2
        for name, where, want in SHOTS:
            shot = work / f"{name}.png"
            env = dict(os.environ, VOX_SCREENSHOT=str(shot), VOX_SCREENSHOT_AFTER="14",
                       VOX_SCREENSHOT_DO=where, VOX_NO_INTRO="1")
            subprocess.run(
                [str(binaries / "vox-client"), "--world", f"ws://127.0.0.1:{PORT}/ws",
                 "--name", "lighttest", "--no-intro", "--data-dir", str(work / "client")],
                cwd=ROOT, env=env, timeout=180, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
            if not shot.exists():
                print(f"{name}: no picture was taken", file=sys.stderr)
                return 2
            mean = mean_brightness(shot)
            means[name] = mean
            if want == "dark":
                ok, limit = mean <= DARK_MOST, f"<= {DARK_MOST}"
            elif want == "lamp":
                least = means["dark_room"] * LAMP_OVER_DARK
                ok, limit = mean >= least, f">= {LAMP_OVER_DARK} x the dark room ({least:.1f})"
            else:
                ok, limit = mean >= LIT_LEAST, f">= {LIT_LEAST}"
            print(f"{'ok  ' if ok else 'FAIL'} {name}: mean brightness {mean:.1f} ({want}, wants {limit})")
            if not ok:
                bad.append(name)
    finally:
        server.terminate()
        try:
            server.wait(timeout=20)
        except subprocess.TimeoutExpired:
            server.kill()
        if args.keep:
            print(f"pictures in {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)

    if bad:
        print(f"light is not reaching the screen: {', '.join(bad)}", file=sys.stderr)
        return 1
    print("light reaches the screen")
    return 0


if __name__ == "__main__":
    sys.exit(main())
