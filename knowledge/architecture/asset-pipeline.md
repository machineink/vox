---
type: Process
title: "Asset Pipeline: MagicaVoxel to glTF"
description: "How characters, props, sets, levels and textures are authored and generated, and which script rebuilds what."
tags: [process, assets, python, tools, glb]
generated: { by: agent/mcp, at: "2026-12-06T01:09:28Z" }
status: stable
code_refs: [tools/, source/vox/, data/]
---

# Asset Pipeline

Sources: MagicaVoxel `.vox` files in `source/vox/` (characters, props, sets, early versions). Outputs: `.glb` (glTF 2.0) in `assets/`. All GLBs pass the Khronos glTF validator with no errors or warnings. Python 3 scripts in `tools/`, about 5.9k lines, use PIL, plus Playwright for tests.

| Script | Produces |
| --- | --- |
| `build_animals.py` | Blue, dog, rhino, donkey, capybara, the Brain and Pub on the shared rig (e.g. `python3 tools/assets/build_animals.py`) |
| `build_cats.py` | The cat family: `cat` and 24 `cat_*` (coats, outfits, the shared cat props and emotes); `--props` also writes the cat hand props to `assets/props/cats/` |
| `build_roasted.py` | The six roasted-peanut outfits and their props |
| `build_fauna.py` (with `tools/assets/fauna/`) | The three animal rigs for agents (`quad`, `biped`, `flier`): grey mannequins at default proportions in `assets/models/fauna/rig_*.glb`, and `data/fauna_rigs.json` (joints, clips, loops, `stride_m`); `--sheet` draws `docs/design/fauna-rigs.png`, `--check` compares with the committed files; tested by `test_fauna.py` (in CI). Node-tree rigs with rigid parts, no skins, clips in place (docs/design/animals.md section 2) |
| `repack.py`, `make_stepped.py` | Re-pack rigs; make stepped-timing twins (`make_stepped.py in.glb out.glb data/lead_manifest.json`) |
| `build_wardrobe.py` | Hats and face pieces; measures each head into `data/head_fit.json` |
| `build_bare_heads.py` | Second, capless head for ten characters (`data/bare_heads.json`) |
| `build_sets.py` | The six stage sets (greedy box merge) |
| `build_blocks.py` | Block tiles from noise (colour, height, glow) |
| `build_void.py`, `build_islands.py`, `build_sea.py`, `build_orbit.py` | Level JSON for the Void, the islands, the dark sea and orbit |
| `rescale_level.py` | Scales a level's blocks, portals, cameras, objective, floor and bounds by a factor, keeping sizes in metres. Hollow walls keep their thickness (`thick`). |
| `make_portraits.py` | A front orthographic portrait per character |
| `guess_surfaces.py` | First-guess surface map for stubble/hair/cloth (`data/surfaces.json`); every `cat_*` is an animal |
| `build_catalogue.py` | `data/characters.json` (families: peanut, cat, agent, senator, ...; the cats' names and abouts come from `build_cats.py`) and `data/wardrobe.json` |
| `eval_voice.py` | Voice-analysis accuracy against Praat |
| `visual_test.py`, `web_e2e.py`, `editor_e2e.py`, `build_web.sh` | Tests and the browser build |

The portrait, wardrobe-fit and surface scripts regenerate every character; on another machine some outputs differ byte for byte, so keep only the new characters' changes (docs/avatar/avatar-workflow.md).

## Levels at quarter-metre blocks
- Blocks are 0.25 m (`architecture/quarter-metre-blocks-decision`). The level builders still draw in half-metre units and pass their level through `rescale_level.rescale(level, 2)` before writing it.
- Regenerating them gave exactly the old levels doubled, checked file by file.
- The hand-made levels (yard, the block showcase, the Crypt) were converted once with `python3 tools/assets/rescale_level.py <file>`.
- `build_void.py` also gives the Void its `bounds`: 25.6 km across.

## World props (Rust, not Python)
The props that worlds accept and the editor places are built by `bins/vox-props` (`cargo run -p vox-props -- --source source/props --out data/props`) from `source/props/`:
- **Inputs**: a `palette.json` (a `vox_art::Palette`) and one `<name>.json` per prop (`{ "def": {...}, "recipe": {...} }`). The recipe is evaluated into voxels through `vox-art`; the def holds id, name, tags, pivot, placement and collision.
- **Checks**: a prop that fails any check is refused, and nothing is written.
- **Outputs** in `data/props/`, deterministic (same sources, same bytes):
  - `catalogue.json`: name, tags, hash.
  - One `<hash>.voxp` blob per prop (`vox_format::prop::PropBlob`, hash in lowercase hex).
  - A `<hash>.png` thumbnail for the editor's prop list.
  - `palette.json`, keyed by palette version, so the client can colour each prop.
- `vox-server --props` and the client read this folder; don't edit it by hand. First props: barrel, crate, stool.
- Prop footprints stay in half-metre cells, each covering 2 × 2 world blocks.
- `vox-art`'s world scale is 0.25 m: one voxel per block.

## Rig rule
- The hierarchy is `Character > Rig > Hips > Head, UpperArm_L > LowerArm_L, ...`. Each node's origin is its joint.
- Characters are built from 5 cm blocks, facing +Z.
- Swappable parts are children toggled by scale 0/1. A prop parented to `Rig` (the cats' box and laser dots) stays on the floor while the body moves.
- A new character that follows this rig gets all 100+ shared clips, faces and props for free.
- Animals in worlds use the fauna rigs instead (`Animal > Rig > Body > ...`, same node-tree style, their own joints and clips; [[decisions/animals-first-agent-release]]).

## Manifests
`data/lead_manifest.json` and `cast_manifest.json` give clip timing, the props used, and dialogue lines. `characters.json` is the catalogue shared by the app, the directory and the web pages. `data/fauna_rigs.json` is the animal rigs' manifest.

## Rules
All assets must satisfy `convention/hard-constraints`. Sound effects stay real CC0 recordings. The assets were 110 MB before the cat family (about 100 MB more), but compress to a small installer.

# Related Concepts
- [Characters, Props, Sets and Content Licences](../project/characters-and-content.md): what the pipeline produces
- [Design (proposed): Props and the Prop Pipeline](prop-pipeline-design.md): the design behind the Rust prop builder
- [Decision: The World Editor](../decisions/world-editor.md): the editor that places these props
- [Quarter-metre blocks](quarter-metre-blocks-decision.md): why levels are written through the rescaler
- [Decision: Finer Voxel Parts and a Sloshing Fluid Material for Avatars](../decisions/fine-voxel-parts-and-jar-fluid.md): Finer-than-5 cm avatar parts and the VoxelFluid material
- [Decision: The First Agent Release Is Animals](../decisions/animals-first-agent-release.md): why the fauna rigs exist
