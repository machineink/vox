#!/usr/bin/env bash
# The block-state drawing, shot: burning leaves, charred grass, snow on leaves, snow on the
# ground, and icicles under a snowy shelf. One PNG per scene, drawn by the real client (no HUD),
# into /tmp/shots/state_<name>.png (or the folder given first). Run it when fire, char, snow or
# icicles change, then look at the pictures; this script does not judge them.
#
# Usage: tools/dev/state_shots.sh [out folder, /tmp/shots] [scene names...]
#   (the pictures are state_<scene>.png, the client's logs state_<scene>.client.log)
#   e.g. tools/dev/state_shots.sh /tmp/shots burning      (just the burning tree)
#   SHOTS="name|seed|weather|prestep|after|commands" tools/dev/state_shots.sh   (try other views)
#   prestep is VOX_WEATHER_PRESTEP for the server, in seconds of weather run before anyone
#   arrives (120 is the server's default; the snow and icicle scenes use 1800, so the ground
#   has its snow when the picture is taken).
#
# How a scene is made (the server stores states in its chunk_state table and only loads them
# for chunks that exist, so the scene is made in three steps):
#   1. a fresh scratch world from data/levels/yard.json (a copy, with the scene's weather
#      written into it when the scene needs one), started once until its chunks are saved;
#   2. the server is stopped (SIGINT saves it), and the states are written into chunk_state
#      with Python's sqlite3, encoded as vox-core's ChunkStates::encode does (postcard of a
#      sorted (cell index, kind, value) list; cell index = y*1024 + z*32 + x in the 32-block
#      chunk, vox-core::world::index); the block under each state is checked against the
#      level, which Python reads as level::apply does (boxes in order, `to` inclusive, `round`
#      an ellipsoid, air clears);
#   3. the server is started again on the same database and the client takes the picture,
#      with the view set by the control page's `world:` commands (VOX_SCREENSHOT_DO).
# Burning values are the end tick mod 65536, counted from the saved sim_tick: 3000 sim ticks
# (500 ms each) is about 25 minutes, so the fire is still there for the shot.
#
# Scenes: burning (Burning 3000 ticks on 40 leaves at the crown's top, nearest the trunk: each
# burning cell's flame stands on the air above it, 1.45 blocks tall, see fire_draw.rs),
# burnt (Char 200 on a 5 by 5 patch of grass at x 6 to 10, z -5 to -1), scorched (the same patch
# laid as dirt with Char 255, the grass round it still green: the scorched patch the greening
# works from, shot from the burnt camera), far_burnt (the scorched patch seen from about 11 m off,
# from over the grass at x -34, z 4, looking at -81:-10. The client's full-detail radius is set to
# 16 m by VOX_FAR_VIEW_M (the least it allows, detail.rs), so the patch's chunks lie outside full
# detail and the far rings draw it. At the desktop's 128 m default the yard's grass cannot hold a
# camera far enough off), snowy_leaves (Snow 10,
# the leaves' snow hold, on the crown's top leaves), snow (weather snow written into the level,
# 1800 s of weather run before the world is drawn, no states), icicles (the snow weather, and a
# one-block planks shelf at y 9, x 34 to 37, z -19 to -16 added to this scene's copy of the level
# only, since the yard's eaves are two blocks thick and vox-core::icicle hangs icicles only under
# a single block with open sky above it; the camera looks up from the ground), wet (Wet 16 on the
# burnt scene's 5 by 5 grass patch at x 6 to 10, and Wet 8 on the patch beside it at x 11 to 15:
# the wet look on the tops, level 3 and level 2, with the dry grass next to them), shapes (no
# weather and no states: one of each shaped block kind on the grass at x 16 to 29, z -4 to -1,
# a few blocks south-east of the camera at x 15, z -9, which looks south-east over the patch (the
# metal box at x 10 to 13 is west of its line of sight). Stairs run from z -1 up to z -4,
# facing south so their high side is north (a stair's front is its low side, shape.rs), on
# stone bricks; then bottom and top slabs, a glass pane row, a fence row of four posts two tall,
# a cobblestone wall row, a red carpet patch, a double door (x 23 hinged low, x 24 high) two
# tall, a trapdoor, a gate, and a 3-long dirt path. The scene fails if the client or server log names
# a block the palette does not have, so a name typo in the layout shows up here), charged (no weather
# and no states: a stone block on the grass at x 18, z -2 with a lever ON on its top
# (`lever_lever_u_on`), four wires east of it, and a switch lamp at x 23; a generator at x 18, z -4
# with a switch lamp beside it at x 19. Nothing is stored: the server solves the circuit on its
# ticks, and the picture is taken 5 s after the world is drawn (VOX_SCREENSHOT_AFTER), so the lamps
# have charged. Like the
# shapes scene, it fails on an unknown block name in either log).
#
# Ground snow: the weather keeps a cover per column (vox-core::weather, snowpack: cold rain adds
# to it, air above 0.5 C melts it). The shader (assets/shaders/block.wesl) whitens every
# sky-exposed top by that cover, whatever the block: it does not read snow_hold. snow_hold is
# the state's limit for Snow on a block (leaves, and roots through snow.rs), not the ground's.
#
# The client needs a GPU (Vulkan) the way tools/dev/screenshots.sh does; set VK_ICD_FILENAMES
# yourself to choose a driver (the visual tests use Mesa's software one, see
# .github/workflows/visual.yml). The client's log for each scene is kept beside its picture as
# state_<name>.client.log.
set -euo pipefail
cd "$(dirname "$0")/../.."

out="${1:-/tmp/shots}"
shift || true
want=" $* "

level="data/levels/yard.json"

# name | seed (burning, burnt, snowy, wet, none) | weather (off = the level's own) | seconds after the
# world is drawn | commands, `;` between them
shots=(
  "burning|burning|off|120|3|time:12;fly;goto:14:20:-10;camera:first;look:-41:-23"
  "burnt|burnt|off|120|3|time:12;goto:8:0:-9;camera:first;look:180:-50"
  "scorched|scorched|off|120|3|time:12;goto:8:0:-9;camera:first;look:180:-50"
  "far_burnt|scorched|off|120|3|time:12;goto:-34:0:4;camera:first;look:-81:-10"
  "snowy_leaves|snowy|off|120|3|time:12;fly;goto:14:20:-10;camera:first;look:-41:-23"
  "snow|none|snow|1800|8|time:12;fly;goto:-10:9:-8;camera:first;look:-6:-8"
  "icicles|none|snow|1800|8|time:12;fly;goto:33:0:-12;camera:first;look:-24.5:19"
  "wet|wet|off|120|3|time:12;goto:8:0:-9;camera:first;look:180:-50"
  "shapes|none|off|120|3|time:12;goto:15:0:-9;camera:first;look:-131:-35"
  "charged|none|off|120|5|time:12;goto:15:0:-8;camera:first;look:-132:-30"
)

# SHOTS (one shot a line, in the same form) replaces the list: for trying out views
if [[ -n "${SHOTS:-}" ]]; then
  mapfile -t shots <<<"$SHOTS"
fi

cargo build --release -p vox-server -p vox-client
mkdir -p "$out"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

# Waits until the world's chunks are in the table and the count has stopped rising (the server
# writes them in one flush), at most three minutes.
wait_for_chunks() {
  python3 - "$1" <<'PY'
import sqlite3, sys, time

db = sys.argv[1]
last, stable = -1, 0
deadline = time.time() + 180
while time.time() < deadline:
    try:
        n = sqlite3.connect(db, timeout=5).execute("SELECT COUNT(*) FROM chunks").fetchone()[0]
    except sqlite3.Error:
        n = 0
    if n > 0 and n == last:
        stable += 1
        if stable >= 4:
            sys.exit(0)
    else:
        stable = 0
    last = n
    time.sleep(0.5)
sys.exit("no chunks were saved in three minutes")
PY
}

# Writes a scene's states into the stopped world's chunk_state table. Prints what it wrote.
seed_states() {
  python3 - "$1" "$2" "$3" <<'PY'
import json, math, sqlite3, sys

db, level_path, scene = sys.argv[1], sys.argv[2], sys.argv[3]
CHUNK = 32
BURNING, CHAR, SNOW, WET = 1, 2, 3, 5  # vox-core::state::Kind


def level_cells(path):
    """The blocks a level puts, cell -> block name (vox-core::level::apply)."""
    f = json.load(open(path))
    cells = {}
    for bx in f.get("boxes", []):
        lo = [min(a, b) for a, b in zip(bx["from"], bx["to"])]
        hi = [max(a, b) for a, b in zip(bx["from"], bx["to"])]
        size = [h - l for h, l in zip(hi, lo)]
        centre = [(l + h) / 2 for l, h in zip(lo, hi)]
        half = [max(s / 2 + 0.5, 0.5) for s in size]
        thick = max(1, int(bx.get("thick") or 1))
        rnd = bx.get("round")
        name = bx["block"]
        for x in range(lo[0], hi[0] + 1):
            for y in range(lo[1], hi[1] + 1):
                for z in range(lo[2], hi[2] + 1):
                    p = (x, y, z)
                    if bx.get("hollow") and all(lo[i] + thick <= p[i] <= hi[i] - thick for i in range(3)):
                        continue
                    if rnd is not None and math.sqrt(sum(((p[i] - centre[i]) / half[i]) ** 2 for i in range(3))) > rnd:
                        continue
                    if name == "air":
                        cells.pop(p, None)
                    else:
                        cells[p] = name
    for x, y, z, name in f.get("blocks", []):
        if name == "air":
            cells.pop((x, y, z), None)
        else:
            cells[(x, y, z)] = name
    return cells


def varint(n):
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def encode(entries):
    """postcard of Vec<(u16, u8, u16)>: a length, then varint, byte, varint per entry."""
    out = bytearray(varint(len(entries)))
    for idx, kind, value in sorted(entries):
        out += varint(idx) + bytes([kind]) + varint(value)
    return bytes(out)


def d2(a, b):
    return sum((a[i] - b[i]) ** 2 for i in range(3))


con = sqlite3.connect(db)
meta = con.execute("SELECT value FROM meta WHERE key = 'sim_tick'").fetchone()
sim_tick = int(meta[0]) if meta else 0
cells = level_cells(level_path)
states = {}  # (cell, kind) -> value


def put(cell, kind, value, want):
    if cells.get(cell) not in want:
        sys.exit(f"{scene}: {cell} is {cells.get(cell)}, not one of {want}")
    states[(cell, kind)] = value


if scene == "burning":
    # the fire ends 3000 sim ticks on (mod 65536, never 0: vox-core::state). The flames stand on
    # the air above a burning cell (fire_draw.rs), 1.45 blocks tall (blocks::flame_quads), so a
    # cell with air above shows its flame: the leaves on the crown's top, nearest the trunk's top
    end = (sim_tick + 3000) % 65536 or 1
    top = [c for c, n in cells.items() if n == "leaves" and (c[0], c[1] + 1, c[2]) not in cells and d2(c, (20.5, 18, -17.5)) <= 36]
    top.sort(key=lambda c: (d2(c, (20.5, 18, -17.5)), c))
    for c in top[:40]:
        put(c, BURNING, end, ["leaves"])
elif scene == "burnfields":
    # burning leaves laid on the grass by level_copy, for the fire pictures: one cell, a row of four, a 10 by 6 patch and a 7 by 4 patch
    # over the chunk edge at x 32. Each burning cell's flame stands on the air above it (fire_draw.rs)
    end = (sim_tick + 3000) % 65536 or 1
    spots = [(3, 2)] + [(x, 2) for x in range(11, 15)] + [(x, z) for x in range(18, 28) for z in range(-9, -3)] + [(x, z) for x in range(29, 36) for z in range(-9, -5)]
    for x, z in spots:
        put((x, 0, z), BURNING, end, ["leaves"])
elif scene == "burnt":
    # a 5 by 5 patch of the grass top (the grass is at y -2 and -1; the sand pit is near the
    # origin, so the patch is at x 6 to 10, z -5 to -1), charred to 200
    for x in range(6, 11):
        for z in range(-5, 0):
            c = (x, -1, z)
            if cells.get(c) == "grass" and (x, 0, z) not in cells:
                put(c, CHAR, 200, ["grass"])
elif scene == "scorched":
    # the burnt scene's patch laid as dirt by level_copy, at Char 255 on the dirt's top, under air
    for x in range(6, 11):
        for z in range(-5, 0):
            c = (x, -1, z)
            if cells.get(c) == "dirt" and (x, 0, z) not in cells:
                put(c, CHAR, 255, ["dirt"])
elif scene == "snowy":
    # snow on the crown's top leaves: a leaf with air above, up to the leaves' snow hold (10)
    holds = {b["name"]: b["snow_hold"] for b in json.load(open("data/blocks.json"))["blocks"] if "snow_hold" in b}
    top = [c for c, n in cells.items() if n == "leaves" and (c[0], c[1] + 1, c[2]) not in cells and d2(c, (20.5, 18, -17.5)) <= 81]
    for c in top:
        put(c, SNOW, min(10, holds["leaves"]), ["leaves"])
elif scene == "wet":
    # the grass tops of the burnt scene's patch (x 6 to 10, z -5 to -1) at Wet 16 (level 3), and
    # the patch beside it (x 11 to 15) at Wet 8 (level 2); the dry grass is the rest
    for x in range(6, 16):
        for z in range(-5, 0):
            c = (x, -1, z)
            if cells.get(c) == "grass" and (x, 0, z) not in cells:
                put(c, WET, 16 if x < 11 else 8, ["grass"])
else:
    sys.exit(f"no scene {scene}")
if not states:
    sys.exit(f"{scene}: no block in the level matched the scene")

rows = {}
for (cell, kind), value in states.items():
    key = tuple(c // CHUNK for c in cell)
    local = [cell[i] - key[i] * CHUNK for i in range(3)]
    idx = local[1] * 1024 + local[2] * CHUNK + local[0]
    rows.setdefault(key, []).append((idx, kind, value))
for key, entries in rows.items():
    if con.execute("SELECT 1 FROM chunks WHERE x = ? AND y = ? AND z = ?", key).fetchone() is None:
        sys.exit(f"{scene}: chunk {key} has no blocks, so it cannot hold states")
    con.execute("INSERT OR REPLACE INTO chunk_state(x, y, z, data) VALUES (?, ?, ?, ?)", (*key, encode(entries)))
con.commit()
print(f"  {scene}: {len(states)} states in {len(rows)} chunks (sim tick {sim_tick})")
PY
}

# The level copy for a scene: the level's own, or with its weather replaced.
level_copy() {
  python3 - "$level" "$1" "$2" "$3" <<'PY'
import json, sys

src, dst, weather, scene = sys.argv[1:5]
d = json.load(open(src))
if weather != "off":
    d["world"]["weather"] = weather
if scene in ("scorched", "far_burnt"):
    # the burnt patch (x 6 to 10, z -5 to -1) laid as dirt over the grass's top (y -1), so the grass
    # round it is what the greening spreads from; far_burnt uses the scorched seed (see the scenes)
    d.setdefault("blocks", []).extend([x, -1, z, "dirt"] for x in range(6, 11) for z in range(-5, 0))
if scene == "icicles":
    # a one-block shelf to hang icicles from (see the scenes above)
    d["boxes"].append({"block": "planks", "from": [34, 9, -19], "to": [37, 9, -16]})
if scene == "shapes":
    # the shaped blocks on the grass (its top is y -1), at y 0 and up, x 16 to 29, z -4 to -1.
    # Names are the palette's variant names (shape.rs variant_name). The stairs climb north from
    # z -1: step k (z = -1 - k) sits at y k, with stone bricks under it.
    cells = []
    for k in range(4):
        z = -1 - k
        cells += [[16, y, z, "stone_bricks"] for y in range(k)]
        cells.append([16, k, z, "stone_bricks_stairs_s_bottom"])
    cells += [[18, 0, -1, "planks_slab_bottom"], [19, 0, -1, "planks_slab_bottom"], [20, 0, -1, "planks_slab_top"]]
    cells += [[x, 0, -2, "glass_pane"] for x in range(18, 21)]
    cells += [[x, y, -3, "planks_fence"] for x in range(18, 22) for y in range(2)]
    cells += [[x, 0, -4, "cobblestone_wall"] for x in range(18, 21)]
    cells += [[x, 0, z, "cloth_red_carpet"] for x in range(23, 26) for z in (-2, -1)]
    for y in range(4):
        cells.append([23, y, -4, "planks_door_n_shut_low"])
        cells.append([24, y, -4, "planks_door_n_shut_high"])
    cells.append([26, 0, -2, "planks_trapdoor_n_bottom_shut"])
    cells.append([26, 0, -4, "planks_gate_n_shut"])
    cells += [[x, 0, -1, "dirt_path"] for x in range(27, 30)]
    d.setdefault("blocks", []).extend(cells)
if scene.startswith("vfire"):
    # the leaves the fire pictures' fires burn on (see seed_states), on the grass (its top is y -1)
    spots = [(3, 2)] + [(x, 2) for x in range(11, 15)] + [(x, z) for x in range(18, 28) for z in range(-9, -3)] + [(x, z) for x in range(29, 36) for z in range(-9, -5)]
    d.setdefault("blocks", []).extend([x, 0, z, "leaves"] for x, z in spots)
if scene.startswith("fires"):
    # fire blocks on the grass (its top is y -1), at y 0: one alone, a row of four, a 10 by 6 patch
    # (bigger than the 8 a flame merges to), and a 7 by 4 patch over the chunk edge at x 32
    cells = [[3, 0, 2, "fire"]]
    cells += [[x, 0, 2, "fire"] for x in range(11, 15)]
    cells += [[x, 0, z, "fire"] for x in range(18, 28) for z in range(-9, -3)]
    cells += [[x, 0, z, "fire"] for x in range(29, 36) for z in range(-9, -5)]
    d.setdefault("blocks", []).extend(cells)
if scene.startswith("aura"):
    # four figures of stone to put the effects round (about 1.8 m: a body of 3 by 2 cells and 5 high, a
    # head of 2 by 2 by 2, arms), standing on the grass (its top is y -1) in a row at z 26 to 27, their
    # middles at x 24.5 (the first, for a lone shot) and 15.5, 33.5, 42.5
    figs = []
    for x0 in (23, 14, 32, 41):
        figs += [[x, y, z, "stone"] for x in range(x0, x0 + 3) for z in range(26, 28) for y in range(0, 5)]
        figs += [[x, y, z, "stone"] for x in range(x0, x0 + 2) for z in range(26, 28) for y in range(5, 7)]
        figs += [[x, y, z, "stone"] for x in (x0 - 1, x0 + 3) for z in (26,) for y in (3, 4)]
    d.setdefault("blocks", []).extend(figs)
if scene == "charged":
    # a circuit on the grass (its top is y -1), in the open at x 18 to 23, z -4 to -2. The lever is ON
    # and stands on the stone under it, so its variant is `u` (the top of the block below, shape.rs).
    d.setdefault("blocks", []).extend([
        [18, 0, -2, "stone"],
        [18, 1, -2, "lever_lever_u_on"],
        *[[x, 1, -2, "wire_wire"] for x in range(19, 23)],
        [23, 1, -2, "switch_lamp"],
        [18, 0, -4, "generator"],
        [19, 0, -4, "switch_lamp"],
    ])
json.dump(d, open(dst, "w"))
PY
}

stop_server() {
  kill -INT "$1" 2>/dev/null || true
  wait "$1" 2>/dev/null || true
}

run_scene() {
  local name="$1" seed="$2" weather="$3" prestep="$4" after="$5" cmds="$6" port="$7"
  local db="$scratch/$name.db" copy="$scratch/$name.level.json"
  local serve=(env "VOX_WEATHER_PRESTEP=$prestep" ./target/release/vox-server --listen "127.0.0.1:$port" --name yard --db "$db" --seed "$copy" --no-snapshots --trust-moves --wet off)
  level_copy "$copy" "$weather" "$name"

  "${serve[@]}" >"$scratch/$name.server.log" 2>&1 &
  local server=$!
  sleep 1
  if ! wait_for_chunks "$db"; then
    stop_server "$server"
    echo "  $name: the world was not saved; the server's last lines:" >&2
    tail -n 20 "$scratch/$name.server.log" >&2
    return 1
  fi
  stop_server "$server"

  if [[ "$seed" != none ]]; then
    if ! seed_states "$db" "$copy" "$seed"; then
      echo "  $name: the states were not written" >&2
      return 1
    fi
  fi

  "${serve[@]}" >>"$scratch/$name.server.log" 2>&1 &
  server=$!
  sleep 2
  echo "shot $name (seed $seed, weather $weather, prestep ${prestep}s, ${after}s)"
  # far_burnt: the full-detail radius must be 16 m, so the patch's chunks are outside it and drawn by the rings
  local view_env=()
  if [[ "$name" == far_burnt ]]; then view_env=(VOX_FAR_VIEW_M=16); fi
  # FIRE_MEASURE=<label>: time the frames at the scene's camera instead of taking the picture
  if [[ -n "${FIRE_MEASURE:-}" ]]; then
    view_env+=(VOX_FRAME_LOG="$out/frames_${name}_$FIRE_MEASURE.csv" VOX_FRAME_LABEL="${name}_$FIRE_MEASURE" VOX_MEASURE_DO="$cmds" VOX_FRAME_FRAMES=400)
    env "${view_env[@]}" timeout 900 ./target/release/vox-client --world "ws://127.0.0.1:$port/ws" --name Visitor >"$scratch/$name.client.log" 2>&1 || true
  elif ! env "${view_env[@]}" VOX_SCREENSHOT="$out/state_$name.png" VOX_SCREENSHOT_AFTER="$after" VOX_SCREENSHOT_DO="$cmds" \
    VOX_SCREENSHOT_CLEAN=1 VOX_SCREENSHOT_SIZE=960x540 \
    timeout 900 ./target/release/vox-client --world "ws://127.0.0.1:$port/ws" --name Visitor >"$scratch/$name.client.log" 2>&1; then
    echo "  the client failed; its last lines:" >&2
    tail -n 20 "$scratch/$name.client.log" >&2
  fi
  stop_server "$server"
  if [[ -s "$out/state_$name.png" ]]; then
    echo "  $out/state_$name.png"
  else
    echo "  no picture for $name" >&2
    return 1
  fi
  local problems
  problems="$(grep -ci 'problem\|panic\|error' "$scratch/$name.client.log" || true)"
  echo "  client log lines with problem, panic or error: $problems (copied to $out/state_$name.client.log)"
  cp "$scratch/$name.client.log" "$out/state_$name.client.log"
  if [[ "$name" == shapes || "$name" == charged ]] && grep -qi 'unknown block\|no block called\|no such block' "$scratch/$name.client.log" "$scratch/$name.server.log"; then
    echo "  $name: a log names a block the palette does not have" >&2
    return 1
  fi
  grep -i 'bad state\|left out\|problem\|panic\|error' "$scratch/$name.server.log" | head -n 5 >&2 || true
}

port=7809
for shot in "${shots[@]}"; do
  IFS='|' read -r name seed weather prestep after cmds <<<"$shot"
  if [[ "$want" != "  " && "$want" != *" $name "* ]]; then
    continue
  fi
  port=$((port + 1))
  run_scene "$name" "$seed" "$weather" "$prestep" "$after" "$cmds" "$port" || echo "  $name failed" >&2
done
