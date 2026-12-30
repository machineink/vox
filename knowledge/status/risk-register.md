---
type: Status Report
id: risk-register
title: Risk register
description: "As of 2026-12-30: the old risk, hygiene and documentation-drift lists looked at again, with a verdict for most items, a list of what was not re-checked, and links to the current Risk notes."
tags:
  - status
  - risks
  - security
  - technical-debt
  - documentation-drift
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-01-30
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/risks-and-open-issues.md
    title: The old risk list
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/repository-hygiene.md
    title: The old hygiene list
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/documentation-drift.md
    title: The old drift list
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L23"
    title: Default hotkeys
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/http.rs#L42-L55"
    title: Client address
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L115-L119"
    title: Firewall rule
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L119"
    title: Viewer server on loopback
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L40-L55"
    title: Stream build without Whisper
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/fx.rs#L136-L170"
    title: Sound playback
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/sim.rs#L8-L20"
    title: Capped catch-up
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L68-L75"
    title: Webcam drivers
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/proto.rs#L55-L62"
    title: Show hello has no wardrobe
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L525-L629"
    title: Relay routing
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L75-L76"
    title: Twelve lights
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/portals.rs#L14-L18"
    title: Echoes as built
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L68-L79"
    title: Token claims
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L463-L512"
    title: Known gaps
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L60-L70"
    title: Tests on pull requests
  - id: s19
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.gitignore
    title: Ignored files
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L43-L60"
    title: Where the stream app writes
  - id: s21
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L138-L150"
    title: Run command
  - id: s22
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L1-L25"
    title: MCP server in production
  - id: s23
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L1-L6"
    title: Stale status line
  - id: s24
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.7.md#L1-L8"
    title: Settlements built
  - id: s25
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1243-L1262"
    title: Daily earning cap
  - id: s26
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L85-L95"
    title: Control page
  - id: s27
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md#L12-L12"
    title: Windows playtest
  - id: s28
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L401-L520"
    title: Client messages
  - id: s29
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L59"
    title: The MCP server's row
  - id: s30
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.gitattributes
    title: Line-ending rules only
  - id: s31
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L44-L48"
    title: Checkout with lfs
  - id: s32
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L57"
    title: vox-host starts worlds on demand
  - id: s33
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L184-L190"
    title: Renaming exists
  - id: s34
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/building.md#L53-L59"
    title: Plots
  - id: s35
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L114-L118"
    title: Snapshot restore
  - id: s36
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L188-L252"
    title: The macOS build
  - id: s39
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/project-audit-2026-11-28.md#L32-L40"
    title: No fuzzing of the decoders
  - id: s38
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/octree.rs#L1502-L1580"
    title: Random and mutated input tests for tiles
  - id: s37
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1564-L1638"
    title: Tickets for any named account
links:
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: verification-gaps
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: current-state
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-no-warden-on-vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-planet-edits-not-backed-up
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-token-valid-on-every-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-world-secret-can-mint
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-live-movement-unproven
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-player-caps-unmeasured
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Open risk notes

- [Planet edits may not be backed up](../risks/risk-planet-edits-not-backed-up.md)
- [Server movement is unproven on the live site](../risks/risk-live-movement-unproven.md)
- [A sign-in token is valid on every world](../risks/risk-token-valid-on-every-world.md): claims name no world[^s16]
- [A world secret holder can mint Authority](../risks/risk-world-secret-can-mint.md): playing rewards have a daily cap;[^s25] the same secret also gets a ticket for any account[^s37]
- [Windows builds are not signed](../risks/risk-unsigned-windows-builds.md)
- [The ask page may trust a spoofed address](../risks/risk-ask-page-forwarded-address.md): narrowed to loopback peers, still takes the first `X-Forwarded-For` entry[^s5]
- [Default hotkeys can steal AltGr characters](../risks/risk-altgr-hotkeys.md): still Ctrl+Alt[^s4]
- [Player caps are estimates](../risks/risk-player-caps-unmeasured.md)
- [Generation must match on every machine](../risks/risk-generation-must-match-everywhere.md)
- [The Warden may be missing on vox.fail](../risks/risk-no-warden-on-vox-fail.md)
- [The edge Worker refuses Vox Stream's downloads](../risks/risk-vox-stream-downloads-refused.md)

# Smaller risks kept in other notes

| Risk | Where |
| --- | --- |
| The neighbour link's handshake is not bound to its connection | [ADR 0005](../decisions/adr-0005-traversing-servers.md) |
| Losing or changing the launcher's release key is costly | [ADR 0007](../decisions/adr-0007-launcher-updates-and-links.md) |
| Deleting an account leaves its support bundles until they expire | [Support bundles stay private](../decisions/support-bundles-stay-private.md) |
| Anyone who makes a workspace can issue alpha codes | [Build choices](../decisions/vox-directory-build-choices.md) |
| Content pack files grow the directory's database; a crash while dropping a pack can leave its blocks in a snapshot | [Content packs](../decisions/content-packs.md) |
| The support scrubber has no rule for witness tokens by themselves | [Support bundle](../formats/support-bundle-format.md) |
| The Fastback's shape is a real maker's trade dress, accepted by the owner | [Fastback exception](../decisions/fastback-likeness-exception.md) |

# The rest of the old list[^s1]

Fixed or largely fixed:

- No git repository; a huge `main.rs`; client-trusted movement.[^s1][^s17]
- No tests on pull requests: CI now runs the workspace's tests.[^s18]
- No Linux webcam: there is a v4l2loopback output, though `AGENTS.md` still denies it.[^s11][^s17]
- No voice in worlds: built. There is still no text chat message.[^s28]
- No ownership or undo: there are plots and snapshot restore.[^s34][^s35]
- Portals need the other server running: vox-host now starts a world when someone arrives.[^s32]
- Others' wardrobe hidden, names fixed: the token carries what you wear, and you can rename.[^s16][^s33]
- macOS never built: CI builds the client; no record of a run.[^s36]
- No Windows run: the game was played on Windows; no record for Vox Stream.[^s27]

Still true:

- The installer opens TCP 7778 although the viewer server listens on loopback only.[^s6][^s7]
- No Whisper in built releases; each effect sound gets its own output stream (at most 8).[^s8][^s9]
- A guest's show hello carries no wardrobe.[^s12]
- Echoes show a level as built; only 12 point lights are lit at once.[^s14][^s15]
- A one-block edit rebuilds its chunk; duplicated helpers. Fog still bakes on the main thread, in slices.[^s17]
- Guests and worlds without sign-in are trusted for their first position.[^s17]
- The control page is still a Rust string and previews only the shorts camera.[^s26]
- The relay has no accounts.[^s13]
- No coverage-guided fuzzer runs on the decoders for [untrusted bytes](../constraints/network-input-is-untrusted.md) (the 2026-11-28 audit advised starting with `octree::Tile::decode`); tiles have only seeded random and mutated input tests.[^s39][^s38]

Changed by design: a slow frame now slows the stream simulation instead of clamping silently (100 ms catch-up).[^s10]

Not re-checked: name tags, tests that write into the project, the missing git identity, the hygiene list's secrets and large-history rows, the drift list's own unchecked rows (help pages, ADR statuses, deploy figures) and its `PROJECT.md` size and deployment rows, ADPCM's size, JPEG re-encoding in short export, ALSA mic names, wasm size, sky-only reflections, what a relay guest receives back.[^s1][^s2][^s3]

# Hygiene and drift

- Running Vox Stream from source still writes beside the program, and `.gitignore` lists few of those files.[^s19][^s20]
- Local disk, worktree and branch findings cannot be checked from the repository; workflows still set `lfs: true` with no LFS rules.[^s2][^s30][^s31]
- The manual still says `cargo run --release`, which a virtual workspace needs `-p vox_stream` for.[^s3][^s21]
- New drift: `AGENTS.md` calls the MCP server not deployed (it is, since 0.8.5), and the settlements design says nothing is built (it shipped in 0.5.7).[^s22][^s23][^s24][^s29]

[^s1]: [The old risk list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/risks-and-open-issues.md)
[^s2]: [The old hygiene list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/repository-hygiene.md)
[^s3]: [The old drift list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/documentation-drift.md)
[^s4]: [Default hotkeys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L23)
[^s5]: [Client address](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/http.rs#L42-L55)
[^s6]: [Firewall rule](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L115-L119)
[^s7]: [Viewer server on loopback](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L119)
[^s8]: [Stream build without Whisper](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L40-L55)
[^s9]: [Sound playback](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/fx.rs#L136-L170)
[^s10]: [Capped catch-up](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/sim.rs#L8-L20)
[^s11]: [Webcam drivers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L68-L75)
[^s12]: [Show hello has no wardrobe](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/proto.rs#L55-L62)
[^s13]: [Relay routing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L525-L629)
[^s14]: [Twelve lights](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L75-L76)
[^s15]: [Echoes as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/portals.rs#L14-L18)
[^s16]: [Token claims](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L68-L79)
[^s17]: [Known gaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L463-L512)
[^s18]: [Tests on pull requests](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L60-L70)
[^s19]: [Ignored files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.gitignore)
[^s20]: [Where the stream app writes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L43-L60)
[^s21]: [Run command](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L138-L150)
[^s22]: [MCP server in production](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L1-L25)
[^s23]: [Stale status line](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L1-L6)
[^s24]: [Settlements built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.7.md#L1-L8)
[^s25]: [Daily earning cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1243-L1262)
[^s26]: [Control page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L85-L95)
[^s27]: [Windows playtest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md#L12-L12)
[^s28]: [Client messages](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L401-L520)
[^s29]: [The MCP server's row](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L59)
[^s30]: [Line-ending rules only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.gitattributes)
[^s31]: [Checkout with lfs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L44-L48)
[^s32]: [vox-host starts worlds on demand](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L57)
[^s33]: [Renaming exists](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L184-L190)
[^s34]: [Plots](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/building.md#L53-L59)
[^s35]: [Snapshot restore](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L114-L118)
[^s36]: [The macOS build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L188-L252)
[^s39]: [No fuzzing of the decoders](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/project-audit-2026-11-28.md#L32-L40)
[^s38]: [Random and mutated input tests for tiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/octree.rs#L1502-L1580)
[^s37]: [Tickets for any named account](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1564-L1638)

## Related

- part-of: [Vox](../project/vox.md)
- relates-to: [What has never been run](verification-gaps.md)
- relates-to: [Current state](current-state.md)
- relates-to: [The Warden may be missing on vox.fail](../risks/risk-no-warden-on-vox-fail.md)
- relates-to: [Planet edits may not be backed up](../risks/risk-planet-edits-not-backed-up.md)
- relates-to: [A sign-in token is valid on every world](../risks/risk-token-valid-on-every-world.md)
- relates-to: [A holder of the world secret can mint Authority](../risks/risk-world-secret-can-mint.md)
- relates-to: [Server movement is unproven on the live site](../risks/risk-live-movement-unproven.md)
- relates-to: [Production player caps are estimates](../risks/risk-player-caps-unmeasured.md)
