#!/usr/bin/env bash
# Puts a release's files on its GitHub release, and publishes it once every product it should
# hold is there. Run by the release workflows (steam.yml and servers.yml for v* tags, avatar.yml
# for avatar-v* tags, launcher.yml for launcher-v* tags).
#
#   tools/release/publish.sh <tag> "<product> ..." <file>...
#   e.g. tools/release/publish.sh v0.4.0 "vox-client vox-server" out/*
#   tools/release/publish.sh --self-test      (a fake gh, no network; CI runs it)
#
# A release on this repository is immutable once published (new files are refused, HTTP 422), so
# it is made as a draft, filled, and published only when each named product's
# <product>-<version>-SHA256SUMS.txt is on it. The version is the tag without its avatar- or launcher-
# prefix (avatar-v0.1.0 -> v0.1.0), as every file of a release is named. Two workflows filling one tag both name both
# products: the first leaves the draft, the second publishes. Their release jobs share a
# concurrency group (release-files-<tag>), so they never run this at the same moment.
#
# Nothing but this script publishes a release. A draft that is waiting says so in its title
# ("v0.4.0 (draft: waiting for vox-client; ...)"), because publishing it by hand, on GitHub or
# with gh, costs the tag: v0.6.0 was published outside this script (no workflow run did it) with
# the servers on it while the clients were still building, and could never take them. If a workflow fails, the release stays a draft
# with what arrived: rerun the failed job, and it publishes. A tag whose release was published
# without one of its products fails here, and needs a new version. Run again for a release that
# is already published with every product and these files on it, this does nothing.
#
# Needs gh and python3, with GH_TOKEN and GH_REPO set.
set -euo pipefail

fail() { echo "publish: $*" >&2; exit 1; }

# Prints "none", or "draft" or "published" and then the release's file names, one a line. It
# reads the list of releases, which is where a draft is found by its tag. It fails when GitHub
# can't be read (an error is not "no release": making a second draft for a tag would publish half)
# and when two releases have the tag.
release_state() {
  gh api --paginate "repos/$GH_REPO/releases?per_page=100" | python3 -I -c '
import json, sys

tag, text, at, found = sys.argv[1], sys.stdin.read(), 0, []
decoder = json.JSONDecoder()
while True:  # gh prints one JSON array a page, one after another
    while at < len(text) and text[at].isspace():
        at += 1
    if at >= len(text):
        break
    page, at = decoder.raw_decode(text, at)
    found += [r for r in page if r.get("tag_name") == tag]
if len(found) > 1:
    sys.exit("publish: %d releases have the tag %s: delete the drafts that should not be" % (len(found), tag))
if not found:
    print("none")
else:
    print("draft" if found[0].get("draft") else "published")
    for a in found[0].get("assets") or []:
        print(a["name"])
' "$1"
}

# The products of $need whose SHA256SUMS is not among the names in $1, on one line.
missing_from() {
  local p out=""
  for p in $need; do
    grep -qxF "$p-$version-SHA256SUMS.txt" <<<"$1" || out="$out $p"
  done
  echo "${out# }"
}

# A line for the workflow run's summary page, when there is one.
summary() {
  [[ -z "${GITHUB_STEP_SUMMARY:-}" ]] || echo "$*" >> "$GITHUB_STEP_SUMMARY"
}

# What to say when the release was published without something it should hold.
published_short() {
  fail "the release $tag is already published without ${1}, and a published release takes no more files. Nothing but this script should publish a release. Ship these files as a new version (deploy/README.md, Releasing)."
}

self_test() {
  local tmp me t
  me="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
  tmp="$(mktemp -d)"
  # shellcheck disable=SC2064  # now: tmp is this function's, gone by the time the trap runs
  trap "rm -rf '$tmp'" EXIT
  mkdir -p "$tmp/bin" "$tmp/files"
  # a gh that keeps releases in $FAKE_GH/state.json and answers what this script asks of it
  cat > "$tmp/bin/gh" <<'EOF'
#!/usr/bin/env python3
import json, os, sys

path = os.path.join(os.environ["FAKE_GH"], "state.json")
state = json.load(open(path))
args = sys.argv[1:]
state["calls"].append(" ".join(args[:2]))

def save():
    json.dump(state, open(path, "w"))

def find(tag):
    return [r for r in state["releases"] if r["tag_name"] == tag][0]

if args[0] == "api":
    save()
    if state.get("down"):
        sys.exit("gh: HTTP 502")
    out = [dict(r, assets=[{"name": n} for n in r["assets"]]) for r in state["releases"]]
    # two pages, as --paginate prints them
    print(json.dumps(out[:1]) + json.dumps(out[1:]))
elif args[:2] == ["release", "create"]:
    title = args[args.index("--title") + 1]
    assert "--draft" in args and "--verify-tag" in args
    state["releases"].append({"tag_name": args[2], "draft": True, "name": title, "assets": []})
    save()
elif args[:2] == ["release", "upload"]:
    r = find(args[2])
    if not r["draft"]:
        save()
        sys.exit("HTTP 422: an immutable release takes no files")
    r["assets"] = sorted(set(r["assets"]) | {os.path.basename(a) for a in args[3:] if not a.startswith("--")})
    save()
elif args[:2] == ["release", "edit"]:
    r = find(args[2])
    if "--title" in args:
        r["name"] = args[args.index("--title") + 1]
    if "--draft=false" in args:
        r["draft"] = False
    save()
else:
    sys.exit("fake gh: unexpected call: " + " ".join(args))
EOF
  chmod +x "$tmp/bin/gh"
  for t in vox-server-v9.9.9-linux-x64.tar.gz vox-server-v9.9.9-SHA256SUMS.txt \
           vox-client-v9.9.9-linux-x64.tar.gz vox-client-v9.9.9-SHA256SUMS.txt \
           vox-avatar-v0.1.0-linux-x64.tar.gz vox-avatar-v0.1.0-SHA256SUMS.txt; do
    echo "$t" > "$tmp/files/$t"
  done
  local servers=("$tmp"/files/vox-server-*) clients=("$tmp"/files/vox-client-*) avatar=("$tmp"/files/vox-avatar-*)
  local both="vox-client vox-server" other='{"tag_name": "v9.9.8", "draft": false, "name": "v9.9.8", "assets": []}'

  reset() { echo "{\"calls\": [], \"releases\": [$other${1:+, $1}]}" > "$tmp/state.json"; }
  run() { PATH="$tmp/bin:$PATH" FAKE_GH="$tmp" GH_REPO=test/repo GITHUB_STEP_SUMMARY="" bash "$me" "$@" >"$tmp/out" 2>&1; }
  # is <python expression over r, the release with the tag $1, and s, the whole state> true?
  # (eval is safe here: the expressions are the ones written below, never input)
  is() {
    python3 -I -c '
import json, sys
s = json.load(open(sys.argv[1]))
rs = [r for r in s["releases"] if r["tag_name"] == sys.argv[2]]
r = rs[0] if rs else None
sys.exit(0 if eval(sys.argv[3]) else 1)' "$tmp/state.json" "$1" "$2" || { cat "$tmp/out" >&2; fail "self-test: $3"; }
  }

  # the servers first: a draft that says what it waits for; then the clients: published
  reset
  run v9.9.9 "$both" "${servers[@]}" || fail "self-test: the first workflow failed"
  is v9.9.9 'r["draft"] and len(r["assets"]) == 2' "the servers alone must leave a draft"
  is v9.9.9 '"waiting for vox-client" in r["name"] and "by hand" in r["name"]' "a waiting draft must say so in its title"
  run v9.9.9 "$both" "${clients[@]}" || fail "self-test: the second workflow failed"
  is v9.9.9 'not r["draft"] and len(r["assets"]) == 4 and r["name"] == "v9.9.9"' "both products must publish the release under its tag"
  is v9.9.9 'len(s["releases"]) == 2' "one release a tag"

  # the clients first: the same, the other way round
  reset
  run v9.9.9 "$both" "${clients[@]}" || fail "self-test: the first workflow failed (clients first)"
  is v9.9.9 'r["draft"] and "waiting for vox-server" in r["name"]' "the clients alone must leave a draft"
  run v9.9.9 "$both" "${servers[@]}" || fail "self-test: the second workflow failed (clients first)"
  is v9.9.9 'not r["draft"] and len(r["assets"]) == 4' "both products must publish the release (clients first)"

  # run again once published and whole: nothing to do, and nothing changed
  run v9.9.9 "$both" "${servers[@]}" || fail "self-test: a rerun on a whole release must pass"
  is v9.9.9 's["calls"].count("release upload") == 2 and s["calls"].count("release edit") == 2' "a rerun must change nothing"

  # published by hand with the servers only (v0.6.0): the clients' workflow fails and says why
  reset '{"tag_name": "v9.9.9", "draft": false, "name": "v9.9.9", "assets": ["vox-server-v9.9.9-SHA256SUMS.txt"]}'
  ! run v9.9.9 "$both" "${clients[@]}" || fail "self-test: a release published without the clients must fail"
  grep -q "already published without vox-client" "$tmp/out" || fail "self-test: the failure must name what is missing"
  is v9.9.9 'len(r["assets"]) == 1 and "release upload" not in s["calls"]' "a published release must be left alone"

  # GitHub unreadable: fail, and make no second draft
  reset '{"tag_name": "v9.9.9", "draft": true, "name": "x", "assets": []}'
  python3 -I -c 'import json, sys; s = json.load(open(sys.argv[1])); s["down"] = True; json.dump(s, open(sys.argv[1], "w"))' "$tmp/state.json"
  ! run v9.9.9 "$both" "${clients[@]}" || fail "self-test: an unreadable GitHub must fail"
  is v9.9.9 '"release create" not in s["calls"] and len(s["releases"]) == 2' "an unreadable GitHub must not make a release"

  # two releases with the tag: fail
  reset '{"tag_name": "v9.9.9", "draft": true, "name": "a", "assets": []}, {"tag_name": "v9.9.9", "draft": true, "name": "b", "assets": []}'
  ! run v9.9.9 "$both" "${clients[@]}" || fail "self-test: two releases with one tag must fail"
  grep -q "2 releases have the tag" "$tmp/out" || fail "self-test: two releases with one tag must be named"

  # one product on its own tag (avatar-v0.1.0 holds v0.1.0 files): published at once
  reset
  run avatar-v0.1.0 vox-avatar "${avatar[@]}" || fail "self-test: the avatar release failed"
  is avatar-v0.1.0 'not r["draft"] and len(r["assets"]) == 2 and r["name"] == "avatar-v0.1.0"' "a one-product release must publish at once"

  # odd input
  ! run 'v1;x' vox-avatar "${avatar[@]}" || fail "self-test: an odd tag must fail"
  ! run v9.9.9 "$both" "$tmp/files/none" || fail "self-test: a missing file must fail"
  echo "publish: self-test passed"
}

if [[ "${1:-}" == "--self-test" ]]; then
  self_test
  exit 0
fi

[[ $# -ge 3 ]] || fail "usage: publish.sh <tag> \"<product> ...\" <file>..."
tag="$1" need="$2"
shift 2
[[ "$tag" =~ ^((avatar|launcher)-)?v[A-Za-z0-9._-]+$ ]] || fail "odd tag: $tag"
[[ "$need" =~ ^[a-z0-9-]+(\ [a-z0-9-]+)*$ ]] || fail "odd products: $need"
[[ -n "${GH_REPO:-}" ]] || fail "GH_REPO is not set"
for f in "$@"; do [[ -f "$f" ]] || fail "no file $f"; done
version="${tag#avatar-}"
version="${version#launcher-}"

info="$(release_state "$tag")" || fail "can't read the releases of $GH_REPO"
state="$(head -n 1 <<<"$info")"
have="$(tail -n +2 <<<"$info")"
case "$state" in
  published)
    missing="$(missing_from "$have")"
    [[ -z "$missing" ]] || published_short "$missing"
    for f in "$@"; do
      grep -qxF "$(basename "$f")" <<<"$have" || published_short "$(basename "$f")"
    done
    echo "publish: $tag is already published with every product and these files on it: nothing to do"
    exit 0 ;;
  draft) echo "publish: filling the draft release $tag" ;;
  none) gh release create "$tag" --draft --verify-tag --title "$tag (draft: being filled; it publishes itself, do not publish it by hand)" --generate-notes ;;
  *) fail "odd release state: $state" ;;
esac
gh release upload "$tag" "$@" --clobber

# read again: what is on it now, and whether it is still the draft this filled
info="$(release_state "$tag")" || fail "can't read the releases of $GH_REPO"
have="$(tail -n +2 <<<"$info")"
missing="$(missing_from "$have")"
[[ "$(head -n 1 <<<"$info")" == draft ]] || published_short "${missing:-a check that it was whole}"
if [[ -n "$missing" ]]; then
  # said in the title, where anyone about to publish it by hand will read it
  gh release edit "$tag" --title "$tag (draft: waiting for ${missing// / and }; it publishes itself, do not publish it by hand)"
  echo "publish: $tag stays a draft until the files of ${missing// / and } are on it (that workflow publishes it then)"
  summary "The release \`$tag\` is a **draft**, waiting for ${missing// / and }. It publishes itself when that workflow's release job passes: do not publish it by hand (a published release takes no more files)."
  exit 0
fi
gh release edit "$tag" --title "$tag" --draft=false
echo "publish: $tag published"
summary "The release \`$tag\` is **published** with ${need// / and } on it."
