# Controls

These are the default controls. Each button is named for the action it does. You can change
them in the controls menu (press Esc to open the menu).

## Keyboard and mouse

| Action | Default |
| --- | --- |
| Walk forward, back, left, right | W, S, A, D |
| Jump (fly up while flying) | Space |
| Sneak (fly down while flying) | Left Shift |
| Sprint | Left Ctrl |
| Break the block you aim at (hold) | Left mouse button |
| Place the block in your hand, or use what you aim at | Right mouse button |
| Pick block (put the block you aim at in your hand) | Middle mouse button |
| Quick block | 1 to 9 |
| Next or previous quick block | Mouse wheel |
| Emote wheel (hold, point with the mouse, let go to play the emote) | B |
| Lock on, in the emote wheel | Right mouse button |
| Fly | F |
| Inventory | E |
| Use potion (drink the first healing potion in your bag) | H |
| Performance overlay (full, compact, one line, hidden) | F3 |
| Change view (first person, behind the shoulder, from above) | F5 |
| Menu (pause; also backs out of a menu) | Esc |
| Push to talk (hold to send voice) | V |
| Voice channel (switch between nearby and party) | N |

In a world with health, such as the Dark Sea, flight is off.

The performance overlay sits at the top right. It starts compact (on a Steam Deck, as one line):
frames a second, frame time, a short graph and the slowest frames. F3 steps it through one small
line (frame rate, frame time, GPU time, video and system memory, ping, quality), then hidden, then
the full panel (your CPU and GPU, memory, and what the game is loading), then the compact one.

You start in the view from above. The mouse is a pointer there, and the wheel zooms. In first
person or behind the shoulder the mouse looks round (the first click captures it) and the mouse
wheel cycles the quick blocks. The hotbar at the bottom centre shows the nine of them; the lit slot is the block in
your hand.

### From above

Press F5 to change the view. It cycles: from above, then first person, then behind the shoulder.
From above, the mouse is a pointer:

- Left click walks to the point under the pointer.
- Right click places a block; Shift + right click removes one.
- The wheel zooms; Shift + wheel changes the quick block.
- Q and R turn the view.
- Left click on loot lying on the ground takes it if you are close, and walks you up to it if not.
- In a world where you can be hurt, a strip down the right edge shows your weapon, your ammo,
  your potions and your coins. H drinks a potion. The strip and the key work in every view.
- Z turns combat mode on and off. It works only from above, in a world where you can be hurt.
  In combat mode a left click picks the agent under the pointer and attacks, a right click uses
  your second ability, and the number keys 1 to 6 use your abilities. Clicks do not build, and the
  number keys do not pick blocks. Shift + left click still walks to the point and takes loot.
  Leaving the view from above turns combat mode off. In build mode (C), Z undoes instead.

## Controller

Buttons are named by position. The names on screen match the brand of your controller:
Xbox (A, B, X, Y; LB, RB, LT, RT), PlayStation (cross, circle, square, triangle; L1, R1, L2, R2),
Nintendo (B, A, Y, X; L, R, ZL, ZR), and Steam (A, B, X, Y). Other pads use the Xbox names.

| Action | Default button |
| --- | --- |
| Walk | Left stick |
| Look and turn the camera | Right stick |
| Jump (fly up while flying) | South (bottom face button) |
| Sneak (fly down while flying) | East (right face button) |
| Sprint | Left stick click |
| Break the block you aim at (hold) | Right trigger (RT) |
| Place the block in your hand, or use what you aim at | Left trigger (LT) |
| Pick block | West (left face button) |
| Next quick block (wraps round) | Right bumper (RB) |
| Previous quick block (wraps round) | Left bumper (LB) |
| Emote wheel (hold, point with the right stick, let go to play the emote) | D-pad left |
| Lock on, in the emote wheel (the left stick looks) | Left trigger (LT) |
| Fly | D-pad down |
| Change view | D-pad up |
| Inventory | North (top face button) |
| Menu (pause) | Start |
| Build mode (shapes by shoulder chords; see [Build mode](#build-mode)) | D-pad right |
| Push to talk (hold to send voice) | Right stick click |
| Voice channel (switch between nearby and party) | Select |

While a wheel is open you stand still: the sticks and the mouse work the wheel. See
[Emotes](#emotes) below.

Controls saved under an older layout are moved to these defaults once (the layout of 2026-12-15,
when the d-pad's right went from chat, which has no text field yet, to build mode). A button you
had changed yourself stays as you set it.

In menus, the face button South confirms, East backs out, and the bumpers switch tabs.

Nintendo pads: with the Nintendo option in the menu on (it is off by default), the face buttons
swap: South and East, West and North. Then the right-hand button confirms and the bottom one backs out.

## Build mode

Build mode is a way to build whole shapes from a controller, being tried out. D-pad right (C on
the keyboard) turns it on and off. While it is on, a panel on the right says what each button does
in the step you are in, and the buttons below are taken from play.

1. **Shape.** Hold shoulder buttons together, then let go: the chord picks the shape.

   | Shape | Chord |
   | --- | --- |
   | Line | LB |
   | Wall | RB |
   | Floor | LT |
   | Box | RT |
   | Stairs | LB + RB |
   | Room | LT + RT |
   | Tower | LB + LT |
   | Pyramid | RB + LT |
   | Dome | LB + RT |
   | Roof | RB + RT |
   | Erase | all four |

   East (B) goes back to a single block.
2. **Size.** South (A) starts the shape where you aim. The left stick pulls its far corner across
   the ground (you stand still meanwhile), LT lowers it and RT raises it. East (B) cancels.
3. **Paint.** The shape is built of the block in your hand. West (X) at rest takes the block you
   aim at into your hand, and the one you had becomes the accent. While sizing, the bumpers step
   through the patterns the accent is laid in (Solid, Trim, Base and cap, Bands, Quoins, Checker,
   Speckle) and West (X) swaps the two blocks.
4. **Build.** South (A) again builds it. The outline shows each piece: green for the block in your
   hand, gold for the accent, red for erasing, grey for a piece out of reach.

Select undoes the last shape. A shape is built as rows and planes, by the same rule as dragging (see
[Building](building.md)): anything you may place one block at a time, within twice your reach. The
world keeps your last eight pieces for undo, so a big shape in a pattern may not come back whole.

On the keyboard: U, I, J and K stand for LB, RB, LT and RT; Enter, Backspace and X for South, East
and West; the arrows for the left stick; Z undoes.

## Steam Deck

On a Steam Deck (or any window of 1280 x 800 or less) the HUD and menus are drawn a quarter larger.
On a Deck the window is the panel's 1280 x 800 whatever scale the screen reports (it used to open at
2773 x 1560, four times the pixels the panel has), and the far ground is meshed a few pieces a frame, so
a frame is never spent catching up. `--render-scale 0.75` (or `VOX_RENDER_SCALE=0.75`, 0.25 to 1) draws
the window's surface smaller still and lets the display scale it up; the HUD stays sharp.
Every action is on a button. The block wheel is off for now, so it has no button. Steam's on-screen keyboard is not wired in yet.

## Menus

| Action | Keyboard and mouse | Controller |
| --- | --- | --- |
| Confirm | Enter | South |
| Back | Esc or Backspace | East |
| Next tab | Tab or Page Down | Right bumper |
| Previous tab | Q or Page Up | Left bumper |
| Move through the menu | Arrow keys | D-pad or left stick |

## Emotes

Hold the D-pad left (or **B**) for the emote wheel: eight emotes in a circle.

1. Point at an emote with the right stick or the mouse.
2. To face someone or something, aim and lock on, as in a third-person action game:
   - On a controller, look round with the **left stick** while the wheel is open. Whoever or
     whatever is in the middle of your view (a player, a prop or a doorway, up to 16 m off) is
     named in the middle of the wheel. Press the **left trigger** (L2, LT or ZL) to lock on.
   - With the keyboard and mouse, the view stays put: **right click** locks on to what is in
     the middle of it.
   - The lock follows them as they move. Press again to let go.
3. Let go of the wheel. You turn to face what you locked on to and play the emote. With no
   lock, you play it where you face. Walking stops it.

Everyone nearby sees it. Some emotes (sitting, dancing, snoring) go on until you walk.

Choose the eight on the **Emotes** screen of the menu (Esc, then Emotes). Choose a place in the
wheel on the left, then a group and an emote on the right. **Do it now** closes the menu and plays
the emote in the chosen place. The wheel is kept on this device.

There are about 180 emotes in twelve groups, from Greetings to Respect. The last group, **Moves**,
has your character's own animations.
