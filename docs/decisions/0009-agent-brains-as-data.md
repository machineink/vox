# ADR 0009: Agent brains as data, Luau at the leaves, and Luau in signed packs

- **Status:** accepted (2026-12-05, agreed with the owner in the design's stress test); not built
- **Date:** 2026-12-05
- **Decider:** the owner
- **Design:** [ai-navigation.md](../design/ai-navigation.md) (including its stress-test results)
- **Amends:** [signed-packs.md](../design/signed-packs.md), owner decision 2 ("data only")
- **Builds on:** [ADR 0003](0003-lua-triggers.md) (Luau on the world server)
- **Beads:** stress test `vox-11j`

## Context

The owner wants mobiles in worlds: NPCs that walk, talk and fight, and automata (drones, carts,
patrols) driven mostly by Luau. The goal is that a new decision tree, a tuned path cost or a new
line of dialogue ships in a pack, with no recompile and no client release.

What constrains the choice:

- Luau already runs on the world server (ADR 0003) with hard budgets: 32 calls a tick, 2 ms of
  the world thread's CPU a tick, 20,000 interrupt points a call. Those budgets protect the world
  thread for every trigger in the world.
- A world of 128 awake agents thinking at the 10 Hz world tick needs 1,280 brain ticks a second;
  the scripting budget allows 320 calls.
- A path search at block resolution expands thousands of cells. A per-cell cost function in Luau
  would spend a call's points and the tick's 2 ms by itself.
- Signed packs were data only (signed-packs.md, owner decision 2). Content packs may carry Luau,
  read by a moderator. Signed packs are trusted by their publisher's key, and a world that names
  one by `min_version` takes newer versions at its next start.

## Decision

1. **Brains are behaviour trees written as JSON**, interpreted by Rust in `vox-core` (`brain`), with
   a closed list of node kinds grown only when two packs are found faking a kind with `script`
   nodes. Trees, nav profiles and dialogue graphs are data in packs or level folders, checked by
   one `validate` in `vox-core` before they run.
2. **Luau only at the leaves**: a `script` node calls one Luau function, at most every 5 ticks while
   it runs; a brain may be one Luau function called at most every 5 ticks. Both run inside the
   scripting runtime and its budgets, unchanged.
3. **No Luau callback per path node.** The search is Rust; everything a designer tunes (sizes,
   steps, drops, costs per block flag, tag and name, caps, heuristic weight) is a JSON profile.
4. **Luau may ship in signed packs** (the owner's decision), as a new kind `script` appended to the
   closed list. Only world servers run it, in the same sandbox and under the same restricted Pack
   authority as content-pack scripts; clients never fetch it. **A world runs a signed pack's
   scripts only when its entry for that pack says `"scripts": true`** (default false). The same
   per-pack opt-in pattern covers a pack's agents dealing damage (`"may_damage"`) and a running
   world taking a new version (`"live"`).

## Rationale

- Data trees are checked before they run, cost a few dozen node visits a tick in Rust, and ship in
  any pack: the "no recompile" goal without spending the scripting budget.
- Keeping Luau at the leaves keeps one sandbox, already reviewed and budgeted, rather than raising
  its caps for agents and weakening them for every trigger.
- Path costs as data cost nothing per node and say what a cost function would say in practice.
- Signed packs are how the official content and approved publishers ship; refusing Luau there
  would force every scripted agent into the separate content-pack route. The per-pack opt-in
  stands in for a moderator's reading: a publisher cannot start running code in a world that
  required its pack for textures by adding a script to a later version.

## Options considered

- **Luau for every brain.** One system, no new interpreter. Rejected: four times the calls the
  scripting runtime allows, and raising the cap weakens the world thread's protection.
- **Hard-coded brains in Rust.** Fastest. Rejected: every behaviour change is a release.
- **GOAP or HTN planners.** Rejected for version 1: harder to budget and to explain in an editor.
- **A Luau path-cost callback.** Rejected on cost (above).
- **Signed packs stay data only.** Rejected by the owner.
- **Luau in signed packs with no opt-in.** Rejected: a texture pack's next version could start
  running code in every world that names it.

## Consequences

- `vox-core` gains `agent`, `brain`, `nav` and `dialogue`, all engine-free; `signed_pack` gains the
  `script` kind. Older builds refuse manifests carrying it; agents need a protocol bump anyway.
- The node list is a format: adding a kind is code, a release and a pack `version` bump, so it
  grows slowly by design. Packs that need more use `script` nodes meanwhile.
- Trust in a signed pack's scripts rests on the publisher's key and the world owner's opt-in, not a
  moderator; the publisher list and revocations (signed-packs.md, section 5) matter more.
- signed-packs.md and content-packs.md are rewritten for the `script` kind when it is built
  (ai-navigation.md, phase N7); signed-packs.md's decision 2 already points here.
