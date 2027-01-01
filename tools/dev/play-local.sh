#!/usr/bin/env bash
# Run Limbo, Home, the islands, the dark sea and orbit locally, all in one vox-host (guests allowed, so
# portals work), and join Limbo with the desktop client. Home is the planet: its landing tile is Lanternford's
# place, and its port 7781 leads there, so the levels' portals to :7781 still arrive on the planet.
# --editors-all: local worlds accept edits from guests (no directory, so nobody is asked about editor
# rights). Never run a directory-backed world with it; the world refuses that combination.
# This script serves no site, so the /edit page is not started here.
# Worlds are saved in local-worlds/ (their *.db files, and Home's tiles in local-worlds/atlas-home/).
# Local worlds grant views of up to 256 m (--view-radius); the client asks for what its profile draws:
# 128 m on the desktop profile, 192 m with --detail high (a machine with cores and a GPU to spare).
# Usage: tools/dev/play-local.sh [client args...]   e.g. --name Sam --model models/dog.glb --detail high
set -euo pipefail
cd "$(dirname "$0")/../.."

port=7790
if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then
  echo "port $port is already in use (a leftover vox-host? try: pkill vox-host)" >&2
  exit 1
fi

cargo build --release -p vox-host -p vox-client

mkdir -p local-worlds
# every world's id has its old port as an alias (/w/7780/ws is Limbo, /w/7781/ws is Home)
./target/release/vox-host --listen "127.0.0.1:$port" --data local-worlds \
  --world limbo@7780 --world home@7781 --world ember@7782 --world lumen@7785 --world moon@7786 --world town@7787 --world sea@7783 --world orbit@7784 \
  --limbo :7780 --editors-all --view-radius 256 &
pid=$!
trap 'kill -INT "$pid" 2>/dev/null; wait "$pid" 2>/dev/null || true' EXIT
sleep 1

# your --name wins: the client takes the first one it sees
name=()
[[ " $* " == *" --name "* ]] || name=(--name "${USER:-Guest}")
./target/release/vox-client --world "ws://127.0.0.1:$port/w/7780/ws" "$@" "${name[@]}"
