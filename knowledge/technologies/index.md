Directory: `technologies/`

# Technology

* [akb](akb.md) - The tool that writes, checks and queries this knowledge base: OKF and AI-XF files, a domain ontology, SPARQL, SHACL and an MCP server. Built from a pinned commit.
* [Audio and speech](audio-stack.md) - cpal captures and plays audio, vox-voice holds the pure Rust DSP and ADPCM codec, and Whisper speech to text is an optional Vox Stream feature.
* [Bevy 0.20.1](bevy.md) - Bevy 0.20.1 is the engine for the game, the browser client and Vox Stream; shaders are WESL, shared rules stay engine-free, and upgrades need the owner.
* [Bun and the web stack](bun-and-web-stack.md) - The web apps (site, edge Worker, launcher page) are a Bun workspace with TypeScript 7, React 19 and Mantine 9; the site and launcher add three.js.
* [Cloudflare](cloudflare.md) - vox.fail runs on Cloudflare: a Worker, a Durable Object that runs one container with the servers, R2 buckets for data and downloads, and Email Service for codes.
* [Developer and agent tooling](developer-tooling.md) - Agents here use beads for tasks, akb for the knowledge base (it replaced okf), Pi role files for writers and reviewers, and an MCP server entry in .mcp.json.
* [GitHub Actions](github-actions.md) - Twelve workflows: a pull request gate, path and visual checks, two avatar bots, a tag maker, and release workflows for vox.fail, Steam, servers, launcher and stream.
* [Luau (mlua)](luau.md) - World scripts are Luau, run through mlua on the world server only, in a sandbox with a memory limit, a point budget and a 2 ms share of each tick.
* [Media and asset tools](media-tools.md) - Asset work uses Python scripts with numpy and Pillow, KTX tools for texture arrays, three.js with Playwright for review renders, and optional ffmpeg in Vox Stream.
* [Oxen](oxen.md) - Oxen is an optional store for world snapshots, one commit per snapshot through the oxen command line; vox.fail keeps no snapshots, so it is not used there.
* [Rust and the Cargo workspace](rust.md) - Vox is Rust 2024 in one Cargo workspace (bins and crates), toolchain 1.100, with a separate workspace for the launcher and a wasm build profile.
* [Serialization and cryptography](serialization-and-cryptography.md) - postcard carries wire messages and token claims, JSON and RON hold data, Ed25519 signs, BLAKE3 and SHA-256 name content, and Argon2 hashes passwords.
* [SQLite (rusqlite)](sqlite.md) - SQLite through rusqlite (bundled) holds the directory's data and each world's chunks, edit log and state; queries are parameterised and production streams copies to R2.
* [Steamworks](steamworks.md) - Steam ticket sign-in sits behind an off-by-default steam feature in the client and launcher; a tagged release also builds Steam depots and can upload them.
* [Tauri](tauri.md) - The desktop launcher is a Tauri 2 app in its own Cargo workspace; its page is apps/launcher and only listed Rust commands are reachable from it.
* [tokio and axum](tokio-and-axum.md) - The server programs use tokio with axum 0.8 for HTTP and WebSockets; Vox Stream and the desktop game use threads and blocking clients instead.
* [WebAssembly and WebGPU](webassembly-and-webgpu.md) - The game client also builds to WebAssembly and draws with WebGPU only; no threads in shared code, and frame rates were measured on one desktop GPU.
* [Windows integration](windows-integration.md) - Windows-only pieces are Vox Stream's global hotkeys, its OBS virtual camera and NSIS installer, and the launcher's installer and keychain; builds are unsigned.
