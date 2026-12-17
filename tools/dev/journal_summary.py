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


def pearson(xs, ys):
    n = len(xs)
    if n < 5:
        return None
    mx, my = sum(xs) / n, sum(ys) / n
    sx = sum((x - mx) ** 2 for x in xs) ** 0.5
    sy = sum((y - my) ** 2 for y in ys) ** 0.5
    if sx == 0 or sy == 0:
        return None
    return sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / (sx * sy)


def table(rows, head):
    widths = [max(len(str(x)) for x in col) for col in zip(head, *rows)]
    out = [" ".join(str(x).ljust(w) if i == 0 else str(x).rjust(w) for i, (x, w) in enumerate(zip(head, widths)))]
    out += [" ".join(str(x).ljust(w) if i == 0 else str(x).rjust(w) for i, (x, w) in enumerate(zip(r, widths))) for r in rows]
    return "\n".join(out)


def system(r):
    """The machine, from the journal's `system` record."""
    if not r:
        return
    os_, cpu, mem, gpu = r.get("os", {}), r.get("cpu", {}), r.get("memory", {}), r.get("gpu", {})
    print(f"system: {os_.get('name') or os_.get('family')} kernel {os_.get('kernel')}, {os_.get('session') or '?'} session{' (gamescope)' if os_.get('gamescope') else ''}")
    print(f"  cpu: {cpu.get('model')}, {cpu.get('logical')} threads, governor {cpu.get('governor')}, {cpu.get('min_mhz')}-{cpu.get('max_mhz')} MHz")
    print(f"  memory: {mem.get('ram_mb')} MiB RAM, {mem.get('swap_mb')} MiB swap{', zram' if mem.get('zram') else ''}")
    lim = gpu.get("limits", {})
    print(f"  gpu: {gpu.get('name')} {gpu.get('type')} ({gpu.get('backend')}, {gpu.get('driver')} {gpu.get('driver_info')}), vram {gpu.get('vram_total_mb')} MiB, gtt {gpu.get('gtt_total_mb')} MiB, max texture {lim.get('max_texture_2d')}, array layers {lim.get('max_texture_array_layers')}")
    d = r.get("display", {})
    mons = ", ".join(f"{m.get('width')}x{m.get('height')}@{m.get('refresh_hz')}" for m in d.get("monitors", []))
    w = d.get("window") or {}
    print(f"  display: window {w.get('width')}x{w.get('height')}, ui scale {d.get('ui_scale')}, monitors {mons or '?'}")
    pw = r.get("power", {})
    sup = ", ".join(f"{x.get('kind')} {x.get('status') or ('online' if x.get('online') else 'offline')}{' ' + str(x.get('capacity_pct')) + '%' if x.get('capacity_pct') is not None else ''}" for x in pw.get("supplies", []))
    print(f"  power: {sup or '?'}, profile {pw.get('profile')}")
    v = r.get("versions", {})
    print(f"  game {v.get('game')} (bevy {v.get('bevy')}, protocol {v.get('protocol')}), locale {r.get('locale')}")
    env = r.get("env", {})
    if env:
        print("  env: " + " ".join(f"{k}={val}" for k, val in sorted(env.items())))
    print()


def memory(rows, top):
    """Memory over the run, what the assets hold, and the GPU allocator's largest users."""
    recs = [r for r in rows if r.get("k") == "memory"]
    if recs:
        print("\nmemory (MiB; the heap is the game's own counted allocations, rss includes the driver's):")
        out = []
        for r in recs:
            p, h, a_, v, g = r.get("process", {}), r.get("heap", {}), r.get("assets", {}), r.get("vram", {}), r.get("gpu_allocator", {})
            img, msh = a_.get("images", {}), a_.get("meshes", {})
            out.append((r.get("at"), r.get("t"), p.get("rss_mb"), p.get("peak_mb"), p.get("anon_mb"), h.get("live_mb"), img.get("count"), img.get("mb"), f"{msh.get('count')} ({msh.get('gpu_only')} gpu only)", g.get("allocated_mb"), g.get("reserved_mb"), v.get("used_mb"), v.get("gtt_used_mb")))
        print(table(out, ("at", "t", "rss", "peak", "anon", "heap", "images", "img mb", "meshes", "gpu alloc", "gpu rsvd", "vram used", "gtt used")))
        if len(recs) > 1:
            first, last = recs[0], recs[-1]
            grew = (last.get("heap", {}).get("live_mb") or 0) - (first.get("heap", {}).get("live_mb") or 0)
            churn = (last.get("heap", {}).get("allocs") or 0) - (first.get("heap", {}).get("allocs") or 0)
            secs = max((last.get("t") or 0) - (first.get("t") or 0), 1)
            print(f"  over the run: heap {grew:+.1f} MiB, {churn / secs:,.0f} allocations a second, rss {(last.get('process', {}).get('rss_mb') or 0) - (first.get('process', {}).get('rss_mb') or 0):+.0f} MiB")
        fm = recs[-1].get("assets", {}).get("images", {}).get("by_format")
        if fm:
            print("  images by format: " + ", ".join(f"{f} x{n} {mb} MiB" for f, n, mb in fm[:8]))
    tex = next((r for r in rows if r.get("k") == "textures"), None)
    if tex and tex.get("images"):
        print("\nlargest images (name, w x h x layers, format, mips, MiB):")
        for n, w, h, l, f, m, mb in tex["images"][: min(top, 12)]:
            print(f"  {mb:7.1f}  {n[:50]:50} {w}x{h}x{l} {f} mips {m}")
    if tex and tex.get("meshes"):
        print("largest meshes held by the game (those on the GPU only are not listed):")
        for n, v, mb in tex["meshes"][:5]:
            print(f"  {mb:7.1f}  {n[:50]:50} {v} vertices")
    al = next((r for r in rows if r.get("k") == "allocator"), None)
    if al:
        t = al.get("totals", {})
        print(f"\ngpu allocator: {t.get('allocated_mb')} MiB allocated in {t.get('allocations')} allocations, {t.get('reserved_mb')} MiB reserved in {t.get('blocks')} blocks; largest by name:")
        print(table([(n[:60], c, mb) for n, c, mb in al.get("top", [])[: min(top, 15)]], ("name", "count", "MiB")))
    print()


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
    system(next((r for r in rows if r.get("k") == "system"), None))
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

    memory(rows, a.top)
    samples = [r for r in rows if r.get("k") == "sample"]
    if samples:
        series = defaultdict(list)
        for r in samples:
            for k, v in r.get("g", {}).items():
                series[k].append((r["t"], v))
        print(f"\ngauges ({len(samples)} samples, one a second; a gauge the machine did not give is not here):")
        grows = []
        for k in sorted(series):
            v = [x for _, x in series[k]]
            grows.append((k, f"{min(v):.1f}", f"{sum(v)/len(v):.1f}", f"{pct(v,95):.1f}", f"{max(v):.1f}"))
        print(table(grows, ("gauge", "min", "avg", "p95", "max")))
        # what moves with the frame rate: each gauge against fps, second by second
        fps = {t: v for t, v in series.get("fps", [])}
        if len(fps) >= 5:
            found = []
            for k, pts in series.items():
                if k in ("fps", "frame_ms_max"):
                    continue
                xs = [fps[t] for t, _ in pts if t in fps]
                ys = [v for t, v in pts if t in fps]
                r = pearson(xs, ys)
                if r is not None and abs(r) >= 0.5:
                    found.append((abs(r), k, r))
            if found:
                print("\nmoves with fps (|r| >= 0.5 over the seconds of the run; a link, not a cause):")
                for _, k, r in sorted(found, reverse=True)[:10]:
                    print(f"  {k:<22} r = {r:+.2f}")
        # a clock that fell or a part that ran hot
        flags = []
        for clk in ("cpu_mhz_avg", "gpu_mhz"):
            v = [x for _, x in series.get(clk, [])]
            if len(v) >= 5 and max(v) > 0 and min(v) < 0.75 * max(v):
                flags.append(f"{clk} fell to {min(v):.0f} from {max(v):.0f} MHz: held down (power, heat, or idle)")
        for t, limit in (("gpu_temp_c", 85), ("cpu_temp_c", 90)):
            v = [x for _, x in series.get(t, [])]
            if v and max(v) >= limit:
                flags.append(f"{t} reached {max(v):.0f} C")
        w = [x for _, x in series.get("gpu_power_w", [])]
        cap = [x for _, x in series.get("gpu_power_cap_w", [])]
        if w and cap and max(cap) > 0 and pct(w, 95) >= 0.95 * max(cap):
            flags.append(f"gpu power ran at its cap ({max(cap):.0f} W): the GPU was power-limited")
        if series.get("battery_discharging") and sum(x for _, x in series["battery_discharging"]) > 0:
            flags.append("on battery")
        for k in ("psi_cpu_pct", "psi_mem_pct"):
            v = [x for _, x in series.get(k, [])]
            if v and max(v) >= 20:
                flags.append(f"{k} reached {max(v):.0f}: something waited on it")
        if flags:
            print("\nflags:")
            for f in flags:
                print("  " + f)

    # slow frames by where they happened: the events the client writes for a frame over 33 ms,
    # `ms world x y z chunk_x chunk_z speed grounded`, grouped by world and chunk
    spots = defaultdict(list)
    for e in events:
        if e.get("what") != "slow":
            continue
        p = e.get("detail", "").split()
        if len(p) >= 9:
            try:
                spots[(p[1], int(float(p[5])), int(float(p[6])))].append((float(p[0]), float(p[7]), p[8] == "1"))
            except ValueError:
                pass
    if spots:
        print("\nslow frames (over 33 ms) by place (world, chunk of 32 blocks):")
        rows_ = sorted(spots.items(), key=lambda kv: -len(kv[1]))[: a.top]
        print(table([(f"{w} ({cx},{cz})", len(v), f"{sum(x[0] for x in v)/len(v):.0f}", f"{max(x[0] for x in v):.0f}", f"{sum(x[1] for x in v)/len(v):.1f}", f"{sum(x[2] for x in v)}/{len(v)}") for (w, cx, cz), v in rows_], ("place", "slow", "avg ms", "max ms", "avg speed", "grounded")))
    # and where the player was in each second, against that second's frame rate
    loc = [(r["t"], r["g"]) for r in samples if "chunk_x" in r.get("g", {}) and "fps" in r.get("g", {})]
    if loc:
        by = defaultdict(list)
        for _, g in loc:
            by[(int(g["chunk_x"]), int(g["chunk_z"]))].append(g["fps"])
        worst = sorted(by.items(), key=lambda kv: sum(kv[1]) / len(kv[1]))[:5]
        print("\nchunks by lowest average fps (seconds spent there):")
        for (cx, cz), v in worst:
            print(f"  ({cx},{cz})  avg {sum(v)/len(v):.0f} fps over {len(v)} s")
        speeds = [g.get("speed", 0) for _, g in loc]
        fp = [g["fps"] for _, g in loc]
        r = pearson(speeds, fp)
        if r is not None:
            print(f"speed vs fps: r = {r:+.2f} (moving fast: ring replans and streaming)")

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
