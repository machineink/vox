#!/usr/bin/env python3
"""Tests for pack.py: the same files make the same bytes, the manifest catches changes, programs
stay programs, and odd inputs are refused. Run: python3 tools/release/test_pack.py"""

import hashlib
import json
import os
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

PACK = Path(__file__).with_name("pack.py")


def run(*args, env=None, ok=True):
    r = subprocess.run([sys.executable, str(PACK), *map(str, args)], capture_output=True, text=True, env=env)
    if ok and r.returncode != 0:
        raise AssertionError(f"pack.py {args} failed: {r.stderr}")
    return r


def digest(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


class Pack(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.stage = self.root / "stage"
        (self.stage / "data" / "levels").mkdir(parents=True)
        (self.stage / "assets").mkdir()
        (self.stage / "vox-stream").write_bytes(b"\x7fELF program")
        os.chmod(self.stage / "vox-stream", 0o755)
        (self.stage / "data" / "blocks.json").write_text('{"blocks": []}')
        (self.stage / "data" / "levels" / "void.json").write_text("{}")
        (self.stage / "assets" / "icon.png").write_bytes(b"\x89PNG")

    def tearDown(self):
        self.tmp.cleanup()

    def test_tar_is_reproducible_and_keeps_programs(self):
        a, b = self.root / "a" / "x-linux.tar.gz", self.root / "b" / "x-linux.tar.gz"
        run("pack", self.stage, a)
        os.utime(self.stage / "data" / "blocks.json", (1, 1))  # a different date changes nothing
        run("pack", self.stage, b)
        self.assertEqual(digest(a), digest(b))
        with tarfile.open(a) as t:
            names = t.getnames()
            self.assertEqual(names[0], "x-linux")
            self.assertIn("x-linux/MANIFEST.sha256", names)
            self.assertEqual(t.getmember("x-linux/vox-stream").mode, 0o755)
            self.assertEqual(t.getmember("x-linux/data/blocks.json").mode, 0o644)
            self.assertEqual({m.uid for m in t.getmembers()}, {0})
            self.assertEqual(names, sorted(names))

    def test_source_date_epoch_sets_the_dates(self):
        out = self.root / "x.tar.gz"
        run("pack", self.stage, out, env={**os.environ, "SOURCE_DATE_EPOCH": "1700000000"})
        with tarfile.open(out) as t:
            self.assertEqual({m.mtime for m in t.getmembers()}, {1700000000})

    def test_zip_is_reproducible_and_marks_forced_programs(self):
        os.chmod(self.stage / "vox-stream", 0o644)  # as on a Windows runner
        a, b = self.root / "a" / "x-windows.zip", self.root / "b" / "x-windows.zip"
        run("pack", self.stage, a, "--exec", "vox-stream")
        run("pack", self.stage, b, "--exec", "vox-stream")
        self.assertEqual(digest(a), digest(b))
        with zipfile.ZipFile(a) as z:
            self.assertIn("x-windows/data/levels/void.json", z.namelist())
            self.assertEqual((z.getinfo("x-windows/vox-stream").external_attr >> 16) & 0o777, 0o755)

    def test_manifest_catches_changes_and_strays(self):
        out = self.root / "x.tar.gz"
        run("pack", self.stage, out, "--top", "unpacked")
        with tarfile.open(out) as t:
            t.extractall(self.root / "u", filter="data")
        unpacked = self.root / "u" / "unpacked"
        self.assertIn("all 4 files match", run("verify", unpacked).stdout)
        (unpacked / "data" / "blocks.json").write_text("tampered")
        (unpacked / "extra.dll").write_text("x")
        (unpacked / "assets" / "icon.png").unlink()
        r = run("verify", unpacked, ok=False)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("changed: data/blocks.json", r.stdout)
        self.assertIn("missing: assets/icon.png", r.stdout)
        self.assertIn("not in the manifest: extra.dll", r.stdout)

    def test_sums_lists_by_name_for_sha256sum(self):
        a, b = self.root / "b.zip", self.root / "a.tar.gz"
        a.write_bytes(b"one")
        b.write_bytes(b"two")
        sums = self.root / "SHA256SUMS"
        run("sums", sums, a, b)
        lines = sums.read_text().splitlines()
        self.assertEqual(len(lines), 2)
        self.assertEqual(lines, sorted(lines))
        self.assertIn(f"{digest(b)}  a.tar.gz", lines)

    def test_refusals(self):
        self.assertNotEqual(run("pack", self.stage, self.root / "x.7z", ok=False).returncode, 0)
        self.assertNotEqual(run("pack", self.stage, self.root / "x.zip", "--top", "../up", ok=False).returncode, 0)
        self.assertNotEqual(run("pack", self.stage, self.root / "x.zip", "--exec", "nope", ok=False).returncode, 0)
        os.symlink("data", self.stage / "link")
        self.assertIn("symbolic link", run("pack", self.stage, self.root / "x.zip", ok=False).stderr)

    GOOD = ("--version", "v0.3.0", "--platform", "linux-x64", "--entry", "vox-stream")

    def folder_with(self, *names):
        d = Path(tempfile.mkdtemp(dir=self.root))
        for n in ("vox-stream", *names):
            p = d / n
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(b"x")
        return d

    def test_manifest_lists_every_file_sorted(self):
        for rel in ("assets/icon.png", "data/blocks.json", "data/levels/void.json", "vox-stream"):
            os.chmod(self.stage / rel, 0o644)
        (self.stage / "MANIFEST.sha256").write_text("stale\n")  # left out of the manifest
        out = self.root / "m" / "linux-x64.json"
        r = run("manifest", self.stage, out, *self.GOOD, "--exec", "data/blocks.json")
        self.assertIn("manifest:", r.stdout)
        s = self.stage
        expected = {
            "schema": 1,
            "version": "v0.3.0",
            "platform": "linux-x64",
            "entry": "vox-stream",
            "files": [
                {"path": "assets/icon.png", "sha256": digest(s / "assets/icon.png"),
                 "size": (s / "assets/icon.png").stat().st_size, "exec": False},
                {"path": "data/blocks.json", "sha256": digest(s / "data/blocks.json"),
                 "size": (s / "data/blocks.json").stat().st_size, "exec": True},
                {"path": "data/levels/void.json", "sha256": digest(s / "data/levels/void.json"),
                 "size": (s / "data/levels/void.json").stat().st_size, "exec": False},
                {"path": "vox-stream", "sha256": digest(s / "vox-stream"),
                 "size": (s / "vox-stream").stat().st_size, "exec": True},
            ],
        }
        # the entry is a program even with its mode unset (Windows); key order and separators are fixed
        want = json.dumps(expected, separators=(",", ":"), ensure_ascii=False) + "\n"
        self.assertEqual(out.read_bytes(), want.encode("utf-8"))

    def test_manifest_is_the_same_bytes_every_time(self):
        a, b = self.root / "a.json", self.root / "b.json"
        run("manifest", self.stage, a, *self.GOOD)
        os.utime(self.stage / "data" / "blocks.json", (1, 1))  # a date changes nothing
        run("manifest", self.stage, b, *self.GOOD)
        self.assertEqual(digest(a), digest(b))

    def test_manifest_refuses_bad_arguments(self):
        bad = {
            "version without v": ("--version", "0.3.0", "--platform", "linux-x64", "--entry", "vox-stream"),
            "version with a space": ("--version", "v0 3", "--platform", "linux-x64", "--entry", "vox-stream"),
            "unknown platform": ("--version", "v0.3.0", "--platform", "linux-arm64", "--entry", "vox-stream"),
            "missing entry": ("--version", "v0.3.0", "--platform", "linux-x64", "--entry", "nope"),
            "no entry flag": ("--version", "v0.3.0", "--platform", "linux-x64"),
            "exec names no file": (*self.GOOD, "--exec", "nope"),
        }
        for why, args in bad.items():
            with self.subTest(why):
                out = self.root / "bad.json"
                r = run("manifest", self.stage, out, *args, ok=False)
                self.assertNotEqual(r.returncode, 0)
                self.assertFalse(out.exists())

    def test_manifest_refuses_empty_folder(self):
        empty = self.root / "empty"
        empty.mkdir()
        r = run("manifest", empty, self.root / "e.json", *self.GOOD, ok=False)
        self.assertIn("has no files", r.stderr)
        only_sums = self.root / "sums-only"
        only_sums.mkdir()
        (only_sums / "MANIFEST.sha256").write_text("")
        r = run("manifest", only_sums, self.root / "s.json", *self.GOOD, ok=False)
        self.assertIn("has no files", r.stderr)

    def test_manifest_refuses_paths_the_launcher_refuses(self):
        bad = [
            "con.txt", "CON .txt", "COM5 .txt", "NUL", "lpt1.log", "dir/Aux.json", "trailing.", "trailing ", "bad\x01name",
            "a:b", "/".join(["y" * 200] * 6), "back\\slash",  # the path is over 1,024 bytes
        ]
        for name in bad:
            with self.subTest(name):
                d = self.folder_with(name)
                r = run("manifest", d, self.root / "p.json", *self.GOOD, ok=False)
                self.assertNotEqual(r.returncode, 0)
                self.assertFalse((self.root / "p.json").exists())

    def test_manifest_accepts_names_that_only_look_like_device_names(self):
        d = self.folder_with("COM10.txt", "console.txt", "data/ok name.json")
        out = self.root / "ok.json"
        run("manifest", d, out, *self.GOOD)
        paths = [f["path"] for f in json.loads(out.read_text())["files"]]
        self.assertEqual(paths, ["COM10.txt", "console.txt", "data/ok name.json", "vox-stream"])

    def test_manifest_refuses_version_ids_that_collide_with_markers(self):
        for version in ["v1.ok", "v1.TMP", "v1.old", "v1.", "v1-"]:
            with self.subTest(version):
                out = self.root / "v.json"
                r = run("manifest", self.stage, out, "--version", version, "--platform", "linux-x64",
                        "--entry", "vox-stream", ok=False)
                self.assertNotEqual(r.returncode, 0)
                self.assertFalse(out.exists())
        out = self.root / "ok.json"
        run("manifest", self.stage, out, "--version", "v0.3.1-RC1", "--platform", "linux-x64",
            "--entry", "vox-stream")
        self.assertEqual(json.loads(out.read_text())["version"], "v0.3.1-RC1")

    def test_manifest_refuses_paths_equal_ignoring_case(self):
        r = run("manifest", self.folder_with("Assets/icon.png", "assets/icon.png"),
                self.root / "c.json", *self.GOOD, ok=False)
        self.assertIn("ignoring case", r.stderr)
        # a file and a folder that differ only by case
        r = run("manifest", self.folder_with("DATA", "data/x.json"),
                self.root / "c2.json", *self.GOOD, ok=False)
        self.assertIn("ignoring case", r.stderr)


if __name__ == "__main__":
    unittest.main()
