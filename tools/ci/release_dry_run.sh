#!/usr/bin/env bash
# The release packaging's dry run, with no build: what the docs job of .github/workflows/ci.yml
# runs. It stages fake programs with the repository's real assets and data the way the release
# workflows do (tools/release/stage.sh and deploy/steam/stage.sh), packs each twice with
# tools/release/pack.py and checks the bytes match, unpacks one and checks it against its
# manifest, and checks SHA256SUMS with sha256sum -c. Signs and uploads nothing.
#
# Needs bash, python3 3.12+, GNU coreutils and sha256sum.
set -euo pipefail
cd "$(dirname "$0")/../.."

fail() { echo "release_dry_run: $*" >&2; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export SOURCE_DATE_EPOCH="$(git log -1 --format=%ct 2>/dev/null || echo 946684800)"
pack() { python3 tools/release/pack.py "$@"; }

# fake programs and a fake built site
mkdir -p "$tmp/bins" "$tmp/site"
for p in vox-directory vox-server vox-host vox-relay vox_stream vox-client; do echo "fake $p" > "$tmp/bins/$p"; done
echo "<!doctype html>" > "$tmp/site/index.html"

tools/release/stage.sh stream "$tmp/bins/vox_stream" "$tmp/stage/stream" >/dev/null
tools/release/stage.sh server "$tmp/bins" "$tmp/site" "$tmp/stage/server" >/dev/null
bash deploy/steam/stage.sh "$tmp/bins/vox-client" "$tmp/stage/client" >/dev/null
[[ -x "$tmp/stage/stream/vox-stream" ]] || fail "the stream stage has no vox-stream program"
[[ -x "$tmp/stage/server/bin/vox-host" && -f "$tmp/stage/server/web/index.html" ]] || fail "the server stage is incomplete"

mkdir -p "$tmp/out" "$tmp/again"
pack pack "$tmp/stage/stream" "$tmp/out/vox-stream-ci-linux-x64.tar.gz" >/dev/null
pack pack "$tmp/stage/server" "$tmp/out/vox-server-ci-linux-x64.tar.gz" >/dev/null
pack pack "$tmp/stage/client" "$tmp/out/vox-client-ci-windows-x64.zip" --exec vox-client >/dev/null
# again, from the same stages: the bytes must be the same
pack pack "$tmp/stage/stream" "$tmp/again/vox-stream-ci-linux-x64.tar.gz" >/dev/null
pack pack "$tmp/stage/server" "$tmp/again/vox-server-ci-linux-x64.tar.gz" >/dev/null
pack pack "$tmp/stage/client" "$tmp/again/vox-client-ci-windows-x64.zip" --exec vox-client >/dev/null
for f in "$tmp"/out/*; do
  cmp -s "$f" "$tmp/again/$(basename "$f")" || fail "$(basename "$f") came out different the second time"
done

# unpacked, it matches its manifest, by pack.py and by sha256sum
mkdir -p "$tmp/unpacked"
tar -xzf "$tmp/out/vox-server-ci-linux-x64.tar.gz" -C "$tmp/unpacked"
pack verify "$tmp/unpacked/vox-server-ci-linux-x64" >/dev/null || fail "the server download doesn't match its manifest"
(cd "$tmp/unpacked/vox-server-ci-linux-x64" && sha256sum -c --quiet MANIFEST.sha256) || fail "sha256sum -c disagrees with the manifest"

pack sums "$tmp/out/SHA256SUMS" "$tmp"/out/*.tar.gz "$tmp"/out/*.zip >/dev/null
(cd "$tmp/out" && sha256sum -c --quiet SHA256SUMS) || fail "SHA256SUMS doesn't check"
echo "release_dry_run: ok (stream, server and client staged, packed twice alike, verified)"
