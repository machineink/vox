#!/usr/bin/env python3
"""Build assets/fonts/MaterialSymbolsRounded-Filled.ttf: the icon font the game's hints and menus draw with.

The source is Google's Material Symbols variable font (Apache-2.0), fetched from the material-design-icons
repository and cached under build/fonts/ (never committed). It is instanced at FILL 1, GRAD 0, opsz 24,
wght 500 (filled, rounded, 24 px optical size, medium weight), then subset to every codepoint in its
.codepoints file with the GSUB, GPOS and DSIG tables dropped (the game draws icons by codepoint, not by
ligature name). The output is written to assets/fonts/ and its sha256 is recorded below.

Usage:
  python3 tools/assets/build_icons.py            fetch (or reuse the cache), build, write the font,
                                                 its licence copy and the icon fixture
  python3 tools/assets/build_icons.py --check    offline: the committed font, licence and fixture match
                                                 their recorded sha256, and every icon the game names
                                                 is in the font's cmap

Needs fontTools (pip install fonttools). The font's bytes depend on the fontTools version, so a rebuild
that changes the bytes must update OUT_SHA256 here, and assets/fonts/README.md, in the same commit.
"""

import argparse
import hashlib
import shutil
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "build" / "fonts"

SOURCE_BASE = "https://raw.githubusercontent.com/google/material-design-icons/master/variablefont/"
SOURCE_TTF = "MaterialSymbolsRounded[FILL,GRAD,opsz,wght].ttf"
SOURCE_CODEPOINTS = "MaterialSymbolsRounded[FILL,GRAD,opsz,wght].codepoints"
SOURCE_SHA256 = {
    SOURCE_TTF: "7e74e36533ccee12c2b81e75bfcf3ccf123d3bb7e7e46d65d94445f23db0c97c",
    SOURCE_CODEPOINTS: "a7404d9e5a1b63f496cf05ace45d386075886b5a7f123fba9f29527cb6006fde",
}
LICENSE_URL = "https://raw.githubusercontent.com/google/material-design-icons/master/LICENSE"
LICENSE_SHA256 = "58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd"

AXES = {"FILL": 1, "GRAD": 0, "opsz": 24, "wght": 500}
DROP_TABLES = ["GSUB", "GPOS", "DSIG"]

OUT = ROOT / "assets" / "fonts" / "MaterialSymbolsRounded-Filled.ttf"
OUT_SHA256 = "c36304eaf39ce9e0b18a0a82eb7f3d7854454635dc88c6abad16152cc39307db"
LICENSE_OUT = ROOT / "assets" / "fonts" / "MaterialSymbols-LICENSE.txt"
FIXTURE = ROOT / "crates" / "vox-world" / "testdata" / "material_symbols.txt"

# The icons the game names, by snake_case name, with the codepoint each has in the source's
# .codepoints file. Crates/vox-world/src/icons.rs has the same table as an enum; its test reads FIXTURE.
ICONS = {
    "data_alert": 0xF7F6,
    "point_scan": 0xF70C,
    "key_vertical": 0xF51A,
    "move_item": 0xF1FF,
    "steppers": 0xE9E7,
    "stat_0": 0xE697,
    "stat_1": 0xE698,
    "stat_2": 0xE699,
    "stat_3": 0xE69A,
    "stat_minus_1": 0xE69B,
    "stat_minus_2": 0xE69C,
    "stat_minus_3": 0xE69D,
    "resize": 0xF707,
    "arrows_outward": 0xF72C,
    "upload": 0xF09B,
    "single_arrow": 0xFFED9,
    "person": 0xF0D3,
    "group": 0xEA21,
    "groups": 0xF233,
    "thumb_up": 0xF577,
    "share": 0xE80D,
    "handshake": 0xEBCB,
    "mood": 0xEA22,
    "sunny": 0xE81A,
    "gavel": 0xE90E,
    "diamond": 0xEAD5,
    "recycling": 0xE760,
    "monitor_heart": 0xEAA2,
    "workspaces": 0xEA0F,
    "recommend": 0xE9D2,
    "pill": 0xE11F,
    "femur": 0xF891,
    "crossword": 0xF5E5,
    "stars": 0xE8D0,
    "explosion": 0xF685,
    "health_cross": 0xF2C3,
    "cardio_load": 0xF4B9,
    "person_cancel": 0xF566,
    "weather_hail": 0xF67F,
    "weather_mix": 0xF60B,
    "snowing": 0xE80F,
    "snowing_heavy": 0xF61C,
    "water_lux": 0xF874,
    # the HUD's sky glyphs (crates/vox-world/src/sky_hud.rs)
    "schedule": 0xEFD6,
    "navigation": 0xE55D,
    "clear_night": 0xF159,
    "partly_cloudy_day": 0xF172,
    "partly_cloudy_night": 0xF174,
    "cloud": 0xF15C,
    "foggy": 0xE818,
    "rainy_light": 0xF61E,
    "rainy": 0xF176,
    "rainy_heavy": 0xF61F,
}


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fetch(url: str, name: str, want: str) -> Path:
    """The cached file, downloaded if needed; its sha256 must be the recorded one."""
    CACHE.mkdir(parents=True, exist_ok=True)
    path = CACHE / name
    if path.is_file() and sha256(path) == want:
        return path
    print(f"fetching {url}")
    with urllib.request.urlopen(url, timeout=120) as resp:
        data = resp.read()
    tmp = path.with_suffix(path.suffix + ".part")
    tmp.write_bytes(data)
    got = sha256(tmp)
    if got != want:
        tmp.unlink()
        sys.exit(f"error: {name} has sha256 {got}, not the recorded {want}; the upstream file changed")
    tmp.replace(path)
    return path


def read_codepoints(path: Path) -> dict[str, int]:
    """The .codepoints file: one 'name hex' pair per line."""
    out = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        parts = line.split()
        if len(parts) == 2:
            out[parts[0]] = int(parts[1], 16)
    return out


def build(ttf: Path, codepoints: Path, out: Path) -> None:
    from fontTools.ttLib import TTFont
    from fontTools.varLib import instancer
    from fontTools import subset

    # recalcTimestamp off: the output bytes depend only on the input and the tools, not on the clock.
    font = TTFont(str(ttf), recalcTimestamp=False)
    font = instancer.instantiateVariableFont(font, AXES)
    unicodes = sorted(read_codepoints(codepoints).values())
    options = subset.Options()
    options.drop_tables += DROP_TABLES
    sub = subset.Subsetter(options=options)
    sub.populate(unicodes=unicodes)
    sub.subset(font)
    font.save(str(out))


def write_fixture(path: Path) -> None:
    lines = ["# Icon names and codepoints the game uses (crates/vox-world/src/icons.rs), from the",
             "# .codepoints file of the source font. Written by tools/assets/build_icons.py."]
    lines += [f"{name} {cp:x}" for name, cp in ICONS.items()]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def check() -> int:
    from fontTools.ttLib import TTFont

    problems = []
    if not OUT.is_file():
        problems.append(f"missing {OUT.relative_to(ROOT)}")
    elif sha256(OUT) != OUT_SHA256:
        problems.append(f"{OUT.relative_to(ROOT)} has sha256 {sha256(OUT)}, not {OUT_SHA256}")
    else:
        cmap = TTFont(str(OUT)).getBestCmap()
        for name, cp in ICONS.items():
            if cp not in cmap:
                problems.append(f"{name} (U+{cp:04X}) is not in the font's cmap")
    if not LICENSE_OUT.is_file() or sha256(LICENSE_OUT) != LICENSE_SHA256:
        problems.append(f"{LICENSE_OUT.relative_to(ROOT)} is missing or not the recorded licence")
    if not FIXTURE.is_file():
        problems.append(f"missing {FIXTURE.relative_to(ROOT)} (run the script without --check)")
    else:
        want = []
        buf = FIXTURE.read_text(encoding="utf-8")
        for line in buf.splitlines():
            if line and not line.startswith("#"):
                want.append(line)
        have = [f"{n} {c:x}" for n, c in ICONS.items()]
        if want != have:
            problems.append(f"{FIXTURE.relative_to(ROOT)} is out of date (run the script without --check)")
    for p in problems:
        print(f"error: {p}", file=sys.stderr)
    if problems:
        return 1
    print(f"ok: {OUT.relative_to(ROOT)} ({len(ICONS)} icons in the cmap), licence and fixture match")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="offline check of the committed files")
    args = ap.parse_args()
    if args.check:
        return check()

    ttf = fetch(SOURCE_BASE + urllib.request.quote(SOURCE_TTF), SOURCE_TTF, SOURCE_SHA256[SOURCE_TTF])
    cps = fetch(SOURCE_BASE + urllib.request.quote(SOURCE_CODEPOINTS), SOURCE_CODEPOINTS, SOURCE_SHA256[SOURCE_CODEPOINTS])
    lic = fetch(LICENSE_URL, "LICENSE-material", LICENSE_SHA256)

    # Each icon's codepoint must be the source's own value (taken from the file, not from memory).
    source = read_codepoints(cps)
    for name, cp in ICONS.items():
        if source.get(name) != cp:
            sys.exit(f"error: {name} is {source.get(name)} in the source, not {cp:x}")

    tmp = CACHE / "built.ttf"
    build(ttf, cps, tmp)
    got = sha256(tmp)
    if got != OUT_SHA256:
        print(f"note: built font sha256 is {got}; OUT_SHA256 in this script is {OUT_SHA256}")
    shutil.copyfile(tmp, OUT)
    shutil.copyfile(lic, LICENSE_OUT)
    write_fixture(FIXTURE)
    print(f"wrote {OUT.relative_to(ROOT)} ({OUT.stat().st_size} bytes, sha256 {got})")
    return check()


if __name__ == "__main__":
    sys.exit(main())
