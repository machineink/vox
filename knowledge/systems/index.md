Directory: `systems/`

# System

* [Audience interaction](audience-interaction.md) - Twitch, YouTube and Kick chat in Vox Stream: throws, dress-up, polls, a small crowd, raid and sub moments, a co-host, and the limits that stop spam taking over.
* [Chunk streaming](chunk-streaming.md) - Chunks are stored with palettes, sent run-length encoded, nearest first within a view radius and a byte budget; each device profile picks its draw distance.
* [Client prediction](client-prediction.md) - The client shows its own block edits and steps at once, then reconciles them with what the server says: edits by id, movement by replaying commands.
* [Controls and camera](controls-and-camera.md) - Three views with the view from above as the default, a rebindable action layer for keyboard, mouse and gamepad, button hints for the last device, and a combat mode that needs a mouse.
* [Crash reports and support](support-and-crash-reports.md) - A crash leaves a record on the player's machine; a scrubbed zip goes, only if the player chose it, through the edge Worker to a private R2 bucket for up to 30 days.
* [Drawing a world](world-rendering.md) - How the client turns chunks into pictures: mesh jobs within a frame budget, four mesh parts per chunk, a 24-byte packed block vertex, material arrays, a sky dome and detail profiles.
* [Far field](far-field.md) - Ground past full detail: the server streams 256 m octree tiles, the client meshes them into rings of coarser cells, and an optional ray march over a 64-tree is off by default.
* [Foliage](foliage.md) - Grown trees and plants drawn at three sizes (fine voxels, block size, leaf cards), with ground cover, GPU culling by Bevy and wind computed in the vertex shader.
* [HUD and menus](hud-and-menus.md) - The in-game screen: hotbar, hearts, item strip, combat bar, minimap, sky glyphs, quest journal, emote wheel, controller-navigable menus and the F3 performance overlay.
* [Identity and accounts](identity-and-accounts.md) - How people sign in to the directory, what sessions, device credentials and witness tokens are, what names allow, and which kinds of secret the services hold.
* [Interest and replication](interest-and-replication.md) - Who the world server tells what: edits by chunk interest, poses by distance and party on the fast tick, and agents, voice and fights by range.
* [Launcher](launcher-system.md) - The Tauri launcher as built: a rail of two games, installations, shared settings, sign-in by browser or phone code, signed updates, a Steam mode and a SteamOS AppImage.
* [Lighting and post-processing](lighting-and-post.md) - One shadowed sun or moon, twelve shadowless point lights, a server-computed sky and block light field, and exposure, grade, bloom and near defocus that depend on the quality level.
* [Pack delivery](content-pack-delivery.md) - Two delivery paths reach worlds and clients: uploaded content packs approved in the directory and fetched by hash, and signed packs served from vox.fail/packs.
* [Planet generator](planet-generator.md) - The integer-only planet generator: a coarse map then block columns and chunks, a wrapping map of 256 m tiles, generator numbers 3, 4 (tectonics) and 5 (settlement planner), and stored edits only.
* [Server-authoritative movement](authoritative-movement.md) - The world server steps each signed-in player's body from their move commands and tells the client where it is; the client's pose no longer moves it.
* [Shards](shards.md) - Planet tiles can be split across several vox-host containers by region; VOX_SHARDS turns it on, it is 1 in production, and Rust and the edge Worker share the placement rule.
* [Sky, clouds and the station](sky-clouds-and-station.md) - The shader sky: cloud deck, storms and lightning, modelled moons and drawn tides, the Orbit station overhead, and the sky that changes with altitude on the fall from Orbit.
* [Upscaling and frame generation](upscaling-and-frame-generation.md) - FSR 1, Vox's own temporal FSR 2-style pass, optional DLSS, vsync-only frame generation and anti-aliasing. DLSS has drawn no frame on RTX and nothing was measured on a Steam Deck.
* [Viewer questions](viewer-questions.md) - Viewers record a question on Vox Stream's ask page; the streamer hears and approves it before it airs in the viewer's own voice. Covers limits, security controls and known weaknesses.
* [Voice analysis and lip sync](voice-and-lipsync.md) - The vox-voice analysis: 10 ms windows, pitch and formants, five lip-sync styles, laugh and sing detection, how Vox Stream uses them and what was measured.
* [Vox Stream control](avatar-control.md) - How Vox Stream is driven: one text command language, a local control page and HTTP API on port 7777, keys, Windows global hotkeys, the settings file and the user folder.
* [Vox Stream rendering and outputs](avatar-rendering.md) - Vox Stream's picture: the window, a virtual webcam (OBS on Windows, v4l2loopback on Linux), portrait shorts and comic strips from the last 45 s, studio lighting, sets and retro mode.
* [Vox Stream runtime](avatar-runtime.md) - How Vox Stream runs: one Bevy process with ordered system chains grouped by pipeline, worker threads for blocking work, and a 120 Hz fixed step with blended drawing.
* [Workspaces, listings and releases](creator-platform.md) - The directory's model for teams and published content: URNs, workspaces, listings, ratings, releases, reviews, entitlements, sessions and invites.
* [World crossings](world-crossings.md) - How a player moves from one world to the next: the far side is prepared and watched, tiles are warmed, the prepared socket is promoted, and resume tokens cover reconnects.
* [World generators](world-generators.md) - A world's spec can name a generator (planet, flat, void, place, dungeon or city) made of base, structure and dress layers that claim ground, with templates for buildings and rooms.
* [World loading and reconnecting](world-loading.md) - How the client connects, waits for Ready, redials with backoff and a resume token, veils far arrivals and reuses a prepared world, with the measured load times.
* [World persistence](world-persistence.md) - Each world saves to its own SQLite database every few seconds, a host keeps all bags in bags.db, snapshots give a week of history, and vox.fail relies on Litestream instead.
* [World tick and governor](world-tick.md) - One thread owns each world; a 100 ms tick and a fast tick (25 Hz by default) drive it, and a governor skips optional work when ticks run over budget.
