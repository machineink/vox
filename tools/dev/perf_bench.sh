#!/usr/bin/env bash
# Loading and flying on the planet's landing tile, measured by the real client (bins/vox-client
# lib.rs `measure`, the same mode as far_bench.sh). One vox-host serves Home (`home@7781`) on a free
# port, and the client runs two passes against it:
#   load: stands at the landing spot from the moment the world settles, 600 frames;
#   fly:  flies (`fly`) and walks 16 m/s east (VOX_WALK=8:0.5), 900 frames.
# Each pass writes a CSV and a summary: frame times, GPU passes where the adapter has timestamps,
# the far field, mesh work, bytes in per second, and when the world was ready and settled (seconds
# from the client's start). Those are the before/after numbers for a change.
#
# Usage: tools/dev/perf_bench.sh [out folder, ~/.cache/voxtmp/perf] [label, baseline]
# Needs a display (the client draws). Scratch files go under $TMPDIR, or ~/.cache/voxtmp, never /tmp.
set -euo pipefail
cd "$(dirname "$0")/../.."

out="${1:-$HOME/.cache/voxtmp/perf}"
label="${2:-baseline}"
if [[ ! "$label" =~ ^[A-Za-z0-9._-]+$ ]]; then
  echo "the label may hold only letters, digits, '.', '_' and '-': $label" >&2
  exit 2
fi

base="${TMPDIR:-$HOME/.cache/voxtmp}"
if [[ "$base" == /tmp || "$base" == /tmp/ ]]; then
  base="$HOME/.cache/voxtmp"
fi
mkdir -p "$base" "$out"
scratch="$(mktemp -d "$base/perf_bench.XXXXXX")"
host=""
cleanup() {
  # only the vox-host this script started; the clients have ended by now
  if [[ -n "$host" ]]; then
    kill -INT "$host" 2>/dev/null || true
    wait "$host" 2>/dev/null || true
  fi
  rm -rf "$scratch"
}
trap cleanup EXIT

cargo build --release -p vox-host -p vox-client

port="$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
mkdir -p "$scratch/data"
./target/release/vox-host --listen "127.0.0.1:$port" --data "$scratch/data" --world home@7781 \
  --trust-moves --no-snapshots >"$scratch/host.log" 2>&1 &
host=$!
listening=0
for _ in $(seq 1 300); do
  (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null && { listening=1; break; }
  if ! kill -0 "$host" 2>/dev/null; then
    echo "vox-host stopped; last lines:" >&2
    tail -n 20 "$scratch/host.log" >&2
    exit 1
  fi
  sleep 0.2
done
[ "$listening" = 1 ] || { echo "vox-host never listened on $port in 60 s" >&2; exit 1; }

# pass | frames | VOX_MEASURE_DO | VOX_WALK (metres:seconds, or empty)
run_pass() {
  local pass="$1" frames="$2" commands="$3" walk="$4"
  local csv="$out/$label.$pass.csv"
  local status=0
  rm -f "$csv" "$csv.summary.txt"
  echo "== $label / $pass ($frames frames)"
  env VOX_FRAME_LOG="$csv" VOX_FRAME_LABEL="$label/$pass" VOX_FRAME_WARMUP=0 VOX_FRAME_FRAMES="$frames" \
    VOX_MEASURE_DO="$commands" VOX_WALK="$walk" \
    timeout 600 ./target/release/vox-client --world "ws://127.0.0.1:$port/w/7781/ws" --name Bench --no-intro \
    >"$scratch/$pass.log" 2>&1 || status=$?
  cp "$scratch/$pass.log" "$out/$label.$pass.client.log"
  if (( status != 0 )) || [[ ! -s "$csv.summary.txt" ]]; then
    echo "the $pass pass failed (status $status); last lines:" >&2
    tail -n 12 "$scratch/$pass.log" >&2
    exit 1
  fi
  cat "$csv.summary.txt"
  echo
}

run_pass load 600 "" ""
run_pass fly 900 "fly" "8:0.5"
echo "wrote $out/$label.load.csv and $out/$label.fly.csv (with .summary.txt beside each)"
