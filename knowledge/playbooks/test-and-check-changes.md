---
type: Playbook
id: test-and-check-changes
title: Test and check a change
description: Run tests, clippy, the file budget, link and knowledge checks and the web app tests before a pull request; CI adds wasm and DLSS checks and the visual tests.
tags:
  - playbook
  - testing
  - ci
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/development.md#L62-L85"
    title: Test commands
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L61-L87"
    title: Rust job
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L212-L239"
    title: The gate
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci/file_budget.sh#L1-L13"
    title: Line budget
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci/clippy_new.sh#L1-L10"
    title: Clippy on added lines
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/visual_test.py#L1-L20"
    title: Visual tests
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L12"
    title: Determinism check
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/development.md#L119-L121"
    title: Signed pack files
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1768-L1788"
    title: What the pack test compares
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L554-L557"
    title: Done means
  - id: s10
    resource: https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/knowledge.sh
    title: The knowledge base's check
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/web_e2e.py#L35-L50"
    title: The pages the web test drives
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/editor-camera-and-volumes.md#L382-L386"
    title: The editor test's last run
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/light_test.py#L1-L103"
    title: The light's end-to-end test
  - id: s12
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows
    title: CI workflows, none of which names light_test
links:
  - rel: relates-to
    to: github-actions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: merge-a-pull-request
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: measure-performance
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: publish-the-official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shared-code-builds-for-wasm
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Steps

1. Run the tests: `cargo test --workspace`.[^s1][^s9]
2. Lint: `cargo clippy --workspace`. The tree has old warnings; add none. CI counts only warnings on added lines: `tools/ci/clippy_new.sh origin/main`.[^s1][^s5]
3. Check file sizes: `bash tools/ci/file_budget.sh`. A non-test Rust file may hold 1,200 lines; listed larger ones may only shrink.[^s4]
4. Check links: `tools/dev/check_links.sh`.[^s1]
5. If you changed `knowledge/`, run `tools/dev/knowledge.sh check` ([akb](../technologies/akb.md)).[^s10]
6. Web apps: `(cd apps/site && bun run typecheck && bun test)`.[^s1]
7. If you touched shared code, check the browser build: `cargo check -p vox-client --target wasm32-unknown-unknown`.[^s2]
8. If you touched the planet generator, run `tools/dev/wasm_golden.sh`: native and wasm hashes must match. It needs node and is not a CI step.[^s7][^s2]
9. For Vox Stream rendering: `cargo build --release`, then `python3 tools/test/visual_test.py`. Use `xvfb-run` without a display. References depend on the renderer.[^s6]
10. If you changed the [light field](../decisions/light-in-three-parts.md): `cargo build --release -p vox-server -p vox-client`, then `python3 tools/test/light_test.py`. It judges real client pixels of two sealed rooms, and no CI workflow runs it.[^s11][^s12]

The `tools/test/*_e2e.py` browser tests are run by hand.[^s1]

`web_e2e.py` still drives the old pages (`#tab-up`, `#go`, `#enter`), which the React site does not have, so expect it to fail at sign-up (read, not run).[^s13] `editor_e2e.py` passed by hand on 2026-12-01.[^s14]

# CI

The Rust job also runs `cargo check --workspace`, checks the client with `--features dlss`, verifies the signed pack manifests and runs the clippy script's self-test.[^s2] `gate` passes only when the rust, site, launcher and docs jobs all passed.[^s3]

# Watch out

Most files under `assets/` and `data/` are in the signed official pack.[^s8] Changing a packed file in `data/`, `assets/fonts` or `assets/blocks` fails a test until the pack is signed again, which needs the owner's key.[^s8] The test does not compare models, `assets/props` or sounds, so nothing warns you about those.[^s15]

# It worked if

Every command exits 0 and the pull request's checks are green.[^s3]

[^s1]: [Test commands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/development.md#L62-L85)
[^s2]: [Rust job](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L61-L87)
[^s3]: [The gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L212-L239)
[^s4]: [Line budget](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci/file_budget.sh#L1-L13)
[^s5]: [Clippy on added lines](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci/clippy_new.sh#L1-L10)
[^s6]: [Visual tests](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/visual_test.py#L1-L20)
[^s7]: [Determinism check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L12)
[^s8]: [Signed pack files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/development.md#L119-L121)
[^s15]: [What the pack test compares](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1768-L1788)
[^s9]: [Done means](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L554-L557)
[^s10]: [The knowledge base's check](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/knowledge.sh)
[^s13]: [The pages the web test drives](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/web_e2e.py#L35-L50)
[^s14]: [The editor test's last run](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/editor-camera-and-volumes.md#L382-L386)
[^s11]: [The light's end-to-end test](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/light_test.py#L1-L103)
[^s12]: [CI workflows, none of which names light_test](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows)

## Related

- relates-to: [GitHub Actions](../technologies/github-actions.md)
- relates-to: [Merge a pull request](merge-a-pull-request.md)
- relates-to: [Measure performance](measure-performance.md)
- relates-to: [Publish the official pack](publish-the-official-pack.md)
- relates-to: [Shared code must work on wasm32](../constraints/shared-code-builds-for-wasm.md)
