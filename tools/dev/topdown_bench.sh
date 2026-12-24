#!/usr/bin/env bash
# The top-down camera's bench (docs/design/audit-2026-12-19-engine-rendering.md, section 4 and
# item 2 of section 7): the Diablo camera at zoom 13 and 45 on the islands, the sea, the yard and,
# through one vox-host, Home (the planet's landing tile), the Town and the generated dungeon
# (`data/worlds/dungeons/generated`, as a plain world). Each view runs under several configs, one
# real client each in measurement mode (`VOX_FRAME_LOG`, bins/vox-client/src/measure.rs): vsync
# off, a warm-up, then N frames. Each run writes a CSV and `<view>.<config>.csv.summary.txt`.
#
# A last pass per view runs `VOX_PERF_CAPTURE=<seconds>` (bins/vox-client/src/capture.rs), which
# writes the journal of every render pass and span, and summarises it with journal_summary.py.
# `summary.md` in the out folder is a table of all the runs, in the style of the audit's 4.2.
#
# Usage: tools/dev/topdown_bench.sh [out folder, ~/.cache/voxtmp/topdown] [view names...]
#   FRAMES=600 WARMUP=8 CAPTURE=30 tools/dev/topdown_bench.sh /tmp/topdown islands home
# Views: islands sea yard home town dungeon. Environment: FRAMES (600), WARMUP (8 s), CAPTURE (the
# capture's seconds, 30; 0 leaves the capture pass out), NO_BUILD=1 (use the built binaries).
# Needs a GPU and a display (the client draws). Scratch files go under $TMPDIR, or ~/.cache/voxtmp,
# never /tmp.
set -uo pipefail
cd "$(dirname "$0")/../.."

out="${1:-$HOME/.cache/voxtmp/topdown}"
shift || true
want=" $* "
frames="${FRAMES:-600}"
warmup="${WARMUP:-8}"
capture="${CAPTURE:-30}"
for n in "$frames" "$warmup" "$capture"; do
  if [[ ! "$n" =~ ^[0-9]+$ ]]; then
    echo "FRAMES, WARMUP and CAPTURE take whole numbers: $n" >&2
    exit 2
  fi
done

base="${TMPDIR:-$HOME/.cache/voxtmp}"
if [[ "$base" == /tmp || "$base" == /tmp/ ]]; then
  base="$HOME/.cache/voxtmp"
fi
mkdir -p "$base" "$out"
scratch="$(mktemp -d "$base/topdown_bench.XXXXXX")"
started="$(date +%s)"
server=""
level_pid=""
capture_pid=""
cleanup() {
  # only what this script started and has not already stopped: the host, a level server and a
  # capture client still running when the script is interrupted
  for pid in $server $level_pid $capture_pid; do
    kill -INT "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  done
  rm -rf "$scratch"
}
trap cleanup EXIT

if [[ "${NO_BUILD:-0}" != 1 ]]; then
  cargo build --release -p vox-server -p vox-host -p vox-client || exit 1
fi

free_port() {
  python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'
}

# Waits up to 60 s for a port to accept connections; fails early if the process (pid) has gone.
# $3 is the log to show then.
wait_listening() {
  local port="$1" pid="$2" log="$3"
  for _ in $(seq 1 300); do
    (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null && return 0
    if ! kill -0 "$pid" 2>/dev/null; then
      echo "the server stopped; last lines of $log:" >&2
      tail -n 20 "$log" >&2
      return 1
    fi
    sleep 0.2
  done
  echo "nothing listened on $port in 60 s" >&2
  return 1
}

# name | where: `level:<name>` (its own vox-server) or `host:<id>@<port>` (a world of the vox-host) | commands
views=(
  "islands|level:islands|goto:0:40:0"
  "sea|level:sea|goto:0:30:0"
  "yard|level:yard|"
  "home|host:home@7981|"
  "town|host:town@7987|"
  # the boss room of the sample's own seed (1), 3 blocks south of its goal marker ([42, 3, 59], from the
  # generator's `markers`). As a plain world the crypt starts a player
  # at its corner, outside, where there is next to nothing to draw
  "dungeon|host:dungeon=data/worlds/dungeons/generated@7988|goto:42.5:3:62.5"
)
# label | commands after the view's own | environment | client arguments
configs=(
  "diablo13_default|camera:diablo;zoom:13||"
  "diablo45_default|camera:diablo;zoom:45||"
  "diablo13_farOff|camera:diablo;zoom:13|VOX_FAR_FAR=0|"
  "diablo13_view64|camera:diablo;zoom:13|VOX_FAR_VIEW_M=64|"
  "diablo13_noCloudSh|camera:diablo;zoom:13|VOX_FAR_CLOUD_SHADOWS=0|"
  "diablo13_low|camera:diablo;zoom:13||--quality low"
  "diablo13_browser|camera:diablo;zoom:13||--detail browser --quality medium"
)

# One measurement run: label, world URL, commands, environment, client arguments.
# A run that fails is said so and the next one goes on.
run_one() {
  local name="$1" label="$2" url="$3" cmds="$4" cenv="$5" cargs="$6"
  local csv="$out/$name.$label.csv" status=0
  rm -f "$csv" "$csv.summary.txt"
  echo "== $name / $label"
  mkdir -p "$scratch/home"
  # shellcheck disable=SC2086
  env $cenv VOX_HOME="$scratch/home" VOX_FRAME_LOG="$csv" VOX_FRAME_LABEL="$name/$label" \
    VOX_FRAME_FRAMES="$frames" VOX_FRAME_WARMUP="$warmup" VOX_MEASURE_DO="$cmds" \
    timeout 600 ./target/release/vox-client --world "$url" --name Bench --no-intro $cargs \
    >"$out/$name.$label.client.log" 2>&1 || status=$?
  if (( status != 0 )) || [[ ! -s "$csv.summary.txt" ]]; then
    echo "  the run failed (status $status); last lines:" >&2
    tail -n 5 "$out/$name.$label.client.log" >&2
    return 0
  fi
  sed -n 1,8p "$csv.summary.txt"
}

# The capture pass: the default config for `capture` seconds, with spans on. The client does not
# stop when a capture ends, so this waits for the journal and then stops it. The frame log is
# set only to carry the view's commands (it never gets its frames).
capture_pass() {
  local name="$1" url="$2" cmds="$3"
  local home="$scratch/capture-$name" status=0 waited=0 limit=$(( capture + 180 ))
  rm -rf "$home"
  mkdir -p "$home"
  echo "== $name / capture ($capture s)"
  env VOX_HOME="$home" VOX_PERF_CAPTURE="$capture" VOX_FRAME_LOG="$scratch/capture-$name.csv" \
    VOX_FRAME_LABEL="$name/capture" VOX_FRAME_FRAMES=100000000 VOX_FRAME_WARMUP=0 VOX_MEASURE_DO="$cmds" \
    ./target/release/vox-client --world "$url" --name Bench --no-intro \
    >"$out/$name.capture.client.log" 2>&1 &
  local pid=$!
  capture_pid=$pid
  # capture.json is written first, then the journal (which is left out when it is over its size
  # cap): wait for capture.json and the client being alive, then a few seconds for the journal
  while [[ ! -s "$home/capture.json" ]]; do
    if ! kill -0 "$pid" 2>/dev/null; then status=1; break; fi
    if (( waited >= limit )); then status=2; break; fi
    sleep 1
    waited=$(( waited + 1 ))
  done
  if (( status == 0 )); then
    for _ in $(seq 1 10); do
      [[ -s "$home/journal.jsonl" ]] && break
      sleep 1
    done
  fi
  kill -INT "$pid" 2>/dev/null || true
  for _ in $(seq 1 20); do kill -0 "$pid" 2>/dev/null || break; sleep 0.5; done
  kill -KILL "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  capture_pid=""
  if (( status != 0 )); then
    echo "  the capture failed (status $status); last lines:" >&2
    tail -n 5 "$out/$name.capture.client.log" >&2
    return 0
  fi
  cp "$home/capture.json" "$out/$name.capture.json"
  if [[ ! -s "$home/journal.jsonl" ]]; then
    echo "  no journal came (it may be over its size cap); capture.json is kept" >&2
    return 0
  fi
  cp "$home/journal.jsonl" "$out/$name.capture.journal.jsonl"
  python3 tools/dev/journal_summary.py "$out/$name.capture.journal.jsonl" >"$out/$name.capture.journal.summary.txt" 2>&1 \
    && echo "  wrote $out/$name.capture.journal.summary.txt" \
    || echo "  journal_summary.py failed; the journal is kept" >&2
}

run_view() {
  local name="$1" url="$2" pos="$3" cfg label cmds cenv cargs
  for cfg in "${configs[@]}"; do
    IFS='|' read -r label cmds cenv cargs <<<"$cfg"
    run_one "$name" "$label" "$url" "${pos:+$pos;}$cmds" "$cenv" "$cargs"
  done
  if (( capture > 0 )); then
    capture_pass "$name" "$url" "${pos:+$pos;}camera:diablo;zoom:13"
  fi
}

# the vox-host's views are served by one host, started when one of them is asked for
host_port=""
host_failed=0
start_host() {
  (( host_failed )) && return 1
  [[ -n "$host_port" ]] && return 0
  host_failed=1
  host_port="$(free_port)"
  local args=() keep="" view where name
  for view in "${views[@]}"; do
    IFS='|' read -r name where _ <<<"$view"
    [[ "$where" == host:* ]] || continue
    [[ "$want" != "  " && "$want" != *" $name "* ]] && continue
    args+=(--world "${where#host:}")
    # the planet's landing tile stays running while the clients come and go
    [[ "$name" == home ]] && keep=home
  done
  mkdir -p "$scratch/data"
  ./target/release/vox-host --listen "127.0.0.1:$host_port" --data "$scratch/data" "${args[@]}" \
    --trust-moves --no-snapshots ${keep:+--keep "$keep"} >"$scratch/host.log" 2>&1 &
  server="$server $!"
  # a failed start is remembered, so no later host view runs against a dead host
  wait_listening "$host_port" "${server##* }" "$scratch/host.log" || return 1
  host_failed=0
}

for view in "${views[@]}"; do
  IFS='|' read -r name where pos <<<"$view"
  [[ "$want" != "  " && "$want" != *" $name "* ]] && continue
  case "$where" in
    level:*)
      level="${where#level:}"
      port="$(free_port)"
      ./target/release/vox-server --listen "127.0.0.1:$port" --name "$level" --db "$scratch/$name.db" \
        --seed "data/levels/$level.json" --no-snapshots --trust-moves >"$scratch/$name.server.log" 2>&1 &
      pid=$!
      level_pid=$pid
      if ! wait_listening "$port" "$pid" "$scratch/$name.server.log"; then
        wait "$pid" 2>/dev/null || true
        level_pid=""
        continue
      fi
      run_view "$name" "ws://127.0.0.1:$port/ws" "$pos"
      kill -INT "$pid" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
      level_pid=""
      ;;
    host:*)
      # the world's path is its id (the part before `=` or `@`)
      id="${where#host:}"; id="${id%%[=@]*}"
      start_host || continue
      run_view "$name" "ws://127.0.0.1:$host_port/w/$id/ws" "$pos"
      ;;
  esac
done

# summary.md: one row per run, from the summaries written above
python3 - "$out" "$frames" "$started" <<'PY'
import csv, glob, os, re, statistics, sys

out, frames, started = sys.argv[1], sys.argv[2], int(sys.argv[3])


def stat(text, key, which="median"):
    m = re.search(rf"^{key}: .*?\b{which} (\S+)", text, re.M)
    return m.group(1) if m else "n/a"


def value(text, key):
    m = re.search(rf"^{key}: (\S+)", text, re.M)
    return m.group(1) if m else "n/a"


def far_rings(csv_path):
    # the CSV's far_rings column (the far field's rings stat); the summary has no line for it
    try:
        with open(csv_path) as f:
            values = [float(r["far_rings"]) for r in csv.DictReader(f)]
    except (OSError, KeyError, ValueError):
        return "n/a", "n/a"
    if not values:
        return "n/a", "n/a"
    return f"{statistics.median(values):.0f}", f"{max(values):.0f}"


rows = []
for path in sorted(glob.glob(os.path.join(out, "*.csv.summary.txt"))):
    # only this run's files: an older run's summaries may share the folder
    if os.path.getmtime(path) < started:
        continue
    text = open(path).read()
    run = os.path.basename(path).removesuffix(".csv.summary.txt")
    over = re.search(r"^frames over 16\.7 ms: (\d+)", text, re.M)
    rows.append((
        run,
        stat(text, "frame_ms"),
        stat(text, "frame_ms", "p95"),
        stat(text, "gpu_main_opaque_ms"),
        over.group(1) if over else "n/a",
        *far_rings(path.removesuffix(".summary.txt")),
        value(text, "frames"),
    ))

lines = [
    "Frame time and the timed GPU pass. `diablo13` and `diablo45` are the top-down camera at that zoom in metres.",
    "`far_rings` is the CSV's far_rings column: the far field's `rings` stat (0 with `VOX_FAR_FAR=0`). Proposed M1 gate (home and dungeon, diablo13_default; to be confirmed): frame ms median <= 16.7 and far_rings max 0.",
    "",
    f"| run (view.config) | frame ms median | frame ms p95 | GPU main-opaque ms median | frames over 16.7 ms (of {frames}) | far_rings median | far_rings max |",
    "| --- | --- | --- | --- | --- | --- | --- |",
]
for run, med, p95, gpu, over, rings, rings_max, n in rows:
    note = "" if n == frames else f" ({n} frames)"
    lines.append(f"| {run}{note} | {med} | {p95} | {gpu} | {over} | {rings} | {rings_max} |")
with open(os.path.join(out, "summary.md"), "w") as f:
    f.write("\n".join(lines) + "\n")
print("\n".join(lines))
PY
echo "wrote $out/<view>.<config>.csv.summary.txt, the capture journals and $out/summary.md"
