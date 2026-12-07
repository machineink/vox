#!/usr/bin/env bash
# Assembles one Steam depot: the Vox Launcher at the top, the game under game/, and on Windows and
# Linux the avatar under avatar/, with steam.json beside the launcher (docs/design/launcher-v2.md,
# "Steam (decision 1)"). steam.yml runs it once per platform, after the builds, the launcher and the
# avatar are in hand. Nothing is downloaded here.
#
#   deploy/steam/stage_depot.sh --platform windows --app 4242 \
#     --launcher steam-launcher/windows/vox-launcher.exe --game steam/windows \
#     --avatar avatar-stage/windows --out depots/windows
#
#   --platform  windows | linux | macos
#   --app       the Steam app id (digits); written to steam.json as app_id
#   --launcher  windows: the program (vox-launcher.exe); linux: a folder with vox-launcher and lib/
#               (and share/, if the AppImage had one); macos: the launcher's "Vox Launcher.app"
#   --game      the staged client (the artifact's folder: vox-client(.exe) or Vox.app, assets/, data/)
#   --avatar    the avatar's staged folder (vox-avatar(.exe), assets/, data/); windows and linux only
#   --out       the depot folder; it is wiped first
#
# Layout. Windows and Linux: the launcher and its files at the top, game/ and avatar/ beside them,
# steam.json beside the launcher. Linux also gets vox-launcher.sh, which sets the environment the
# AppImage's own runner and GTK hook set (the spike's squashfs-root: AppRun.wrapped and
# apprun-hooks/linuxdeploy-plugin-gtk.sh) and then starts vox-launcher. macOS: "Vox Launcher.app" at the top, and
# game/ and steam.json in its Contents/MacOS, beside the launcher program, which is where the
# launcher looks for them (no avatar on macOS).
#
# Fails if an entry the launcher starts is missing from its folder. Refuses an out folder that is
# the repository, holds it, or has a .. in its path: the folder is wiped first.
set -euo pipefail
cd "$(dirname "$0")/../.."

fail() { echo "stage_depot: $*" >&2; exit 1; }

platform="" app="" launcher="" game="" avatar="" out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --platform) platform="${2:?}"; shift 2 ;;
    --app) app="${2:?}"; shift 2 ;;
    --launcher) launcher="${2:?}"; shift 2 ;;
    --game) game="${2:?}"; shift 2 ;;
    --avatar) avatar="${2:?}"; shift 2 ;;
    --out) out="${2:?}"; shift 2 ;;
    *) fail "unknown argument: $1" ;;
  esac
done

[[ "$app" =~ ^[0-9]+$ ]] && [ "$app" -gt 0 ] || fail "--app must be a Steam app id, got '$app'"
case "$out" in ""|/|.|..) fail "refusing to stage into '$out'" ;; esac
case "/$out/" in */../*) fail "refusing to stage into '$out': no .. in the path" ;; esac
repo="$(pwd -P)"
target="$(realpath -m -- "$out")"
if [[ "$target" == "$repo" || "$target" == / || "$repo" == "$target"/* ]]; then
  fail "refusing to stage into '$out': that is the repository or a folder that holds it"
fi

# the entries the launcher starts, relative to the launcher's folder (steam.json's game and avatar)
case "$platform" in
  windows) game_entry="vox-client.exe"; avatar_entry="vox-avatar.exe" ;;
  linux) game_entry="vox-client"; avatar_entry="vox-avatar" ;;
  macos) game_entry="Vox.app/Contents/MacOS/vox-client"; avatar_entry="" ;;
  *) fail "--platform must be windows, linux or macos, got '$platform'" ;;
esac
if [ "$platform" = macos ]; then
  [ -z "$avatar" ] || fail "macos has no avatar build: leave out --avatar"
else
  [ -n "$avatar" ] || fail "--avatar is required for $platform"
  [ -f "$avatar/$avatar_entry" ] || fail "no $avatar_entry in the avatar folder $avatar"
fi
[ -d "$game" ] || fail "no game folder at $game"
[ -f "$game/$game_entry" ] || fail "no $game_entry in the game folder $game"
[ -f "$game/data/blocks.json" ] || fail "the game folder $game has no data/blocks.json"

# the launcher's files are checked before the wipe, so a bad argument leaves the out folder alone
case "$platform" in
  windows) [ -f "$launcher" ] || fail "no launcher program at $launcher" ;;
  linux)
    [ -f "$launcher/vox-launcher" ] || fail "no vox-launcher in $launcher"
    [ -d "$launcher/lib" ] || fail "no lib/ in $launcher: the depot's launcher needs its libraries"
    for lib in libfreetype.so.6 libfontconfig.so.1 libharfbuzz.so.0; do
      [ -f "$launcher/lib/$lib" ] || fail "no $lib in $launcher/lib: the launcher needs it under the Steam runtime"
    done
    ;;
  macos)
    [ -d "$launcher" ] && [[ "$launcher" == *.app ]] || fail "macos: --launcher must be the launcher's .app folder, got '$launcher'"
    [ -f "$launcher/Contents/MacOS/vox-launcher" ] || fail "no vox-launcher program in $launcher/Contents/MacOS"
    ;;
esac

rm -rf -- "$out"
mkdir -p "$out"

case "$platform" in
  windows)
    cp -- "$launcher" "$out/vox-launcher.exe"
    dir="$out"
    ;;
  linux)
    cp -a -- "$launcher/vox-launcher" "$launcher/lib" "$out/"
    [ -d "$launcher/share" ] && cp -a -- "$launcher/share" "$out/" || true
    chmod 755 "$out/vox-launcher"
    # the environment the AppImage's runner and GTK hook set, with this folder in place of the
    # AppImage's usr/ (and of its APPDIR, which the depot does not have); WebKit's own DMA-BUF
    # renderer is off on the Deck's GPU stack under the Steam runtime (docs/design/launcher-v2.md,
    # Findings)
    cat > "$out/vox-launcher.sh" <<'WRAP'
#!/usr/bin/env bash
# Starts the Vox Launcher from its folder: the environment the AppImage's runner and GTK hook set,
# with this folder's lib/ and share/ in place of the AppImage's usr/, then the launcher. Written by
# deploy/steam/stage_depot.sh.
set -euo pipefail
here="$(dirname "$(readlink -f "$0")")"
# These settings are for the launcher alone. Before they are made, each variable's original value
# is saved in VOX_ORIG_<NAME> (or "__vox_unset__" when it had none), and the launcher gives the
# game and Vox Avatar that environment back: they are built against the Steam runtime's own
# libraries, not the AppImage's. bins/vox-launcher/src/steam_mode.rs (WRAPPER_VARS) names the same
# variables, and a test there keeps the two lists equal.
save_originals() {
  local name
  for name in "$@"; do
    if [ -n "${!name+x}" ]; then export "VOX_ORIG_$name=${!name}"; else export "VOX_ORIG_$name=__vox_unset__"; fi
  done
}
save_originals LD_LIBRARY_PATH XDG_DATA_DIRS GSETTINGS_SCHEMA_DIR GI_TYPELIB_PATH GIO_MODULE_DIR GTK_EXE_PREFIX GTK_DATA_PREFIX GTK_THEME GTK_PATH GTK_IM_MODULE_FILE GDK_PIXBUF_MODULE_FILE WEBKIT_DISABLE_DMABUF_RENDERER
export LD_LIBRARY_PATH="$here/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export XDG_DATA_DIRS="$here/share:/usr/share${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
export GSETTINGS_SCHEMA_DIR="$here/share/glib-2.0/schemas"
export GI_TYPELIB_PATH="$here/lib/girepository-1.0"
export GIO_MODULE_DIR="$here/lib/gio/modules"
# the hook sets GTK_DATA_PREFIX to the AppImage's APPDIR; this folder stands in for that root, and
# for usr/ too, since lib/ and share/ sit in it
export GTK_EXE_PREFIX="$here"
export GTK_DATA_PREFIX="$here"
# the hook's theme when the desktop states no preference (its dark choice is not checked here)
export GTK_THEME=Adwaita:light
export GTK_PATH="$here/lib/gtk-3.0"
export GTK_IM_MODULE_FILE="$here/lib/gtk-3.0/3.0.0/immodules.cache"
export GDK_PIXBUF_MODULE_FILE="$here/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache"
export WEBKIT_DISABLE_DMABUF_RENDERER=1
exec "$here/vox-launcher" "$@"
WRAP
    chmod 755 "$out/vox-launcher.sh"
    dir="$out"
    ;;
  macos)
    cp -a -- "$launcher" "$out/"
    app_name="$(basename "$launcher")"
    dir="$out/$app_name/Contents/MacOS"
    ;;
esac

# the launcher's folder: the game, the avatar and steam.json beside the program
cp -a -- "$game" "$dir/game"
if [ -n "$avatar" ]; then cp -a -- "$avatar" "$dir/avatar"; fi
if [ -n "$avatar_entry" ]; then
  printf '{\n  "app_id": %s,\n  "game": "game/%s",\n  "avatar": "avatar/%s"\n}\n' "$app" "$game_entry" "$avatar_entry" > "$dir/steam.json"
else
  printf '{\n  "app_id": %s,\n  "game": "game/%s",\n  "avatar": null\n}\n' "$app" "$game_entry" > "$dir/steam.json"
fi

# the file must parse, and the entries it names must be there
python3 - "$dir" "$platform" <<'PY' || fail "steam.json or the depot's layout is wrong"
import json, os, sys
folder, platform = sys.argv[1], sys.argv[2]
with open(os.path.join(folder, "steam.json")) as f:
    s = json.load(f)
assert set(s) == {"app_id", "game", "avatar"}, s
assert isinstance(s["app_id"], int) and s["app_id"] > 0
assert os.path.isfile(os.path.join(folder, s["game"]))
if s["avatar"] is not None:
    assert os.path.isfile(os.path.join(folder, s["avatar"]))
PY

echo "staged the $platform depot into $out: $(du -sh "$out" | cut -f1)"
