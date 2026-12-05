#!/usr/bin/env bash
# The determinism check for the planet generator (`vox_core::planet`, docs/design/planet.md): the
# same seed and size must give the same seven hashes in WebAssembly as natively, or a browser
# client would draw a different planet from the server's.
#
#   tools/dev/wasm_golden.sh          exit 0 when the seven hashes match, 1 otherwise
#
# It builds `planet_golden_wasm` (a cdylib with no imports) for wasm32-unknown-unknown, prints the
# hashes that `planet_golden_native` gives, and calls the wasm's `golden(0..7)` from node. Needs the
# wasm32 target (`rustup target add wasm32-unknown-unknown`) and node on the PATH.
set -euo pipefail
cd "$(dirname "$0")/../.."
# cargo installs here, which isn't always on PATH
export PATH="$HOME/.cargo/bin:$PATH"

command -v node >/dev/null || { echo "wasm_golden: needs node on the PATH" >&2; exit 1; }

cargo build --release -p vox-core --example planet_golden_wasm --target wasm32-unknown-unknown
wasm="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/examples/planet_golden_wasm.wasm"
native="$(cargo run --release -q -p vox-core --example planet_golden_native)"

# The module must need no imports: an empty import object is then the whole of its environment.
read -r -d '' js <<'JS' || true
const fs = require('fs');
const module = new WebAssembly.Module(fs.readFileSync(process.env.WASM));
const imports = WebAssembly.Module.imports(module);
if (imports.length > 0) {
  console.error('planet_golden_wasm imports ' + imports.map(i => i.module + '.' + i.name).join(', ') +
    '; this check gives it none');
  process.exit(1);
}
const { golden } = new WebAssembly.Instance(module, {}).exports;
if (typeof golden !== 'function') {
  console.error('planet_golden_wasm does not export golden');
  process.exit(1);
}
for (let i = 0; i < 7; i++) {
  console.log(BigInt.asUintN(64, golden(i)).toString(16).padStart(16, '0'));
}
JS
wasm_hashes="$(WASM="$wasm" node -e "$js")"

labels=(continent map climate column sky water chunks)
fail=0
echo "hash       native            wasm"
for i in 0 1 2 3 4 5 6; do
  n="$(sed -n "$((i + 1))p" <<<"$native")"
  w="$(sed -n "$((i + 1))p" <<<"$wasm_hashes")"
  if [ -n "$n" ] && [ "$n" = "$w" ]; then
    mark=same
  else
    mark=DIFFERENT
    fail=1
  fi
  printf '%-10s %s  %s  %s\n' "${labels[$i]}" "$n" "$w" "$mark"
done

if [ "$fail" -ne 0 ]; then
  echo "wasm_golden: the wasm and native hashes differ" >&2
  exit 1
fi
echo "wasm_golden: all seven hashes match"
