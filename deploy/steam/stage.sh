#!/usr/bin/env bash
# Stages the Vox desktop client into one folder, the way Steam's depots and the GitHub release
# files unpack it: the program, then the paths listed in client-assets.txt (the files the client
# loads from assets/, and data/). steam.yml runs it for both depots: inside the Steam Linux
# Runtime SDK container on Linux, and under Git Bash on windows-latest.
#
# Usage: [VOX_STAGE_EXTRA=<folder>] deploy/steam/stage.sh <client binary> <folder>   (run from anywhere; paths are relative
#        to the repository root, the way the workflow gives them)
#   e.g. deploy/steam/stage.sh target/release/vox-client /tmp/stage
#
# Fails if a listed path matches nothing (the list and the tree disagree: fix the list), unless the
# line starts with ? (an optional path, such as the owner's block packs, which are not in git): then
# it is skipped with a notice. Fails if the staged tree lacks data/blocks.json or assets/shaders, which the client cannot start without.
# Refuses an out folder that is the repository, holds it, or has a .. in its path: the folder is
# wiped first.
set -euo pipefail
cd "$(dirname "$0")/../.."

bin="${1:?usage: stage.sh <client binary> <folder>}"
out="${2:?usage: stage.sh <client binary> <folder>}"
list="deploy/steam/client-assets.txt"

fail() { echo "stage: $*" >&2; exit 1; }

case "$out" in
  ""|/|.|..) fail "refusing to stage into '$out'" ;;
esac
# a .. anywhere in the path is refused, even where it would normalise to a safe folder
case "/$out/" in */../*) fail "refusing to stage into '$out': no .. in the path" ;; esac
# the folder is wiped first, so it must not be the repository, the filesystem root, or a folder
# that holds the repository (resolved, so a symlink or a doubled slash does not hide it)
repo="$(pwd -P)"
target="$(realpath -m -- "$out")"
if [[ "$target" == "$repo" || "$target" == / || "$repo" == "$target"/* ]]; then
  fail "refusing to stage into '$out': that is the repository or a folder that holds it"
fi
[[ -f "$bin" ]] || fail "no client binary at $bin"
[[ -f "$list" ]] || fail "no $list"

# a fresh folder every time, so nothing from an older stage rides along
rm -rf -- "$out"
mkdir -p "$out"
cp -- "$bin" "$out/"

# unquoted on purpose: a line may be a glob. Paths in the list have no spaces.
shopt -s nullglob
count=0
while IFS= read -r line || [[ -n "$line" ]]; do
  line="${line%$'\r'}"                  # a checkout on Windows may have CRLF endings
  line="${line%"${line##*[![:space:]]}"}"
  # a case, not &&: an && that fails as a loop's last command would end the script
  case "$line" in ''|\#*) continue ;; esac
  # a leading ? makes the line optional: a path that is not there is skipped, not a failure
  optional=0
  case "$line" in '?'*) optional=1; line="${line#?}" ;; esac
  found=0
  for f in $line; do
    f="${f%/}"
    [[ -e "$f" ]] || continue
    cp -r --parents -- "$f" "$out/"   # --parents keeps assets/... and data/... as they are
    found=$((found + 1))
    count=$((count + 1))
  done
  if (( found == 0 )); then
    if (( optional )); then
      echo "stage: notice: optional '$line' is not there; not staged"
      continue
    fi
    fail "'$line' in $list matches nothing"
  fi
done < "$list"

# VOX_STAGE_EXTRA names a folder whose files go into the staged tree as they are: the DLSS runtime
# library beside the program, and NVIDIA's notices under licenses/ (the .github/actions/dlss-sdk
# action lays it out; the library must sit next to the program, unmodified and unrenamed)
if [[ -n "${VOX_STAGE_EXTRA:-}" ]]; then
  [[ -d "$VOX_STAGE_EXTRA" ]] || fail "VOX_STAGE_EXTRA is '$VOX_STAGE_EXTRA', which is not a folder"
  cp -r -- "$VOX_STAGE_EXTRA"/. "$out/"
  echo "stage: added $(find "$VOX_STAGE_EXTRA" -type f | wc -l) files from $VOX_STAGE_EXTRA"
fi

[[ -f "$out/data/blocks.json" ]] || fail "the staged tree has no data/blocks.json"
[[ -d "$out/assets/shaders" ]] || fail "the staged tree has no assets/shaders"

echo "staged $count paths and $(basename "$bin") into $out: $(du -sh "$out" | cut -f1)"
