#!/usr/bin/env bash
# The launcher downloads' dry run, with no bucket: what the docs job of .github/workflows/ci.yml
# runs, and what to run by hand to try tools/release/dl_publish.py before the first real publish.
#
# It makes a dry-run release key, stages fake platform folders (linux, windows, macos),
# and publishes versions into a folder (dir:, not R2): v0.0.1 (stable and beta), then
# v0.0.2-rc1 (beta only), which shares one unchanged file with the first. Then it checks the
# index (both versions, the channels), vox-dist verify, that the shared file is one object, and
# that every object is named by the SHA-256 of its bytes. Then the channel rule: an older tag
# (v0.0.0, released before both) is refused and uploads nothing; with --allow-older-channel it
# is listed and moves the channels back, with a warning, in a copy of the folder. Then Vox Avatar's
# downloads (--product avatar): its index under avatar/, its files in the shared objects, the game's
# index and manifests unchanged, a macOS build refused, and a pre-release moving only beta. Uploads nothing.
#
# Needs bash, python3, cargo (to build vox-dist), GNU sed and awk.
set -euo pipefail
cd "$(dirname "$0")/../.."

fail() { echo "dl_dry_run: $*" >&2; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

cargo build -q -p vox-dist
vox=target/debug/vox-dist
echo "vox-dist: built"

# the dry-run key. Its seed goes into VOX_RELEASE_KEY and is never printed.
keys=$("$vox" keygen) || fail "vox-dist keygen failed"
seed=$(awk '$1 == "seed" { print $2 }' <<<"$keys")
public=$(awk '$1 == "public" { print $2 }' <<<"$keys")
[[ "$seed" =~ ^[0-9a-f]{64}$ && "$public" =~ ^[0-9a-f]{64}$ ]] || fail "keygen printed no seed and public key"
export VOX_RELEASE_KEY="$seed"
echo "keygen: a dry-run key (the seed is not printed)"

# the protocol the launcher's index names: the same number the wire code uses
protocol=$(sed -n 's/^pub const PROTOCOL: u32 = \([0-9]*\);.*/\1/p' crates/vox-core/src/wire.rs)
[[ "$protocol" =~ ^[0-9]+$ ]] || fail "crates/vox-core/src/wire.rs has no PROTOCOL number"

# fake platform folders. data/blocks.json is the same in every folder and both versions (the
# shared file); the programs differ by version.
stage() {  # stage <folder> <version>
  local dir=$1 version=$2
  mkdir -p "$dir/linux/data" "$dir/windows/data" "$dir/macos/Vox.app/Contents/MacOS" "$dir/macos/data"
  printf '{}\n' | tee "$dir/linux/data/blocks.json" "$dir/windows/data/blocks.json" "$dir/macos/data/blocks.json" >/dev/null
  echo "fake linux client $version" > "$dir/linux/vox-client"
  echo "fake windows client $version" > "$dir/windows/vox-client.exe"
  echo "fake macos client $version" > "$dir/macos/Vox.app/Contents/MacOS/vox-client"
}

dl="$tmp/dl"
publish() {  # publish <tag> <folder> <released-unix> <dest-folder> [extra dl_publish.py flags]
  local tag=$1 folder=$2 released=$3 dest=$4
  shift 4
  python3 tools/release/dl_publish.py --tag "$tag" --protocol "$protocol" --dest "dir:$dest" \
    --vox-dist "$vox" --key "$public" --released "$released" "$@" \
    --platform "linux-x64=$folder/linux:vox-client" \
    --platform "windows-x64=$folder/windows:vox-client.exe" \
    --platform "macos-universal=$folder/macos:Vox.app/Contents/MacOS/vox-client"
}

# the release times are given: the dry run's tags are not in git
stage "$tmp/stage-1" v0.0.1
publish v0.0.1 "$tmp/stage-1" 1700000000 "$dl" || fail "dl_publish.py failed for v0.0.1"

stage "$tmp/stage-2" v0.0.2-rc1
publish v0.0.2-rc1 "$tmp/stage-2" 1700000100 "$dl" > "$tmp/second.log" || { cat "$tmp/second.log" >&2; fail "dl_publish.py failed for v0.0.2-rc1"; }
cat "$tmp/second.log"
grep -qF "already there" "$tmp/second.log" || fail "the second publish sent the shared file again"
echo "publish: two versions published; the shared file was not sent twice"

# the index: signed, and checked with the public key
"$vox" verify "$dl/index.json" "$dl/index.json.sig" --key "$public" || fail "vox-dist verify failed"

python3 - "$dl" <<'PY' || fail "the index or the objects are not as expected"
import hashlib, json, pathlib, sys

root = pathlib.Path(sys.argv[1])
index = json.loads((root / "index.json").read_text())
ids = sorted(v["id"] for v in index["versions"])
assert ids == ["v0.0.1", "v0.0.2-rc1"], ids
assert index["channels"] == {"stable": "v0.0.1", "beta": "v0.0.2-rc1"}, index["channels"]
print("index: versions", ", ".join(ids), "| stable v0.0.1, beta v0.0.2-rc1")

# every file the manifests name, and the objects on disk: the same set, each named by its hash
entries = []
for manifest in sorted((root / "v").glob("*/*.json")):
    entries += json.loads(manifest.read_text())["files"]
named = {f["sha256"] for f in entries}
objects = sorted(p.name for p in (root / "o").iterdir())
assert objects == sorted(named), "the objects are not the files the manifests name"
for name in objects:
    assert hashlib.sha256((root / "o" / name).read_bytes()).hexdigest() == name, name

# the shared file: six entries (two versions, three platforms), one object
blocks = hashlib.sha256(b"{}\n").hexdigest()
uses = sum(1 for f in entries if f["sha256"] == blocks)
assert uses == 6, uses
assert objects.count(blocks) == 1
print(f"objects: {len(objects)}, named by sha256; the shared data/blocks.json is one object used {uses} times")
PY

# an older tag after a newer one: beta and stable would move back, so the publish is refused
# before anything is uploaded, and the channels stay where they were
stage "$tmp/stage-3" v0.0.0
if publish v0.0.0 "$tmp/stage-3" 1690000000 "$dl" > "$tmp/older.log" 2>&1; then
  cat "$tmp/older.log" >&2
  fail "an older tag moved a channel back without --allow-older-channel"
fi
grep -qF "refusing to move it back" "$tmp/older.log" || { cat "$tmp/older.log" >&2; fail "the refusal did not say why"; }
[[ ! -e "$dl/v/v0.0.0" ]] || fail "a refused publish uploaded manifests"
python3 - "$dl" <<'PY' || fail "the refused publish changed the index"
import json, pathlib, sys
index = json.loads((pathlib.Path(sys.argv[1]) / "index.json").read_text())
assert index["channels"] == {"stable": "v0.0.1", "beta": "v0.0.2-rc1"}, index["channels"]
PY
echo "publish: an older tag was refused; nothing uploaded; the channels stay"

# the same older tag with --allow-older-channel, into a copy of the folder: it is listed, the
# channels move back, and the publish says so
cp -r "$dl" "$tmp/dl-old"
publish v0.0.0 "$tmp/stage-3" 1690000000 "$tmp/dl-old" --allow-older-channel > "$tmp/flag.log" 2>&1 \
  || { cat "$tmp/flag.log" >&2; fail "dl_publish.py failed with --allow-older-channel"; }
grep -qF "warning: stable is on v0.0.1" "$tmp/flag.log" || { cat "$tmp/flag.log" >&2; fail "no warning with --allow-older-channel"; }
"$vox" verify "$tmp/dl-old/index.json" "$tmp/dl-old/index.json.sig" --key "$public" || fail "vox-dist verify failed on the copy"
python3 - "$tmp/dl-old" <<'PY' || fail "--allow-older-channel did not list the version and move the channels"
import json, pathlib, sys
index = json.loads((pathlib.Path(sys.argv[1]) / "index.json").read_text())
ids = sorted(v["id"] for v in index["versions"])
assert ids == ["v0.0.0", "v0.0.1", "v0.0.2-rc1"], ids
assert index["channels"] == {"stable": "v0.0.0", "beta": "v0.0.0"}, index["channels"]
PY
echo "publish: --allow-older-channel listed v0.0.0 and warned; the channels moved back"

# Vox Avatar's downloads (--product avatar, protocol 0): its own index under avatar/, its files in
# the same o/ folder as the game's, and the game's index and manifests left as they were.
stage_avatar() {  # stage_avatar <folder> <version>
  local dir=$1 version=$2
  mkdir -p "$dir/linux/data" "$dir/windows/data"
  printf '{}\n' | tee "$dir/linux/data/blocks.json" "$dir/windows/data/blocks.json" >/dev/null
  echo "fake linux avatar $version" > "$dir/linux/vox-avatar"
  echo "fake windows avatar $version" > "$dir/windows/vox-avatar.exe"
}
avatar_publish() {  # avatar_publish <tag> <folder> <released-unix> <dest-folder> [extra dl_publish.py flags]
  local tag=$1 folder=$2 released=$3 dest=$4
  shift 4
  python3 tools/release/dl_publish.py --product avatar --tag "$tag" --protocol 0 --dest "dir:$dest" \
    --vox-dist "$vox" --key "$public" --released "$released" "$@" \
    --platform "linux-x64=$folder/linux:vox-avatar" \
    --platform "windows-x64=$folder/windows:vox-avatar.exe"
}

cp "$dl/index.json" "$tmp/game-index.before"
cp "$dl/index.json.sig" "$tmp/game-index.sig.before"
(cd "$dl" && find v -type f | sort) > "$tmp/game-v.before"

stage_avatar "$tmp/stage-avatar-1" v0.0.1
avatar_publish avatar-v0.0.1 "$tmp/stage-avatar-1" 1700000200 "$dl" > "$tmp/avatar1.log" 2>&1 \
  || { cat "$tmp/avatar1.log" >&2; fail "dl_publish.py failed for avatar-v0.0.1"; }
cat "$tmp/avatar1.log"
grep -qF "avatar/index.json: uploaded" "$tmp/avatar1.log" || fail "the avatar's index was not written under avatar/"
grep -qE "^object [0-9a-f]{12}: already there$" "$tmp/avatar1.log" || fail "the avatar sent the shared data/blocks.json again"
"$vox" verify "$dl/avatar/index.json" "$dl/avatar/index.json.sig" --key "$public" --product avatar || fail "vox-dist verify failed for the avatar's index"
cmp -s "$dl/index.json" "$tmp/game-index.before" || fail "the avatar publish changed the game's index.json"
cmp -s "$dl/index.json.sig" "$tmp/game-index.sig.before" || fail "the avatar publish changed the game's index.json.sig"
(cd "$dl" && find v -type f | sort) | cmp -s - "$tmp/game-v.before" || fail "the avatar publish added or changed game manifests"

python3 - "$dl" "v0.0.1" <<'PY' || fail "the avatar's index or objects are not as expected"
import hashlib, json, pathlib, sys

root = pathlib.Path(sys.argv[1])
want = sys.argv[2]
index = json.loads((root / "avatar" / "index.json").read_text())
ids = sorted(v["id"] for v in index["versions"])
assert ids == [want], ids
assert index["channels"] == {"stable": want, "beta": want}, index["channels"]
manifests = sorted((root / "avatar" / "v").glob("*/*.json"))
names = sorted(p.parent.name + "/" + p.name for p in manifests)
assert names == [f"{want}/linux-x64.json", f"{want}/windows-x64.json"], names
entries = []
for m in manifests:
    entries += json.loads(m.read_text())["files"]
for f in entries:
    assert hashlib.sha256((root / "o" / f["sha256"]).read_bytes()).hexdigest() == f["sha256"], f["path"]
blocks = hashlib.sha256(b"{}\n").hexdigest()
assert sum(1 for f in entries if f["sha256"] == blocks) == 2, "the shared file is named by both platforms"
print("avatar: index lists", ids, "| every file is an object in the shared o/ folder")
PY

# a macOS build is refused for the avatar before anything is uploaded
if python3 tools/release/dl_publish.py --product avatar --tag avatar-v0.0.2 --protocol 0 --dest "dir:$dl" \
  --vox-dist "$vox" --key "$public" --released 1700000300 \
  --platform "linux-x64=$tmp/stage-avatar-1/linux:vox-avatar" \
  --platform "macos-universal=$tmp/stage-avatar-1/linux:vox-avatar" > "$tmp/avatar-mac.log" 2>&1; then
  cat "$tmp/avatar-mac.log" >&2
  fail "the avatar publish accepted a macOS build"
fi
grep -qF "the avatar has no macOS build" "$tmp/avatar-mac.log" || { cat "$tmp/avatar-mac.log" >&2; fail "the macOS refusal did not say why"; }
[[ ! -e "$dl/avatar/v/v0.0.2" ]] || fail "a refused avatar publish uploaded manifests"
echo "avatar: a macOS build was refused; nothing uploaded"

# a pre-release tag moves only the avatar's beta channel
stage_avatar "$tmp/stage-avatar-2" v0.0.2-rc1
avatar_publish avatar-v0.0.2-rc1 "$tmp/stage-avatar-2" 1700000400 "$dl" > "$tmp/avatar2.log" 2>&1 \
  || { cat "$tmp/avatar2.log" >&2; fail "dl_publish.py failed for avatar-v0.0.2-rc1"; }
cat "$tmp/avatar2.log"
"$vox" verify "$dl/avatar/index.json" "$dl/avatar/index.json.sig" --key "$public" --product avatar || fail "vox-dist verify failed for the avatar's index after rc1"
python3 - "$dl" <<'PY' || fail "the avatar's rc1 publish did not move only beta"
import json, pathlib, sys
root = pathlib.Path(sys.argv[1])
index = json.loads((root / "avatar" / "index.json").read_text())
ids = sorted(v["id"] for v in index["versions"])
assert ids == ["v0.0.1", "v0.0.2-rc1"], ids
assert index["channels"] == {"stable": "v0.0.1", "beta": "v0.0.2-rc1"}, index["channels"]
PY
cmp -s "$dl/index.json" "$tmp/game-index.before" || fail "the avatar's rc1 publish changed the game's index.json"
echo "avatar: rc1 moved beta only; stable stays v0.0.1; the game's index is unchanged"

echo "dl_dry_run: ok"
