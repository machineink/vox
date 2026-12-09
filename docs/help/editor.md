# The editor

The editor changes a world while you stand in it. Go to `/edit?world=` and the world's id, as
in `/edit?world=yard`. You sign in as you do to play, and the editor starts the world in edit
mode on the same canvas.

## Opening the editor

- The editor shows the world's name, the tools on the left, and the list of what is in the world.
- **Undo** and **Redo** are at the top. They undo your own changes only (see below).
- The badge shows how many other people are in the world with you, and that the page is live.
- Everyone starts in **Basic**. The switch to **Advanced** appears only for the world's owner and
  its editors; everyone else sees just "Basic".

## Moving around

The editor has its own camera. Your character stands still while you move the camera, so you
can look at the whole build from above or from the side.

- **Right-drag** orbits and **middle-drag** pans. The wheel zooms, towards the pointer.
- **W A S D** pan along the ground. **Space** and **Shift** raise and lower the focus.
- **F** focuses on the selected thing, or else on the block under the pointer. **Home** focuses
  on your character.
- **V** switches Orbit and Plan (Plan looks straight down). The header's Orbit and Plan switch does
  the same.
- **P** plays: the camera follows your character again. **P** once more returns to the editor's
  view, where you left it.

## Seeing inside: the slice

The slice hides the blocks above a layer, so you can see a floor plan or the inside of a building.
Blocks above the slice are not drawn, and you cannot pick them.

- **\** turns the slice on at the layer under the focus, or off.
- **[** and **]** move it down and up one block. With Shift they move it a metre (4 blocks).
- The header's **Slice** switch turns it on at layer 0. The layer field beside it sets the layer.

## Basic tools

Basic lets you change your own plot. A plot is a square of 64 × 64 blocks you have claimed
(see [Building](building.md)).

- **Select** picks and moves things. Pick a thing in the world or in the list to open its panel.
- **Blocks** shows the block palette. Choose a block, then build with it. Its brush size is
  above the palette (see Brushes below).
- **Box** fills a box of blocks in one go (see Building with boxes below).
- **Paste** writes a box you have copied. It appears once you have copied one (see Copying and pasting below).
- **Portal** marks a spot in your plot; a form opens there. A portal is 8 to 16 blocks wide and
  12 to 32 blocks tall (2 to 4 m wide, 3 to 8 m tall). A plot holds two of your portals at most, and each portal costs 30
  Authority.
- **Prop** shows the prop catalogue while it is held. Choose a prop, then mark a spot. A prop
  needs something to stand on (the floor, or a wall, a ceiling, water or a table, as the prop
  allows), and nobody can put a block where a prop stands; if what holds a prop up is broken, the
  prop goes. A plot holds 64 props. If the catalogue is empty, the world accepts no props yet.

### Pairing portals

A portal leads to a world, or to another of your portals. To make a pair, choose "my other
portal" where the form asks where it leads, and pick one of your keys: the key names the other portal. Pairs run both ways: the
other end is turned to lead back. The keys you can pick are the portals you have made, listed
in your inventory.

Your own portals can be moved, turned and resized in your plot (the form keeps a portal 8 to 16
wide and 12 to 32 tall). The name of a portal you made
is fixed once it is made.

## Building with boxes

The Box tool fills a whole box in one go.

1. Press the left mouse button on a block's face. Drag across to set the far corner. The box stays
   in that layer and is one block high.
2. **↑** and **↓** change its height, one block at a time (Shift: a metre).
3. Pick a mode under **Fill** in the left column: **Solid**, **Hollow** (a shell, with the inside
   emptied), **Walls** (the four
   sides only), **Replace** (writes over the blocks of the one you choose under "Replace from"),
   or **Clear** (empties the box). The box is filled with the block you chose under Blocks.
4. Press **Enter**, or the **Fill** button in the inspector. **Esc** drops the box.

A box is at most 64 blocks (16 m) on a side. A box the rules would refuse is drawn in red. Plot
builders can fill inside their own plots. The world's owner and its editors can fill anywhere, and
an editor's fill skips other people's plots. The inspector says how many cells changed and how many
were left alone.

## Copying and pasting

Copy a box, then paste it somewhere else in the world. The blocks are copied on the server, so
they never come to your computer.

1. Mark a box with the Box tool. Click **Copy** in the inspector, or press **Ctrl+C** (**Cmd+C** on
   a Mac). The inspector says `Copied: X × Y × Z, N solid`, where N counts the blocks that are not
   air. The box stays marked.
2. Pick the **Paste** tool, or press **Ctrl+V**. Click a block's face with the left mouse button. The
   copied box's outline appears in front of that face: green where the paste is allowed, red where
   it is refused.
3. In the inspector, choose a turn (0°, 90°, 180° or 270°), and switch on **Mirror** or **Paste
   air** if you want them. **R** turns the paste a quarter and **M** mirrors it, while the Paste
   tool is held.
4. Press **Enter**, or **Paste now**. The inspector says `Pasted: N changed, M left`. **Esc** drops
   the spot.

The keys do nothing while you type in a text field, with Alt held, or with a dialog open. A held
key acts once. Ctrl+Shift+C and Ctrl+Shift+V are left to the browser.

- **Turns** are about the vertical axis only. There is no flip or tilt.
- **Turned blocks**: blocks that face, such as stairs, doors, trapdoors, gates, torches, levers,
  buttons and relays, turn with the paste, so a stair still climbs the right way. A block with no turned form in the world keeps
  its own form.
- **Paste air** is off by default. Then the copied box's air leaves the blocks there alone. On, it
  clears them, so you can paste a hollow room over rock.
- Only blocks are copied. Props, portals and other things in the box stay where they are, and a
  pasted block starts with no state, as a block you place does.

Who may copy and paste:

- An editor of the world may copy and paste anywhere. A paste skips blocks in other people's plots;
  the inspector counts them as left.
- A plot builder may copy open ground and their own plots, but not another builder's plot. A
  builder may paste only into their own plots, so a paste that reaches open ground is refused.
- Guests cannot copy or paste.

A copy or paste follows the fill's limits: the box must be in your view, it counts against the same
rate of blocks as a fill, and it is refused while one of your builds is still running.

Your clipboard belongs to your connection. It is lost when you leave the world, when you reconnect,
and when you go through a portal. A new copy replaces it.

## Brushes

With the Blocks tool, the brush size sets how big one click is: **1 block**, **1 m**, **2 m** or
**4 m** (a cube of 1, 4, 8 or 16 blocks a side). A click places a cube, lined up on the brush's own grid, that holds
the cell in front of the face you point at. Placing fills only the air in the cube, so a big brush never writes over a block that
is already there. Breaking clears the cube that holds the block you point at.

## Moving and turning things

Select a portal or a prop and its handles appear on the ground and at the top of a portal.

- Drag the disc at the sill (or at a prop's foot) to move it.
- Drag the ring around it to turn it.
- Drag the knob at the top corner of a portal to resize it.

Right click drops a drag without changing anything.

## Undo and redo

Undo takes back your last change, and redo puts it back. The editor keeps the last 100 changes.
Undo only ever takes back your own changes. If someone else has changed the same thing since,
the undo is refused and nothing is overwritten.

A box fill, a paste or a brush click is one step too. Undo puts back only the blocks that still
hold what the fill or paste put there. A block someone has changed since stays as it is. Redo sends
the same box again after a fill. A paste cannot be redone, because your clipboard may have changed.

A paid portal costs 30 Authority. Taking one back with Undo refunds its Authority only if you
placed it within the last minute; after that, it is gone with no refund. Putting a paid portal
back as a new purchase costs 30 Authority again. Undo and Redo ask first when they would do either,
and say which one it is.

## Advanced

Advanced is for the world's owner and its editors. A world belongs to a workspace: on your own
world that is just you; on a team's world, its builders edit, and its admins may share it with up
to 32 other people as editors. It adds:

- **Any destination** for a portal: a world, your other portal, a spot in this world ("here"),
  an address ("url"), or a dungeon ("dungeon").
- **World settings**: the sky, the time of day, the weather, the clouds, the relief of the
  ground, the water, the quick blocks (the `hotbar` setting), and on an atlas tile the edges that lead on.
- **Spawn** and **Objective**: where players start, and a place with a radius to reach.
- **Add node**: a graph node, with its kind, size, recipe and seed, and a **Build** button that
  asks the server to build it. Nodes show as outlines, and the selected one as a preview of what
  it builds, with its block count. Undo takes a build back too, block by block, leaving any block
  someone has changed since; a message in the world says how many were left.

Advanced does not change a player's own portal, which is read-only there. The world's settings
cannot be removed, and the last spawn cannot be removed.
