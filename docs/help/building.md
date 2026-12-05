# Building

You build with blocks. Each block is a cube, a quarter of a metre (0.25 m) on a side.

## Breaking and placing

- **Left mouse** (hold) breaks the block you aim at.
- **Right mouse** places the block in your hand where you point.
- On a controller, the right trigger breaks and the left trigger places.

## Quick blocks

Each world gives you up to nine quick blocks. They show in a bar at the bottom centre of the
screen, as pictures. The lighter slot is the block in your hand, and its name shows for a moment
when it changes.

- Press **1** to **9** on the keyboard to choose one; the mouse wheel steps through them.
- On a controller, the **right bumper** (RB) takes the next quick block and the **left bumper**
  (LB) the previous one. They wrap round.

The block wheel is off for now.

## Picking a block

Pick puts the block you aim at into your hand.

- Keyboard and mouse: **middle mouse button**.
- Controller: the **West** button.

## Blocks

Every block is 0.25 m. These are the blocks in the game:

grass, dirt, stone, cobblestone, bricks, planks, log, sand, gravel, snow, leaves, glass,
concrete, metal, tile, lamp, water, obsidian, basalt, magma, ash, crystal, fire, pearl, lumen

## Water

Water falls, spreads and levels out on a floor. It runs down a slope and stops at stone, glass
and stairs. It never flows uphill, so two pools joined low do not level out. The sea, the lakes
and the rivers are sources: they never run dry. Water you place is finite.

A ditch dug beside the sea or a river fills from the water there, one level at a time. On a flat
floor it reaches about seven blocks along, and further downhill. A shaft dug into the seabed fills
to the sea's level from above.

The water you place is one block's worth (`water_8`); the default quick blocks put it in slot 8. It spreads and can
drain away. A solid block placed over it removes the water. A server started with `--water off`
stops the flow: nothing moves, and the water already there stays put.

## Where you can build

A **plot** is a square of 64 × 64 blocks (16 × 16 m). You claim one for 20 authority, and you
can hold up to six in each world. Only you, or a group you share it with, can build on it.

Fire is part of building too. A `fire` block lights the logs, planks, leaves and tree roots on its
six faces, if you may build on them. Fire does not spread into a plot that the person who lit it
may not build on, so a plot protects what you build in it. Builds outside plots can burn.
