Directory: `programs/`

# Program

* [Vox Stream (vox-stream)](vox-stream.md) - Vox Stream is the streaming app: a microphone-driven block character for OBS and video calls, formerly Block Avatar and Vox Avatar.
* [vox-bots](vox-bots.md) - A headless load tester: bots join a Vox world, walk, send poses at 30 Hz, and a table and CSV report what that load costs.
* [vox-client](vox-client.md) - The game itself, one app for the desktop and the browser: it adds the window, camera, sign-in, intro and measuring tools around vox-world.
* [vox-convert](vox-convert.md) - A tool that turns JSON levels in data/levels into world folders in data/worlds, reads each one back, and can halve a world's block size.
* [vox-directory](vox-directory.md) - The account service: sign-in, characters, signed tokens and tickets, the economy, packs, listings and sessions, an OAuth 2.1 server and the site's API.
* [vox-host](vox-host.md) - Runs many worlds in one process on one port: starts them on demand, stops idle ones, keeps neighbours warm, makes dungeon instances and planet tiles.
* [vox-launcher](vox-launcher.md) - The Tauri desktop launcher: installs, checks and starts the game and Vox Stream, updates itself, signs the player in and sends reports.
* [vox-mcp](vox-mcp.md) - The vox MCP server: a person's own AI reads their account, workspaces, listings and support bundles, and may delete a bundle, using vox OAuth tokens.
* [vox-pack](vox-pack.md) - The command-line tool that builds, lists, verifies and signs content packs and the publisher list. It prints upload commands but never uploads.
* [vox-props](vox-props.md) - A build tool that turns the prop recipes in source/props into the accepted props in data/props: VOXP blobs, a catalogue, a palette and thumbnails.
* [vox-relay](vox-relay.md) - A small relay that lists live Vox Stream shows and passes their traffic between a host, viewers and one guest. vox.fail's image does not run it.
* [vox-server](vox-server.md) - The world server: one thread owns a world's blocks, players and edit order; players connect by WebSocket; SQLite and snapshots keep the world.
