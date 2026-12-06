---
type: Decision
title: "Decision: Photo-Textured Block Catalogue and Signed Resource Packs"
description: "Blocks matching the reference block game by function under our own names, CC0 photo textures (1 m over 4x4 blocks) pre-compressed per GPU format and size, shapes, working blocks, circuits, a Charged state and reaction table (protocol 17); every asset set is a signed, data-only pack hostable anywhere."
tags: [decision, blocks, textures, resource-packs, signing, ed25519, blake3, circuits, protocol]
generated: { by: agent/mcp, at: "2026-12-05T22:56:37Z" }
status: stable
---

# Decision (owner, 2026-12-01; built on branch feat-hires-block-textures for release 0.4.0)

Designs: `docs/design/block-catalogue.md` and `docs/design/signed-packs.md` (both marked built, with what is cut). Measurements: `docs/design/block-catalogue-measurements.md`. Release notes: `docs/releases/0.4.0.md`.

## Owner decisions
- **Parity scope:** everything the reference block game has by function: full cubes, shapes (slabs, stairs, fences, walls, panes, doors, trapdoors), working blocks and a circuit system, simulated deterministically on the server like fire. Our own names only; never the reference game's names, coined terms or textures.
- **Textures:** CC0 only (ambientCG, Poly Haven, cgbookcase, ShareTextures), provenance per texture; originals never in git. One texture covers 1 m (4x4 quarter-metre blocks). The 25 existing blocks are retextured, same ids and names.
- **Sizes:** import at the source's top resolution and downsample to 1024/512/256/128. Pre-compressed KTX2 per format (BC7/BC5/BC4, ASTC 4x4) plus an uncompressed fallback; no Basis Universal (bevy issue #17657: does not build for wasm32-unknown-unknown). Desktop 512 (1024 ultra), browsers with compression 256, Firefox and mobile 128.
- **Reactions:** new state kind `Charged` (6), owned by the circuit solver only; a data-driven reaction table on the sim tick reads states and never writes Charged. One protocol bump, 15 on the branch, 17 after merging main (main had used 15 for content packs and 16 for respawning).
- **Signed packs:** every asset set is a signed, data-only pack (never shaders or scripts). Ed25519 over a domain-separated canonical postcard manifest (`vox-pack-v1`), files addressed by full 32-byte BLAKE3 so any host (R2 first) is untrusted. Only directory-listed publisher keys; the official key is built in (public half `7e035f8b...`), its private half kept on the owner's machine; CI only verifies. High-water version marks refuse rollback.
- **Hosting:** the agent writes scripts and dry runs; the owner creates buckets and uploads (`vox-pack upload --dry-run` prints the commands).
- **Mud (owner, 2026-12-02):** bare dirt (not grass) whose top is saturated (Wet 10, its soak 0.6 x 16 rounded) turns into `sodden_dirt` (mud's look, off the build wheel) and dries back to dirt at Wet 0; placed `mud` never changes.
- **Fonts and icons in the pack (owner, 2026-12-02):** UI fonts and Material Symbols icons ship in the official pack; the client swaps to the pack's faces when it has them. Not from Google's CDN: Bevy reads only ttf/otf (Google serves woff2 to browsers), the file URLs are versioned, and fetching from Google would hand it every player's address.

## Decided while building
- **160 bases, 148 materials in 79 array layers.** Colour variants share their base's layer and carry a tint; the table texture's third texel holds the layer. Three arrays (colour sRGB, normal RG, data: height, roughness, glow mask) fit WebGPU's 16-texture limit. Glass-like blocks stay on the atlas path.
- **Scale:** blocks are 0.25 m; fences and walls are full-height posts; a door is a grid of 3/16-thick panels that toggle together (at most 64); stairs climb away from the player.
- **Rights:** doors, gates, trapdoors and buttons are usable by anyone in reach; levers need build rights; plates are pressed only by players standing on them (poses sampled each 500 ms tick).
- **Circuits:** charge 0 to 15, relay delays 1/2/4/8 ticks, sensor range 8; `--circuits`, `--circuit-cap`.
- **Reactions:** rows in file order, first match wins, decided from the start of the tick; salts 100 to 255 (below are fire, snow and wet); an awake set (`MAX_AWAKE` 65,536) rebuilt at open and restore from cells whose whole row holds; reactions change no block in a claimed plot (state changes allowed); fire's wet thresholds read from the table but fire runs them. `--reactions`, `--reaction-cap`.
- **Packs:** the official `vox` and `vox-textures` packs (version 2) are committed as `data/packs/*.signed`; a test fails when the repository's data or fonts differ from the signed pack, so edits must be re-packed and re-signed. A 1024 px array is about 90 MB, so the local pack list uses the pack format's file limit (256 MiB native, 128 MiB in wasm).

# Related Concepts
- [Decision: Block State, Plant Collision, Fire, Snow and Icicles](block-state-fire-snow-collision.md): the state kinds and sim tick this extends
- [Decision: Signed Tokens Instead of Server Call-backs](ed25519-signed-launch-tokens.md): the same Ed25519 keys, a different signature domain
- [Decision: The Hotbar Returns; Controls Follow the Reference Game](hotbar-returns-reference-controls.md): the HUD changes made on the same branch
- [Decision: The First Agent Release Is Animals](animals-first-agent-release.md): Animals follow the same rule as the blocks: match the reference block game by function, under our own names and looks.
