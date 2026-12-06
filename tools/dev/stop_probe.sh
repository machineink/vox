#!/usr/bin/env bash
# Does a world save when the whole container is stopped?
#
# A container runtime (Cloudflare's, Docker's) signals every process it holds at once, and
# deploy/docker/vox-supervise forwards a SIGTERM of its own, so each server is signalled more than
# once and the reader of its log is signalled too. This runs vox-supervise the way the container
# does, signals the whole process group, and checks that the world was written: the database grows
# and the log holds "saving…". Needs no R2 and no network (container_probe.sh covers those).
#
#   cargo build --release -p vox-directory -p vox-host && tools/dev/stop_probe.sh
#
# Prints PASS or FAIL. Ports 17701 and 17791.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
for b in vox-directory vox-host; do
  [ -x "$ROOT/target/release/$b" ] || { echo "build first: cargo build --release -p vox-directory -p vox-host"; exit 1; }
done

WORK="$(mktemp -d)"
trap 'pkill -f "$WORK/bin/vox" 2>/dev/null; rm -rf "$WORK"' EXIT
mkdir -p "$WORK/bin" "$WORK/etc"
for b in vox-directory vox-host; do cp "$ROOT/target/release/$b" "$WORK/bin/$b"; done
printf -- '--listen\n127.0.0.1:17701\n--db\n%s/dir.db\n--key\n%s/directory.key\n' "$WORK" "$WORK" > "$WORK/etc/directory.args"
printf -- '--listen\n127.0.0.1:17791\n--data\n%s\n--world\nlimbo@7780\n--limbo\n:7780\n--editors-all\n' "$WORK" > "$WORK/etc/host.args"

# its own session, so the signal below reaches only it
setsid env VOX_DATA="$WORK" VOX_ETC="$WORK/etc" VOX_BIN="$WORK/bin" \
  bash "$ROOT/deploy/docker/vox-supervise" > "$WORK/out.log" 2>&1 &

for _ in $(seq 60); do
  grep -q "vox-host: started" "$WORK/out.log" 2>/dev/null && break
  sleep 1
done
host=$(pgrep -f "$WORK/bin/vox-host" | head -1)
if [ -z "$host" ]; then echo "FAIL: vox-host never started"; tail -5 "$WORK/out.log"; exit 1; fi
group=$(ps -o pgid= -p "$host" | tr -d ' ')
mine=$(ps -o pgid= -p $$ | tr -d ' ')
if [ -z "$group" ] || [ "$group" = "$mine" ]; then echo "FAIL: can't tell the servers' process group apart from this script's"; exit 1; fi
before=$(stat -c%s "$WORK/limbo.db" 2>/dev/null || echo 0)

# the stop, as the runtime gives it: every process in the group at once
kill -TERM -"$group"
for _ in $(seq 30); do
  pgrep -f "$WORK/bin/vox-host" > /dev/null || break
  sleep 1
done

after=$(stat -c%s "$WORK/limbo.db" 2>/dev/null || echo 0)
saved=$(grep -c 'saving' "$WORK/out.log")
logged=$(grep -c 'saving' "$WORK/logs/supervise.log" 2>/dev/null || echo 0)
echo "limbo.db $before -> $after bytes; \"saving…\" on stderr: $saved, in supervise.log: $logged"
if [ "$after" -gt "$before" ] && [ "$saved" -ge 1 ] && [ "$logged" -ge 1 ]; then
  echo PASS
  exit 0
fi
echo "FAIL: the world was not saved when the container was stopped"
tail -5 "$WORK/out.log"
exit 1
