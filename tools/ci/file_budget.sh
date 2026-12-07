#!/usr/bin/env bash
# The file-size ratchet (G2, docs/design/modularization.md): a Rust source file that is not a test
# file may hold at most 1,200 lines. The files already over it are listed, with their size then,
# in tools/ci/file_budget.txt; each may shrink but never grow. A listed file that is back under the
# limit should leave the list (the script says so).
#
#   tools/ci/file_budget.sh               check the tree
#   tools/ci/file_budget.sh --self-test   check the rules on made-up sizes, no tree
set -euo pipefail
cd "$(dirname "$0")/../.."

LIMIT=1200
LIST=tools/ci/file_budget.txt

# judge <path> <lines> <allowed or empty>: prints a problem and returns 1, or returns 0
judge() {
  local path=$1 lines=$2 allowed=$3
  if [ -z "$allowed" ]; then
    if [ "$lines" -gt "$LIMIT" ]; then
      echo "$path: $lines lines, over the $LIMIT-line budget (split it; see docs/design/modularization.md)"
      return 1
    fi
  elif [ "$lines" -gt "$allowed" ]; then
    echo "$path: $lines lines, grown past its listed $allowed (it may only shrink)"
    return 1
  elif [ "$lines" -le "$LIMIT" ]; then
    echo "note: $path is $lines lines, under the budget now: take it off $LIST"
  fi
  return 0
}

if [ "${1:-}" = "--self-test" ]; then
  fail=0
  judge new.rs 1200 "" > /dev/null || { echo "self-test: 1200 lines should pass"; fail=1; }
  judge new.rs 1201 "" > /dev/null && { echo "self-test: 1201 new lines should fail"; fail=1; }
  judge old.rs 3000 3000 > /dev/null || { echo "self-test: a listed file at its size should pass"; fail=1; }
  judge old.rs 3001 3000 > /dev/null && { echo "self-test: a listed file that grew should fail"; fail=1; }
  [ "$(judge old.rs 900 3000)" != "" ] || { echo "self-test: a shrunk file should be noted"; fail=1; }
  [ "$fail" = 0 ] && echo "file_budget self-test: ok"
  exit "$fail"
fi

declare -A allowed
while read -r path size; do
  [ -n "$path" ] && allowed[$path]=$size
done < "$LIST"

bad=0
while IFS= read -r f; do
  lines=$(wc -l < "$f")
  judge "$f" "$lines" "${allowed[$f]:-}" || bad=1
done < <(find bins crates -name '*.rs' -not -path '*/target/*' -not -path '*/tests/*' \
  -not -path 'bins/vox-launcher/*' -not -name 'tests.rs' -not -name '*_tests.rs' | sort)

if [ "$bad" = 0 ]; then
  echo "file budget: ok (limit $LIMIT lines; ${#allowed[@]} files listed above it)"
fi
exit "$bad"
