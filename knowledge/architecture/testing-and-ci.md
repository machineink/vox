---
type: Process
title: Testing and Continuous Integration
description: "What the tests cover, how to run them (unit, integration, visual, browser end-to-end) and what CI does."
tags: [process, testing, ci, github-actions]
generated: { by: agent/mcp, at: "2026-12-20T01:04:59Z" }
status: stable
code_refs: [.github/workflows/visual.yml, .github/workflows/stream.yml, tools/test/visual_test.py, tools/test/web_e2e.py, testdata/]
---

# Testing and CI

## Commands
```
cargo test --workspace --release        # all unit and integration tests
python3 tools/test/visual_test.py       # render fixed scenes, compare with testdata/visual/ref/
python3 tools/test/visual_test.py --update   # accept new references (make your own on a new GPU)
python3 tools/test/web_e2e.py OUT_DIR   # browser: sign up, make a character, enter the Void
bun install && (cd apps/site && bun test)    # site tests
tools/dev/play-local.sh                 # run three local worlds and join as a guest
```
Linux needs `libasound2-dev libudev-dev`; CI also uses `libwayland-dev libxkbcommon-dev mesa-vulkan-drivers xvfb python3-pil`.

## Counts (2026-11-26, main at `7c4e517`: all passed, 2 min 20 s warm)
256 passed, 0 failed, 1 ignored. vox_avatar 85, vox-world 48, vox-core 51, avatar-voice 21 (+1 ignored), vox-server 16, vox-relay 13, vox-directory 12, vox-format 7, vox-link 2, vox-client 1. Site: 1 test file (not run).

## What the tests pin
- **Voice**: real-voice regression (`crates/avatar-voice/src/tests_real.rs`): pitch vs Praat, vowels, no false tilts; laugh/sing on real recordings. Fixtures in `testdata/real/`.
- **Viewer questions**: nothing airs unheard, limits, bans across restarts, blocked words, broken WAVs, a full fake-Twitch login and upload with a real recording, the page exposes no control commands.
- **Chat**: IRC parsing against a fake IRC server, flood limits, dress-up permissions, head fit for every character.
- **Output**: OBS shared-memory header byte for byte, NV12 range, OBS-style reader, comic strip and cards.
- **Worlds**: chunk keys, RLE, edit checks, raycasts, box mover, moves budget, levels, prediction, weather, portals, sky; server over real sockets (one edit order, refusals only to sender, rate limit, restart keeps edit numbers, snapshots and restore).
- **Format**: region blob round trips, crafted blobs refused, store and snapshots.
- **Network**: pose packing, playout clock, ADPCM SNR, jitter buffer; relay fan-out, expiry, simulated delay/loss, new rate limits.
- **Directory**: accounts, economy (5), Steam/Discord against stand-ins (forged or repeated-key answers refused).
- **Sim clock**: identical motion tick for tick at 30, 60 and 144 fps.
Rendering and Bevy systems are verified by headless runs and screenshots, not assertions.

## Gaps
Tests write into the project folder; `web_e2e.py` is not in CI; no test of the control page's JavaScript; no macOS, real GPU or Windows run.

## CI (`.github/workflows/`)
- **visual.yml**: push to `main`, pull requests, manual. Ubuntu 24.04, Mesa software Vulkan, Xvfb, `cargo build --release -p vox_avatar`, `visual_test.py`; uploads the report. References came from Linux software rendering.
- **avatar.yml** (was windows.yml): on `avatar-v*` tags (vox-avatar has its own releases; Vox uses `v*`): `cargo test --release -p vox_avatar`, Windows build and NSIS installer, Linux build in the Steam Linux Runtime SDK, signed and attested release files, optional Steam upload. Never run.
- **servers.yml**: on `v*` tags, the self-hosting servers for linux x64 and arm64. Never run.
- **Release packaging** in CI's docs job: `tools/release/test_pack.py` and `tools/ci/release_dry_run.sh`.
- **ci.yml (the pull request gate)**: every pull request, every push to `main`, manual. Jobs `rust` (`cargo test --workspace --locked` after touching avatar-voice, `cargo check --workspace`, the wasm32 `vox-client` check, and `tools/ci/clippy_new.sh`: cargo's JSON clippy output intersected with the lines the PR adds, so old warnings do not block), `site` (site typecheck, tests and build; the edge Worker's tests, typecheck and build), `docs` (link check, `okf validate knowledge --strict --drift`, actionlint, `bash -n` of the scripts; okf v0.9.0 and actionlint v1.7.12 pinned by sha256), and `gate`, which passes only when the three passed. The owner must require `gate` on `main` in branch protection; until then it is advisory. Proved on GitHub: green on the real PR, red on a scratch branch with a failing test, red on one with a planted clippy warning.
- **Still not run in CI**: the browser end-to-end test (`tools/test/web_e2e.py`, `editor_e2e.py`).

Related: `status/test-results`, `status/verification-gaps`.

# Related Concepts
- [Test Results on main (2026-11-26 run)](../status/test-results.md): the latest measured results
