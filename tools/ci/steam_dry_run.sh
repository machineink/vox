#!/usr/bin/env bash
# The Steam upload's dry run, with no Steam: what the docs job of .github/workflows/ci.yml runs,
# and what to run by hand before the first upload (deploy/steam/README.md, the first upload
# checklist).
#
#   1. deploy/steam/upload.sh --dry-run prints the build script for three fake depots (windows,
#      linux, macos) and must list each depot id, with its folder, and exit 0.
#   2. deploy/steam/stage.sh stages a fake client binary with the repository's assets and data
#      into a temporary folder, which must then hold data/blocks.json.
#   3. deploy/steam/stage_depot.sh builds the windows, linux and macos depots from stand-in launchers,
#      games and avatars: the layout, the Linux wrapper's settings and steam.json must be as steam.yml
#      expects, and bad arguments must be refused without wiping the out folder.
#
# Uploads nothing: no steamcmd and no login. Needs bash, mktemp, and GNU coreutils (cp --parents
# and realpath, as stage.sh uses them).
set -euo pipefail
cd "$(dirname "$0")/../.."

fail() { echo "steam_dry_run: $*" >&2; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# 1. the build script for three depots, one file in each
for name in windows linux macos; do
  mkdir -p "$tmp/depots/$name"
  echo "fake $name build" > "$tmp/depots/$name/vox-client"
done
script=$(deploy/steam/upload.sh --app 1 --branch beta --desc ci --root "$tmp/depots" \
  --depot 2=windows --depot 3=linux --depot 4=macos --dry-run) || fail "upload.sh --dry-run exited with an error"
for id in 2 3 4; do
  grep -qE "^ *\"$id\"\$" <<<"$script" || fail "the build script does not list depot $id"
done
for name in windows linux macos; do
  grep -qF "\"$name/*\"" <<<"$script" || fail "the build script does not map the $name folder"
done
# the upload sets only the test branch live; promoting to default is done by hand (the README)
grep -qF '"SetLive" "beta"' <<<"$script" || fail "the build script does not set the beta branch live"
if grep -qF '"SetLive" "default"' <<<"$script"; then
  fail "the build script sets the default branch live"
fi
echo "upload.sh --dry-run: the build script lists depots 2, 3 and 4"

# 2. the staged client: the repository's data and assets, and a stand-in binary
printf 'fake vox-client\n' > "$tmp/vox-client"
stage="$tmp/stage"
deploy/steam/stage.sh "$tmp/vox-client" "$stage" || fail "stage.sh failed"
[ -f "$stage/data/blocks.json" ] || fail "the staged tree has no data/blocks.json"
[ -f "$stage/vox-client" ] || fail "the staged tree has no vox-client"
echo "stage.sh: staged data/blocks.json and vox-client"

# 3. the depots: the launcher at the top, game/, avatar/ and steam.json (deploy/steam/stage_depot.sh).
# Stand-ins for the launcher, the game and the avatar; the layout and steam.json are what is checked.
mk() { mkdir -p "$(dirname "$1")"; printf 'fake %s\n' "$(basename "$1")" > "$1"; }
for name in windows linux macos; do
  mkdir -p "$tmp/game-$name/data"
  printf '{}\n' > "$tmp/game-$name/data/blocks.json"
done
mk "$tmp/game-windows/vox-client.exe"
mk "$tmp/game-linux/vox-client"
mk "$tmp/game-macos/Vox.app/Contents/MacOS/vox-client"
mk "$tmp/avatar-windows/vox-avatar.exe"
mk "$tmp/avatar-linux/vox-avatar"
mk "$tmp/launcher-windows/vox-launcher.exe"
mk "$tmp/launcher-linux/vox-launcher"
for lib in libfreetype.so.6 libfontconfig.so.1 libharfbuzz.so.0; do mk "$tmp/launcher-linux/lib/$lib"; done
mk "$tmp/launcher-macos/Vox Launcher.app/Contents/MacOS/vox-launcher"
stage_depot=deploy/steam/stage_depot.sh
"$stage_depot" --platform windows --app 4242 --launcher "$tmp/launcher-windows/vox-launcher.exe" \
  --game "$tmp/game-windows" --avatar "$tmp/avatar-windows" --out "$tmp/depots/windows" >/dev/null \
  || fail "stage_depot.sh failed for windows"
"$stage_depot" --platform linux --app 4242 --launcher "$tmp/launcher-linux" \
  --game "$tmp/game-linux" --avatar "$tmp/avatar-linux" --out "$tmp/depots/linux" >/dev/null \
  || fail "stage_depot.sh failed for linux"
"$stage_depot" --platform macos --app 4242 --launcher "$tmp/launcher-macos/Vox Launcher.app" \
  --game "$tmp/game-macos" --out "$tmp/depots/macos" >/dev/null \
  || fail "stage_depot.sh failed for macos"

# each depot's layout, and its steam.json (parsed; the launcher reads the same keys)
check_layout() { # the depot folder, and the files that must be in it
  local dir="$1"; shift
  for f in "$@"; do [ -e "$dir/$f" ] || fail "the depot $dir has no $f"; done
}
check_layout "$tmp/depots/windows" vox-launcher.exe steam.json game/vox-client.exe avatar/vox-avatar.exe game/data/blocks.json
check_layout "$tmp/depots/linux" vox-launcher vox-launcher.sh lib/libfreetype.so.6 lib/libfontconfig.so.1 lib/libharfbuzz.so.0 steam.json game/vox-client avatar/vox-avatar game/data/blocks.json
check_layout "$tmp/depots/macos" "Vox Launcher.app/Contents/MacOS/vox-launcher" "Vox Launcher.app/Contents/MacOS/steam.json" "Vox Launcher.app/Contents/MacOS/game/Vox.app/Contents/MacOS/vox-client"
[ ! -e "$tmp/depots/macos/Vox Launcher.app/Contents/MacOS/avatar" ] || fail "the macos depot has an avatar/ folder"
[ -x "$tmp/depots/linux/vox-launcher.sh" ] || fail "vox-launcher.sh is not executable"
# the wrapper's two main settings (deploy/steam/stage_depot.sh): the library path and the WebKit renderer
grep -qF 'export LD_LIBRARY_PATH="$here/lib' "$tmp/depots/linux/vox-launcher.sh" || fail "vox-launcher.sh does not set LD_LIBRARY_PATH to lib/"
grep -qxF 'export WEBKIT_DISABLE_DMABUF_RENDERER=1' "$tmp/depots/linux/vox-launcher.sh" || fail "vox-launcher.sh does not set WEBKIT_DISABLE_DMABUF_RENDERER=1"
[ -x "$tmp/depots/linux/vox-launcher" ] || fail "the Linux launcher is not executable"
# the wrapper saves the original values before it sets its own (the launcher gives them back to
# game/ and avatar/): run it with a stand-in launcher that prints what it sees
printf '#!/bin/sh\nprintf "%%s\\n" "$LD_LIBRARY_PATH" "$VOX_ORIG_LD_LIBRARY_PATH" "$VOX_ORIG_GTK_THEME"\n' > "$tmp/depots/linux/vox-launcher"
seen=$(env -u GTK_THEME LD_LIBRARY_PATH=/orig bash "$tmp/depots/linux/vox-launcher.sh") || fail "vox-launcher.sh did not run"
want=$(printf '%s\n%s\n%s' "$tmp/depots/linux/lib:/orig" /orig __vox_unset__)
[ "$seen" = "$want" ] || fail "vox-launcher.sh does not save the original environment: got '$seen'"

expect_json() { # the depot's steam.json, and the values it must hold (python parses, no shell quoting)
  python3 - "$1" "$2" "$3" "$4" <<'PY' || fail "steam.json at $1 is not as expected"
import json, sys
path, app, game, avatar = sys.argv[1:]
s = json.load(open(path))
assert set(s) == {"app_id", "game", "avatar"}, s
assert s["app_id"] == int(app), s
assert s["game"] == game, s
assert s["avatar"] == (None if avatar == "null" else avatar), s
PY
}
expect_json "$tmp/depots/windows/steam.json" 4242 game/vox-client.exe avatar/vox-avatar.exe
expect_json "$tmp/depots/linux/steam.json" 4242 game/vox-client avatar/vox-avatar
expect_json "$tmp/depots/macos/Vox Launcher.app/Contents/MacOS/steam.json" 4242 game/Vox.app/Contents/MacOS/vox-client null
echo "stage_depot.sh: the windows, linux and macos depots have the launcher, game/, avatar/ and steam.json"

# and the refusals: no avatar where there must be one, an avatar on macOS, a bad app id
if "$stage_depot" --platform linux --app 4242 --launcher "$tmp/launcher-linux" --game "$tmp/game-linux" --out "$tmp/refused" >/dev/null 2>&1; then
  fail "stage_depot.sh staged a linux depot with no avatar"
fi
if "$stage_depot" --platform macos --app 4242 --launcher "$tmp/launcher-macos/Vox Launcher.app" --game "$tmp/game-macos" --avatar "$tmp/avatar-linux" --out "$tmp/refused" >/dev/null 2>&1; then
  fail "stage_depot.sh staged a macos depot with an avatar"
fi
if "$stage_depot" --platform windows --app 0 --launcher "$tmp/launcher-windows/vox-launcher.exe" --game "$tmp/game-windows" --avatar "$tmp/avatar-windows" --out "$tmp/refused" >/dev/null 2>&1; then
  fail "stage_depot.sh accepted app id 0"
fi
# a launcher without one of the three libraries is refused, and the out folder is not wiped first
mkdir -p "$tmp/kept" && echo keep > "$tmp/kept/keep.txt"
mkdir -p "$tmp/launcher-short/lib" && cp "$tmp/launcher-linux/vox-launcher" "$tmp/launcher-short/"
cp "$tmp/launcher-linux/lib/libfreetype.so.6" "$tmp/launcher-linux/lib/libfontconfig.so.1" "$tmp/launcher-short/lib/"
if "$stage_depot" --platform linux --app 4242 --launcher "$tmp/launcher-short" --game "$tmp/game-linux" --avatar "$tmp/avatar-linux" --out "$tmp/kept" >/dev/null 2>&1; then
  fail "stage_depot.sh staged a linux depot without libharfbuzz.so.0"
fi
[ -f "$tmp/kept/keep.txt" ] || fail "stage_depot.sh wiped its out folder before the launcher check"
echo "stage_depot.sh: refuses a linux depot without an avatar, a macos depot with one, a launcher without its libraries, and app id 0"

# the avatar release the depots ship is one avatar-v tag (deploy/steam/avatar-release.txt)
grep -v '^#' deploy/steam/avatar-release.txt | sed 's/[[:space:]]*$//' | grep -q '^avatar-v[0-9][A-Za-z0-9._-]*$' \
  || fail "deploy/steam/avatar-release.txt has no avatar-v<version> line"

echo "steam_dry_run: ok"
