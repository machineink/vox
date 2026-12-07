#!/usr/bin/env python3
"""Publish the launcher's downloads (/dl): each platform's files by hash, a manifest per
platform, and a new signed index.json (docs/design/launcher.md, "Formats (as built)").

    dl_publish.py --tag vX --protocol N --dest <dest> --vox-dist <vox-dist> [--key <public hex>]
                  [--released <unix>] [--allow-older-channel] [--product game|avatar]
                  --platform <p>=<folder>:<entry> [--platform ...]

    --product avatar      Vox Avatar's downloads (launcher-v2.md, "Vox Avatar as a product"). The
                          tag is avatar-vX and the version is vX (protocol 0). Its index and
                          manifests go under avatar/ (avatar/index.json, avatar/v/vX/<platform>.json);
                          the objects are the same /o/<sha256> files as the game's.

    --dest s3://<bucket>  R2 through the aws CLI: --endpoint-url $R2_ENDPOINT, credentials from
                          AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY.
    --dest dir:<path>     plain copies into a folder (the dry run and the tests).
    --key <public hex>    the release public key. The index already published is checked with it
                          before a new one is built on it, and the new index is checked after it
                          is signed. Required once an index exists: nothing is built on an index
                          that can't be checked.
    --released <unix>     when the version was made. Default: the commit time of the tag (git log),
                          so give it when the tag is not in the checkout.
    --allow-older-channel let a channel move back to a version released later than this one. It
                          warns. Without it, such a publish is refused before anything is uploaded.
    VOX_RELEASE_KEY       the seed that signs the index (vox-dist sign reads it; never printed).

Channels: a version with a dash (a pre-release, such as v0.4.0-rc1) moves only the beta channel;
any other version moves beta and stable. The new version is always listed.

Order: the index already published is checked first; then the files, then the manifests, then
index.json, then index.json.sig. Objects are named by their SHA-256 and never change; the index is
short-lived (max-age 60). Standard library only.

If a run fails after it uploaded files or manifests, re-run the failed job: the same bytes are
found there and are not sent again. A rebuild that changes a manifest's bytes (a re-signed macOS
app, say) is refused for that tag, because a published version doesn't change: publish a new tag.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path, PurePosixPath

PACK = Path(__file__).resolve().parent / "pack.py"
TAG_RE = re.compile(r"v[A-Za-z0-9._-]{1,63}")
AVATAR_TAG_RE = re.compile(r"avatar-(v[A-Za-z0-9._-]{1,63})")
PUBLIC_RE = re.compile(r"[0-9a-fA-F]{64}")
PLATFORMS = ("windows-x64", "linux-x64", "macos-universal")
IMMUTABLE = "public, max-age=31536000, immutable"
INDEX_CACHE = "public, max-age=60"


def fail(message):
    sys.exit(f"dl_publish: {message}")


def run(cmd, what, show=False):
    """Run a command and return its stdout. A failure stops the publish with the tool's message.
    The command lines never carry a secret: credentials and the seed come from the environment.
    `show` prints what the tool said on success (vox-dist's summary and warnings); the aws CLI's
    JSON is left out, so each step is one line."""
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        fail(f"{what} failed: {(proc.stderr or proc.stdout).strip()}")
    if show:
        for line in (proc.stdout + proc.stderr).splitlines():
            if line.strip():
                print(f"  {line.strip()}")
    return proc.stdout


def sha256_of(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


class Folder:
    """dir:<path>. Plain copies; the cache and content types only mean something to a bucket."""

    def __init__(self, root):
        self.root = Path(root)

    def exists(self, key):
        return (self.root / key).is_file()

    def get(self, key):
        path = self.root / key
        return path.read_bytes() if path.is_file() else None

    def put(self, key, src, cache, content_type):
        dst = self.root / key
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dst)


class Bucket:
    """s3://<bucket> on R2, through the aws CLI."""

    def __init__(self, bucket, endpoint):
        self.bucket = bucket
        self.endpoint = endpoint

    def _aws(self, *args):
        return ["aws", "--endpoint-url", self.endpoint, "s3api", *args]

    def exists(self, key):
        proc = subprocess.run(
            self._aws("head-object", "--bucket", self.bucket, "--key", key),
            capture_output=True,
            text=True,
        )
        if proc.returncode == 0:
            return True
        text = proc.stdout + proc.stderr
        # a missing object is an answer; any other failure must not look like one
        if "(404)" in text or "Not Found" in text:
            return False
        fail(f"cannot check {key} in the bucket: {text.strip()}")

    def get(self, key):
        if not self.exists(key):
            return None
        with tempfile.TemporaryDirectory(prefix="dl-get-") as d:
            out = Path(d) / "object"
            run(
                self._aws("get-object", "--bucket", self.bucket, "--key", key, str(out)),
                f"download {key}",
            )
            return out.read_bytes()

    def put(self, key, src, cache, content_type):
        run(
            self._aws(
                "put-object",
                "--bucket",
                self.bucket,
                "--key",
                key,
                "--body",
                str(src),
                "--cache-control",
                cache,
                "--content-type",
                content_type,
            ),
            f"upload {key}",
        )


def open_store(dest):
    if dest.startswith("dir:"):
        if len(dest) == 4:
            fail("dir: needs a path")
        return Folder(dest[4:])
    if dest.startswith("s3://"):
        bucket = dest[5:].rstrip("/")
        if not bucket or "/" in bucket:
            fail("s3:// takes a bucket name only")
        for name in ("R2_ENDPOINT", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY"):
            if not os.environ.get(name):
                fail(f"{name} is not set (s3 needs it; its value is not printed)")
        if shutil.which("aws") is None:
            fail("the aws CLI is not on PATH")
        return Bucket(bucket, os.environ["R2_ENDPOINT"])
    fail("--dest is s3://<bucket> or dir:<path>")


def parse_platform(spec):
    name, sep, rest = spec.partition("=")
    if not sep or name not in PLATFORMS:
        fail(f"--platform {spec!r}: give <platform>=<folder>:<entry>, platform one of {', '.join(PLATFORMS)}")
    # the entry is a path inside the folder and never has a colon (the launcher refuses one),
    # so the last colon splits it off (a Windows folder can have a drive colon)
    folder_text, sep, entry = rest.rpartition(":")
    if not sep or not folder_text or not entry:
        fail(f"--platform {spec!r}: give <folder>:<entry>")
    folder = Path(folder_text)
    if not folder.is_dir():
        fail(f"{name}: no folder {folder}")
    if not (folder / entry).is_file():
        fail(f"{name}: entry {entry!r} is not a file in {folder}")
    return name, folder, entry


def build_manifest(tag, name, folder, entry, out):
    cmd = [sys.executable, str(PACK), "manifest", str(folder), str(out),
           "--version", tag, "--platform", name, "--entry", entry]
    if name == "windows-x64":
        # the entry is always a program in the manifest; marking it here names the product's own
        cmd += ["--exec", entry]
    run(cmd, f"manifest for {name}")
    return json.loads(out.read_bytes())


def source_of(folder, rel):
    parts = PurePosixPath(rel).parts
    if not parts or any(p in ("", ".", "..") for p in parts):
        fail(f"manifest path {rel!r} is not a relative path")
    return folder.joinpath(*parts)


def tag_time(tag):
    """The tag's commit time, in unix seconds: when the version was made. The channel rule
    compares these, so it uses the tag's own time, not the time of this publish."""
    proc = subprocess.run(["git", "log", "-1", "--format=%ct", tag, "--"],
                          capture_output=True, text=True)
    text = proc.stdout.strip()
    if proc.returncode != 0 or not text.isdigit():
        fail(f"no commit time for {tag} (the tag is not in this checkout): give --released <unix>")
    return int(text)


def check_channels(index_bytes, tag, released, allow_older):
    """The channel rule. A channel never moves to a version released later than this one, unless
    allow_older is given (then it warns). Runs on an index already checked with the key."""
    index = json.loads(index_bytes)
    released_of = {v["id"]: v["released"] for v in index["versions"]}
    moves = ["beta"] if "-" in tag else ["beta", "stable"]
    for channel in moves:
        target = index["channels"].get(channel)
        if target is None or target == tag:
            continue
        if released_of[target] > released:
            message = f"{channel} is on {target}, released after {tag}"
            if not allow_older:
                fail(f"{message}; refusing to move it back (give --allow-older-channel to do it)")
            print(f"warning: {message}; moving {channel} back to {tag} (--allow-older-channel)")


def main():
    ap = argparse.ArgumentParser(description="Publish the launcher's downloads (/dl).")
    ap.add_argument("--tag", required=True)
    ap.add_argument("--protocol", required=True, type=int)
    ap.add_argument("--dest", required=True)
    ap.add_argument("--vox-dist", required=True)
    ap.add_argument("--key")
    ap.add_argument("--released", type=int, metavar="UNIX")
    ap.add_argument("--allow-older-channel", action="store_true")
    ap.add_argument("--product", choices=("game", "avatar"), default="game")
    ap.add_argument("--platform", action="append", required=True, metavar="P=FOLDER:ENTRY")
    args = ap.parse_args()

    if args.product == "avatar":
        match = AVATAR_TAG_RE.fullmatch(args.tag)
        if match is None:
            fail(f"tag {args.tag!r} is not avatar-v<version> (the avatar's tags)")
        version = match.group(1)
    else:
        version = args.tag
    if not TAG_RE.fullmatch(version):
        fail(f"tag {args.tag!r} doesn't match ^v[A-Za-z0-9._-]{{1,63}}$")
    if not 0 <= args.protocol < 1 << 32:
        fail("--protocol must be a whole number")
    key = args.key or None
    if key is not None and not PUBLIC_RE.fullmatch(key):
        fail("--key is the public key: 64 hex digits")
    vox_dist = Path(args.vox_dist)
    if not vox_dist.is_file():
        fail(f"--vox-dist {vox_dist} is not a file")
    released = args.released if args.released is not None else tag_time(args.tag)
    if not 0 <= released < 1 << 64:
        fail("--released must be a whole number of unix seconds")
    platforms = [parse_platform(spec) for spec in args.platform]
    names = [name for name, _, _ in platforms]
    if len(set(names)) != len(names):
        fail("a platform is given twice")
    # refused before anything is uploaded: vox-dist would refuse it only at the index
    if args.product == "avatar" and "macos-universal" in names:
        fail("the avatar has no macOS build (its platforms are windows-x64 and linux-x64)")
    if "VOX_RELEASE_KEY" not in os.environ:
        fail("VOX_RELEASE_KEY is not set (the index is signed with it)")
    store = open_store(args.dest)
    tag = version
    # the avatar's index and manifests sit under avatar/; its objects are the shared o/ files
    base = "avatar/" if args.product == "avatar" else ""
    extra = ["--product", "avatar"] if args.product == "avatar" else []
    print(f"publish {tag} ({args.product}, protocol {args.protocol}) to {args.dest}: {', '.join(names)}")

    with tempfile.TemporaryDirectory(prefix="dl-publish-") as d:
        tmp = Path(d)

        # 0. the index already published, checked before anything is built on it or uploaded. A
        # refused channel move stops the run here, before any upload.
        old_index = store.get(base + "index.json")
        old_sig = store.get(base + "index.json.sig")
        old_path = None
        if old_index is not None or old_sig is not None:
            if key is None:
                fail("index.json is already published: give --key so it can be checked first")
            if old_index is None or old_sig is None:
                fail("index.json and index.json.sig must both be there")
            old_path = tmp / "old-index.json"
            old_sig_path = tmp / "old-index.json.sig"
            old_path.write_bytes(old_index)
            old_sig_path.write_bytes(old_sig)
            run([str(vox_dist), "verify", str(old_path), str(old_sig_path), "--key", key, *extra],
                f"checking the current {base}index.json", show=True)
            print(f"{base}index.json: checked")
            check_channels(old_index, tag, released, args.allow_older_channel)
        else:
            print("no index.json yet: starting one")

        # a. one manifest per platform, from the staged folder
        manifests = {}
        for name, folder, entry in platforms:
            out = tmp / f"{name}.json"
            manifests[name] = (out, build_manifest(tag, name, folder, entry, out))
            print(f"manifest {name}: {len(manifests[name][1]['files'])} files")

        # b. every file, once, by hash; a file already there is not sent again
        sources = {}
        for name, folder, _ in platforms:
            for f in manifests[name][1]["files"]:
                if f["sha256"] in sources:
                    continue
                src = source_of(folder, f["path"])
                if not src.is_file() or sha256_of(src) != f["sha256"]:
                    fail(f"{name}: {f['path']} is missing or changed since its manifest was made")
                sources[f["sha256"]] = src
        for sha, src in sources.items():
            key_name = f"o/{sha}"
            if store.exists(key_name):
                print(f"object {sha[:12]}: already there")
            else:
                store.put(key_name, src, IMMUTABLE, "application/octet-stream")
                print(f"object {sha[:12]}: uploaded")

        # c. the manifests. A published version never changes, so different bytes are refused.
        for name in names:
            out, _ = manifests[name]
            key_name = f"{base}v/{tag}/{name}.json"
            data = out.read_bytes()
            current = store.get(key_name)
            if current is None:
                store.put(key_name, out, IMMUTABLE, "application/json")
                print(f"manifest {key_name}: uploaded")
            elif current == data:
                print(f"manifest {key_name}: already there")
            else:
                fail(f"{key_name} is published with other bytes; a published version doesn't change")

        # d. the new index, signed; checked again when a key is given
        index_out = tmp / "index.json"
        cmd = [str(vox_dist), "index", "--out", str(index_out), "--add", tag,
               "--protocol", str(args.protocol), "--released", str(released)]
        if old_path is not None:
            cmd += ["--old", str(old_path)]
        for name in names:
            cmd += ["--platform", f"{name}={manifests[name][0]}"]
        cmd += ["--channel", "beta"]
        # a pre-release (a version with a dash) moves only the beta channel
        if "-" not in tag:
            cmd += ["--channel", "stable"]
        cmd += extra
        run(cmd, "building the index", show=True)
        sig_out = tmp / "index.json.sig"
        run([str(vox_dist), "sign", str(index_out)], "signing the index")
        if key is not None:
            run([str(vox_dist), "verify", str(index_out), str(sig_out), "--key", key, *extra],
                "checking the new index", show=True)
        print(f"{base}index.json: built and signed")

        # e. the index, then its signature. Between the two uploads a launcher can read the new
        # index with the old signature: the check fails there, and the launcher retries
        # (docs/design/launcher.md).
        store.put(base + "index.json", index_out, INDEX_CACHE, "application/json")
        print(f"{base}index.json: uploaded")
        store.put(base + "index.json.sig", sig_out, INDEX_CACHE, "text/plain")
        print(f"{base}index.json.sig: uploaded")

    print(f"publish {tag}: done")


if __name__ == "__main__":
    main()
