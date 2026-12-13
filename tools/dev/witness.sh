#!/usr/bin/env bash
# Run a witness script (docs/design/witness.md, section 5) against local worlds, and print its exit code.
#
#   tools/dev/witness.sh [--directory] [--start <world>] <script.witness> [out-dir]
#
#   --start <world>  the client starts in this world (its id, such as atlas-home-5-35) instead of the
#                    default start. A script that starts there does not go through `home` first
#                    (witness.md section 5, "The command").
#
# Two modes:
#   default      Limbo, Home (the planet), the Islands, the Sea and Orbit in one vox-host with `--witnesses ghost` and no
#                directory. The witness joins as the guest "ghost". Physics only: no tickets, no
#                sign-in, so a fault in tickets, auth or waking a world cannot show here.
#   --directory  The same worlds behind a local vox-directory, with `--directory-key` and
#                `--directory-url`, and an account "ghost" that is a witness (`--witness ghost`). The
#                witness signs in and every crossing goes through a real wt1. ticket.
#
# The client opens a window (it needs a display and a GPU). Everything goes in $TMPDIR (default
# ~/.cache/voxtmp): never /tmp. Only the processes this script starts are stopped.
set -euo pipefail
cd "$(dirname "$0")/../.."

directory=0
world_path="/w/7784/ws"
while [ $# -gt 0 ] && [ "${1#--}" != "$1" ]; do
  case "$1" in
    --directory) directory=1; shift ;;
    --start)
      start="${2:?--start needs a world id, such as atlas-home-5-35}"
      # spelt out, not a- or A-z ranges, which a locale may collate; and no leading dash, so `--start --x` fails
      case "$start" in ""|-*|*[!abcdefghijklmnopqrstuvwxyz0-9-]*) echo "--start: a world id of lower-case letters, digits and dashes, not starting with a dash: $start" >&2; exit 2 ;; esac
      world_path="/w/$start/ws"; shift 2 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
script="${1:?usage: tools/dev/witness.sh [--directory] [--start <world>] <script.witness> [out-dir]}"
[ -f "$script" ] || { echo "no script at $script" >&2; exit 2; }
TMPDIR="${TMPDIR:-$HOME/.cache/voxtmp}"
run="$TMPDIR/witness-$(date +%s)"
out="${2:-$run/out}"
mkdir -p "$run/worlds" "$run/home" "$out"
export TMPDIR

HOST_PORT=7795
DIR_PORT=7796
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

cargo build -q --release -p vox-host -p vox-client -p vox-directory

# as production runs them (deploy/docker/host.args): every world but Limbo starts when asked for and
# stops when unused, so a crossing also tests waking the world there
worlds=(--world limbo@7780 --world home@7781 --world ember@7782 --world lumen@7785 --world moon@7786 --world sea@7783 --world orbit@7784 --limbo :7780 --no-snapshots
  --idle-stop 10 --keep limbo)
# WITNESS_HOST_FLAGS: extra world flags for the host, e.g. `--view-radius 32 --view-rings 0` so a client that draws in
# software is not sent more than it can take in before the script's next step
# shellcheck disable=SC2206
worlds+=(${WITNESS_HOST_FLAGS:-})
free "$HOST_PORT"

if [ "$directory" = 1 ]; then
  free "$DIR_PORT"
  dir_url="http://127.0.0.1:$DIR_PORT"
  # the worlds and the directory share a secret: without it a world asks for no tickets and the run
  # would cross without them (`vox-server` flags: "--directory-url without VOX_WORLD_SECRET")
  VOX_WORLD_SECRET="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
  export VOX_WORLD_SECRET
  dir_args=(--listen "127.0.0.1:$DIR_PORT" --db "$run/directory.db" --key "$run/directory.key"
    --world "limbo=Limbo=/w/7780/ws" --world "atlas-home-39-154=Home=/w/7781/ws" --world "atlas-ember-51-25=Ember=/w/7782/ws" --world "atlas-lumen-29-22=Lumen=/w/7785/ws" --world "atlas-moon-0-19=The Moon=/w/7786/ws" --world "sea=The Dark Sea=/w/7783/ws" --world "orbit=Orbit=/w/7784/ws"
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
  ./target/release/vox-host --listen "127.0.0.1:$HOST_PORT" --data "$run/worlds" "${worlds[@]}" \
    --directory-key "$run/directory.key.pub" --directory-url "$dir_url" > "$run/host.log" 2>&1 &
  pids+=($!)
  wait_port "$HOST_PORT" "${pids[-1]}" vox-host "$run/host.log"
  if grep -q "no directory address and world secret\|without VOX_WORLD_SECRET" "$run/host.log"; then
    echo "the worlds run without the directory secret: no tickets" >&2
    exit 2
  fi
  client=(--directory "$dir_url" --witness-login ghost)
  export VOX_WITNESS_PASSWORD="$password"
else
  ./target/release/vox-host --listen "127.0.0.1:$HOST_PORT" --data "$run/worlds" "${worlds[@]}" \
    --witnesses ghost > "$run/host.log" 2>&1 &
  pids+=($!)
  wait_port "$HOST_PORT" "${pids[-1]}" vox-host "$run/host.log"
  client=(--name ghost)
fi

code=0
# WITNESS_CLIENT_FLAGS: extra client flags, e.g. `--quality low` for a machine that draws in software
# (its frames are slow, and so is taking in what the world sends)
# shellcheck disable=SC2086
./target/release/vox-client --witness "${client[@]}" ${WITNESS_CLIENT_FLAGS:-} --data-dir "$run/home" \
  --world "ws://127.0.0.1:$HOST_PORT$world_path" --script "$script" --out "$out" > "$run/client.log" 2>&1 || code=$?
unset VOX_WITNESS_PASSWORD VOX_WORLD_SECRET
echo "witness.log: $out/witness.log"
tail -n 3 "$out/witness.log" 2>/dev/null || true
echo "exit $code"
exit "$code"
