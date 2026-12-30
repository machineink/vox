#!/usr/bin/env bash
# Lays out the official vox base pack folder from the repository's assets and writes its unsigned
# manifest with vox-pack. It never signs: the owner signs the manifest with the official key.
#
# Usage: tools/assets/pack_official.sh [--dry-run] [--publisher <hex>] [--version <n>]
#   --dry-run     print the files it would copy and exit: nothing copied, nothing built
#   --publisher   the publisher's public key, 64 lower-case hex digits. Default: all zeros, a placeholder
#                 for dry runs; the owner passes the official key's public half.
#   --version     the pack's version, a whole number (default 1)
#
# Writes build/packs/vox/ (recreated each run) and build/packs/vox.manifest. The pack mirrors the
# depot list in deploy/steam/client-assets.txt: the same folders, and in assets/models and
# assets/sounds only the files that list names. Logical paths drop assets/ (assets/models/x.glb is
# models/x.glb) and keep data/. Files whose names break the pack path rules are listed and the script
# fails; nothing is renamed in the repository. The font files and the two readmes are lower-cased in
# the pack's paths only (their repository names are unchanged). Other markdown files are not packed,
# and each one is named in the output.
#
# The block tiles and materials (assets/blocks/tiles, assets/blocks/materials) are packed for the
# browser, which fetches them by hash (bins/vox-client/src/lib.rs, entry_for); its site copy is the
# fallback. CREDITS.md in the materials folder is documentation, so it is named as skipped.
#
# Left out on purpose: data/levels/ (world data, not assets) and assets/sets/ (Vox Avatar only).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

PACKS_ROOT="$ROOT/build/packs"
OUT="$PACKS_ROOT/vox"
MANIFEST="$PACKS_ROOT/vox.manifest"
PLACEHOLDER_PUBLISHER="0000000000000000000000000000000000000000000000000000000000000000"

die() {
  echo "error: $*" >&2
  exit 1
}

dry_run=0
publisher="$PLACEHOLDER_PUBLISHER"
version=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)
      dry_run=1
      shift
      ;;
    --publisher)
      [[ $# -ge 2 ]] || die "--publisher needs a value"
      publisher="$2"
      shift 2
      ;;
    --version)
      [[ $# -ge 2 ]] || die "--version needs a value"
      version="$2"
      shift 2
      ;;
    -h | --help)
      sed -n '2,/^set -euo/p' "$0" | sed '$d'
      exit 0
      ;;
    *)
      echo "error: unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

[[ "$publisher" =~ ^[0-9a-f]{64}$ ]] || die "--publisher is 64 lower-case hex digits"
[[ "$version" =~ ^[0-9]+$ ]] || die "--version is a whole number"

# The plan. PLAN rows are (source folder, pack folder, how to read it, lower-case names?):
#   "json"  the *.json files at the top of the folder
#   "glb"   the *.glb files at the top of the folder (the depot's assets/models/*.glb; variants/
#           is not shipped, so it is not read)
#   "tree"  every file under the folder, as the depot ships the whole folder
# FILES rows are single files the depot ships: (source, pack path). A markdown file is packed only
# when FILES names it (the credits); any other markdown file is listed as skipped.
plan="$(python3 - "$ROOT" <<'PY'
import os
import re
import sys

root = sys.argv[1]

PLAN = [
    ("data", "data", "json", False),
    ("data/props", "data/props", "tree", False),
    ("assets/models", "models", "glb", False),
    ("assets/emotes", "emotes", "glb", False),
    ("assets/props", "props", "tree", False),
    ("assets/sounds/ambience", "sounds/ambience", "tree", False),
    ("assets/fonts", "fonts", "tree", True),
    ("assets/blocks/tiles", "blocks/tiles", "tree", False),
    ("assets/blocks/materials", "blocks/materials", "tree", False),
]
FILES = [
    ("assets/sounds/splat.wav", "sounds/splat.wav"),
    ("assets/sounds/pop.wav", "sounds/pop.wav"),
    ("assets/sounds/door_creak.wav", "sounds/door_creak.wav"),
    ("assets/sounds/lever_click.wav", "sounds/lever_click.wav"),
    ("assets/sounds/button_click.wav", "sounds/button_click.wav"),
    ("assets/sounds/thud.wav", "sounds/thud.wav"),
    ("assets/sounds/README.md", "sounds/readme.md"),
    ("data/props/README.md", "data/props/readme.md"),
]
DEVICE = re.compile(r"(con|prn|aux|nul|com[1-9]|lpt[1-9])")


def pack_path_problem(p):
    # The rules of signed-packs.md section 2, as vox-pack's verifier states them.
    if not 1 <= len(p.encode("utf-8")) <= 128:
        return "length must be 1 to 128 bytes"
    if not re.fullmatch(r"[a-z0-9._/-]+", p):
        return "only a-z 0-9 . _ - / are allowed"
    if p.startswith("/") or p.endswith("/"):
        return "no leading or trailing /"
    for part in p.split("/"):
        if part in ("", ".", ".."):
            return "no empty, . or .. part"
        if part.endswith("."):
            return "no part may end in ."
        if DEVICE.fullmatch(part.split(".")[0]):
            return "no Windows device name"
    return None


rows = []
seen = {}


def add(src, logical):
    problem = pack_path_problem(logical)
    if problem is None and logical in seen:
        problem = f"same pack path as {seen[logical]}"
    if problem is not None:
        rows.append(("BAD", src, logical, problem))
        return
    seen[logical] = src
    rows.append(("COPY", src, logical, ""))


explicit = {src for src, _ in FILES}
for src_dir, dst_dir, how, lower in PLAN:
    src_root = os.path.join(root, src_dir)
    if not os.path.isdir(src_root):
        print(f"error: missing folder {src_dir}", file=sys.stderr)
        sys.exit(1)
    found = []
    if how == "tree":
        for here, dirs, files in os.walk(src_root):
            dirs.sort()
            for name in sorted(files):
                found.append(os.path.relpath(os.path.join(here, name), src_root))
    else:
        suffix = ".json" if how == "json" else ".glb"
        for name in sorted(os.listdir(src_root)):
            if name.endswith(suffix) and os.path.isfile(os.path.join(src_root, name)):
                found.append(name)
    for rel in found:
        src = os.path.join(src_dir, rel)
        if src in explicit:
            continue  # packed from FILES below
        if rel.lower().endswith(".md"):
            rows.append(("SKIP", src, "", "documentation, not packed"))
            continue
        name = rel.lower() if lower else rel
        add(src, f"{dst_dir}/{name}")

for src, logical in FILES:
    if not os.path.isfile(os.path.join(root, src)):
        print(f"error: missing file {src}", file=sys.stderr)
        sys.exit(1)
    add(src, logical)

for kind, src, logical, reason in rows:
    print("\t".join([kind, src, logical, reason]))
PY
)" || die "could not read the asset folders"

copies=()
skips=()
bads=()
while IFS=$'\t' read -r kind src dst reason; do
  case "$kind" in
    COPY) copies+=("$src"$'\t'"$dst") ;;
    SKIP) skips+=("$src") ;;
    BAD) bads+=("$src -> $dst: $reason") ;;
  esac
done <<< "$plan"

if [[ ${#bads[@]} -gt 0 ]]; then
  echo "error: ${#bads[@]} file(s) break the pack path rules. Nothing was copied and no name was changed." >&2
  printf '  %s\n' "${bads[@]}" >&2
  echo "decide per file: rename it in the repository, or leave it out of the plan." >&2
  exit 1
fi

if [[ $dry_run -eq 1 ]]; then
  for entry in "${copies[@]}"; do
    IFS=$'\t' read -r src dst <<< "$entry"
    echo "copy $src -> build/packs/vox/$dst"
  done
  for src in "${skips[@]}"; do
    echo "skip $src (documentation, not packed)"
  done
  echo "dry run: ${#copies[@]} files, ${#skips[@]} skipped; nothing copied, nothing built"
  exit 0
fi

if [[ "$publisher" == "$PLACEHOLDER_PUBLISHER" ]]; then
  echo "WARNING: --publisher not given. The manifest names the all-zero placeholder key." >&2
  echo "WARNING: This is a dry-run manifest. The owner must rebuild it with the official key's public half." >&2
fi

# Refuse to remove anything but the one folder this script owns.
case "$OUT" in
  "$PACKS_ROOT"/?*) ;;
  *) die "refusing to remove $OUT: it is not under $PACKS_ROOT/" ;;
esac
if [[ -e "$OUT" ]]; then
  rm -r -- "$OUT"
fi
rm -f -- "$MANIFEST"
mkdir -p -- "$OUT"

for entry in "${copies[@]}"; do
  IFS=$'\t' read -r src dst <<< "$entry"
  mkdir -p -- "$(dirname "$OUT/$dst")"
  cp -- "$ROOT/$src" "$OUT/$dst"
done
echo "copied: ${#copies[@]} files into $OUT/ (${#skips[@]} documentation files skipped)"

cargo run -q -p vox-pack -- build "$OUT" --name vox --version "$version" --publisher "$publisher" --out "$MANIFEST"
cargo run -q -p vox-pack -- verify --unsigned "$MANIFEST" "$OUT"
echo "unsigned manifest: $MANIFEST (not signed)"
