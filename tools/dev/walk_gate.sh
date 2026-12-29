#!/usr/bin/env bash
# The real-client gate of --authoritative-moves (docs/design/load-test-2026-12-20.md): walk a real
# client yourself through trees and up and down stairs for a minute or more, close it, and read how far
# the server's walk of your keys ended from where your client said you were.
#
#   tools/dev/walk_gate.sh [client args...]   e.g. --detail high
#
# It starts one vox-host with the default worlds' Home (a planet: trees near where you arrive) and the
# town, with --shadow-walk on and --authoritative-moves off, and joins Home as a guest. The host's
# stats are read every 3 s (each covers 10 s) and the worst is kept. Do not fly, teleport or cross to
# another world: walk, run and jump. Exit 0: below 0.05 m with no reseed. Exit 1: not. Exit 2: no
# pose was measured, so the run says nothing (a difference of 0 with poses measured is a pass); also 2 when the
# script could not start (a taken port, a host that did not answer). Needs a display, a GPU, curl and python3.
# Everything goes in $TMPDIR (default ~/.cache/voxtmp), never /tmp; your own local worlds are not touched.
#   WALK_GATE_WORLD=town tools/dev/walk_gate.sh   starts in the town instead (stairs and buildings).
set -euo pipefail
cd "$(dirname "$0")/../.."

port=7895
TMPDIR="${TMPDIR:-$HOME/.cache/voxtmp}"
run="$TMPDIR/walk-gate-$(date +%s)-$$"
mkdir -p "$run/worlds" "$run/home"
export TMPDIR
if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then
  echo "port $port is already in use" >&2
  exit 2
fi
case "${WALK_GATE_WORLD:-home}" in
  home) at=7781 ;;
  town) at=7787 ;;
  *) echo "WALK_GATE_WORLD: home or town" >&2; exit 2 ;;
esac

cargo build -q --release -p vox-host -p vox-client

VOX_WORLD_SECRET="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
export VOX_WORLD_SECRET
pids=()
cleanup() { for p in "${pids[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null || true; done; }
trap cleanup EXIT
./target/release/vox-host --listen "127.0.0.1:$port" --data "$run/worlds" \
  --world limbo@7780 --world home@7781 --world town@7787 --limbo :7780 --no-snapshots \
  --authoritative-moves off --shadow-walk on > "$run/host.log" 2>&1 &
host=$!
pids+=("$host")
for _ in $(seq 1 60); do
  kill -0 "$host" 2>/dev/null || { tail -n 20 "$run/host.log" >&2; exit 2; }
  curl -s -f "http://127.0.0.1:$port/healthz" > /dev/null && break
  sleep 0.5
done
curl -s -f "http://127.0.0.1:$port/healthz" > /dev/null || { echo "the host did not answer in 30 s: $run/host.log" >&2; exit 2; }

# the secret goes through a file descriptor, never on a command line
auth() { printf 'authorization: Bearer %s\n' "$VOX_WORLD_SECRET"; }
(
  while true; do
    curl -s -f -H @<(auth) "http://127.0.0.1:$port/api/host/stats" >> "$run/stats.jsonl" && echo >> "$run/stats.jsonl" || true
    sleep 3
  done
) &
poller=$!
pids+=("$poller")

env -u VOX_WORLD_SECRET ./target/release/vox-client --world "ws://127.0.0.1:$port/w/$at/ws" --name Walker \
  --data-dir "$run/home" "$@" > "$run/client.log" 2>&1 || echo "the client ended with an error: $run/client.log" >&2

# the last window is published up to 10 s after the walk ends; then the file must be still to be read
echo "reading the last stats (14 s)"
sleep 14
kill "$poller" 2>/dev/null || true
wait "$poller" 2>/dev/null || true
echo "stats: $run/stats.jsonl"
python3 - "$run/stats.jsonl" <<'PY'
import json, os, sys
worst, reseeds, dropped, seen, fixes, measured, pushed = 0.0, 0, 0, 0, 0, 0, 0
if os.path.exists(sys.argv[1]):
    last = {}
    for line in open(sys.argv[1]):
        try:
            worlds = json.loads(line)["worlds"]
        except ValueError:
            continue  # blank, or cut short when the reading stopped
        for w in worlds:
            now = (w["walk_diverge_max_m"], w["walk_diverge_avg_m"], w["walk_reseeds"], w["walk_dropped"], w["walk_corrections"], w["walk_measured"], w["walk_pushed"])
            # the same published window is read about three times: count it once
            if last.get(w["world"]) == now:
                continue
            last[w["world"]] = now
            fixes += w["walk_corrections"]
            measured += w["walk_measured"]
            pushed += w["walk_pushed"]
            if w["walk_diverge_max_m"] > 0:
                seen += 1
            worst = max(worst, w["walk_diverge_max_m"])
            reseeds = max(reseeds, w["walk_reseeds"])
            dropped = max(dropped, w["walk_dropped"])
print(f"walk_diverge_max_m {worst:.4f}  reseeds (most in a window) {reseeds}  corrections {fixes}  dropped commands {dropped}  windows with a difference {seen}  poses measured {measured}  pushed steps {pushed}")
if measured == 0 and reseeds == 0:
    print("nothing was measured: walk for at least 20 s and try again")
    sys.exit(2)
ok = worst < 0.05 and reseeds == 0
print("gate: " + ("passed (below 0.05 m)" if ok else "NOT passed (needs below 0.05 m and no reseed)"))
sys.exit(0 if ok else 1)
PY
