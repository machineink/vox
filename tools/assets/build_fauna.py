#!/usr/bin/env python3
"""Builds the animal rigs (docs/design/animals.md section 2): every rig module whose rig() is
not None becomes assets/models/fauna/rig_<name>.glb, and data/fauna_rigs.json describes them.
The first species (fauna/species.py: cow, sheep, chicken) become assets/models/<name>.glb.

    python3 tools/assets/build_fauna.py           # write the files
    python3 tools/assets/build_fauna.py --check   # build in memory; exit 1 naming any file that differs or is missing
    python3 tools/assets/build_fauna.py --sheet   # docs/design/fauna-rigs.png: every clip, side and front
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from fauna import core, quad, biped, flier, species  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
MODELS = ROOT / "assets" / "models" / "fauna"
SPECIES_DIR = ROOT / "assets" / "models"  # an agent def finds models/<id>.glb
DATA = ROOT / "data" / "fauna_rigs.json"
SHEET = ROOT / "docs" / "design" / "fauna-rigs.png"
MODULES = (quad, biped, flier)


def build():
    """{path: bytes} for every file the builder writes."""
    rigs = []
    files = {}
    for mod in MODULES:
        rig = mod.rig()
        if rig is None:
            continue
        rigs.append(rig)
        files[MODELS / f"rig_{rig.name}.glb"] = core.glb_bytes(rig)
    files.update(species.build(SPECIES_DIR))
    files[DATA] = (json.dumps(core.manifest(rigs), indent=1) + "\n").encode()
    return files


def main(argv=None):
    ap = argparse.ArgumentParser(description="Build the animal rigs and data/fauna_rigs.json.")
    ap.add_argument("--check", action="store_true", help="compare with the files on disk; write nothing")
    ap.add_argument("--sheet", action="store_true", help="write docs/design/fauna-rigs.png, the contact sheet of every built rig")
    args = ap.parse_args(argv)
    if args.sheet:
        from fauna import sheet  # only the contact sheet needs it
        rigs = [rig for rig in (mod.rig() for mod in MODULES) if rig is not None]
        width, height = sheet.render(rigs, SHEET)
        size = SHEET.stat().st_size
        print(f"wrote {SHEET.relative_to(ROOT)}: {width}x{height} px, {size} bytes from {len(rigs)} rig(s)")
        if size >= 2 * 1024 * 1024:
            print("contact sheet is 2 MiB or more", file=sys.stderr)
            return 1
        return 0
    files = build()
    if args.check:
        stale = []
        for path, data in files.items():
            if not path.exists() or path.read_bytes() != data:
                stale.append(str(path.relative_to(ROOT)))
        for name in stale:
            print(f"differs or missing: {name}", file=sys.stderr)
        return 1 if stale else 0
    for path, data in files.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        print(f"wrote {path.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
