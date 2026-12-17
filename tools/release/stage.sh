#!/usr/bin/env bash
# Stages a release download into one folder, ready for tools/release/pack.py. The desktop game
# has its own (deploy/steam/stage.sh, which Steam's depots use too); this does the other two.
#
#   tools/release/stage.sh stream <vox_stream binary> <folder>
#       vox-stream: the program (renamed vox-stream / vox-stream.exe), assets/ and data/ beside it
#       (asset_base in bins/vox-stream/src/main.rs looks there), and the manual as README.md.
#   tools/release/stage.sh server <folder with the four server programs> <site folder> <folder>
#       vox-server: bin/ (vox-directory, vox-server, vox-host, vox-relay), web/ (the built site,
#       with the browser client), assets/, data/, systemd/ (the units in deploy/) and README.md.
#       The programs find data/ and web/ one folder above bin/ (find_root and find_data).
#
# Paths are relative to the repository root. The folder is wiped first, so it may not be the
# repository, a folder that holds it, or have a .. in its path. Needs GNU coreutils (realpath -m).
set -euo pipefail
cd "$(dirname "$0")/../.."

fail() { echo "stage: $*" >&2; exit 1; }
usage() { fail "usage: stage.sh stream <binary> <folder> | stage.sh server <bin folder> <site folder> <folder>"; }

fresh() { # the folder, checked and emptied
  local out="$1" repo target
  case "$out" in ""|/|.|..) fail "refusing to stage into '$out'" ;; esac
  case "/$out/" in */../*) fail "refusing to stage into '$out': no .. in the path" ;; esac
  repo="$(pwd -P)"
  target="$(realpath -m -- "$out")"
  if [[ "$target" == "$repo" || "$target" == / || "$repo" == "$target"/* ]]; then
    fail "refusing to stage into '$out': that is the repository or a folder that holds it"
  fi
  rm -rf -- "$out"
  mkdir -p "$out"
}

kind="${1:-}"
case "$kind" in
  stream)
    [[ $# -eq 3 ]] || usage
    bin="$2" out="$3"
    [[ -f "$bin" ]] || fail "no program at $bin"
    fresh "$out"
    name=vox-stream
    [[ "$bin" == *.exe ]] && name=vox-stream.exe
    cp -- "$bin" "$out/$name"
    chmod 755 "$out/$name"
    cp -r assets data "$out/"
    cp docs/avatar/manual.md "$out/README.md"
    [[ -d "$out/assets/models" && -f "$out/data/surfaces.json" ]] || fail "the stage lacks assets/models or data/surfaces.json"
    ;;
  server)
    [[ $# -eq 4 ]] || usage
    bins="$2" site="$3" out="$4"
    [[ -f "$site/index.html" ]] || fail "no built site at $site (index.html)"
    fresh "$out"
    mkdir -p "$out/bin" "$out/systemd"
    for p in vox-directory vox-server vox-host vox-relay; do
      [[ -f "$bins/$p" ]] || fail "no $p in $bins"
      cp -- "$bins/$p" "$out/bin/"
      chmod 755 "$out/bin/$p"
    done
    cp -r "$site" "$out/web"
    cp -r assets data "$out/"
    cp deploy/vox-directory.service deploy/vox-host.service deploy/vox-world@.service "$out/systemd/"
    cp tools/release/server-README.md "$out/README.md"
    [[ -f "$out/data/characters.json" ]] || fail "the stage lacks data/characters.json"
    ;;
  *) usage ;;
esac
echo "staged $kind into $out: $(du -sh "$out" | cut -f1)"
