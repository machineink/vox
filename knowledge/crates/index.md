Directory: `crates/`

# Crate

* [vox-art](vox-art.md) - The engine-free voxel art library: scales, sparse grids, the project palette, a seeded RNG, prop definitions, recipes, and plants and creatures grown from seeds.
* [vox-core](vox-core.md) - Vox's shared rules with no game engine: blocks, edits, movement, levels, the wire format, tokens, the planet and combat, run by servers, clients and the directory.
* [vox-dist](vox-dist.md) - The launcher's download rules with no engine and no network: the signed version index, per-platform manifests, pack.json checks, the object store and atomic installs.
* [vox-format](vox-format.md) - How a Vox world is stored: zone and region blobs, the blob store and week of snapshots, world folders, templates, prop blobs, and the checked unpacking of pack zips.
* [vox-graph](vox-graph.md) - The world graph crate: nodes with detail levels, links, placement rules and recipe expansion. Today only expansion is used, by the server's Build and the editor's preview.
* [vox-link](vox-link.md) - A small desktop-only crate that keeps a WebSocket open on its own thread and reconnects with backoff, for world clients, Vox Stream and neighbouring world servers.
* [vox-oauth](vox-oauth.md) - Checks the OAuth 2.1 access tokens vox.directory issues (EdDSA JWTs) against its JWKS, with no I/O and no clock, for the APIs the tokens are meant for.
* [vox-settings](vox-settings.md) - Reads and writes the player's settings files (settings.toml, controls.json, voice.json) the same way for the desktop client and the launcher, leniently and atomically.
* [vox-support](vox-support.md) - Crash records, the run marker, the performance record and journal, the secret scrubber and the capped support bundle zip, used by clients, launcher and servers.
* [vox-voice](vox-voice.md) - Pure Rust voice code with no dependencies: the 16 kHz ADPCM codec and jitter buffer for voice chat, and Vox Stream's lip sync, pitch, laugh and sing analysis.
* [vox-world](vox-world.md) - The Bevy crate that draws a Vox world and talks to its server: meshing, sky, portals, far field, prediction, HUD, voice and the editor, shared by the client and Vox Stream.
