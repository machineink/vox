#!/usr/bin/env bash
# Load a local world with bots (bins/vox-bots) and print a table of what it costs.
#
#   tools/dev/loadtest.sh --players N --secs S [--spread-m M] [--view-radius-m M]
#   tools/dev/loadtest.sh --sweep "16 30 50 100" --secs S
#
# Each run starts a world in the bots' own process (a flat floor, --trust-moves rules), joins N
# guests, walks them and sends a pose at 30 Hz each, and prints one row every five seconds and a
# total row. --sweep runs each N in turn and prints the total rows together. The exit status is 0
# only if no bot was dropped (a Bye, a lost socket or a failed join) and the in-process world
# logged no warning. The release build is used.
# Logs and CSV files go in $TMPDIR (default ~/.cache/voxtmp): never /tmp.
set -euo pipefail
cd "$(dirname "$0")/../.."

players=50
secs=30
sweep=""
extra=()
while [ $# -gt 0 ]; do
  case "$1" in
    --players) players="${2:?--players needs a number}"; shift 2 ;;
    --secs) secs="${2:?--secs needs a number}"; shift 2 ;;
    --sweep) sweep="${2:?--sweep needs a quoted list, such as \"16 30 50\"}"; shift 2 ;;
    --spread-m|--view-radius-m) extra+=("$1" "${2:?$1 needs a number}"); shift 2 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done

TMPDIR="${TMPDIR:-$HOME/.cache/voxtmp}"
run="$TMPDIR/loadtest-$(date +%s)"
mkdir -p "$run"
echo "logs and CSV files: $run"
cargo build --release -p vox-bots
bin=target/release/vox-bots

if [ -z "$sweep" ]; then
  status=0
  "$bin" --bots "$players" --seconds "$secs" --csv "$run/bots-$players.csv" ${extra[@]+"${extra[@]}"} 2>&1 | tee "$run/bots-$players.log" || true
  # tee hides the bots' status; the log's last line says it
  grep -qx 'dropped: 0' "$run/bots-$players.log" || status=1
  exit "$status"
fi

status=0
table=""
for n in $sweep; do
  echo "== $n players =="
  "$bin" --bots "$n" --seconds "$secs" --csv "$run/bots-$n.csv" ${extra[@]+"${extra[@]}"} 2>&1 | tee "$run/bots-$n.log" || true
  grep -qx 'dropped: 0' "$run/bots-$n.log" || status=1
  table+="$(grep '^total' "$run/bots-$n.log" || echo "total (no result for $n players)")"$'\n'
done
echo
echo "== sweep: one total row per N =="
grep -h '^row ' "$run/bots-${sweep%% *}.log" || true
printf '%s' "$table"
exit "$status"
