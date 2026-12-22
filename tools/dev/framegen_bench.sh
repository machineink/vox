#!/usr/bin/env bash
# Frame generation, measured by the real client (bins/vox-client `framegen_log.rs`): one vox-host
# serves Home (`home@7781`) and the client runs against it twice with FSR 2 on and vsync (the
# display's own rate), once with frame generation off (the baseline: every update draws the world)
# and once with it on. Each run writes a CSV and `<csv>.summary.txt`: the spread of the intervals
# between updates (what the display paces), and the GPU time of the interpolation pass.
#
# Usage: tools/dev/framegen_bench.sh [out folder, ~/.cache/voxtmp/framegen] [label, run]
# Needs a display (the client draws). Scratch files go under $TMPDIR, or ~/.cache/voxtmp, never /tmp.
# `FG_WARMUP` (default 12) and `FG_SECONDS` (default 25) set the run; `FG_UPSCALE` the quality mode
# (default `quality`); `FG_SHOT=1` also takes a picture of each run.
set -euo pipefail
cd "$(dirname "$0")/../.."

out="${1:-$HOME/.cache/voxtmp/framegen}"
label="${2:-run}"
if [[ ! "$label" =~ ^[A-Za-z0-9._-]+$ ]]; then
  echo "the label may hold only letters, digits, '.', '_' and '-': $label" >&2
  exit 2
fi
warm="${FG_WARMUP:-12}"
secs="${FG_SECONDS:-25}"
quality="${FG_UPSCALE:-quality}"
bin="${CARGO_TARGET_DIR:-target}/release"

base="${TMPDIR:-$HOME/.cache/voxtmp}"
if [[ "$base" == /tmp || "$base" == /tmp/ ]]; then
  base="$HOME/.cache/voxtmp"
fi
mkdir -p "$base" "$out"
scratch="$(mktemp -d "$base/framegen_bench.XXXXXX")"
host=""
cleanup() {
  if [[ -n "$host" ]]; then
    kill -INT "$host" 2>/dev/null || true
    wait "$host" 2>/dev/null || true
  fi
  rm -rf "$scratch"
}
trap cleanup EXIT

[[ "${FG_NO_BUILD:-}" == 1 ]] || cargo build --release -p vox-host -p vox-client

port="$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
mkdir -p "$scratch/data" "$scratch/home"
printf '[graphics]\nupscaler = "fsr2"\nupscale_quality = "%s"\n' "$quality" >"$scratch/home/settings.toml"
"$bin/vox-host" --listen "127.0.0.1:$port" --data "$scratch/data" --world home@7781 \
  --trust-moves --no-snapshots >"$scratch/host.log" 2>&1 &
host=$!
listening=0
for _ in $(seq 1 300); do
  (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null && { listening=1; break; }
  kill -0 "$host" 2>/dev/null || { echo "vox-host stopped:" >&2; tail -n 20 "$scratch/host.log" >&2; exit 1; }
  sleep 0.2
done
[[ "$listening" = 1 ]] || { echo "vox-host never listened on $port in 60 s" >&2; exit 1; }

run() {
  local name="$1" fg="$2"
  local csv="$out/$label.$name.csv"
  rm -f "$csv" "$csv.summary.txt"
  echo "== $label / $name"
  env VOX_HOME="$scratch/home" VOX_FRAMEGEN_LOG="$csv" VOX_FRAMEGEN_WARMUP="$warm" VOX_FRAMEGEN_SECONDS="$secs" \
    VOX_FRAME_VSYNC=1 VOX_FRAME_LABEL="$label/$name" VOX_SCREENSHOT_SIZE="${FG_SIZE:-1280x720}" \
    timeout 300 "$bin/vox-client" --world "ws://127.0.0.1:$port/w/7781/ws" --name Bench --no-intro --frame-generation "$fg" \
    >"$scratch/$name.log" 2>&1 || true
  cp "$scratch/$name.log" "$out/$label.$name.client.log"
  [[ -s "$csv.summary.txt" ]] || { echo "the $name run wrote no summary; last lines:" >&2; tail -n 15 "$scratch/$name.log" >&2; exit 1; }
  cat "$csv.summary.txt"
  echo
}

# a picture of each (its own run: the timing runs quit when they are done), once the world has settled
shoot() {
  local name="$1" fg="$2"
  echo "== $label / $name (picture)"
  env VOX_HOME="$scratch/home" VOX_SCREENSHOT="$out/$label.$name.png" VOX_SCREENSHOT_AFTER="$warm" VOX_SCREENSHOT_SIZE="${FG_SIZE:-1280x720}" \
    timeout 300 "$bin/vox-client" --world "ws://127.0.0.1:$port/w/7781/ws" --name Bench --no-intro --frame-generation "$fg" \
    >"$scratch/$name.shot.log" 2>&1 || true
  [[ -s "$out/$label.$name.png" ]] || { echo "no picture; last lines:" >&2; tail -n 15 "$scratch/$name.shot.log" >&2; }
}

# the real frames either side of a generated one, and it, while walking (`FG_DUMP=1`)
if [[ "${FG_DUMP:-}" == 1 ]]; then
  echo "== $label / dump"
  env VOX_HOME="$scratch/home" VOX_FRAMEGEN_PIN=1 VOX_FRAMEGEN_DUMP="$out/$label.dump" VOX_FRAMEGEN_DUMP_AT="${FG_DUMP_AT:-400}" \
    VOX_SCREENSHOT="$scratch/unused.png" VOX_SCREENSHOT_AFTER=100000 VOX_SCREENSHOT_DO="${FG_DO:-look:0:-5;walk:1:0:30}" VOX_SCREENSHOT_SIZE="${FG_SIZE:-1280x720}" \
    timeout 300 "$bin/vox-client" --world "ws://127.0.0.1:$port/w/7781/ws" --name Bench --no-intro --frame-generation on \
    >"$scratch/dump.log" 2>&1 || true
  ls "$out/$label.dump" 2>/dev/null || { echo "no dump; last lines:" >&2; tail -n 15 "$scratch/dump.log" >&2; }
  exit 0
fi

if [[ "${FG_SHOT:-}" == 1 ]]; then
  shoot off off
  shoot on on
fi
run off off
run on on
echo "wrote $out/$label.off.csv and $out/$label.on.csv (with .summary.txt beside each)"
