# Design: blueprints and drag-building

Status: **proposed** (2026-12-13), waiting on the owner.

Builds on: [copy-paste.md](copy-paste.md) (server clipboard, `Paste`, turn/mirror),
[editor-camera-and-volumes.md](editor-camera-and-volumes.md) (box fills, `BuildJob`, `FillDone`),
[controls-and-hud.md](controls-and-hud.md) (hotbar, inventory screen, controller menus),
[world-block-size.md](world-block-size.md) (PR 207: block size per world).

## Summary

Two additions to building in play, both on top of the fill/paste job the server already runs:

1. **Drag-build.** Hold Place, sweep, release: a row or a flat rectangle of the held block. Same
   with Break to clear one. Works with the mouse (both cameras) and a controller.
2. **Blueprints.** A new *Blueprints* tab in the Blocks screen (stairs, columns, walls, walls with
   windows, floors, arches...). Put one in the hotbar like a block; Place shows its outline and
   stamps it. Some blueprints **stretch**: drag a wall-with-windows and it repeats its module
   along the drag; drag a stair and the run sets the height.

Everything is in **blocks**, never metres, so it holds on a 0.25 m world and on the 0.5 m planet.

## Where the code is today (surveyed)

- Play: `client::controls` sends one `ToServer::Edit` per click; held Break/Place repeat
  (`BuildRepeat`). Server checks: building allowed, edit bucket, block known, hand-water rule,
  reach (`edit::REACH` = 8 m in blocks), claimed plots, not inside a body (`message.rs:332`).
- Edit mode: `ToServer::Fill` (box ≤ 64 a side, Solid/Hollow/Walls/Replace) and `Copy`/`Paste`
  (server clipboard, turn, mirror, stairs re-face). Applied as a `BuildJob` in batches, one
  `FillDone`, one undo step (`Unbuild`). Limits: per-player cell bucket (262,144 cells/min),
  one job per account, box in view. Rights: needs an account; a Builder only in own plots.
- Shapes already exist per block (slab, stairs, posts, walls, panes) in `vox_core::shape`.
  Blueprints are **multi-block** structures made of those.
- Blocks screen (`menu.rs`, Screen::Inventory): controller-navigable grid, bumpers step groups,
  South = "Put in hand". The prefab tab lives here, so navigation is already solved.

## 1. Drag-build

**Input.** Tap Place = one block, as today. Hold Place past 0.2 s *or* move off the start cell =
drag. The start is the cell the click would have placed. The end is the aim ray (crosshair, or
mouse in the Diablo camera) met with the plane of the clicked face, clamped to the limits. Release
places; pressing the other trigger (Break while placing) cancels; so does Back.

- Floor/ceiling face → horizontal rectangle. Wall face → vertical rectangle (a wall in one go).
- **Line lock**: Alternate (X / West) while dragging snaps to the longer axis, for one row.
- Break drag clears the same shapes to air.
- On a controller, the left stick still walks while you hold LT, so you can walk a long row.
- Held repeat (`BuildRepeat`) goes away: drag does the same job, better.

**Preview.** The fill outline already drawn in edit mode (`editor::fill::draw_box`, green/red with
`with_check`) plus a count: `12 × 3 = 36`.

**Wire.** No new message: a drag is `ToServer::Fill { mode: Solid }` with a box one thick.

## 2. Blueprints

**Format.** `data/blueprints/*.json` (packs may add their own, like blocks). Each:

```json
{ "name": "wall_window", "group": "Walls", "scale": "quarter",
  "size": [8, 12, 1], "stretch": "x",
  "slots": { "a": "main:stone_bricks", "g": "glass:glass_pane", "t": "trim:oak_planks" },
  "layers": ["aaaaaaaa", "aaaaaaaa", "aaggggaa", "..."] }
```

- `layers` bottom up, one char per cell; `.` = leave alone, ` ` = air. A char may name a shape
  variant (`stairs_n`), turned with the blueprint as paste already does.
- **Material slots** (`main`, `trim`, `glass`): the blueprint's defaults, swappable on the
  Blueprints tab (West cycles the focused slot through blocks you have). A stone wall and an oak
  wall are one blueprint.
- `stretch`: the axis a drag repeats along (walls, fences, floors), or `"rise"` for stairs
  (drag length = steps). Absent: a fixed stamp.
- `scale`: the block size it was drawn for. A world lists only blueprints of its own scale
  (PR 207's `Scale`). The 0.5 m planet gets its own set; most quarter ones halve cleanly, and a
  tool can draft them.

**Starter set** (v1, ~12): straight stair, stair with landing, square and round column,
wall, wall + window, wall + door gap, arch, floor tile, roof slope, fence run, pillar + beam.

**Wire.** `ToServer::Stamp { id, blueprint: u16, at, turn, mirror, repeat: u8, slots: Vec<u16> }`
(blueprint = index in the list the world sends on join). The server expands it into cells
itself (the client never sends cells), checks it as a paste, runs it as one `BuildJob`: one
`FillDone`, one undo step. Expanded size ≤ 64 a side like any fill.

## 3. The Blocks screen, redesigned

John (2026-12-13): the Blocks screen is hard to navigate. What makes it so today (`menu.rs`,
`Screen::Inventory`):

- Tabs, the grid, the page buttons and the shape row are all stops for the d-pad, so moving
  down from the grid lands on "Next page", and up lands on the tabs.
- 18 blocks a page (two rows of nine); *colour* alone is three pages, each turned by walking focus
  to a button. Tiles are icons only: no name until you pick.
- Shapes (slab, stairs, wall...) appear as a text row under the grid only *after* you pick a base.
- A pick always replaces the hand's slot; the hotbar is not on the screen; the panel is rebuilt
  on every change, so focus can jump.

**Proposed layout** (one screen, three columns, plus the hotbar):

```
 [LB] Recent  Blueprints  Wood  Stone  Glass  Colour  Natural  Works  Props [RB]
 +--------------------------------------------+------------------------+
 |  grid of 64 px tiles, 8 across, scrolls    |  big icon              |
 |  (no pages); the focused tile is outlined  |  Oak planks            |
 |                                            |  Shapes: [X] slab ...  |
 |                                            |  (blueprint: slots)    |
 +--------------------------------------------+------------------------+
   hotbar  [1][2][3][4][5][6][7][8][9]   target slot outlined   LT/RT move it
```

- **Only the grid takes d-pad focus.** Categories are LB/RB (and Tab/Q), never a focus stop.
  The grid scrolls; the right stick or the triggers' page jump moves a screen at a time.
- **Recent** first: the last 18 blocks and blueprints you used, so most trips are one press.
- **South** puts the focused item in the target slot and the screen *stays open*; the target moves
  to the next slot, so filling a hotbar is South, South, South. Back or Y closes.
- **X (West) = Shapes**: a strip of the focused block's shapes opens in the detail pane (left/right,
  South to take). No more pick-then-scroll-down.
- **Detail pane** names the focused item; for a blueprint it lists material slots (West cycles).
- Mouse: hover, click, wheel scrolls, drag a tile onto a hotbar slot. Keyboard: typing filters
  by name (the search box only shows while you type).
- Colour blocks as a swatch grid sorted by hue, so 49 colours fit one screen.
- The panel is built once per category; focus and scroll are kept, only outlines change.

## 4. Server rules for play-mode builds

Today Fill/Paste are edit-mode tools (Builder only in own plots). For drag and blueprints in play
I propose **"what you may place by hand, you may place in bulk"**:

- Signed-in players only (guests keep single blocks; undo needs an account).
- Each cell judged as `Edit` judges it: world allows building, block known, hand-water rule,
  claimed plots *skipped* (counted in `left`, like an editor's fill), no cell inside a body.
- Whole box within **2 × reach** (16 m) of the player and in view. Drag: 1 thick, ≤ 64 a side
  (a 64 × 64 floor = 4,096 cells). Blueprint: its expanded box ≤ 64 a side.
- Same cell bucket and one-job-per-account as fills; small jobs (≤ 64 cells) apply at once,
  big ones batch through `build_step`, so a 4,096-cell floor never stalls the tick.
- Undo last build: Ctrl+Z, and "Undo last build" in the pause menu (controller).

## Phases

1. **Drag-build** (client drag + `Fill` in play with the rule above). Smallest, most useful.
2. **Blocks screen redesign** (section 3), blocks and props only. Independent of the rest.
3. **Blueprint format + `Stamp`** on the server, with tests; starter set as data; the Blueprints
   category, outline preview, material slots.
4. **Stretch** (repeat along a drag) for walls/fences/stairs.

Block size: all limits in blocks via `in_blocks`; lands cleanly before or after PR 207.

**As built (phase 3).** One file, `data/blueprints.json`, compiled into `vox_core::blueprint`
(12 blueprints; `layers` are `[y][z]` rows of x characters, at most four slots). The wire names a
blueprint by its name, not an index: `ToServer::Stamp { id, blueprint, at, turn, mirror, slots }`,
appended last at protocol 18. The server expands it into a clipboard and runs it as a hand paste:
the box's corners within twice the hand's reach (`edit::stamp_in_reach`, no flatness needed),
claimed plots and props left out and counted, one undo step. In play the stamp's front (z 0)
faces the player and its bottom middle sits where a block would go; Place stamps once a press,
and the box is outlined while it is held (`vox-world` `client::stamp`). On the Blueprints tab
(after Recent) Alternate steps the focused blueprint's main slot through the hotbar's solid
blocks and back to its default; the other slots keep their defaults. Mirroring and shaped
variants inside blueprints are not done yet.

**As built (phase 4).** Stretch is along the blueprint's x only (`"stretch": "x"`; every stock
blueprint but the columns). `ToServer::Stamp` carries `copies`, side by side along x, at most
64 blocks; the server refuses more, or copies of one that does not stretch. In play a stretching
blueprint is stamped when Place is let go; held, the aim on the start's layer pulls copies either
way along its width, rounded to whole copies, with the outline following (`client::stamp::pulled`).
A stair stretches wider, not longer (the design's `"rise"` is not built).

## Open questions

1. Play-mode bulk rights as above, or Builders in own plots only (today's fill rule)?
2. Survival worlds: should a stamp cost the blocks it places? (Not in v1.)
3. Player-made blueprints (save a Copy as a blueprint, share via vox.directory): later?
