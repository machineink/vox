#!/usr/bin/env bash
# The README's pictures: each world from a set view, drawn by the real client (no HUD), one
# PNG per shot into docs/screenshots/, which the README shows. Run it when the look of the game
# has changed, then commit the pictures with the change, so the README keeps up.
#
# Usage: tools/dev/screenshots.sh [out folder, docs/screenshots] [shot names...]
#   e.g. tools/dev/screenshots.sh docs/screenshots sea      (just the sea)
#
# Each shot is a fresh world (a scratch database, thrown away), the client's screenshot mode
# (bins/vox-client/src/lib.rs, `screenshot`) and the control page's `world:` commands for the
# view. Hand-built worlds run on their own vox-server from their level file; the planet (home),
# Limbo and the station run together on one vox-host from their world folders (data/worlds/), the
# way vox.fail runs them, so doorways and the fall between them work. Host shots keep the hour
# at VOX_TIME (default 11), since the planet's own clock follows the wall clock. Without a GPU, run it under Mesa's software Vulkan the way
# the visual tests do (see .github/workflows/visual.yml).
set -euo pipefail
cd "$(dirname "$0")/../.."

out="${1:-docs/screenshots}"
shift || true
want=" $* "

# name | level, or host:<port> for a world of the host | seconds after the world is drawn |
# commands, `;` between them
shots=(
  "gate|host:7784|4|goto:0:0:-6;look:0:-4"                 # the Planet Gate: Lanternford on its far side
  "sea|sea|3|time:20.5"                                    # the pier's fires over the swell
  "islands|islands|3|look:90:-5"                           # a doorway among the floating islands
  "above|host:7781|10|camera:diablo;zoom:16"               # Lantern Square from above, the view the game starts in
  "city|host:7781|20|camera:behind;zoom:9;look:160:-5"     # a character in Lantern Square, on the planet
  # Lanternford from above the square (x 40: the way up does not cross the Station Gate at x -8..8)
  "home|host:7781|45|fly:on;goto:40:100:250;look:10:-15"
  "orbit|host:7784|4|goto:0:-400:0;look:0:-30"             # the planet from just below the station
  "fall|host:7784|4|goto:0:-31800:0;look:0:-20"            # 2 km above home, falling from the station
  "limbo|host:7780|3|look:0:-10"                           # Limbo, where you wait to spawn
  "villager|host:7781|25|fly:on;goto:440.5:23:318;look:0:-10" # Bryn the baker behind the counter on Copper Street
)

# SHOTS (one shot a line, in the same form) replaces the list: for trying out views
if [[ -n "${SHOTS:-}" ]]; then
  mapfile -t shots <<<"$SHOTS"
fi

cargo build --release -p vox-server -p vox-host -p vox-client
mkdir -p "$out"
scratch="$(mktemp -d)"
host=""
trap '[[ -n "$host" ]] && kill -INT "$host" 2>/dev/null; rm -rf "$scratch"' EXIT

# one vox-host for every host shot, started when the first one is wanted
host_port=7798
start_host() {
  [[ -n "$host" ]] && return
  mkdir -p "$scratch/host"
  ./target/release/vox-host --listen "127.0.0.1:$host_port" --data "$scratch/host" --no-snapshots --trust-moves \
    --limbo :7780 --world limbo@7780 --world home@7781 --world orbit@7784 >"$scratch/host.log" 2>&1 &
  host=$!
  sleep 3
}

port=7799
for shot in "${shots[@]}"; do
  IFS='|' read -r name level after cmds <<<"$shot"
  if [[ "$want" != "  " && "$want" != *" $name "* ]]; then
    continue
  fi
  server=""
  if [[ "$level" == host:* ]]; then
    start_host
    url="ws://127.0.0.1:$host_port/w/${level#host:}/ws"
  else
    port=$((port + 1))
    ./target/release/vox-server --listen "127.0.0.1:$port" --name "$level" --db "$scratch/$name.db" \
      --seed "data/levels/$level.json" --no-snapshots --trust-moves >"$scratch/$name.server.log" 2>&1 &
    server=$!
    sleep 1
    url="ws://127.0.0.1:$port/ws"
  fi
  echo "shot $name ($level)"
  if ! VOX_TIME="${VOX_TIME:-11}" VOX_SCREENSHOT="$out/$name.png" VOX_SCREENSHOT_AFTER="$after" VOX_SCREENSHOT_DO="$cmds" VOX_SCREENSHOT_CLEAN=1 VOX_SCREENSHOT_SIZE=960x540 \
    timeout 600 ./target/release/vox-client --world "$url" --name Visitor --no-intro >"$scratch/$name.client.log" 2>&1; then
    echo "  the client failed; its last lines:" >&2
    tail -n 20 "$scratch/$name.client.log" >&2
  fi
  if [[ -n "$server" ]]; then
    kill -INT "$server" 2>/dev/null || true
    wait "$server" 2>/dev/null || true
  fi
  [[ -s "$out/$name.png" ]] && echo "  $out/$name.png" || echo "  no picture for $name" >&2
done
