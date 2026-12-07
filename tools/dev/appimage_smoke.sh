#!/usr/bin/env bash
# Starts the launcher's AppImage the way a SteamOS player's machine would: on a read-only root with
# the host's webkit2gtk, javascriptcoregtk, gtk and soup libraries masked, a fresh HOME and a /run/user
# tmpfs, under Xvfb. With --sniper, inside the Steam Linux Runtime (SteamLinuxRuntime_sniper/run)
# instead. It passes when a window named "Vox" is drawn and the screenshot is not uniform.
#
# Usage: tools/dev/appimage_smoke.sh [--add-libs DIR] [--sniper DIR] <AppImage>
#   --add-libs DIR  copies DIR's *.so files into the extracted usr/lib first, as a bundle would hold
#                   them (the spike needed a newer libfreetype.so.6 for the released AppImage).
#   --sniper DIR    runs inside DIR/run (SteamLinuxRuntime_sniper) instead of bwrap.
# Work files go under $TMPDIR (default $HOME/.cache/voxtmp); a $TMPDIR under /tmp or /var/tmp is
# ignored, so nothing is ever written there. The screenshot is kept in that folder as
# appimage-smoke-last.png. Exit 0 on success, 1 on a failed check, 2 on bad use.
# Xvfb itself keeps its socket under /tmp/.X11-unix; that is the X server's own, not ours.

set -euo pipefail

usage() {
  sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
}

die() {
  echo "appimage_smoke: $*" >&2
  exit 1
}

add_libs=""
sniper=""
image=""
while [ $# -gt 0 ]; do
  case "$1" in
    --add-libs) [ $# -ge 2 ] || { usage >&2; exit 2; }; add_libs="$2"; shift 2 ;;
    --sniper) [ $# -ge 2 ] || { usage >&2; exit 2; }; sniper="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    -*) usage >&2; exit 2 ;;
    *) [ -z "$image" ] || { usage >&2; exit 2; }; image="$1"; shift ;;
  esac
done
[ -n "$image" ] || { usage >&2; exit 2; }

[ -f "$image" ] || die "no AppImage at $image"
image="$(readlink -f "$image")"
[ -z "$add_libs" ] || [ -d "$add_libs" ] || die "no folder at $add_libs"
[ -z "$sniper" ] || [ -x "$sniper/run" ] || die "no SteamLinuxRuntime run script in $sniper"

for tool in Xvfb xdotool ffmpeg python3; do
  command -v "$tool" >/dev/null || die "missing $tool"
done
if [ -z "$sniper" ]; then
  command -v bwrap >/dev/null || die "missing bwrap"
fi

base="${TMPDIR:-}"
case "$base" in
  ""|/tmp|/tmp/*|/var/tmp|/var/tmp/*) base="$HOME/.cache/voxtmp" ;;
esac
mkdir -p "$base"
work="$(mktemp -d "$base/appimage-smoke.XXXXXX")"
root="$work/squashfs-root"
home="$work/home"
xpid=""
apppid=""

# Each background job has its own process group (job control, set -m below), so the whole tree
# the launcher started, the runtime's helpers included, goes with one signal.
cleanup() {
  local rc=$?
  if [ -n "$apppid" ]; then kill -TERM -- "-$apppid" 2>/dev/null || true; fi
  if [ -n "$xpid" ]; then kill -TERM -- "-$xpid" 2>/dev/null || true; fi
  wait 2>/dev/null || true
  # a failed run keeps its logs and screenshot for reading
  if [ "$rc" -eq 0 ]; then
    rm -rf "$work"
  else
    echo "appimage_smoke: failed; the logs are in $work" >&2
  fi
}
trap cleanup EXIT

# Extract without FUSE: the runtime unpacks its own squashfs.
( cd "$work" && "$image" --appimage-extract >"$work/extract.log" 2>&1 ) \
  || die "could not extract $image (see $work/extract.log)"
[ -x "$root/AppRun" ] || die "the extracted tree has no AppRun"

if [ -n "$add_libs" ]; then
  mkdir -p "$root/usr/lib"
  copied=0
  for f in "$add_libs"/*.so*; do
    [ -f "$f" ] || continue
    cp -L "$f" "$root/usr/lib/"
    copied=$((copied + 1))
  done
  [ "$copied" -gt 0 ] || die "no .so files in $add_libs"
  echo "appimage_smoke: copied $copied librar(y/ies) from $add_libs into usr/lib"
fi

# A display from :92 up that no X server holds.
display=""
for n in $(seq 92 140); do
  if [ ! -e "/tmp/.X${n}-lock" ]; then
    display="$n"
    break
  fi
done
[ -n "$display" ] || die "no free display from :92 to :140"
export DISPLAY=":$display"

set -m
Xvfb "$DISPLAY" -screen 0 1280x800x24 >"$work/xvfb.log" 2>&1 &
xpid=$!
ready=0
for _ in $(seq 1 30); do
  if xdotool getdisplaygeometry >/dev/null 2>&1; then
    ready=1
    break
  fi
  sleep 0.5
done
[ "$ready" -eq 1 ] || die "Xvfb did not start on $DISPLAY (see $work/xvfb.log)"

mkdir -p "$home"
uid="$(id -u)"
# The environment the page's webview needs under Xvfb (no DRI3), and no Wayland: the host's
# WAYLAND_DISPLAY would win over GDK_BACKEND.
app_env=(
  WEBKIT_DISABLE_DMABUF_RENDERER=1
  GDK_BACKEND=x11
  HOME="$home"
  XDG_RUNTIME_DIR="/run/user/$uid"
  DISPLAY="$DISPLAY"
)

if [ -n "$sniper" ]; then
  (
    cd "$root"
    exec env -u WAYLAND_DISPLAY -u LD_LIBRARY_PATH "${app_env[@]}" "$sniper/run" -- ./AppRun
  ) >"$work/app.log" 2>&1 &
  apppid=$!
else
  # The host's copies of the webkit, javascriptcoregtk, gtk and soup libraries are masked
  # (regular files bound to /dev/null; symlinks follow their masked targets), so the AppImage's
  # own copies are the ones that load. The root is read-only; the fresh home and the X socket
  # are writable.
  masks=()
  while IFS= read -r lib; do
    masks+=(--ro-bind /dev/null "$lib")
  done < <(find /usr/lib /usr/lib64 /lib /lib64 -type f \( \
      -name 'libwebkit2gtk-4.1.so*' -o -name 'libjavascriptcoregtk-4.1.so*' \
      -o -name 'libgtk-3.so*' -o -name 'libgdk-3.so*' -o -name 'libsoup-3.0.so*' \) 2>/dev/null)
  # With no host copies to mask, the run would prove nothing about a machine without webkit.
  [ "${#masks[@]}" -gt 0 ] || die "no host webkit2gtk, javascriptcoregtk, gtk or soup library to mask under /usr/lib, /lib (use --sniper to test without masking)"
  echo "appimage_smoke: masking ${#masks[@]} host library file(s)" >&2
  (
    cd "$root"
    exec env -u WAYLAND_DISPLAY -u LD_LIBRARY_PATH "${app_env[@]}" bwrap \
      --die-with-parent \
      --ro-bind / / \
      --dev /dev \
      --proc /proc \
      --tmpfs /run/user \
      --dir "/run/user/$uid" \
      --bind /tmp/.X11-unix /tmp/.X11-unix \
      --bind "$home" "$home" \
      "${masks[@]}" \
      -- ./AppRun
  ) >"$work/app.log" 2>&1 &
  apppid=$!
fi
set +m

# The window: Tauri names it "Vox" (the window title in bins/vox-launcher/tauri.conf.json).
wid=""
for _ in $(seq 1 150); do
  if ! kill -0 "$apppid" 2>/dev/null; then
    tail -n 20 "$work/app.log" >&2 || true
    die "the launcher exited before it drew a window (log above)"
  fi
  wid="$(xdotool search --name '^Vox$' 2>/dev/null | head -n 1 || true)"
  if [ -n "$wid" ]; then
    break
  fi
  sleep 1
done
[ -n "$wid" ] || die "no window named Vox after 150 s (log: $work/app.log)"
echo "appimage_smoke: window $wid is up; waiting for the page to draw"
sleep 10

if grep -q 'undefined symbol' "$work/app.log"; then
  grep 'undefined symbol' "$work/app.log" | head -n 3 >&2
  die "the launcher failed to load a library"
fi
kill -0 "$apppid" 2>/dev/null || die "the launcher exited after its window came up"

shot="$work/shot.png"
ffmpeg -loglevel error -y -f x11grab -video_size 1280x800 -i "$DISPLAY" -frames:v 1 "$shot" \
  || die "the screenshot failed"
# Distinct gray levels in the grab: a black or blank screen has one.
levels="$(ffmpeg -loglevel error -i "$shot" -f rawvideo -pix_fmt gray - \
  | python3 -c 'import sys; print(len(set(sys.stdin.buffer.read())))')" \
  || die "could not read the screenshot's gray levels"
[ "$levels" -ge 8 ] || die "the screenshot is nearly uniform ($levels gray levels)"

cp "$shot" "$base/appimage-smoke-last.png"
echo "appimage_smoke: ok: window drawn, $levels gray levels in the screenshot"
echo "appimage_smoke: screenshot kept at $base/appimage-smoke-last.png"
