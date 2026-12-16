#!/usr/bin/env bash
# Run a witness script against the worlds split over two shards (docs/design/crossings-and-shards.md,
# section 6): a local vox-directory, two vox-hosts (`--shard 0|1 --shards 2 --shard-region R`) and
# tools/dev/shard_proxy.ts in front, which routes /w/<id>/... by shard.ts as the edge Worker does. The
# witness client talks only to the proxy, so a crossing between tiles on different shards goes through
# the proxy to the other host.
#
#   tools/dev/shards.sh [--region R] <script.witness> [out-dir]
#
#   --region R   tiles on a side of a shard region (default 8). With 2 shards, atlas-home-39-154 (the
#                landing tile, always shard 0) and atlas-home-40-154 (edge-run's east neighbour) are on
#                different shards for R = 8 and not for 1, 2, 4 or 16; the script prints which shard each
#                is on and says so when they share one.
#
# Like witness.sh --directory the client opens a window: run it under `xvfb-run -a -s "-screen 0 1280x720x24"`
# without a display, with WITNESS_CLIENT_FLAGS="--quality low" for software drawing. Everything goes in
# $TMPDIR (default ~/.cache/voxtmp): never /tmp. Only the processes this script starts are stopped.
set -euo pipefail
cd "$(dirname "$0")/../.."

region=8
while [ $# -gt 0 ] && [ "${1#--}" != "$1" ]; do
  case "$1" in
    --region)
      region="${2:?--region needs a number}"
      case "$region" in ""|*[!0-9]*) echo "--region: a whole number: $region" >&2; exit 2 ;; esac
      shift 2 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
script="${1:?usage: tools/dev/shards.sh [--region R] <script.witness> [out-dir]}"
[ -f "$script" ] || { echo "no script at $script" >&2; exit 2; }
TMPDIR="${TMPDIR:-$HOME/.cache/voxtmp}"
run="$TMPDIR/shards-$(date +%s)"
out="${2:-$run/out}"
mkdir -p "$run/worlds0" "$run/worlds1" "$run/home" "$out"
export TMPDIR

SHARDS=2
DIR_PORT=7796
HOST0_PORT=7797
HOST1_PORT=7798
PROXY_PORT=7799
pids=()
cleanup() {
  for p in "${pids[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null || true; done
}
trap cleanup EXIT

free() {
  if (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; then
    echo "127.0.0.1:$1 is already taken by another process: stop it first" >&2
    exit 2
  fi
}

# waits for our process to listen on a port; fails if it ends first
wait_port() {
  local port="$1" pid="$2" name="$3" log="$4"
  for _ in $(seq 1 120); do
    kill -0 "$pid" 2>/dev/null || { tail -n 20 "$log" >&2; echo "$name stopped before it listened" >&2; exit 2; }
    if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then return 0; fi
    sleep 0.5
  done
  echo "$name did not listen on $port in 60 s" >&2
  exit 2
}

# which shard each tile of the edge-run crossing is on, by the Worker's own function
shard_of() {
  bun -e 'import { shardOf } from "./apps/edge/src/shard"; console.log(shardOf(process.argv[1], Number(process.argv[2]), Number(process.argv[3])));' "$1" "$SHARDS" "$region"
}
west=$(shard_of atlas-home-39-154)
east=$(shard_of atlas-home-40-154)
echo "shards: $SHARDS, region $region: atlas-home-39-154 is on shard $west, atlas-home-40-154 on shard $east"
[ "$west" != "$east" ] || echo "note: both tiles are on one shard, so edge-run's crossing does not cross shards" >&2

for port in "$DIR_PORT" "$HOST0_PORT" "$HOST1_PORT" "$PROXY_PORT"; do free "$port"; done
cargo build -q --release -p vox-host -p vox-client -p vox-directory

# the same worlds as witness.sh; every host lists them all and makes only those of its shard
worlds=(--world limbo@7780 --world home@7781 --world ember@7782 --world lumen@7785 --world moon@7786 --world town@7787 --world sea@7783 --world orbit@7784 --limbo :7780 --no-snapshots
  --idle-stop 10 --keep limbo)
# shellcheck disable=SC2206
worlds+=(${WITNESS_HOST_FLAGS:-})

dir_url="http://127.0.0.1:$DIR_PORT"
proxy_url="http://127.0.0.1:$PROXY_PORT"
# the worlds and the directory share a secret (witness.sh: without it a world asks for no tickets)
VOX_WORLD_SECRET="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
export VOX_WORLD_SECRET
dir_args=(--listen "127.0.0.1:$DIR_PORT" --db "$run/directory.db" --key "$run/directory.key"
  --instances-at "http://127.0.0.1:$HOST0_PORT"
  --world "limbo=Limbo=/w/7780/ws" --world "atlas-home-39-154=Home=/w/7781/ws" --world "atlas-ember-51-25=Ember=/w/7782/ws" --world "atlas-lumen-29-22=Lumen=/w/7785/ws" --world "atlas-moon-0-19=The Moon=/w/7786/ws" --world "town=Generated Town=/w/7787/ws" --world "sea=The Dark Sea=/w/7783/ws" --world "orbit=Orbit=/w/7784/ws"
  --atlas home=200x200 --atlas ember=100x100 --atlas lumen=100x100 --atlas moon=40x40)
# first start: make the account (a witness must exist before --witness names it)
./target/release/vox-directory "${dir_args[@]}" > "$run/directory.log" 2>&1 &
pids+=($!)
wait_port "$DIR_PORT" "${pids[-1]}" vox-directory "$run/directory.log"
password="witness-$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')"
jar="$run/jar"
curl -s -f -c "$jar" -H 'content-type: application/json' \
  -d "{\"name\":\"ghost\",\"password\":\"$password\"}" "$dir_url/api/signup" > /dev/null
curl -s -f -b "$jar" -X PUT -H 'content-type: application/json' \
  -d '{"model":"models/blue.glb","wear":[]}' "$dir_url/api/character" > /dev/null
kill "${pids[-1]}"; wait "${pids[-1]}" 2>/dev/null || true
# second start: ghost is a witness
./target/release/vox-directory "${dir_args[@]}" --witness ghost >> "$run/directory.log" 2>&1 &
pids+=($!)
wait_port "$DIR_PORT" "${pids[-1]}" vox-directory "$run/directory.log"

for n in 0 1; do
  port="HOST${n}_PORT"; port="${!port}"
  ./target/release/vox-host --listen "127.0.0.1:$port" --data "$run/worlds$n" "${worlds[@]}" \
    --shard "$n" --shards "$SHARDS" --shard-region "$region" --shard-warm "$proxy_url" \
    --directory-key "$run/directory.key.pub" --directory-url "$dir_url" > "$run/host$n.log" 2>&1 &
  pids+=($!)
  wait_port "$port" "${pids[-1]}" "vox-host $n" "$run/host$n.log"
  if grep -q "no directory address and world secret\|without VOX_WORLD_SECRET" "$run/host$n.log"; then
    echo "the worlds of shard $n run without the directory secret: no tickets" >&2
    exit 2
  fi
done

bun tools/dev/shard_proxy.ts --listen "$PROXY_PORT" --directory "$dir_url" \
  --shards "http://127.0.0.1:$HOST0_PORT,http://127.0.0.1:$HOST1_PORT" --region "$region" > "$run/proxy.log" 2>&1 &
pids+=($!)
wait_port "$PROXY_PORT" "${pids[-1]}" shard_proxy "$run/proxy.log"

export VOX_WITNESS_PASSWORD="$password"
code=0
# shellcheck disable=SC2086
./target/release/vox-client --witness --directory "$proxy_url" --witness-login ghost ${WITNESS_CLIENT_FLAGS:-} --data-dir "$run/home" \
  --world "ws://127.0.0.1:$PROXY_PORT/w/7784/ws" --script "$script" --out "$out" > "$run/client.log" 2>&1 || code=$?
unset VOX_WITNESS_PASSWORD VOX_WORLD_SECRET
echo "logs: $run/{client,host0,host1,proxy,directory}.log"
echo "witness.log: $out/witness.log"
tail -n 3 "$out/witness.log" 2>/dev/null || true
echo "exit $code"
exit "$code"
