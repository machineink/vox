#!/usr/bin/env bash
# Run the M1 acceptance (a quest walked as a player) on a local rig, and print the client's exit code.
#
#   tools/dev/m1_accept.sh <script.witness> [out-dir]
#   tools/dev/m1_accept.sh --check
#
# The rig is witness.sh --directory's, with the changes a player's run needs (docs/design/witness.md,
# "Player mode"):
#   - the account is a player, "hero", with a character, not a witness; it has no party, so the
#     directory runs with --solo-dungeons (a party of one when it enters a dungeon);
#   - vox-host runs with --instances (as deploy/docker/host.args), so a portal to `dungeon:generated`
#     leads to a private copy, and with --trust-moves, because a player's `goto` is checked by the
#     server's move rules unless the world (and so its instances, which share the host's flags) trusts moves;
#   - vox-host also runs with --solo-dungeons, so a dungeon doorway shows open to a lone player;
#   - the directory runs with --instances-at the host and --instances-per-hour 30, so running the
#     script again inside one hour does not hit the default cap of 3 copies.
# The client runs as `--play-login hero`: it signs in with the password in VOX_PLAY_PASSWORD, which this
# script makes fresh each run, gives to the client only, and never writes to a log.
#
# --check needs no display and no script: it builds, starts the directory and the host, makes the
# account, writes one quest row through the world API (PUT /api/world/quests, with the world secret),
# reads it back, and prints `m1 rig: ok` (exit 0) or says what failed (exit 1 or 2).
#
# The full run opens a window (it needs a display and a GPU). Everything goes in $TMPDIR (default
# ~/.cache/voxtmp): never /tmp, and never the repository's own *.db or directory.key files. Only the
# processes this script starts are stopped.
set -euo pipefail
# paths given from elsewhere are resolved before moving to the repository root
for i in 1 2; do
  a="${!i:-}"; if [ -n "$a" ] && [ "$a" != "--check" ]; then set -- "${@:1:i-1}" "$(realpath -m -- "$a")" "${@:i+1}"; fi
done
cd "$(dirname "$0")/../.."

check=0
if [ "${1:-}" = "--check" ]; then
  check=1
  shift
fi
if [ "$check" = 0 ]; then
  script="${1:?usage: tools/dev/m1_accept.sh <script.witness> [out-dir]   |   tools/dev/m1_accept.sh --check}"
  [ -f "$script" ] || { echo "no script at $script" >&2; exit 2; }
fi
[ $# -le 2 ] || { echo "too many arguments" >&2; exit 2; }
TMPDIR="${TMPDIR:-$HOME/.cache/voxtmp}"
run="$TMPDIR/m1-$(date +%s)-$$"
out="${2:-$run/out}"
mkdir -p "$run/worlds" "$run/home" "$out"
export TMPDIR

# ports no other dev script uses (witness.sh has 7795/7796, shards.sh 7797/7798, screenshots.sh 7798)
HOST_PORT=7893
DIR_PORT=7894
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

free "$HOST_PORT"
free "$DIR_PORT"
if [ "$check" = 1 ]; then
  cargo build -q --release -p vox-host -p vox-directory
else
  cargo build -q --release -p vox-host -p vox-client -p vox-directory
fi

# the worlds as witness.sh runs them (as production does: every world but Limbo starts when asked for
# and stops when unused)
worlds=(--world limbo@7780 --world home@7781 --world ember@7782 --world lumen@7785 --world moon@7786 --world sea@7783 --world orbit@7784 --limbo :7780 --no-snapshots
  --idle-stop 10 --keep limbo)
# WITNESS_HOST_FLAGS: extra world flags for the host, as for witness.sh
# shellcheck disable=SC2206
worlds+=(${WITNESS_HOST_FLAGS:-})

dir_url="http://127.0.0.1:$DIR_PORT"
# the worlds and the directory share a secret: without it a world asks for no tickets (witness.sh)
VOX_WORLD_SECRET="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
export VOX_WORLD_SECRET
dir_args=(--listen "127.0.0.1:$DIR_PORT" --db "$run/directory.db" --key "$run/directory.key"
  --instances-at "http://127.0.0.1:$HOST_PORT" --solo-dungeons --instances-per-hour 30
  --world "limbo=Limbo=/w/7780/ws" --world "atlas-home-39-154=Home=/w/7781/ws" --world "atlas-ember-51-25=Ember=/w/7782/ws" --world "atlas-lumen-29-22=Lumen=/w/7785/ws" --world "atlas-moon-0-19=The Moon=/w/7786/ws" --world "sea=The Dark Sea=/w/7783/ws" --world "orbit=Orbit=/w/7784/ws"
  --atlas home=200x200 --atlas ember=100x100 --atlas lumen=100x100 --atlas moon=40x40)
./target/release/vox-directory "${dir_args[@]}" > "$run/directory.log" 2>&1 &
pids+=($!)
wait_port "$DIR_PORT" "${pids[-1]}" vox-directory "$run/directory.log"

# the player: a fresh password each run, sent to the directory only (on stdin, so not in a process list)
password="m1-$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')"
jar="$run/jar"
printf '{"name":"hero","password":"%s"}' "$password" |
  curl -s -f -c "$jar" -H 'content-type: application/json' -d @- "$dir_url/api/signup" > /dev/null
curl -s -f -b "$jar" -X PUT -H 'content-type: application/json' \
  -d '{"model":"models/blue.glb","wear":[]}' "$dir_url/api/character" > /dev/null
# the session cookie is a credential: nothing needs it after the character is made
rm -f "$jar"

# --instances with no folder uses the dungeons' world folders (data/worlds/dungeons)
./target/release/vox-host --listen "127.0.0.1:$HOST_PORT" --data "$run/worlds" "${worlds[@]}" \
  --instances --trust-moves --solo-dungeons \
  --directory-key "$run/directory.key.pub" --directory-url "$dir_url" > "$run/host.log" 2>&1 &
pids+=($!)
wait_port "$HOST_PORT" "${pids[-1]}" vox-host "$run/host.log"
if grep -q "no directory address and world secret\|without VOX_WORLD_SECRET" "$run/host.log"; then
  echo "the worlds run without the directory secret: no tickets" >&2
  exit 2
fi

if [ "$check" = 1 ]; then
  # hero is the first account in a fresh database, so its id is 1; the read below fails (404) if not
  # the header comes from a builtin through a file descriptor, so the secret is never on a command line
  auth() { printf 'authorization: Bearer %s\n' "$VOX_WORLD_SECRET"; }
  quest="$dir_url/api/world/quests"
  put=$(curl -s -f -X PUT -H @<(auth) -H 'content-type: application/json' \
    -d '{"account":1,"quest":"m1_check","state":{"step":1},"expect":0}' "$quest") || { echo "m1 rig: PUT $quest failed" >&2; exit 1; }
  case "$put" in *'"version":1'*) ;; *) echo "m1 rig: unexpected answer to PUT: $put" >&2; exit 1 ;; esac
  got=$(curl -s -f -H @<(auth) "$quest?account=1") || { echo "m1 rig: GET $quest failed" >&2; exit 1; }
  case "$got" in
    *'"quest":"m1_check"'*'"step":1'*) ;;
    *) echo "m1 rig: the row did not read back: $got" >&2; exit 1 ;;
  esac
  echo "host log: $run/host.log"
  echo "directory log: $run/directory.log"
  echo "m1 rig: ok"
  exit 0
fi

code=0
# WITNESS_CLIENT_FLAGS: extra client flags, as for witness.sh (e.g. `--quality low`)
# shellcheck disable=SC2086
# (the password in the environment, not among `env`'s arguments, which a process list shows)
VOX_PLAY_PASSWORD="$password" env -u VOX_WORLD_SECRET ./target/release/vox-client --play-login hero --directory "$dir_url" \
  ${WITNESS_CLIENT_FLAGS:-} --data-dir "$run/home" \
  --world "ws://127.0.0.1:$HOST_PORT/w/atlas-home-39-154/ws" --script "$script" --out "$out" > "$run/client.log" 2>&1 || code=$?
echo "witness.log: $out/witness.log"
tail -n 3 "$out/witness.log" 2>/dev/null || true
echo "host log: $run/host.log"
echo "directory log: $run/directory.log"
echo "client log: $run/client.log"
echo "exit $code"
exit "$code"
