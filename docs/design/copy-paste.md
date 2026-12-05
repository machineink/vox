# Design: copy and paste of a box

Status: **built (0.4.3)** · settles bead `vox-5b3.11`

Builds on: [editor-camera-and-volumes.md](editor-camera-and-volumes.md) (box fills as built; its
open question 3 asks for this, line 313), [world-editor-workshops.md](world-editor-workshops.md)
(proposes `Paste` and a clipboard of structures, for workshop worlds),
[world-format.md](world-format.md) (structures and entitlements),
[block-catalogue.md](block-catalogue.md) (shape variants).

## Summary

The Box tool can fill, hollow, wall and replace a box of up to 64 × 64 × 64 blocks. It cannot
repeat what you built. This adds two server-checked steps on top of the same job and undo:

1. **Copy**: you mark a box; the server reads its blocks and keeps them as your clipboard.
2. **Paste**: you pick a spot, a turn (0 to 3 quarter turns about the vertical axis) and whether to
   mirror; the server writes the clipboard there as one job, one `FillDone` and one undo step.

The clipboard lives **on the server**, per connection. The client never holds the cells, so
nothing large crosses the wire. Rotation and mirror also turn the shape variants that have a
facing (stairs, doors, trapdoors, gates, torches, levers, buttons, relays), so a stair still
climbs the right way.

## Decisions taken for 0.4.3

The owner answered each open question (at the end of this note) with the proposal the note made.
It is built to land in 0.4.3 on protocol 18: the new messages are appended to 18, with no new number.

1. **Copying a foreign plot**: refused (`NotYours`) for a builder; no plot setting. An editor may copy anywhere.
2. **A builder pasting on open ground**: refused (`NotYours`); a builder pastes only inside their own plots.
3. **A ghost of the pasted blocks**: none in v1. You get the outline of the turned box and its cell count.
4. **Blocks that did not turn**: the server logs the count only. No new field on any answer.
5. **Redo of a paste**: none. A paste can be undone, not redone.
6. **Air**: `air: false` is the default: clipboard air leaves what is there alone.
7. **Vertical flip and tilt**: not offered. Turns are about the vertical axis only.
8. **A clipboard across worlds**: lost on travel (and on any reconnect). It lives on one connection.
9. **Workshops' paste**: `ToServer::Paste` stays its own message, beside the workshops' blob paste.

## What stays the same

- The server orders and applies every edit (`bins/vox-server/src/world.rs`); a paste is a
  `BuildJob` with no node, as a fill is (`world.rs:4572`), applied by `build_step` in batches of
  `BUILD_PER_TICK` (4,096, `world.rs:225`) and answered with `ToClient::FillDone`
  (`world.rs:4765`).
- Rights are `vox_core::edit::Role` and the plots, judged the way `check_fill` judges
  (`crates/vox-core/src/edit.rs:589`). Plots, bounds, the cell bucket and the one-job-per-account
  rule are the fill's.
- Undo is `ToServer::Unbuild` over a `KeptBuild` (`bins/vox-server/src/lib.rs:432`), with the
  kept-cells caps (`KEPT_BUILDS` 8, `KEPT_CELLS_PER_PLAYER` 2^19, `lib.rs:443`, `lib.rs:448`).
- Per-block state (char, snow, wet, charged) is not copied. A pasted block starts as a placed
  block does. Props, portals and other world entities are not copied: this is blocks only.

## 1. Where the clipboard lives

**Server, per connection** (chosen). **Client** is the alternative.

| | Server | Client |
| --- | --- | --- |
| Wire | `Copy` and `Paste` are about 20 bytes each | the cells must cross the wire in both directions |
| Size limit | none beyond the cap below | a full box is 64³ = 262,144 cells (`MAX_FILL_CELLS`, `edit.rs:555`) of 2 bytes = 512 KB raw; one message may carry 64 KB (`MAX_MESSAGE`, `wire.rs:224`), so a paste would need chunked messages and a reassembly state |
| Trust | the server read the blocks itself | the client could send any ids at any positions; the server would have to check every cell and every id |
| Chunks not loaded on the client | no problem: the server holds the world | copy would read only what the client has streamed |
| Cost | up to 512 KB a connection | none on the server |
| Across worlds | lost on travel | could survive a portal |

The server's cost is bounded: one clipboard per connection (a new copy replaces the old one),
at most 262,144 `u16` ids (512 KB), dropped when the connection leaves. A world of 25 to 40
players (AGENTS.md, the audit's estimate) holds at most 20 MB of clipboards. A clipboard is
not kept for an account that left, as kept builds are (`lib.rs:452`). If memory matters later,
run-length encode it as chunks are (`crates/vox-core/src/world.rs:199`).

The clipboard is `Clipboard { size: [u8; 3], cells: Vec<u16> }`, each side 1 to 64, cells in
the order `fill_cells` walks (x, then z, then y, `edit.rs:643`). It holds **ids of this world's
palette**, so it makes sense only in the world that made it.

Carrying a clipboard to another world is the structures' job (a saved structure blob,
world-format.md *Structures*), not this document's.

## 2. Wire (protocol 18)

New messages, added last so older messages keep their numbers (the habit in `wire.rs`):

```text
ToServer::Copy  { id: u32, min: Cell, max: Cell }
ToServer::Paste { id: u32, at: Cell, turn: u8, mirror: bool, air: bool }
ToClient::CopyDone { id: u32, size: [u8; 3], solid: u32 }
```

- `Copy`'s corners are inclusive and in any order, as `Fill`'s are (`wire.rs:308`);
  `fill_box` orders them and refuses a side over 64 (`edit.rs:560`).
- `Paste.at` is the **lowest corner of the box the paste fills**, after the turn. `turn` is
  quarter turns clockwise seen from above, 0 to 3; `mirror` flips the clipboard along x **before**
  the turn (a flip along z is a mirror and a turn of 2). `air`: when false (the default in the
  page), clipboard air leaves the target alone; when true it clears it, so you can paste a
  hollow room over rock.
- `CopyDone` says the clipboard's size and how many of its cells are not air. The page shows
  them. The cells themselves never return.
- A paste is answered with the existing `FillDone { id, seq, changed, left }` (`wire.rs:443`),
  so the client's undo and its page events need no new answer.
- Refusals are `EntityRefused` with the existing `EntityWhy` values (`entity.rs:432`):
  `TooBig` (a side over 64), `Invalid` (a turn over 3, an id the world no longer defines),
  `Outside`, `NotYours`, `TooFar`, `TooFast`, `Unavailable`, and `Changed` for a paste with an
  empty clipboard. No new `EntityWhy`.
- Size: both requests are a few dozen bytes, `CopyDone` under 20. No message approaches
  `MAX_MESSAGE`. A wire test pins that.

**No protocol bump.** `PROTOCOL` is 18 (`crates/vox-core/src/wire.rs:56`): the witness took 18
for 0.4.3 and said the 0.5 designs append to it rather than bump again. So these beads only append
`ToServer::Copy`, `ToServer::Paste` after the last `ToServer` variant and `ToClient::CopyDone` after the
last `ToClient` variant, add one byte-pin line each next to the others (`wire.rs:695-715`) at
the next free slot, and add their names to the history comment. They do not change `PROTOCOL`, its
test (`wire.rs:840`) or the number in AGENTS.md. Two things this adds beyond `wire.rs`:
`to_server_kind` and `message` in `bins/vox-server/src/world.rs` and the match in
`crates/vox-world/src/client/receive.rs` are matched in full, so each needs an arm the moment the
variants exist (bead P2 adds them).

## 3. Rights

Copy and paste are judged like `Fill`, by `check_fill`'s rules (`edit.rs:589`), with one added
rule for reading.

| Who | Paste (the box written) | Copy (the box read) |
| --- | --- | --- |
| Editor (`Role::Editor`) | anywhere in the world; cells in plots they do not build in are skipped and counted as `left`, as a fill's are (`world.rs:4553`) | anywhere |
| Plot builder (`Role::Builder`) | every column of the box must be in a plot they build in, else `NotYours` | every column must be in a plot they build in **or in no plot**; a column in someone else's plot is `NotYours` |
| Guest | `NotYours`, except on a local `--editors-all` world, judged as its local account (`world.rs:4484`) | the same |
| Signed in, rights unknown | held while the directory is asked, then judged (`world.rs:3836`, `pending_fill`) | the same |

**Copying others' builds.** Blocks in a world are public: anyone can see them, and the editor
camera already streams them to any editor (editor-camera-and-volumes.md, *Streaming follows the
focus*). Nothing secret lives in blocks. So an editor may copy anything, and a builder may copy
open ground (the common case: copy a tree or a wall and paste it into your plot).

A plot that someone else owns is different: its builders may not want it duplicated. Until
plots are structures, the entitlement rules (`crates/vox-core/src/entitle.rs:8`, *Copy*) have no
record to consult for a plot's loose blocks, so the safe rule is no copy. When plots become
structures (world-format.md *Plots*), a builder's copy of a foreign plot is allowed if the
account's right on that plot's structure is at least `Right::Copy` (`entitle.rs:25`), asked of
the directory as placement is (`GET /api/world/structures/{id}`, world-format.md). That check is
out of scope here; the hook is one function, `check_copy`.

**Workshops' paste.** [world-editor-workshops.md](world-editor-workshops.md) (proposed, line 129)
has `EditOp::Paste { at, turn, mirror, blob }` for a saved structure blob. The two do not clash:
this note's `ToServer::Paste` takes its cells from the connection's own clipboard, and the
workshops' op takes them from a blob. This one lands first (that note is only proposed). It puts
the cell map and the variant table in `vox-core::edit` and `vox-core::shape`, so the blob paste
reuses them and has no second copy of the rules. If workshops later move every edit into
`ToServer::Op`, this message becomes an `EditOp` whose source is the clipboard; that is an owner
question (9), and nothing here depends on it.

**Entitlements do not travel.** Pasted blocks are loose blocks owned by the pasting player's
plot or by the world, as hand-placed blocks are. A paste never creates, copies or changes a
structure or its grants. A paste made by an editor into a plot they do not build in is skipped,
not refused (above), so an editor cannot write into another's plot by pasting either.

Copy reads, and a read is limited as a fill is: the box's chunks must be in the player's view
(`TooFar`, `world.rs:4515` to `4535`), it costs one edit token (`world.rs:4544`), and it is
refused `TooFast` over the rate. Both take their cells from the fill bucket
(`FILL_CELLS_PER_MINUTE`, `lib.rs:119`, `Player::fill_cells`, `lib.rs:733`) and one edit token.
Paste pays its non-skipped cells, counted as `fill_count` does. **Copy pays the cells of the box it
reads**, up to 262,144. A copy reads on the world thread (section 7), so an edit token alone would
let repeated 64 × 64 × 64 copies starve the tick; with the bucket, a player's reads are limited to
the same rate as their writes (a full box a minute on average, one full box of burst). The phase-3
timing measurement stays, but it is a check on this limit, not the limit itself.

New core function, in `vox-core::edit` with the other fill rules so the server and the tests run
the same check:

```text
check_copy(&FillCheck, a, b) -> Result<(Cell, Cell, u32), EntityWhy>   // size, bounds, rights
check_paste(&FillCheck, at, size, turn) -> Result<(Cell, Cell, u32), EntityWhy>
```

`check_paste` works out the box from `at` and the turned size (sides swap on an odd `turn`), then
calls the same bounds and rights checks `check_fill` does, in the same order (size, ids, bounds,
rights). The ids in the clipboard are checked by the server against `block_defined`
(`world.rs:4583`) when the paste starts, since a pack may have changed since the copy.

## 4. Rotate and mirror, and shape variants

### The cell map

Take a clipboard of size `(sx, sy, sz)` and a cell `(x, y, z)` in it (from 0). Mirror first,
then `turn` quarter turns clockwise from above (north is -z, east +x, as `Facing` says,
`crates/vox-core/src/shape.rs:130`):

```text
mirror:        x' = sx - 1 - x
one turn:      (x, z) -> (sz - 1 - z, x),  size (sx, sz) -> (sz, sx)
```

`turn` repeats the one-turn map. `y` is unchanged. Check: a cell on the north edge (z = 0) goes
to the east edge (x' = sz - 1) after one turn, so north becomes east. Pitch rotations and a
vertical flip are not offered: they would turn doors and slabs over, and a build is rarely
needed upside down.

### Variants that face

Blocks are palette ids; a variant is a named id (`planks_stairs_n_bottom`,
`shape.rs:455`). A copy keeps ids. At paste, the server builds a table from each distinct id in
the clipboard to the id of the **turned and mirrored variant**, once, then maps every cell by it.

The variant's key is a list of parts. Families whose key has a facing letter (`n`, `e`, `s`,
`w`, `FACINGS`, `shape.rs:446`): stairs, gate, door, trapdoor, relay, logic. Families whose key
names the side they hang on (`u`, `d`, `n`, `e`, `s`, `w`, `SIDES`, `shape.rs:448`): lever,
button, torch. Others (slab, fence, wall, pane, carpet, path, plate, lantern, wire) have no
horizontal facing and map to themselves.

- **Turn**: each horizontal letter takes the next one clockwise (n → e → s → w → n). `u` and `d`
  stay.
- **Mirror (along x)**: `e` and `w` swap; `n` and `s` stay.
- **Door hinge** (`low` and `high`, `shape.rs:154`): `low` is a coordinate order (the smaller x for a
  door facing north or south, the smaller z for one facing east or west), so the letter rule
  alone gets it wrong. The hinge is found by the shape, below.
- **Open and shut, top and bottom, pressed and on**: unchanged.

Rather than trust those rules, derive them from the shapes. Add to `vox-core::shape`:

```text
Shape::turned(turns, mirror) -> Shape      // Box16s are whole sixteenths, so it is exact
turn_variant(family, key, turns, mirror) -> Option<String>
```

`turn_variant` first applies the letter rule; for the families that have a real shape
(`shape_of_variant`, `shape.rs:671`) it then checks the answer's shape equals the source's
`turned` shape, and when it does not, searches the family's keys (`variant_keys`) for the one
whose shape does. That finds the hinge. The relay and logic families have the full cube as
their shape, so they take the letter rule alone.

A variant that is turned into a name the world's palette does not have (a pack's variants for a
different set of keys) keeps its **original** id: the paste still goes ahead, and `left` is not
touched. The paste's server log line counts them; whether the page should show the count is open
question 4.

## 5. Undo

A paste is queued as a `BuildJob` with `node: None` and the cells computed at queue time, as
`start_fill` does (`world.rs:4553`). When it ends, its `changed` list becomes a `KeptBuild` with
`fill: true` (`world.rs:4750`), so `ToServer::Unbuild` undoes it the way it undoes a fill:
only cells that still hold what the paste wrote are put back, and the rest count as `left`
(`world.rs:4406`).

The client's undo history already has a `Step::fill` for fills (`crates/vox-world/src/editor/undo.rs:19`).
A paste step is the same minus the redo spec: **a paste can be undone but not redone**, as a Build
cannot (`undo.rs:9`), because the clipboard may have changed by then. It is dropped from the
stacks when its undo is answered. The page's Redo does nothing after that, and the page says so in
the notice. If owners want redo, store the paste's spec (`at`, `turn`, `mirror`, `air`) with the
step and resend it; it would paste the **current** clipboard, which is wrong if you copied again
in between, so v1 leaves it out.

The server's cap holds: a full paste is up to 262,144 cells, which is half of
`KEPT_CELLS_PER_PLAYER` (2^19 = 524,288, `lib.rs:448`), and the newest build is never dropped for
the cap (`lib.rs:447`).

## 6. The page and the client

Box tool: a **Copy** button beside Fill (`apps/site/src/features/editor/Inspector.tsx:47`),
enabled when a box is marked. (Not when `why === null`: the box's `why` is the fill's verdict,
and a builder may copy open ground that a fill would refuse. The client runs `check_copy` and the
server judges it again.) After a copy, the Inspector shows the
clipboard's size and solid count, and a second tool **Paste** appears in `ToolRail.tsx`.

Paste tool, the page's controls:

| Control | Does |
| --- | --- |
| click on a block face | sets `at` so the box sits on that face, snapped to blocks (the Box tool's anchor, `editor/fill.rs:30`) |
| Turn (0°, 90°, 180°, 270°) | `turn` |
| Mirror | `mirror` |
| Paste air | `air` (off by default) |
| Paste | sends `Paste` |

Keys, to check against `shortcuts.ts` and `input/bindings.rs` before use: Ctrl+C copies the box,
Ctrl+V picks the Paste tool, `R` turns it a quarter, `M` mirrors it. Ctrl+Z already undoes
(`shortcuts.ts:78`); a held key sends one command, as the other shortcuts do. The page's
Ctrl+C and Ctrl+V do nothing while a text field has focus (`shortcuts.ts`, `typing`), so
copying text still works.

Client: the bridge gets `Command::Copy { ref }`, `Command::PasteMode { turn, mirror, air }`
(the options, set before you click, so the outline can follow them), `Command::Paste { ref }`
(send at the held spot), the tool name `"paste"` (`apps/site/src/game/editor.ts:26`, and its
`isTool`, `:447`), and `Event::CopyDone { ref, size, solid }`. The outline's cell count and its
refusal reach the page as the existing `Event::Box`. A paste answers with the existing `Event::FillDone`
(`bridge.rs:200`). The client's preview in v1 is an **outline of the turned box** at `at`, in the
colour the box tool already uses, and the number of cells it would touch; it draws **no
blocks**, because it has none (the clipboard is on the server). A ghost of the blocks is open
question 3.

`vox-world/src/editor/undo.rs` records the paste as a build-like step (`Step.build = Some(id)`,
`fill: None`), so undo sends `Unbuild` and a finished one is not offered to redo.

## 7. Server work

- `Player` gains `clipboard: Option<Clipboard>`, dropped by `leave` (`world.rs:2379`).
- A `Copy` arm beside the `Fill` arm (`world.rs:5042`): the checks of section 3, then read the
  cells with `World::get` (`crates/vox-core/src/world.rs:373`) into the clipboard, at once, on the
  world thread. At most 262,144 reads, paid from the fill bucket first (section 3). The test
  measures the time of a full box, and if it is over a tick's budget the read becomes a job like a
  fill. The measurement is a phase-3 acceptance, not a claim made here.
- A `Paste` arm: the checks, the id table of section 4, a `BuildJob` of the transformed cells.
  The job is the one `start_fill` makes (`world.rs:4572`), including the small-job fast path.
- A paste whose rights are unknown is held while the directory is asked, as a fill is.
  `Player::pending_fill`'s `HeldFill` tuple (`lib.rs:459`, held in `Player::pending_fill`, `lib.rs:740`) becomes an enum of a held fill, a held copy
  (section 3's table holds it too) or a held paste; the answer handler (`world.rs:3836`) calls the matching `start_*`. **The clipboard
  moves into the held item when the paste arrives** (it is taken out of `Player::clipboard`, or
  copied once), not read when the directory answers: a `Copy` sent in between would otherwise
  change what is pasted. The held paste is judged on the cells it held, and the clipboard is put
  back if the paste is refused.
- `Copy` and `Paste` count as the account's one running job: refused `Unavailable` while the
  account has a build running (`world.rs:4537`), as a fill is. A copy does not start a job, so it
  is allowed while none runs.

## Testing

- `vox-core::edit`: `check_copy` and `check_paste` for each rule and its refusal: an editor
  anywhere, a builder over own plots, a builder over open ground (copy yes, paste no), a builder
  over a foreign plot (copy refused), a box with a side of 65, a turned size that leaves the
  world, extreme coordinates without overflow.
- `vox-core::edit` (or a new `paste` module): the cell map for `turn` 0 to 3 and `mirror`, on a
  small asymmetric box; four turns are the identity; two mirrors are the identity; a mirror then
  a turn equals the other order with its own turn.
- `vox-core::shape`: `turn_variant` for every family in `variant_keys`: the turned variant's
  shape equals the source's `Shape::turned`; four turns are the identity; two mirrors are the
  identity; doors keep their hinge side; a family with two keys of one shape (if any) is named
  by the test that finds it.
- `vox-core::wire`: round trip and message numbers for `Copy`, `Paste` and `CopyDone` (at the
  slots they land on); a `Paste` and a `CopyDone` under 64 bytes.
- `vox-server`: a copy fills the clipboard and answers `CopyDone`; a paste applies and answers
  `FillDone`; `air: false` leaves target cells under clipboard air alone; a builder's paste
  outside their plots is refused; an editor's paste skips a foreign plot (`left`); a pasted stair
  turns; undo puts back only the cells still holding what the paste wrote; a paste with an empty
  clipboard is `Changed`; a clipboard is gone after the connection leaves; paste over the cell
  bucket is `TooFast`, and so is a copy that would overdraw it; the held paste is judged when the directory answers.
- `vox-world`: the undo history drops a paste step when its undo is answered; the bridge's
  command and event round trips.
- Site: `shortcuts.test.ts` for Ctrl+C and Ctrl+V (and that they do nothing in a text field).
- End to end: `tools/test/editor_e2e.py` gains a copy, a turned paste and its undo.

## Beads

Seventeen beads, each for one `vox-writer` run (haiku, under 100k tokens, one reviewer after each).
Line numbers are from the tree when this section was written; earlier beads add lines, so find
a name with `grep -n` before trusting a number. The line numbers in sections 1 to 7 above are
older and some are stale (for example `start_fill` is at `world.rs:4756`, not 4572); use these.

Every bead ends with its acceptance command and its reviewer. Test names carry the prefix shown,
so the command's filter finds them.

```text
P1a  core: cell map and checks   (edit.rs)            no deps
P1b  core: turned shapes         (shape.rs)           no deps
P2   wire: three messages        (wire.rs + 2 arms)   after health H3
P3r  server: split start_fill (refactor)               no deps
P3a  server: Copy                                     after P1a, P2, P3r
P3b  server: Paste                                    after P3a, P1b
P3c  server: paste tests                              after P3b
P4a  client: bridge              (bridge.rs, mod.rs, samples) no deps
P4b  client: undo of a paste     (undo.rs)            no deps
P4c  client: editor state, send  (mod.rs, receive.rs) after P2, P4a, P4b
P4d  client: Paste tool, Copy    (paste.rs, fill.rs)  after P1a, P4c
P5a  page: types and guards      (editor.ts)          after P4a
P5b  page: tool state            (state.ts)           after P5a
P5c  page: Inspector and rail    (3 files)            after P5b
P5d  page: shortcuts             (shortcuts.ts)       after P5c
P6a  end to end                  (editor_e2e.py)      after P5d, P3c, P4d
P6b  docs                        (3 docs)             after P6a
```

P1a, P1b, P2, P4a and P4b can run at the same time (they share no file), except that P2 and P3r
both change `world.rs`: run those two one after the other. P3r, P3a and P3b all change `world.rs`:
never run them together.

**Wire landing order (all three 0.5 designs add messages to `wire.rs`).** Land health's H3 first,
then this doc's P2, then planet-edges' E2a, one at a time, because each pins a byte at the next
free slot and each adds arms to the full matches in `receive.rs`. Today `PutScript` is 16
and `Ghost` is 26 (`wire.rs:712,714`). In that order the slots are: `ToServer::Copy` 17,
`ToServer::Paste` 18 (only P2 adds `ToServer` variants); `ToClient::Health` 27 (H3), `ToClient::CopyDone`
28 (P2), `ToClient::Elsewhere` 29 (E2a). Two of these must never be in flight together.

### P1a. Core: the cell map and the checks

- **Read**: `crates/vox-core/src/edit.rs:40-55` (`Role`, `PlotArea`), `:200-220` (`in_own_plot`,
  `plot_index`), `:536-672` (`FillMode` to `fill_count`), `:673-730` (test helpers `plot`, `ctx`),
  `:1567-1640` (`fill_ctx` and the fill tests). `crates/vox-core/src/world.rs:384` (`World::get`
  gives 0 for a chunk that is not loaded).
- **Change**: `crates/vox-core/src/edit.rs`.
- **Do**:
  1. `pub fn turn_size(size: [u8; 3], turn: u8) -> [u8; 3]`: x and z swap when `turn` is odd.
  2. `pub fn turn_cell(size: [u8; 3], cell: [u8; 3], turn: u8, mirror: bool) -> [u8; 3]`: section 4's
     map. Mirror first (`x' = sx - 1 - x`), then `turn % 4` times `(x, z) -> (sz - 1 - z, x)`, the
     size swapping each time. `cell` is inside `size`.
  3. `pub fn clip_index(size: [u8; 3], cell: [u8; 3]) -> usize`: `(x * sz + z) * sy + y`, the
     order `fill_cells` walks (x, then z, then y).
  4. `pub fn check_copy(c: &FillCheck, a: Cell, b: Cell) -> Result<(Cell, Cell, u32), EntityWhy>`:
     `fill_box` (`TooBig`), the bounds (`Outside`), no account (`NotYours`), then for a builder every
     column must be in a plot they build in or in no plot (`plot_index` is `None`), else `NotYours`.
     An editor may copy anywhere. Returns the ordered corners and the volume.
  5. `pub fn check_paste(c: &FillCheck, at: Cell, size: [u8; 3], turn: u8) -> Result<(Cell, Cell, u32), EntityWhy>`:
     a side of 0 or over `MAX_FILL_SIDE` is `TooBig`, `turn` over 3 is `Invalid`, then the box
     `at ..= at + turn_size - 1` worked out in `i64` (a corner past `i32` is `Outside`), the bounds,
     then rights as `check_fill`'s: a builder needs every column in a plot they build in, so open
     ground is `NotYours`. Returns the corners and the volume. It does not know the clipboard's
     ids or its air; the server checks the ids and counts the cost.
  6. Tests, named `copy_*` and `paste_*`: each rule and its refusal; an editor anywhere; a builder
     over own plots, over open ground (copy yes, paste no) and over a foreign plot (copy no); a side
     of 65; a turned size that leaves the world; extreme coordinates without overflow; the cell map
     for turns 0 to 3 and mirror on a 2 x 3 x 4 box where no two cells look alike; four turns and
     two mirrors are the identity; `turn_cell` always mirrors first, so test the other order with a
     helper in the test module, `flip_x(size, cell)` (`size[0] - 1 - x`): for every `t`,
     `turn_cell(size, c, t, true)` equals `flip_x(turn_size(size, t), turn_cell(size, c, (4 - t) % 4, false))`;
     `clip_index` visits `0..volume` in the order `fill_cells` yields.
- **Acceptance**: `cargo test -p vox-core -- copy_ paste_` -> all pass; `cargo clippy -p vox-core` -> no new warnings.
- **Depends on**: nothing.

### P1b. Core: turned shapes and variants

- **Read**: `crates/vox-core/src/shape.rs:17-60` (`Box16`), `:85-160` (`Side`, `Facing`, `Hinge`),
  `:215-260` (`Shape`), `:262-340` (stairs, door, trapdoor), `:440-500` (`FACINGS`, `SIDES`,
  `variant_keys`, `variant_name`), `:608-700` (`Variant`, `variant_in`, `base_of_any`,
  `shape_of_variant`), `:750-840` (key letters), `:937-975` (`turn_left`, `turn_right`), and the
  test style at `:1178-1230` and `:1487-1545`.
- **Change**: `crates/vox-core/src/shape.rs`.
- **Do**:
  1. `Shape::turned(&self, turns: u8, mirror: bool) -> Shape`: every box in sixteenths about the
     block's middle. Mirror: `(min, max)` on x becomes `(16 - max, 16 - min)`. One turn:
     `x` becomes `(16 - zmax, 16 - zmin)` and `z` becomes `(xmin, xmax)`; `y` stays. Build with
     `Box16::new` and `Shape::new` so the covered sides are worked out again.
  2. `pub fn variant_of_any<'a>(name: &str, base_names: &'a [String]) -> Option<Variant<'a>>`, beside
     `base_of_any` (`variant_in` with `|_, _| true`). The server has no `Families`, only the palette.
  3. `pub fn turn_variant(family: &str, key: &str, turns: u8, mirror: bool) -> Option<String>`: the
     new key (the caller makes the name with `variant_name`). Letter rule first: for stairs, gate,
     door, trapdoor, relay and logic the first part of the key is a facing letter; for lever, button
     and torch it is a side letter, where `u` and `d` stay. Mirror swaps `e` and `w`, then each turn
     takes n, e, s, w to e, s, w, n. A family whose `shape_of_variant` gives a real shape is then checked
     (relay and logic return `Shape::full()`, `shape.rs:693-697`, so for them the letter rule is
     all there is): the answer's shape must equal the source's `turned` shape; if not (a door's hinge), search `variant_keys(family)` for the key
     whose shape does. A family with no horizontal facing gives its own key back. `None` for an
     unknown family or key.
  4. `Shape`'s `==` compares the box list in order, so compare the boxes sorted by `(min, max)`.
  5. Tests, named `shape_turned_*` and `shape_turn_variant_*`: for every family in `FAMILY_NAMES` and
     every key `variant_keys` gives, for turns 0 to 3 with and without mirror, the answer exists and
     its shape equals the source's turned shape; four turns are the identity; two mirrors are the
     identity; a door keeps its hinge side (name the case); a stair facing north turned once faces
     east; a mirrored east stair faces west; `variant_of_any("planks_stairs_n_bottom", ..)` splits it.
     A family whose keys share one shape (plate) is named by the test that finds it.
- **Acceptance**: `cargo test -p vox-core shape_turn` -> all pass; `cargo clippy -p vox-core` -> no new warnings.
- **Depends on**: nothing. (`edit.rs` is P1a's; the two share no code.)

### P2. Wire: three messages

- **Read**: `crates/vox-core/src/wire.rs:25-58` (the history comment, `PROTOCOL`), `:300-335`
  (`ToServer` tail), `:462-475` (`ToClient` tail), `:540-572` and `:596-612` (round-trip lists),
  `:676-715` (the byte pins); `bins/vox-server/src/world.rs:210-236`
  (`to_server_kind`), `:5288-5312` and `:5355-5362` (`message`); `crates/vox-world/src/client/receive.rs:855-880`.
- **Change**: `crates/vox-core/src/wire.rs`; `bins/vox-server/src/world.rs` and
  `crates/vox-world/src/client/receive.rs` for the match arms only.
- **Do**:
  1. Append `ToServer::Copy { id: u32, min: Cell, max: Cell }` and
     `ToServer::Paste { id: u32, at: Cell, turn: u8, mirror: bool, air: bool }` after `PutScript`, and
     `ToClient::CopyDone { id: u32, size: [u8; 3], solid: u32 }` after `Ghost`. Doc comments in the
     style around them ("protocol 18 ... Added last, so older messages keep their numbers").
     `PROTOCOL` stays 18; add the three names to its history comment next to `Ghost`.
  2. Round trips in both lists; byte pins at the next free slots. `PutScript` is 16 and `Ghost`
     is 26, so `ToServer::Copy` is 17 and `ToServer::Paste` is 18. `ToClient::CopyDone` is 28 when
     health's H3 has landed (it takes `Health` at 27), as the landing order above says; if
     `Health` is not in `wire.rs` yet, stop and report, do not take 27. Read the last pin in
     `wire.rs` to confirm. A test that a `Paste` and a `CopyDone` are each under 64 bytes.
  3. The server and client matches are exhaustive, so add the names to `to_server_kind`, an arm in
     `message` that ignores `Copy` and `Paste` for now, and an arm in `receive.rs` that ignores
     `CopyDone`. P3a, P3b and P4c replace them. The witness allow-list already drops both.
- **Acceptance**: `cargo test -p vox-core wire` -> pass; `cargo check --workspace` -> clean.
- **Depends on**: health's H3 (wire slot 27; see the landing order above). There is no shell
  bead: `PROTOCOL` is already 18 (`wire.rs:56`). Planet-edges' E2a lands after this bead and takes 29.

### P3r. Server: split `start_fill` (refactor)

- **Read**: `bins/vox-server/src/lib.rs:469-490` (`KeptBuild`, `HeldFill`), `:743-800` (`Player`);
  `bins/vox-server/src/world.rs:4090-4115` (`editor_answer`), `:4751-4875` (`start_fill`,
  `block_defined`).
- **Change**: `bins/vox-server/src/lib.rs`, `bins/vox-server/src/world.rs`.
- **Do**: no change in what the server does.
  1. `lib.rs`: turn the `HeldFill` tuple into `pub(crate) enum HeldFill { Fill(u32, Cell, Cell, u16, FillMode) }`
     and update `Player::pending_fill`, the hold in `start_fill` and the answer in `editor_answer`
     (`:4098`). P3a adds `Copy` and P3b adds `Paste`.
  2. Out of `start_fill` take two helpers it then calls:
     `fn rights_or_hold(&mut self, conn, id, held: HeldFill) -> Option<(Role, Option<u64>)>` (the
     `(role, judged)` match: the local guest, the known role, or hold and ask the directory; `None`
     when refused or held) and `fn box_in_view(&self, conn, min, max) -> bool` (the chunk probes
     and the no-view reach test).
- **Acceptance**: `cargo test -p vox-server fill` -> still pass; `cargo clippy -p vox-server` -> no new warnings.
- **Depends on**: nothing.

### P3a. Server: Copy

- **Read**: `bins/vox-server/src/lib.rs:112-122` (`FILL_CELLS_PER_MINUTE`), `:469-490`
  (`KeptBuild`, `HeldFill`), `:743-800` (`Player`); `bins/vox-server/src/world.rs:1840-1862`
  (`join_as` builds a `Player`), `:4090-4115` (`editor_answer`), `:4751-4875` (`start_fill`,
  `block_defined`), `:5288-5312` and `:5355-5362` (`message`), `:10600-10620` (`Bucket::take_n`),
  `:13595-13650` (`script_upload_tests`: a test module's helpers); `crates/vox-core/src/edit.rs`
  (P1a's `check_copy`, `clip_index`).
- **Change**: `bins/vox-server/src/lib.rs`, `bins/vox-server/src/world.rs`.
- **Do**:
  1. `lib.rs`: `pub(crate) struct Clipboard { pub size: [u8; 3], pub cells: Vec<u16> }` (ids of this
     world's palette, in `clip_index` order) and `Player::clipboard: Option<Clipboard>` (`None` in
     `join_as`). It is dropped with the player; nothing else keeps it.
  2. `lib.rs`: add `HeldFill::Copy { id: u32, min: Cell, max: Cell }` (P3r made the enum) and
     have `editor_answer` call `start_copy` for it. A copy is held too (section 3's table), since
     it is judged by role. `start_fill`'s helpers `rights_or_hold` and `box_in_view` are P3r's.
  3. `fn start_copy(&mut self, conn, id, a, b)`: no `building_allowed` test (a copy writes nothing);
     `rights_or_hold`; `check_copy` with a `FillCheck` as `start_fill` builds it; `box_in_view`
     else `TooFar`; a running job of the account is `Unavailable`; `p.edits.take(now)` and
     `p.fill_cells.take_n(now, volume as f32)` else `TooFast`. Then read the box with `World::get` in
     `clip_index` order into `Player::clipboard` (a new copy replaces the old) and send
     `ToClient::CopyDone { id, size, solid }`, leaving the connection if the send fails.
  4. `message`: `ToServer::Copy` calls `start_copy`.
  5. A new test module at the end of `world.rs`, `copy_paste_tests`, modelled on `script_upload_tests`.
     Tests named `copy_*`: a copy answers with its size and solid count and fills the clipboard; a
     second copy replaces it; an editor copies anywhere; a builder copies open ground and own plot
     but a foreign plot is `NotYours`; a guest is `NotYours`; a side of 65 is `TooBig`; a copy over
     the cell bucket is `TooFast` and one while a job runs is `Unavailable`; a held copy is judged
     when the directory answers (the pattern is `a_fill_waits_for_the_directory_answer_then_applies`,
     `world.rs:6348`); the clipboard is gone after `leave`. One more times a full 64 x 64 x 64 copy
     with `std::time::Instant` and prints the time with `eprintln!`, with no assert (a time bound
     fails on a slow machine): put that number and `sim::TICK_MS` in your report (section 7 turns the read into a
     job if it is too slow, which is the lead's call).
- **Acceptance**: `cargo test -p vox-server copy_` -> pass; `cargo test -p vox-server fill` -> still pass; `cargo clippy -p vox-server` -> no new warnings.
- **Depends on**: P1a, P2, P3r.

### P3b. Server: Paste

- **Read**: `bins/vox-server/src/world.rs:1024-1030` (`names`, `block_ids`), `:4751-4875`
  (`start_fill`, as P3a left it), `:4942-5075` (`build_step`), `:10879-10887` (`block_ids_of`),
  `:11452-11458` (`block_of`); `bins/vox-server/src/lib.rs` (`HeldFill`, `Clipboard`);
  `crates/vox-core/src/shape.rs` (P1b's `variant_of_any`, `turn_variant`, `variant_name`);
  `crates/vox-core/src/edit.rs` (`check_paste`, `turn_cell`, `turn_size`, `clip_index`).
- **Change**: `bins/vox-server/src/lib.rs`, `bins/vox-server/src/world.rs`.
- **Do**:
  1. `HeldFill::Paste { id, at, turn, mirror, air, clip: Clipboard }`. The clipboard is copied into
     it when the paste arrives, so a `Copy` sent before the directory answers does not change what
     is pasted (`Clipboard` derives `Clone`). `editor_answer` calls `start_paste` for it.
  2. `fn turned_ids(&self, ids: &BTreeSet<u16>, turn: u8, mirror: bool) -> (HashMap<u16, u16>, u32)`: for each
     id, take its name (`names[id - 1]`, `names` as `world.rs:1027` picks it), split it with
     `variant_of_any(name, &self.cfg.palette)`, turn the key with `turn_variant`, make the name with
     `variant_name(v.base, v.family, &key)` and look it up with `block_of`. A name the palette lacks
     (a pack's), or no variant, keeps the id. The second value counts ids whose turned name
     differed and was missing. Id 0 maps to 0.
  3. `fn start_paste(&mut self, conn, id, at, turn, mirror, air)`, in `start_fill`'s order: the world
     allows building (`Unavailable`); no clipboard is `Changed`; `rights_or_hold` (the held paste
     carries the clipboard); every distinct id in the clipboard passes `block_defined`
     (`Invalid`); `check_paste`; `box_in_view` (`TooFar`); a running job is `Unavailable`; then
     `p.edits.take(now)` and `p.fill_cells.take_n(now, cost)` (`TooFast`) where `cost` is the
     clipboard's solid count when `air` is false and its volume when true.
  4. Build the job's cells: walk the clipboard in `clip_index` order; the cell goes to
     `at + turn_cell(..)`; its block is the table's; air is skipped when `air` is false; a cell in a
     plot the judged account does not build in is skipped and counted in `left`, as `start_fill` does.
     Then the same ending as `start_fill`: nothing to write answers `FillDone` at once, a job of at
     most `FILL_AT_ONCE` cells goes to the front and runs, else it queues. The job has `node: None`,
     so `build_step` keeps it as a `KeptBuild { fill: true, .. }` and answers `FillDone`.
  5. If `turned_ids` counted unturned blocks, `eprintln!` one line with the world, the player and
     the count (the server logs with `eprintln!`, as `world.rs` does; there is no `crate::note!`
     in it). The count is not sent to the client.
  6. `message`: `ToServer::Paste` calls `start_paste`.
  7. Tests in `copy_paste_tests`, named `paste_*`: a copy then a paste applies and answers
     `FillDone` with the count; a paste with no clipboard is `Changed`; a turn of 4 is `Invalid`;
     with `air: false` the target cells under clipboard air stay, with `air: true` they clear; a
     builder's paste over open ground is `NotYours`; a builder pastes inside own plot.
- **Acceptance**: `cargo test -p vox-server paste_` -> pass; `cargo test -p vox-server copy_` -> pass; `cargo clippy -p vox-server` -> no new warnings.
- **Depends on**: P3a, P1b.

### P3c. Server: the paste tests that need setup

- **Read**: `bins/vox-server/src/world.rs`: the `copy_paste_tests` module P3a and P3b made, and the
  tests at `:6050-6150` and `:6346-6390`; `bins/vox-server/src/lib.rs:469-490`.
- **Change**: `bins/vox-server/src/world.rs` (the test module only).
- **Do**: tests named `paste_*`, each on its own `Config::new(db, palette)`:
  1. A pasted stair turns: palette `["stone", "planks", "planks_stairs_n_bottom", "planks_stairs_e_bottom", "planks_stairs_s_bottom", "planks_stairs_w_bottom"]`,
     copy one north stair, paste with turn 1: the cell holds the east stair's id. Mirror turns
     east to west. A turn with a palette that lacks the turned twin keeps the id and the paste goes ahead.
  2. An editor's paste skips a foreign plot (`left` counts the cells; the blocks are not written).
  3. Undo puts back only cells that still hold what the paste wrote: paste, change one cell,
     `Unbuild` the paste, `FillDone { changed: n - 1, left: 1 }`.
  4. Over the cell bucket is `TooFast`; a copy that would overdraw it is `TooFast`; a 64 x 64 x 64 copy
     then an at-once second full paste is `TooFast` (they share one bucket, section 3).
  5. The held paste is judged when the directory answers, with the clipboard it held: copy A, paste
     (held), copy B, answer: A is written. A refused held paste leaves the clipboard.
  6. The clipboard is gone after the connection `leave`s and the account joins again.
- **Acceptance**: `cargo test -p vox-server paste_` -> pass.
- **Depends on**: P3b.

### P4a. Client: the bridge

- **Read**: `crates/vox-world/src/editor/bridge.rs:19-45` (`Tool`), `:70-165` (`Command`),
  `:166-258` (`Event`, `parse_command`), `:312-460` (the sample lists and `bridge_samples`),
  `:520-535`; `apps/site/src/game/editor.samples.json:190-245` and `:490-540`.
- **Change**: `crates/vox-world/src/editor/bridge.rs`; `crates/vox-world/src/editor/mod.rs` (two
  placeholder arms only); `apps/site/src/game/editor.samples.json` (written by the test with
  `UPDATE_SAMPLES=1`, not by hand).
- **Also read**: `crates/vox-world/src/editor/mod.rs:476-558` (`apply_commands`).
- **Do**:
  1. `Tool::Paste` (JSON `"paste"`); `consumes_click` is true for it.
  2. `Command::Copy { ref: Option<u32> }` (copy the Box tool's box), `Command::PasteMode { turn: u8, mirror: bool, air: bool }`
     (the options the outline and the next paste use) and `Command::Paste { ref: Option<u32> }`
     (send at the held spot). Same `ref` serde as `Fill`. This changes section 2's `Paste { ref, turn, mirror, air }`:
     the options are set first so the outline can follow them before you click.
  3. `Event::CopyDone { ref: Option<u32>, size: [u8; 3], solid: u32 }`.
  4. `parse_command` refuses a `PasteMode` whose `turn` is over 3.
  5. `apply_commands` matches `Command` with no wildcard, so the crate does not build until it has
     arms: add one arm for `Copy`, `PasteMode` and `Paste` that ignores them. P4c replaces it.
  6. Add one sample of each, run `UPDATE_SAMPLES=1 cargo test -p vox-world bridge_samples`, then
     the plain test. Tests named `bridge_paste_*` for the turn limit and the click rule.
- **Acceptance**: `cargo test -p vox-world bridge` -> pass.
- **Depends on**: nothing.

### P4b. Client: undo of a paste

- **Read**: `crates/vox-world/src/editor/undo.rs:1-135` (header, `Step`, `Sent`), `:296-350`
  (`sent_fill`, `fill_done`), `:385-425` (`take_next`, `take_build`), `:514-535` (`push_undo`),
  tests `:1025-1070` and `:1132-1145`.
- **Change**: `crates/vox-world/src/editor/undo.rs`.
- **Do**:
  1. `Sent::Paste` and `History::sent_paste(id)`.
  2. A paste is answered by `FillDone`, not `EntityDone`, so `fill_done` must take it. Today it
     returns false for a `Taken` step with `fill: None` and the undo would wait for ever (`flight`
     never clears). Extend `fill_done`: `Sent::Paste` with `changed > 0` clears redo and pushes
     `Step { entity: EntityId(0), build: Some(id), fill: None, .. }`; with `changed == 0` it is no
     step. A `Taken` undo of a step with `fill: None` and `build: Some(_)` clears `flight` and drops
     the step (no redo, as for a Build, section 5); `take_next` already sends `Unbuild` for it.
  3. Update the module header (a paste is a build-like step answered by `FillDone`).
  4. Tests named `editor_undo_paste_*`: a finished paste is a step undone by `Unbuild`; its
     `FillDone` drops it and `depths().redo` stays 0; a paste that changed nothing is no step; a
     refused paste leaves none; a refused undo of a paste is kept or dropped as for a build; a new
     paste clears redo.
- **Acceptance**: `cargo test -p vox-world editor_undo` -> pass (old and new).
- **Depends on**: nothing.

### P4c. Client: editor state and sending

- **Read**: `crates/vox-world/src/editor/mod.rs:86-140` (`EditorState`), `:168-198` (`reset`),
  `:238-300` (`refused`, `fill_done`), `:395-420`, `:500-512` (`apply_commands`, the `Fill` arm),
  `:585-650` (`send_fill`), `:940-965` (state tests); `crates/vox-world/src/client/receive.rs:855-880`;
  `crates/vox-world/src/editor/bridge.rs` (P4a's types); `crates/vox-world/src/editor/undo.rs`
  (`sent_paste`).
- **Change**: `crates/vox-world/src/editor/mod.rs`, `crates/vox-world/src/client/receive.rs`.
- **Do**:
  1. `EditorState`: `pub clip: Option<ClipInfo>` (`ClipInfo { size: [u8; 3], solid: u32 }`),
     `pub paste_turn: u8`, `pub paste_mirror: bool`, `pub paste_air: bool`,
     `pub copy_request: Option<Option<u32>>`, `pub paste_request: Option<Option<u32>>`, and
     `copies_out: BTreeSet<u32>`. `reset` clears all of them: a clipboard lives on one connection,
     so every Welcome forgets it (a reconnect to the same world too).
  2. `apply_commands`: replace P4a's placeholder arms. `PasteMode` stores the three options; `Copy` and `Paste` set the requests
     (the tools in P4d take them, as `fill_request` is taken by `box_tool`).
  3. `pub fn send_copy(w, state, min, max, page_ref) -> Result<u32, Event>` and
     `pub fn send_paste(w, state, at, page_ref) -> Result<u32, Event>`, like `send_fill`: the
     `Offline` refusal with no link; a number from `fresh_id`; `send_paste` records
     `history.sent_paste(id)`, `fills_out` and `fill_refs` (so its `FillDone` and refusals reach the
     page under the ref); `send_copy` records `copies_out` and `fill_refs`. `send_paste` with no
     clipboard is refused here as `Nothing` ("copy a box first") and sends nothing.
  4. `EditorState::copy_done(id, size, solid) -> Option<Event>`: for an id in `copies_out`, keep
     the `ClipInfo` and give `Event::CopyDone` with the page's ref. `refused` also forgets a
     refused copy's `copies_out` entry. `receive.rs`: the `CopyDone` arm calls it, as the
     `ScriptDone` arm calls `script_done`.
  5. Tests named `editor_paste_*` in the `mod.rs` test module: a `copy_done` keeps the clip and
     answers with the ref; a copy refused (`EntityRefused`) is an `Event::Refused` with the ref and no
     clip; `reset` forgets the clip; a paste with no clip sends nothing.
- **Acceptance**: `cargo test -p vox-world editor` -> pass; `cargo check --workspace` -> clean.
- **Depends on**: P2, P4a, P4b.

### P4d. Client: the Paste tool and the Copy request

- **Read**: `crates/vox-world/src/editor/fill.rs:14-60` (imports, `anchor`), `:136-230`
  (`preview`, `judged`, `BoxState`, `refused`), `:285-330` (`draw_box`, `box_tool`'s start),
  `:455-480`; `crates/vox-world/src/editor/mod.rs:285-345` (the plugin) and `send_copy`,
  `send_paste`, `ClipInfo`; `crates/vox-world/src/editor/view.rs:325-340`;
  `crates/vox-core/src/edit.rs` (`check_copy`, `check_paste`, `turn_size`).
- **Change**: new `crates/vox-world/src/editor/paste.rs`; `crates/vox-world/src/editor/fill.rs`,
  `crates/vox-world/src/editor/view.rs`, `crates/vox-world/src/editor/mod.rs`.
- **Do**:
  1. `fill.rs`: `box_tool` takes `state.copy_request` each frame, before its `active` test, as it takes
     `fill_request`. With a `Sized` box it runs `check_copy` (a `FillCheck` built as `judged` builds
     it) and refuses with the reason and the page's ref, or sends `send_copy`; with no box, or the
     tool not held, it refuses `Nothing` ("no box to copy: drag one with the Box tool first").
     The box stays after a copy. Make `draw_box` `pub(super)`.
  2. `paste.rs` (starts with a `//!`): `PasteTool { at: Option<Cell>, told: Option<Event> }` as a
     resource; `pub fn paste_box(at: Cell, size: [u8; 3], turn: u8) -> (Cell, Cell)` (saturating);
     the system `paste_tool`, active only with `Tool::Paste`, the view on, the world ready and no
     menu. A click on a block (`Action::Break`, pointer not claimed) sets `at` to
     `fill::anchor(FillChoice::Solid, hit.cell, hit.normal)`; Esc (`Action::Back`) clears it. With a
     clip and an `at`: draw the turned box with `fill::draw_box` (green if `check_paste` allows it,
     red if not) and tell the page `Event::Box { min, max, cells, why, reason }` when it changes
     (`cells` is the clip's solid count, or its volume with `paste_air`), `Event::NoBox {}` when it
     goes. Enter, or `state.paste_request`, calls `send_paste`; `paste_request` with the tool not
     held, no `at` or no clip is refused `Nothing`. It draws no blocks (v1: outline only).
  3. `view.rs`: the bare `V` toggle at `:336` ignores a press with Ctrl or Meta held, so the page's
     Ctrl+V does not also switch the view.
  4. `mod.rs`: `pub mod paste;`, `.init_resource::<paste::PasteTool>()`, and
     `paste::paste_tool` added after `EditorSystems` and `client::controls` like `fill::box_tool`.
  5. Tests named `editor_paste_*` in `paste.rs`: `paste_box` for turns 0 to 3, the preview's count
     with and without air, a builder over open ground refused, the turned box leaving the world refused.
- **Acceptance**: `cargo test -p vox-world editor` -> pass; `cargo check --workspace` -> clean; `cargo clippy -p vox-world` -> no new warnings.
- **Depends on**: P1a, P4c.

### P5a. Page: types and guards

- **Read**: `apps/site/src/game/editor.ts:20-35`, `:320-345`, `:360-385`, `:440-450`, `:690-745`,
  `:800-835`; `apps/site/src/game/editor.test.ts:1-40`; `apps/site/src/game/editor.samples.json`
  (P4a wrote the samples).
- **Change**: `apps/site/src/game/editor.ts`, `apps/site/src/game/editor.test.ts`.
- **Do**: `Tool` and `isTool` gain `"paste"`; `Command` gains `{ type: "copy"; ref?: number | null }`,
  `{ type: "paste_mode"; turn: number; mirror: boolean; air: boolean }` (turn an integer 0 to 3) and
  `{ type: "paste"; ref?: number | null }`, with their cases in `isCommand`; `Event` gains
  `{ type: "copy_done"; ref: number | null; size: [number, number, number]; solid: number }` with its
  case in the event parser. Tests: a turn of 4 or 1.5 is refused, an extra field is refused, a
  `copy_done` parses.
- **Acceptance**: `cd apps/site && bun test src/game/editor.test.ts` -> pass (it reads the samples file).
- **Depends on**: P4a.

### P5b. Page: tool state

- **Read**: `apps/site/src/features/editor/state.ts:1-40` (imports), `:88-215`;
  `apps/site/src/features/editor/state.test.ts:1-40` and `:952-1070`.
- **Change**: `apps/site/src/features/editor/state.ts`, `apps/site/src/features/editor/state.test.ts`.
- **Do**: `ToolState` gains `clip: { size: Vec3; solid: number } | null` (the client's, from
  `copy_done`) and `paste: { turn: 0 | 1 | 2 | 3; mirror: boolean; air: boolean }` (the page's own,
  default `0`, `false`, `false`). `toolStateOf`: `copy_done` sets `clip`; `ready` clears `clip` and
  resets `paste`. Add `copyCommand(ref)`, `pasteModeCommand(paste)`, `pasteCommand(ref)` and
  `turnedSize(size, turn)` (x and z swap on an odd turn), beside `fillCommand`. Tests for each.
- **Acceptance**: `cd apps/site && bun test src/features/editor/state.test.ts` -> pass.
- **Depends on**: P5a.

### P5c. Page: the rail, the Inspector and the page

- **Read**: `apps/site/src/features/editor/ToolRail.tsx` (all), `Inspector.tsx:1-172`,
  `EditorPage.tsx:125-150`, `:270-290`, `:430-490`, `:590-615`, `:755-785`; `state.ts` (P5b's names).
- **Change**: `apps/site/src/features/editor/ToolRail.tsx`, `Inspector.tsx`, `EditorPage.tsx`.
- **Do**:
  1. `ToolRail`: a **Paste** tool, listed only while `tools.clip` is not null (after a copy).
  2. `Inspector`: in the Box section a **Copy** button beside **Fill**, enabled whenever a box is marked
     (`box !== null`, not `why === null`: the box's `why` is the fill's verdict, and a builder may copy
     open ground the fill would refuse; the client and the server judge the copy). After a copy:
     `Copied: {x} × {y} × {z}, {solid} solid`. A Paste section for `tool === "paste"`: the
     clipboard size (turned), a **Turn** control with `0°`, `90°`, `180°`, `270°`, switches
     **Mirror** and **Paste air**, a **Paste now** button, and `Pasted: {changed} changed, {left} left`
     from `lastFill`. Changing a control sends `pasteModeCommand`.
  3. `EditorPage`: send `copyCommand` and `pasteCommand` with fresh refs (as `fillBox` does), route
     `copy_done` into `toolStateOf` (the switch at `:278`), and keep `paste` in `tools`.
- **Acceptance**: `cd apps/site && bun test && bun run build` -> pass.
- **Depends on**: P5b.

### P5d. Page: the keys

- **Read**: `apps/site/src/features/editor/shortcuts.ts` (all), `shortcuts.test.ts:1-136`,
  `EditorPage.tsx:70-120` (`useEditorShortcuts`), `:390-425` (its use).
- **Change**: `apps/site/src/features/editor/shortcuts.ts`, `shortcuts.test.ts`, `EditorPage.tsx`.
- **Do**: `Shortcut` gains `"copy"`, `"paste"`, `"turn"` and `"mirror"`. Ctrl or Cmd with `c` is `copy`,
  with `v` is `paste`; a plain `r` is `turn` and a plain `m` is `mirror` (not with Shift or Alt). A held
  key repeats nothing. The existing rules stand: nothing while typing in a field, with Alt, or with a
  dialog open. In `EditorPage`: `copy` calls the Copy request when a box is marked; `paste` picks
  the Paste tool when there is a clipboard; `turn` and `mirror` act only with the Paste tool held.
  Each returns true only when it acted, so a Ctrl+C that copies text is left alone. Tests: the four
  keys, no effect in a text field, no repeat, Shift and Alt leave `r` and `m` alone. Note for the
  report: the client's diablo camera also turns on `R` (`client/controls.rs:305`).
- **Acceptance**: `cd apps/site && bun test src/features/editor/shortcuts.test.ts && bun run build` -> pass.
- **Depends on**: P5c.

### P6a. End to end

- **Read**: `tools/test/editor_e2e.py:1-46` (the docstring), `:100-170` (helpers), `:237-262`
  (step 6, the fill); the labels P5c made (`Copy`, `Paste`, `Turn`, `90°`, `Paste now`,
  `Copied:`, `Pasted:`).
- **Change**: `tools/test/editor_e2e.py`.
- **Do**: after the fill and its undo, mark a box again with `drag_box`, click **Copy**, wait for
  `Copied:`; hold the **Paste** tool, click the canvas at an offset, choose `90°`, click **Paste now**,
  wait for `Pasted: N changed` with N above 0; click **Undo**. Take a screenshot at each step. Update
  the docstring's flow and renumber the steps after it.
- **Acceptance**: `python3 -m py_compile tools/test/editor_e2e.py` -> no output, and
  `python3 tools/test/editor_e2e.py` -> prints its usage, exit 0. The full run needs a directory,
  worlds, a built client and playwright (not installed here): the lead runs it by hand and reports.
- **Depends on**: P5d, P3c, P4d.

### P6b. Docs

- **Read**: `docs/help/editor.md:66-115`; `docs/design/world-editor.md:460-520` (*As built*);
  the built code for each claim: `bridge.rs`, `paste.rs`, `Inspector.tsx`, `shortcuts.ts`.
- **Change**: `docs/help/editor.md` (the Copy and Paste tools, the keys as built, undo only);
  `docs/design/world-editor.md` (*As built*: a short entry); this file (status **built**, and an *As
  built* section for what implementation settled: the numbers measured in P3a, the `PasteMode`
  command, anything else the reviews found).
- **Do not**: write a claim you cannot point at in code.
- **Acceptance**: `tools/dev/check_links.sh` -> all links ok.
- **Depends on**: P6a.

## As built

What the beads settled that the sections above did not:

- **Measured copy time.** A full box of 64 × 64 × 64 blocks, its lower half solid (131,072 solid
  cells), was read on the world thread in 8.8 ms, in a debug build (`cargo test -p vox-server
  a_full_box_copy_is_timed`, re-run for P6b). The sim tick is 500 ms (`sim::TICK_MS`). So the read stays
  on the world thread: section 7's fallback to a job is not built. The number from P3a is not kept
  in the repository; this one is the record. A release build was not timed.
- **Protocol numbers.** `ToServer::Copy` encodes as 17, `ToServer::Paste` as 18 and
  `ToClient::CopyDone` as 28 (pinned in `wire.rs`). `PROTOCOL` stays 18.
- **`PasteMode` is local.** The page's `paste_mode` command sets the turn, mirror and air that the
  outline follows (`bridge.rs`, `editor/mod.rs`). It sends nothing by itself. Each `Paste` message
  carries the options as they were when the page sent it.
- **Held paste keeps its clipboard.** `HeldFill::Paste` carries the clipboard as it was when the
  paste arrived (`bins/vox-server/src/lib.rs`), so a copy sent while the directory is asked does
  not change what is pasted.
- **Copy keeps the box marked.** The Box tool's box stays marked after a copy (`editor/fill.rs`).
- **Enter pastes too.** In the Paste tool, Enter sends the paste as the page's Paste now does
  (`editor/paste.rs`). Esc drops the spot.
- **Keys.** Ctrl (or Cmd) with `c` and `v` (not with Shift); a plain `r` and `m`, acting only with the
  Paste tool held (`shortcuts.ts`, `EditorPage.tsx`). The client's diablo camera also turns on `R`
  (`client/controls.rs`, *Q and R turn the view*); this is not changed.
- **Undo.** A paste's undo drops the step when its answer comes, so there is no redo (`editor/undo.rs`).
- **Blocks that did not turn** are counted in the server's log only (`turned_ids` in
  `bins/vox-server/src/world.rs`), as decided in the answers above.

## Open questions

All nine are answered above, in *Decisions taken for 0.4.3*. They are kept as asked.

1. **Copying a foreign plot.** The proposal refuses a builder's copy from a plot they do not
   build in, until plots are structures and `Right::Copy` can decide. Should a plot owner be able
   to open a plot to copying now (a plot setting), or is "no" right until then?
2. **A builder pasting onto open ground.** Builders may only write in their plots (as fills),
   so a paste there is refused. Keep it so?
3. **A ghost of the pasted blocks.** With the clipboard on the server the client has only the
   outline. A ghost needs the cells on the client too: either a small client-side copy read from
   chunks the client already has (not authoritative, only for the preview), or a `ClipboardChunk`
   message. Worth it for v1?
4. **A count of blocks that did not turn.** A variant with no turned twin in the palette keeps its
   old id (section 4). Show the count in the page (a new field on the answer), or log it only?
5. **Redo of a paste.** Left out (section 5). Is undo-only acceptable?
6. **Air.** Is `air: false` the right default in the page?
7. **Vertical flip and tilt.** Left out. Needed for ceilings or roofs?
8. **A clipboard across worlds.** Lost on travel. Wait for structures, or let a clipboard follow
   a ticket?
9. **Workshops' paste.** Keep `ToServer::Paste` for the clipboard beside the workshops' blob paste,
   or fold both into one `EditOp::Paste` with a source when workshops land?
