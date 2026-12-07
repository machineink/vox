---
type: Decision
title: "Decision: Modularization Rules and the G2 Split (0.5.4)"
description: "G2 (0.5.4): files hold one concern under a 1,200-line CI ratchet, tests sit beside modules, moves are verbatim, servers log through tracing and deny unwrap and bare prints, workspace lints, a pinned toolchain; world.rs split from 17,731 to 446 lines and the client's connection rules in a pure client/session.rs."
tags: [decision, engineering, modularization, lints, tracing, vox-server, vox-world, g2]
generated: { by: agent/mcp, at: "2026-12-07T21:26:50Z" }
status: stable
---

# Modularization rules and the G2 split

The full rules and the file map are in `docs/design/modularization.md`. G2 of the 2026-12-06 playtest plan, release 0.5.4, epic `vox-wn9`.

## Rules
1. One concern per file; about 800 lines, CI ceiling 1,200 (`tools/ci/file_budget.sh`, the 36 files over it listed in `file_budget.txt` and only allowed to shrink).
2. Tests beside the module (`world/tests/`, `client/tests.rs`, `client/receive/`).
3. Moves are verbatim; only visibility changes (private to `pub(super)`, `pub(super)` to `pub(crate)`).
4. New code in the module of its concern; `world.rs` and `client/mod.rs` do not grow.
5. Servers log through `tracing` (owner, 2026-12-06); vox-server, vox-host and vox-directory deny `unwrap_used`, `print_stdout`, `print_stderr` outside tests.
6. `[workspace.lints]` for every member; new clippy warnings on a pull request's lines fail CI.
7. `rust-toolchain.toml` pins Rust 1.100 with the Dockerfile's `RUST_VERSION`.

## What the oracle decided at the C1 gate
The client's session state machine (`client/session.rs`) owns the timers, the Bye/close/no-Ready rules and the per-connection `greeted` flag; the HUD status string stays on `WorldClient`, and typed link events are deferred to G6 (`vox-f44.2`).

## Related
- [The playtest's plan](playtest-2026-12-06-plan.md)
- [The client's reconnect and Hello rules](reconnect-and-hello-rules.md): the rules session.rs now holds.
- [Project audit 2026-12-05](../status/project-audit-2026-12-05.md): the findings this answers.
