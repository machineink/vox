# FAQ

## Does Vox run in a browser?

Yes. The same client that runs on the desktop is also built for WebAssembly, so it runs in
the browser. You need WebGPU. Current Chrome, Edge, Safari and Firefox have it.

## How do I sign in?

Open the start page and choose **Sign in with Steam**, **Sign in with Discord**, or **New
account** with a name and password. Then pick your character and choose **Play**.

## How do I play on the desktop?

Download the Vox launcher from the start page (Windows, macOS or Linux), sign in from it, and
press **Play**. It installs the game and keeps it up to date. See
[The Vox launcher](launcher.md). A client started by hand takes a launch code from the start page
instead: `vox-client --token <code>`.

## Where are worlds saved?

When you run worlds locally with `tools/dev/play-local.sh`, they save to `local-worlds/`: `limbo.db`,
`islands.db`, `sea.db`, `orbit.db`, and the planet Home's tiles in `local-worlds/atlas-home/`. Git ignores
these files.

## What are the worlds?

Limbo (where you wait before you spawn), the planet Home with its city Lanternford, the islands, the Dark Sea and orbit. Walk
through a portal to reach another world. Portals
name their destination by port.

## What do the button hints show?

The hints draw the button you press. On a controller, they show the button as it looks on
the controller in your hands. On a keyboard, they show the key. They change as soon as you
switch device or rebind a control. The bar of hints shows for the first few seconds of play, and
again for a moment after you switch device or close a menu; then it hides to keep the view clear.

## Why did my wooden house burn?

A `fire` block placed against wood lights it, and fire spreads through leaves, logs, planks and tree
roots that the one who lit it may build on, faster in warm, dry, windy weather. Rain puts it out
where the rain can reach. Fire does not spread into a plot that the one who lit it may not build
on. Claim a plot to protect a build (see [Building](building.md)); a build outside a plot can burn.

## Why can't I fly here?

Flight is off in a world with health, such as the Dark Sea. The server cannot tell a flight from a
fall, so a landing from the air would hurt you. See [Health](worlds.md#health).

## Why can't I walk through a tree?

Trunks are solid. The crown above them is not: you can walk under it, but it slows you to under
half speed, and ground cover slows you a little.

## Why do players push me when we touch?

Players push apart softly when their bodies overlap. It is a gentle nudge, not a wall, so nobody
is stuck.

## Can I use a virtual webcam on Linux?

Yes. Install v4l2loopback and load it with
`sudo modprobe v4l2loopback exclusive_caps=1 card_label="Vox Stream"`, then press `W`. The
avatar shows up as a camera called "Vox Stream". See the Vox Stream manual, and
[Troubleshooting](troubleshooting.md) if it doesn't show up.

## Will my worlds and characters be kept?

Not for certain yet. Vox is in a closed alpha, a test with friends and family, and its worlds,
characters and items may be wiped at any time. The banner at the top of each page says so; its
cross hides it until your next visit. To tell us about a problem or ask for something, see
[Something else is wrong, or you have an idea](troubleshooting.md#something-else-is-wrong-or-you-have-an-idea).
