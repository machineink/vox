#!/usr/bin/env python3
"""Summarise a performance journal (journal.jsonl) or a support bundle that holds one.

    tools/dev/journal_summary.py journal.jsonl
    tools/dev/journal_summary.py support-bundle.zip [--top 20] [--worst 5]

Prints the run (device, profile, level, world), the frame times, the spans that cost the most
(total over the run, and the 99th percentile of their per-frame time), the render passes, the far
and mesh counters, and the worst frames with their span trees. The journal is described in
crates/vox-support/src/journal.rs; docs/dev/profiling.md says how it is made.

A frame's line keeps its 16 costliest span names, so a name that is never among them in a frame is
missing from that frame's sum: the totals are lower bounds for the small spans, and exact for the
ones that matter. Span times are the time spent running (a span's nested spans are inside it).
"""
import argparse
import io
import json
import sys
import zipfile
from collections import defaultdict


def load(path):
    if path.endswith(".zip"):
        with zipfile.ZipFile(path) as z:
            if "journal.jsonl" not in z.namelist():
                sys.exit(f"{path} has no journal.jsonl (entries: {', '.join(z.namelist())})")
            text = z.read("journal.jsonl").decode("utf-8", "replace")
    else:
        with open(path, encoding="utf-8", errors="replace") as f:
            text = f.read()
    rows = []
    for i, line in enumerate(text.splitlines(), 1):
        try:
            rows.append(json.loads(line))
        except json.JSONDecodeError:
            print(f"line {i}: not JSON, skipped", file=sys.stderr)
    return rows


def pct(values, p):
    if not values:
        return 0.0
    v = sorted(values)
    return v[min(len(v) - 1, int(round(p / 100 * (len(v) - 1))))]


def table(rows, head):
    widths = [max(len(str(x)) for x in col) for col in zip(head, *rows)]
    out = [" ".join(str(x).ljust(w) if i == 0 else str(x).rjust(w) for i, (x, w) in enumerate(zip(head, widths)))]
    out += [" ".join(str(x).ljust(w) if i == 0 else str(x).rjust(w) for i, (x, w) in enumerate(zip(r, widths))) for r in rows]
    return "\n".join(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("path")
    ap.add_argument("--top", type=int, default=20, help="rows in each table")
    ap.add_argument("--worst", type=int, default=5, help="slow frames to print")
    a = ap.parse_args()
    rows = load(a.path)
    meta = next((r for r in rows if r.get("k") == "meta"), {})
    frames = [r for r in rows if r.get("k") == "frame"]
    slow = {r["n"]: r for r in rows if r.get("k") == "slow"}
    end = next((r for r in rows if r.get("k") == "end"), {})
    events = [r for r in rows if r.get("k") == "event"]
    dev = meta.get("device", {})

    print(f"run: started by {meta.get('started_by')}, world {meta.get('world')}, spans {'on' if meta.get('spans') else 'off'}")
    print(f"device: {dev.get('adapter')} ({dev.get('backend')}, {dev.get('driver')}), profile {dev.get('profile')}, level {dev.get('level')}, window {dev.get('window')}, {dev.get('cpus')} cpus, {dev.get('ram_mb')} MiB")
    ms = [f["ms"] for f in frames]
    print(f"frames: {len(frames)} kept of {end.get('frames')} ({'truncated' if end.get('truncated') else 'complete'}); {end.get('spans')} spans seen")
    if ms:
        print(f"frame ms: avg {sum(ms)/len(ms):.1f}  p50 {pct(ms,50):.1f}  p95 {pct(ms,95):.1f}  p99 {pct(ms,99):.1f}  max {max(ms):.1f}")
    gpu = [f["gpu"] for f in frames if "gpu" in f]
    if gpu:
        print(f"gpu ms:   avg {sum(gpu)/len(gpu):.1f}  p95 {pct(gpu,95):.1f}  max {max(gpu):.1f}")

    totals, per_frame, counts = defaultdict(int), defaultdict(list), defaultdict(int)
    for f in frames:
        for name, us, n, _mx in f.get("s", []):
            totals[name] += us
            counts[name] += n
            per_frame[name].append(us)
    if totals:
        print("\nspans by total time (ms over the run; p99 is the 99th percentile of its per-frame time, in the frames it was among the costliest):")
        order = sorted(totals, key=totals.get, reverse=True)[: a.top]
        print(table([(n[:70], f"{totals[n]/1000:.1f}", counts[n], f"{pct(per_frame[n],99)/1000:.2f}") for n in order], ("span", "total ms", "calls", "p99 ms")))
    else:
        print("\nno spans in this journal (the run was not one that could capture them: VOX_AUTO_REPORT=1 or VOX_PERF_CAPTURE at start)")

    passes = defaultdict(list)
    for f in frames:
        for path, v in f.get("p", []):
            passes[path].append(v)
    if passes:
        print("\nrender passes (ms per frame, where timed):")
        order = sorted(passes, key=lambda p: -sum(passes[p]) / len(frames))[: a.top]
        print(table([(p, f"{sum(passes[p])/len(frames):.2f}", f"{pct(passes[p],95):.2f}", f"{max(passes[p]):.2f}") for p in order], ("pass", "avg", "p95", "max")))

    far = [f for f in frames if f.get("far_meshed") or f.get("far_ms", 0) > 1]
    if far:
        print(f"\nfar rings: {len(far)} frames did ring work; total {sum(f.get('far_ms',0) for f in frames):.0f} ms, {sum(f.get('far_meshed',0) for f in frames)} meshes, backlog max {max(f.get('far_backlog',0) for f in frames)}")
    mesh = sum(f.get("mesh_ms", 0) for f in frames)
    if mesh:
        print(f"chunk meshing on the frame: {mesh:.0f} ms total, backlog max {max(f.get('mesh_backlog',0) for f in frames)}; in from the world: {sum(f.get('bytes_in',0) for f in frames)} bytes, {sum(f.get('chunks_in',0) for f in frames)} chunks")
    if events:
        print("\nevents:")
        for e in events[:20]:
            print(f"  frame {e.get('n')}: {e.get('what')} {e.get('detail')}")

    worst = sorted(frames, key=lambda f: -f["ms"])[: a.worst]
    for f in worst:
        print(f"\nworst frame {f['n']}: {f['ms']:.1f} ms (gpu {f.get('gpu','?')}), t {f['t']}s")
        for name, us, n, mx in f.get("s", [])[:8]:
            print(f"  {us/1000:7.2f} ms  x{n:<4} max {mx/1000:.2f}  {name[:80]}")
        tree = slow.get(f["n"], {}).get("tree")
        if tree:
            print(f"  longest spans in start order ({len(tree)} kept):")
            for thread, name, start, dur in sorted(tree, key=lambda t: -t[3])[:12]:
                print(f"    t{thread:<3} +{start/1000:8.2f} ms  {dur/1000:7.2f} ms  {name[:70]}")


if __name__ == "__main__":
    main()
