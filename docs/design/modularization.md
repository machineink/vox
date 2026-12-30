# Modularization: the rules, and what G2 moved

Status: **built (G2, 2026-12-07)**. Follows the 2026-12-05 audit (`docs/design/audit-2026-12-05.md`:
"`world.rs` is 13,069 lines… 136 bare prints in the three servers") and the playtest plan (knowledge
`decisions/playtest-plan-in-six-goals`). The plan was a sonnet architect's, checked by an opus oracle.

## The rules

1. **A file holds one concern, at most about 800 lines; a function at most about 150.** CI enforces
   a ceiling of 1,200 lines for any non-test Rust file (`tools/ci/file_budget.sh`). The 36 files
   already over it are listed in `tools/ci/file_budget.txt` with their size; each may only shrink,
   and leaves the list once it is under the ceiling.
2. **Tests live beside the module, not inside it**, once they pass about 150 lines: `<module>/tests/`
   or a child file (`client/tests.rs`). A test module keeps reaching private items through
   `use crate::<module>::*` or `super::`.
3. **Moves are verbatim.** A move commit changes nothing but where code lives and the visibility it
   needs: a private method moved to a child module becomes `pub(super)`, a `pub(super)` one
   `pub(crate)`. Review it with `git diff --color-moved`. Behaviour changes go in their own commits.
4. **New code goes in the module of its concern**, not in the root file. `world.rs` and
   `client/mod.rs` get no net growth.
5. **Servers log through `tracing`.** No bare `println!` or `eprintln!` in library code: the three
   server crates deny `clippy::print_stdout`, `print_stderr` and `unwrap_used` outside tests.
   Each `main.rs` installs the subscriber (stderr, `info`, `RUST_LOG` to change it); the CLI's own
   output stays `println!` in `main.rs`.
6. **Lints are policy.** `[workspace.lints]` in the root `Cargo.toml` lists only lints the tree
   passes; every member opts in with `[lints] workspace = true`. New clippy warnings on a pull
   request's lines fail CI (`tools/ci/clippy_new.sh`).
7. **The toolchain is pinned** in `rust-toolchain.toml` to the Dockerfile's `RUST_VERSION`; bump
   both together.

## What moved

### `bins/vox-server/src/world.rs`: 17,731 lines to 446

- **Tests**: 34 modules into `world/tests/<name>.rs` (vox-21n.18).
- **`impl WorldState` by concern**:

  | File | What |
  | --- | --- |
  | `world/open.rs` | opening a world |
  | `world/persist.rs` | saving |
  | `world/entities_sync.rs` | keeping entities in step |
  | `world/join.rs` | joining and watching |
  | `world/health.rs` | health and Limbo |
  | `world/sim_tick.rs` | the sim tick |
  | `world/entity_edits.rs` | edits to entities |
  | `world/builds.rs` | builds, fills, copy and paste |
  | `world/edits.rs` | block edits |
  | `world/message.rs` | message dispatch |
  | `world/scripts.rs` | Luau triggers |
  | `world/stream.rs` | streaming by view |
  | `world/far_send.rs` | far tiles per player |
  | `world/lighting.rs` | the light field's world side |
  | `world/neighbours_io.rs` | borders over the neighbour link |
  | `world/crossing.rs` | doorways, edges and the way down |

- **Free helpers**:

  | File | What |
  | --- | --- |
  | `world/consts.rs` | the shared numbers |
  | `world/margin.rs` | planet tiles' margins |
  | `world/far_build.rs` | building far tiles off the world thread |
  | `world/circuits.rs` | circuit helpers |
  | `world/edit_helpers.rs` | edit helpers |
  | `world/audit.rs` | audit helpers |
  | `world/owners.rs` | owner helpers |
  | `world/open_helpers.rs` | helpers for opening a world |
  | `world/weather.rs` | weather helpers |
  | `world/tables.rs` | table helpers |
  | `world/lightning.rs` | lightning helpers |
  | `world/flora_heat.rs` | flora and heat helpers |
  | `world/settings_rules.rs` | settings rules |
  | `world/voice.rs` | voice helpers |
  | `world/script_view.rs` | the script view |

- **What `world.rs` keeps**: the module's imports, `run` (the event loop), and the few methods
  every part uses (`send_to`, `broadcast`, `reach`, `settings_now`, `leave`).
- **Not moved**: `WorldState` itself stays in `lib.rs`; its fields are private to the crate root,
  so moving it would mean widening every field.

### The client (`crates/vox-world/src/client/`)

- **Tests**: `mod.rs`'s tests are now `client/tests.rs`, and `receive.rs`'s five test modules are now
  `client/receive/*.rs`.
- **The link's types** (`Incoming`, `Link`, `open_link`, `allowed_before_hello`) moved into `client/link.rs`.
- **`client/session.rs`** is a pure, clock-free state machine for one connection's lifecycle:
  - the redial timers, the wait for Ready, the correction notice and the respawn ask;
  - Bye, close and no-Ready handling as functions of plain facts returning an `Act` that
    `WorldClient::apply` carries out;
  - the per-connection `greeted` flag.

  These are G1's rules (knowledge `decisions/reconnect-and-hello-rules`), with their tests as its event
  table. The HUD's status text stays on `WorldClient`. Typed link events in place of status strings
  are deferred to G6 (bead `vox-f44.2`).

## Still to do

- `client/mod.rs` (2,409 lines) and the other 35 listed files shrink as they are next touched.
- `message.rs` can be split by message family (vox-6iq.1.12's follow-up).
- Supply chain: `cargo deny` and Dependabot (vox-6iq.1.7) are still open.
