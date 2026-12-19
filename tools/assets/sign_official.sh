#!/usr/bin/env bash
# Builds the official vox pack, signs it with your key file, checks it, and prints what is left to do.
# Owner-run (signed-packs.md, R6.2): the key never leaves your machine and never belongs in git.
#
# Usage: tools/assets/sign_official.sh --key <key file> [--version <n>]
#   --key      the official key's file (32-byte seed in hex; `vox-pack keygen` makes one)
#   --version  the pack's version (default: the committed signed pack's version plus one)
#
# What it does: tools/assets/pack_official.sh with the official public key, `vox-pack sign`, copies the
# result to data/packs/vox.signed, `vox-pack verify --official` against build/packs/vox, and writes the
# new pack id into bins/vox-client/src/lib.rs (OFFICIAL_VOX_PACK). It uploads nothing: the upload
# commands are printed by `vox-pack upload --dry-run` and are yours to run.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

key=""
version=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --key) key="${2:?--key needs a file}"; shift 2 ;;
    --version) version="${2:?--version needs a number}"; shift 2 ;;
    -h | --help) sed -n '2,/^set -euo/p' "$0" | sed '$d'; exit 0 ;;
    *) echo "error: unknown argument $1" >&2; exit 1 ;;
  esac
done
[[ -n "$key" && -f "$key" ]] || { echo "error: --key <key file> is needed" >&2; exit 1; }

pack() { cargo run -q --locked -p vox-pack -- "$@"; }
public="$(pack list data/packs/vox.signed | awk '$1 == "publisher" { print $2 }')"
current="$(pack list data/packs/vox.signed | awk '$1 == "pack" { print $4 }')"
version="${version:-$((current + 1))}"

bash tools/assets/pack_official.sh --publisher "$public" --version "$version"
pack sign build/packs/vox.manifest --key "$key"
cp build/packs/vox.manifest.signed data/packs/vox.signed
pack verify --official data/packs/vox.signed build/packs/vox
id="$(pack list data/packs/vox.signed | awk '$1 == "id" { print $2 }')"
sed -i -E "s/(const OFFICIAL_VOX_PACK: &str = \")[0-9a-f]{64}(\";)/\1${id}\2/" bins/vox-client/src/lib.rs
grep -n "const OFFICIAL_VOX_PACK" bins/vox-client/src/lib.rs

echo
echo "Signed vox pack version $version, id $id."
echo "Next: run the upload commands below, then commit data/packs/vox.signed and bins/vox-client/src/lib.rs."
pack upload data/packs/vox.signed build/packs/vox --dry-run
