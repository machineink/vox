# Privacy: support bundles

A support bundle is a small zip file. It holds facts about the game and your computer, the game's
log and, after a crash, the crash record. This page says what it holds today and what happens to
it after you send it.

## What a bundle holds

- **The build:** the version, the commit it was made from, the wire protocol number, the target
  (the kind of computer the program was built for), the profile (release or debug), and whether
  Steam started Vox.
- **The machine:** the operating system, the processor's type (for example `x86_64`) and how many
  processors you have. It does not hold your graphics card (a report can; see below).
- **The times:** when the bundle was made and when the last run started.
- **How the last run ended:** clean, panic, device-lost or unknown.
- **A crash:** the panic message and where it happened (file and line). The backtrace has, for
  each frame, its module (the program file it is in), its offset in that file and its function
  name when the system gives one. Up to 16 KiB of backtrace text is kept. Up to three crashes are
  kept.
- **The log:** up to 256 KiB from the end of `vox.log`, and up to 256 KiB from the end of
  `vox.prev.log` (the run before). The log holds what the game reports and every panic.
- **The game's performance** (`perf.json`): up to the last hour, a second at a time: how many frames,
  how long they took, and how much of the world was drawn and came in. With it, your graphics card's
  name, the graphics system and the detail profile.
- **A performance capture** (`capture.json`), when you made one with **Capture performance**: the
  frame times of that run (averages, percentiles, a histogram and the 20 slowest frames with the
  work done in each), your graphics card, its driver, the operating system, how many processors and
  how much memory you have, whether Steam says it is a Steam Deck, the window's size and the
  game's detail and quality settings. Nothing in it names you.

## What we remove

Before a bundle is made, the program removes what should not leave your computer. We remove the
name of your home folder (it becomes `~`), the paths of the Vox and temp folders, sign-in tokens
and tickets, the values after words such as token, key, secret, password or session, Steam ids,
long strings of hex digits, numeric IP addresses, the host of a game-server (ws) address, and anything
after `?` or `#` in a web address. Folder names outside the usual home folders stay: for example
`/media/<you>` or `D:\Games\<you>` may stay in a file, and you can see them in Show everything. We try
to remove everything that could identify you, but we cannot know every name or number that a log may
hold.

## When it is sent

Only when you turn on **Send reports automatically** or **Capture performance on next launch** on the
launcher's Diagnostics page, or press **Send a report now** there. With the first, the launcher sends
the bundle each time the game stops (when the run crashed or left a performance record), without
showing it to you first; with the second, it sends one captured run. Both are off until you turn them
on. The game itself sends nothing. When you are signed in, the report is kept under your account (so
you, and your own AI through the vox MCP server, can list, read and delete it); signed out, it has no
account. To read what would be sent first, press **Save a copy to read** on the page: it writes the
same zip to your Vox folder's `support` folder. Do not send if you see something private.

## What happens after you send it

- It is kept privately in our storage for **30 days**, then deleted.
- Only the maintainers of the project and the moderators read it.
- It is not put in a public GitHub issue. The issue shows only the bundle's id, such as
  `S-ABCDEFGH`.
- Our upload check keeps your address or your account number in memory for up to a day, to count
  uploads. Cloudflare sees your address, as it does for any page you visit. The stored bundle
  holds only the time we received it and its size.

## Browser diagnostics on a report

The Report form on the site can add diagnostics to a report. This is not the support bundle above.
It is off until you tick **Attach diagnostics**. Its text is shown to you before you send, and the
report is a public GitHub issue, so the text is public too. It holds:

- **The client build:** the version, the commit, the wire protocol number, the target and the profile
  of the browser client, when one runs on the page.
- **The browser:** its brands and versions, its platform, whether it reports a phone or tablet, the
  screen size and pixel ratio, the number of processors, and the memory it reports, in gigabytes.
- **The graphics card:** the WebGPU adapter's vendor, architecture, device and description, and the
  WebGL2 vendor and renderer. Each is shown only where the browser allows it.
- **The recent console lines:** the newest errors and warnings from this page (the last 64 are kept,
  up to 500 characters each). Addresses, secrets and home folders are removed from them, as above.
  A line can still hold a name or something else we do not recognise, so read the text first.

The whole text is kept to 2,000 characters. The browser lines and the graphics card hold no account
or position.

## Asking us to delete it

Send us the bundle's id. It is on the page you sent the bundle from. Put it in a report through
the site's Report form (https://vox.fail/?report=bug), or as a GitHub issue at
https://github.com/machineink/vox/issues. A maintainer deletes the bundle by that id. Keep
the id until you no longer need it, because it is the only thing that names the bundle.
