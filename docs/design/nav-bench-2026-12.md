# Nav bench, 2026-12-05

What block-level A* (`vox_core::nav::find_path`) costs on our worlds, before any cache. Phase N0 of
[ai-navigation.md](ai-navigation.md) asked for these numbers so the search budgets in its section 8
come from measurements. Bead `vox-agt.6`.

- **Command**: `cargo run --release -p vox-core --example nav_bench`
  ([nav_bench.rs](../../crates/vox-core/examples/nav_bench.rs)).
- **Machine**: AMD Ryzen AI 9 HX PRO 370, release build. The machine was busy with other builds
  during the run (load average above 100), so the times may run high. The expansion counts are
  exact and do not depend on load. An earlier run on the same code gave times within about 10%.
- **What it runs**: 200 floor starts a world (the lowest standable cell of a random column). Each
  start gets a goal 8, 16, 32 and 64 m away in a seeded direction, snapped to a standable cell
  within 4 cells. A goal that cannot be snapped is skipped. The agent is a player
  (`Size::PLAYER`, `Moves::PLAYER`), every cell costs 1, `max_nodes` is 32,768, and the heuristic
  weights are 1.0 and 1.2.
- **What it does not include**: the nav layer cache. Every cell a search touches is tested with
  `standable` against `World::solid`. That function counts every block that is not air as solid,
  water and leaves included.

## Results

Expansions and times are over the searches that reached their goal. "Capped" searches hit the
32,768-node cap: their goal could not be reached (another island, say), and each one cost the
full cap.

### The home planet's landing tile (1,280 chunks)

| distance (m) | weight | skipped | runs | found % | capped % | expanded p50 | p95 | max | time µs p50 | p95 | max |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 8 | 1 | 9 | 191 | 100.0 | 0.0 | 155 | 241 | 272 | 6443 | 10768 | 12771 |
| 8 | 1.2 | 9 | 191 | 100.0 | 0.0 | 30 | 32 | 42 | 1230 | 1551 | 1945 |
| 16 | 1 | 30 | 170 | 100.0 | 0.0 | 480 | 862 | 937 | 19720 | 37169 | 53610 |
| 16 | 1.2 | 30 | 170 | 100.0 | 0.0 | 60 | 65 | 68 | 2409 | 3107 | 4834 |
| 32 | 1 | 57 | 143 | 100.0 | 0.0 | 2014 | 3379 | 3667 | 82482 | 134343 | 186000 |
| 32 | 1.2 | 57 | 143 | 100.0 | 0.0 | 124 | 132 | 142 | 5038 | 6188 | 9336 |
| 64 | 1 | 144 | 56 | 100.0 | 0.0 | 7373 | 11851 | 12060 | 316258 | 486243 | 567869 |
| 64 | 1.2 | 144 | 56 | 100.0 | 0.0 | 251 | 258 | 264 | 9873 | 12259 | 14559 |

### Islands (716 chunks)

| distance (m) | weight | skipped | runs | found % | capped % | expanded p50 | p95 | max | time µs p50 | p95 | max | capped time µs p50 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 8 | 1 | 91 | 109 | 90.8 | 7.3 | 178 | 1158 | 7394 | 13416 | 110282 | 727938 | 2612346 |
| 8 | 1.2 | 91 | 109 | 90.8 | 7.3 | 35 | 1125 | 6835 | 3192 | 105063 | 649966 | 2587913 |
| 16 | 1 | 133 | 67 | 82.1 | 17.9 | 535 | 1366 | 1577 | 37920 | 96525 | 163853 | 2615418 |
| 16 | 1.2 | 133 | 67 | 82.1 | 17.9 | 101 | 665 | 1401 | 9362 | 45296 | 81798 | 2683920 |
| 32 | 1 | 186 | 14 | 78.6 | 21.4 | 1837 | 4208 | 4208 | 142932 | 355724 | 355724 | 3702721 |
| 32 | 1.2 | 186 | 14 | 78.6 | 21.4 | 231 | 4670 | 4670 | 22759 | 432196 | 432196 | 3521604 |
| 64 | 1 | 198 | 2 | 0.0 | 100.0 | - | - | - | - | - | - | 3003049 |
| 64 | 1.2 | 198 | 2 | 0.0 | 100.0 | - | - | - | - | - | - | 3436416 |

### The yard level (20 chunks) and the Crypt (8 chunks)

Both are small (about 26 x 18 m and 12 x 12 m), so only the short rows have runs. `crypt_gate`, a
17 x 13 block pad, holds no goal 8 m away and is left out.

| world | distance (m) | weight | runs | found % | expanded p50 | p95 | max | time µs p50 | p95 |
|---|---|---|---|---|---|---|---|---|---|
| yard | 8 | 1 | 127 | 92.1 | 152 | 265 | 754 | 6411 | 12728 |
| yard | 8 | 1.2 | 127 | 92.1 | 32 | 186 | 533 | 1584 | 7739 |
| yard | 16 | 1 | 60 | 91.7 | 516 | 1246 | 2590 | 20947 | 58477 |
| yard | 16 | 1.2 | 60 | 91.7 | 90 | 902 | 3976 | 3578 | 52792 |
| crypt | 8 | 1 | 59 | 100.0 | 150 | 230 | 326 | 7790 | 11224 |
| crypt | 8 | 1.2 | 59 | 100.0 | 31 | 55 | 130 | 1456 | 4105 |
| crypt | 16 | 1 | 4 | 100.0 | 438 | 808 | 808 | 31917 | 46040 |
| crypt | 16 | 1.2 | 4 | 100.0 | 328 | 356 | 356 | 23150 | 24089 |

In the yard, the partial searches (about 8%) end short of a goal walled off inside a building.
None of them hit the cap.

## Reading

1. **An expansion costs about 40 µs without a cache.** For example, the planet at 16 m and weight
   1 takes 19.7 ms for 480 nodes. That is about 1,300 `World::solid` lookups an expansion: the
   player's box is 3 x 3 x 8 cells, tested for each of 8 neighbours, each climb and drop tried,
   and each diagonal's two sides. The design's 1 ms agent budget therefore buys about 25
   expansions a tick. Section 8's starting figure of 16,384 expansions a world a tick would take
   about 650 ms. **The nav layer cache (`vox-agt.13`) is not an optimisation; agents cannot run
   without it.** A per-search memo of `standable` is a cheap first step: a cell is tested about 8
   times a search, once from each neighbour.
2. **A weight of 1.2 is the right default.** On open ground it cuts expansions 5 to 30 times
   (planet, 64 m: 7,373 down to 251), and the path stays on the planet's goals 100% of the time.
   Expansions grow about linearly with distance at 1.2 (about 4 a metre), but with the square of
   the distance at 1.0. Behind walls (the yard, islands) the p95 stays high at either weight: the
   search floods a building or a cove whatever the weight.
3. **Unreachable goals are the cost.** On the islands, 7 to 21% of goals are on another island.
   Each of those searches spends the whole node cap, about 2.6 to 3.7 s uncached at 32,768 nodes.
   A smaller `max_nodes` bounds that waste. The found searches at 16 m need at most 1,577
   expansions (p95 1,366 at weight 1, 902 at 1.2), so a `max_nodes` of 2,048 loses no reachable
   short trip measured here. The real fix is to know before searching that a goal is in another
   region, which the portal graph of phase N4 gives.
4. **The 16 m short trip stands.** Block-level A* within 16 m found every reachable goal measured
   within 1,577 expansions. Two-level search (N4) is not needed sooner for short trips. It is
   needed for anything longer than 16 m on broken ground: 32 m on the islands reaches a p95 of
   4,670.

## Layer builds

The nav layer cache (`vox-agt.13`) builds a chunk's layer with `nav::standable_box`: one read of
the blocks round the chunk (a 34 x 40 x 34 box for a player), then a summed-volume table, so each
of the chunk's 32,768 cells is answered in constant time, exactly as `standable` answers it.
`cargo run --release -p vox-core --example nav_bench -- --layers` times it on up to 64 chunks of
each world that have a standable cell, reading the blocks a row at a time
(`NavWorld::solid_run`, a chunk looked up once a row). The machine was busy (load average about
30), so two runs differ:

| world | chunks | standable cells a chunk | time µs p50 (run 1, run 2) | p95 (run 1, run 2) |
|---|---|---|---|---|
| yard | 8 | 822 | 2952, 954 | 3073, 1080 |
| islands | 64 | 178 | 1240, 1499 | 1494, 2915 |
| crypt | 4 | 682 | 949, 1353 | 1076, 1376 |
| home planet, landing tile | 64 | 1024 | 1037, 789 | 1421, 1120 |

A layer takes about 1 ms, about half of it reading the blocks (some 10 ns a cell through
`Chunk::get`) and half the table. Built cell by cell with `standable` over `World::solid`, the
same layer took 52 ms; over a copy of the blocks, 8 ms. Layers are kept (256 a size) and rebuilt
only when a block in reach changes, so a world rebuilds one a tick when any waits and more only
while the agents' time lasts.

The section 8 numbers these lead to are in [ai-navigation.md](ai-navigation.md#8-budgets-and-caps-starting-numbers-phase-n0-replaces-the-search-ones-with-measurements).
The searches are rerun with the cache once agents run in the world tick (`vox-agt.14`), and the
per-expansion cost above is replaced with the cached figure.
