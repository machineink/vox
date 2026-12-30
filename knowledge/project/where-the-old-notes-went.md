---
type: Catalogue
id: where-the-old-notes-went
title: Where the old notes went
description: Every note of the knowledge base that this one replaced on 2026-12-30, and the note or notes that now cover it. Use it when an old document or task names an old note.
tags:
  - history
  - knowledge-base
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge
    title: The old knowledge base, at the last commit that had it
links:
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: change-the-knowledge-base
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: history
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# How to read this

This knowledge base was written again on 2026-12-30 from the code and documents of release 0.9.3. The 152 old notes were leads, and each claim was checked before it was kept.[^s1] 108 notes were rewritten one for one, 8 were split over several notes, and 36 were merged with others. None was dropped whole. Text that was out of date, or that the code now shows better, was left out.

The old notes are still in git: `git show 790d02c0:knowledge/<old note>.md`.

# architecture

| Old note | How | Now in |
| --- | --- | --- |
| `asset-pipeline` | split | [Avatar model (glTF rig)](../formats/avatar-model.md), [Media and asset tools](../technologies/media-tools.md), [Add an avatar](../playbooks/add-an-avatar.md) |
| `audience-interaction` | rewritten | [Audience interaction](../systems/audience-interaction.md) |
| `avatar-app-runtime` | rewritten | [Vox Stream runtime](../systems/avatar-runtime.md) |
| `biomes-design` | rewritten | [Biomes](../game/biomes.md) |
| `chunk-streaming-design` | rewritten | [Chunk streaming](../systems/chunk-streaming.md) |
| `cloudflare-hosting-design` | rewritten | [Host vox.fail on Cloudflare Containers](../decisions/host-on-cloudflare-containers.md) |
| `control-surfaces` | rewritten | [Vox Stream control](../systems/avatar-control.md) |
| `controls-and-hud-design` | rewritten | [Controls and camera](../systems/controls-and-camera.md) |
| `deployment` | merged | [vox.fail production](../services/vox-fail.md), [Cloudflare](../technologies/cloudflare.md), [Release Vox](../playbooks/release-vox.md), [Windows integration](../technologies/windows-integration.md) |
| `economy-and-social` | split | [Authority, currencies and the ledger](../game/economy-and-authority.md), [Friends, groups and raid parties](../game/friends-groups-and-raids.md), [Plots and laws of a place](../game/plots-and-land-rights.md), [Dungeons and instances](../game/dungeons-and-instances.md) |
| `ground-relief-design` | merged | [Weather](../game/weather.md) |
| `identity-and-tokens` | split | [Identity and accounts](../systems/identity-and-accounts.md), [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md) |
| `production-scaling-plan` | rewritten | [Scale production in four steps (proposed)](../decisions/scale-production-in-steps.md) |
| `prop-authoring-lanes` | merged | [Author a prop](../playbooks/author-a-prop.md) |
| `prop-checks-and-review` | merged | [Author a prop](../playbooks/author-a-prop.md) |
| `prop-definition` | rewritten | [Prop file (VOXP) and prop definition](../formats/prop-file.md) |
| `prop-pipeline-design` | merged | [Props](../game/props.md) |
| `props-in-worlds` | merged | [Props](../game/props.md) |
| `quarter-metre-blocks-decision` | rewritten | [Quarter-metre blocks in every world](../decisions/quarter-metre-blocks.md) |
| `rendering-and-output` | rewritten | [Vox Stream rendering and outputs](../systems/avatar-rendering.md) |
| `show-networking` | rewritten | [Show relay protocol](../protocols/show-relay-protocol.md) |
| `system-overview` | merged | [vox.fail production](../services/vox-fail.md) |
| `testing-and-ci` | merged | [Test and check a change](../playbooks/test-and-check-changes.md) |
| `viewer-questions` | rewritten | [Viewer questions](../systems/viewer-questions.md) |
| `voice-and-lipsync` | rewritten | [Voice analysis and lip sync](../systems/voice-and-lipsync.md) |
| `vox-client-and-web` | rewritten | [vox-client](../programs/vox-client.md) |
| `vox-core` | rewritten | [vox-core](../crates/vox-core.md) |
| `vox-directory` | rewritten | [vox-directory](../programs/vox-directory.md) |
| `vox-server` | rewritten | [vox-server](../programs/vox-server.md) |
| `vox-world` | rewritten | [vox-world](../crates/vox-world.md) |
| `weather-simulation` | merged | [Weather](../game/weather.md) |
| `wire-protocol` | rewritten | [World wire protocol (version 22)](../protocols/world-wire-protocol.md) |
| `world-editor-design` | rewritten | [World editor](../game/world-editor.md) |
| `world-format-design` | split | [World folder (world.ron)](../formats/world-folder.md), [World snapshot (regions and zones)](../formats/world-snapshot.md), [Signed pack](../formats/signed-pack.md) |
| `world-graph-and-art-design` | merged | [Roadmap](../status/roadmap.md), [vox-graph](../crates/vox-graph.md), [vox-art](../crates/vox-art.md) |
| `world-lighting-and-post` | rewritten | [Lighting and post-processing](../systems/lighting-and-post.md) |
| `world-scaling-design` | merged | [Roadmap](../status/roadmap.md), [ADR 0024: Planet scale](../decisions/adr-0024-planet-scale.md), [Zone and region](../terms/term-zone-and-region.md) |
| `worlds-catalogue` | split | [Level file (JSON)](../formats/level-file.md), [Limbo](../worlds/limbo.md), [Home](../worlds/planet-home.md), [The Dark Sea](../worlds/dark-sea.md), [Orbit](../worlds/orbit-station.md), [The Crypt (hand-built)](../worlds/crypt.md), [Blocks](../content/block-catalogue.md) |

# convention

| Old note | How | Now in |
| --- | --- | --- |
| `hard-constraints` | split | [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md), [No synthetic voices](../constraints/no-synthetic-voices.md), [The medic's cross is green](../constraints/medic-cross-is-green.md), [No poses of assaulting police](../constraints/no-poses-of-assaulting-police.md), [Stay on Bevy 0.20.1](../constraints/stay-on-bevy-0-20-1.md), [Sound effects are real CC0 recordings](../constraints/real-sound-recordings.md), [Settle platform rules before modelling real violent events](../constraints/real-violent-events-need-platform-rules.md), [The Fastback follows a real car's shape](../decisions/fastback-likeness-exception.md) |
| `work-tracking` | rewritten | [Track work](../playbooks/track-work.md) |

# decisions

| Old note | How | Now in |
| --- | --- | --- |
| `account-name-changes` | rewritten | [Account name changes](../decisions/account-name-changes.md) |
| `adpcm-network-voice` | rewritten | [ADPCM for network voice](../decisions/adpcm-network-voice.md) |
| `agent-brains-as-data` | rewritten | [ADR 0018: Agent brains as data](../decisions/adr-0018-agent-brains-as-data.md) |
| `alpha-reports-to-github` | rewritten | [Closed alpha banner and reports as GitHub issues](../decisions/alpha-reports-to-github.md) |
| `animals-first-agent-release` | rewritten | [The first agents are animals](../decisions/animals-first.md) |
| `anonymous-twitch-irc` | rewritten | [Read Twitch chat anonymously](../decisions/anonymous-twitch-chat.md) |
| `authority-not-transferable` | rewritten | [Authority cannot be sent](../decisions/authority-is-not-transferable.md) |
| `avatar-and-game-shared-code` | rewritten | [The avatar app and the game share one codebase](../decisions/shared-code-for-avatar-and-game.md) |
| `bevy-0-19-1-pin` | merged | [Upgrade to Bevy 0.20.1, and stay there](../decisions/bevy-0-20-upgrade.md) |
| `bevy-0-20-upgrade` | merged | [Upgrade to Bevy 0.20.1, and stay there](../decisions/bevy-0-20-upgrade.md) |
| `block-catalogue-and-resource-packs` | rewritten | [Photo-textured blocks and signed resource packs](../decisions/block-catalogue-and-resource-packs.md) |
| `block-state-fire-snow-collision` | rewritten | [Block state, fire and snow](../decisions/block-state-fire-and-snow.md) |
| `bsn-scenes-rooms-and-openings` | rewritten | [ADR 0002: BSN scenes, rooms and openings](../decisions/adr-0002-bsn-scenes-rooms-and-openings.md) |
| `cat-family` | rewritten | [The cat family](../decisions/cat-family.md) |
| `clear-air-and-four-rings` | rewritten | [Clear air and four far rings](../decisions/clear-air-and-four-rings.md) |
| `cloudflare-managed-tunnel` | merged | [Host vox.fail on one server behind a tunnel (superseded)](../decisions/self-hosted-server-behind-a-tunnel.md) |
| `cloudflare-tunnel-hosting` | merged | [Host vox.fail on one server behind a tunnel (superseded)](../decisions/self-hosted-server-behind-a-tunnel.md) |
| `content-packs` | rewritten | [Content packs use id ranges that are never reused](../decisions/content-packs.md) |
| `core-without-bevy` | rewritten | [vox-core stays free of Bevy](../decisions/engine-free-core.md) |
| `desktop-launcher` | rewritten | [ADR 0007: The launcher's release key and vox://](../decisions/adr-0007-launcher-updates-and-links.md) |
| `ed25519-signed-launch-tokens` | rewritten | [Signed tokens instead of server call-backs](../decisions/signed-tokens-instead-of-callbacks.md) |
| `edge-worker-offline-page` | rewritten | [The edge Worker shows an offline page](../decisions/edge-worker-offline-page.md) |
| `editor-camera-and-fills` | rewritten | [The editor's own camera, and box fills](../decisions/editor-camera-and-fills.md) |
| `engine-realms-and-planet-scale` | split | [ADR 0023: The engine is the product, realms own play](../decisions/adr-0023-engine-realms-and-identity.md), [ADR 0024: Planet scale](../decisions/adr-0024-planet-scale.md) |
| `far-field-svo-and-raymarch` | rewritten | [Far field: octree rings, and the ray march](../decisions/far-field-octree-and-raymarch.md) |
| `fine-voxel-parts-and-jar-fluid` | rewritten | [Finer voxel parts and the sloshing fluid](../decisions/fine-voxel-parts.md) |
| `fixed-120hz-simulation` | rewritten | [A fixed 120 Hz step in Vox Stream](../decisions/fixed-120-hz-step.md) |
| `haiku-writes-sonnet-reviews` | rewritten | [Small models write, larger ones review](../decisions/small-models-write-larger-review.md) |
| `hotbar-returns-reference-controls` | rewritten | [The hotbar returns; controls follow the reference game](../decisions/hotbar-returns.md) |
| `issue-sweep-2026-11-29` | rewritten | [Rules from the open-issue sweep](../decisions/issue-sweep-rules.md) |
| `launcher-v2` | rewritten | [The launcher is the one front door](../decisions/launcher-is-the-front-door.md) |
| `light-in-parts` | rewritten | [Light in three parts](../decisions/light-in-three-parts.md) |
| `loading-g3` | rewritten | [Loading work in 0.5.5](../decisions/loading-changes-g3.md) |
| `local-first-single-binary-avatar` | rewritten | [Vox Stream is local-first and voice-first](../decisions/local-first-avatar-app.md) |
| `lua-triggers` | rewritten | [ADR 0003: Luau triggers run by the world server](../decisions/adr-0003-lua-triggers.md) |
| `modularization-rules` | rewritten | [Modularization rules](../decisions/modularization-rules.md) |
| `movement-feel-g4` | rewritten | [Movement feel in 0.5.6](../decisions/movement-feel-g4.md) |
| `one-world-portals-instances` | rewritten | [ADR 0020: One connected world](../decisions/adr-0020-one-world-portals-and-instances.md) |
| `oxen-snapshot-store` | rewritten | [Oxen as a snapshot store](../decisions/oxen-snapshot-store.md) |
| `perf-overlay-vox-hud` | rewritten | [The performance overlay is vox_hud](../decisions/performance-overlay-crate.md) |
| `planet-graph-and-vocabularies` | rewritten | [A planet graph from vocabularies (proposed)](../decisions/planet-graph-and-vocabularies.md) |
| `planet-settlements-g5` | rewritten | [Generated settlements in 0.5.7](../decisions/planet-settlements-g5.md) |
| `player-help-single-source` | rewritten | [Player help is Markdown in docs/help](../decisions/player-help-in-one-place.md) |
| `playtest-2026-12-06-plan` | rewritten | [The 2026-12-06 playtest in six goals](../decisions/playtest-plan-in-six-goals.md) |
| `props-closed-behaviours` | rewritten | [Prop behaviours are a closed list](../decisions/props-closed-behaviours.md) |
| `props-hybrid-authoring` | rewritten | [Props come from recipes and MagicaVoxel files](../decisions/props-hybrid-authoring.md) |
| `props-third-kind-of-thing` | rewritten | [Props are a third kind of thing](../decisions/props-are-a-third-kind.md) |
| `pub-likeness-exception` | rewritten | [Pub is a real person, by consent](../decisions/pub-likeness-exception.md) |
| `pull-based-auto-deploy` | merged | [Host vox.fail on one server behind a tunnel (superseded)](../decisions/self-hosted-server-behind-a-tunnel.md) |
| `reconnect-and-hello-rules` | rewritten | [Reconnect and hello rules](../decisions/reconnect-and-hello-rules.md) |
| `release-0-4-3-features` | rewritten | [What release 0.5.0 took on](../decisions/release-0-5-0-features.md) |
| `restructure-into-crates-bins-apps` | merged | [Libraries in crates, programs in bins, web apps in apps](../decisions/crates-bins-apps-layout.md) |
| `seamless-crossings-and-shards` | rewritten | [Promote the prepared socket; shards by tile](../decisions/crossings-and-shards.md) |
| `seamless-transitions` | rewritten | [ADR 0004: Seamless transitions](../decisions/adr-0004-seamless-transitions.md) |
| `signed-release-downloads` | rewritten | [Release downloads are packed reproducibly and signed](../decisions/signed-release-downloads.md) |
| `simulation-in-the-voxel-octree` | rewritten | [ADR 0001: Simulation state in the sparse voxel octree](../decisions/adr-0001-simulation-in-the-voxel-octree.md) |
| `steamworks-crate-optional-feature` | rewritten | [Steamworks is an optional feature](../decisions/steamworks-behind-a-feature.md) |
| `streaming-by-view-as-built` | rewritten | [Streaming by view radius](../decisions/streaming-by-view.md) |
| `structure-entitlements` | rewritten | [Structures have an owner and use, copy and edit rights](../decisions/structure-entitlements.md) |
| `studio-intro-drawn-live` | rewritten | [The studio intro is drawn live](../decisions/studio-intro-drawn-live.md) |
| `support-bundles` | rewritten | [Support bundles stay private](../decisions/support-bundles-stay-private.md) |
| `the-planet-and-limbo` | rewritten | [ADR 0008: The planet, Limbo, and worlds as files](../decisions/adr-0008-the-planet-and-limbo.md) |
| `traversing-servers` | rewritten | [ADR 0005: Traversing servers without seams](../decisions/adr-0005-traversing-servers.md) |
| `vox-directory-build-choices-2026-12-07` | rewritten | [vox.directory build choices](../decisions/vox-directory-build-choices.md) |
| `vox-directory-platform` | split | [ADR 0009: vox.directory, built on vox-directory](../decisions/adr-0009-vox-directory.md), [ADR 0010: URNs for every resource](../decisions/adr-0010-urns-for-every-resource.md), [ADR 0011: Sign-in providers, verified email, names with tags](../decisions/adr-0011-accounts-and-names.md), [ADR 0012: Workspaces, roles and visibility](../decisions/adr-0012-workspaces-roles-and-visibility.md), [ADR 0013: Entitlements and sessions](../decisions/adr-0013-entitlements-and-sessions.md), [ADR 0014: Ratings and agentic moderation](../decisions/adr-0014-ratings-and-agentic-moderation.md), [ADR 0015: An OAuth 2.1 authorization server](../decisions/adr-0015-oauth-authorization-server.md), [ADR 0016: Cloudflare first, portable always](../decisions/adr-0016-portable-hosting-and-postgres.md), [ADR 0017: Creating with your own AI](../decisions/adr-0017-creating-with-your-own-ai.md) |
| `wearable-outfits` | rewritten | [Outfits any body can wear](../decisions/wearable-outfits.md) |
| `wheels-replace-hotbar` | rewritten | [Wheels replace the hotbar (partly reversed)](../decisions/wheels-replace-the-hotbar.md) |
| `world-editor` | rewritten | [The editor edits the running world](../decisions/edit-worlds-live.md) |
| `world-editor-scope` | rewritten | [The world editor's scope](../decisions/world-editor-scope.md) |
| `world-voice-chat` | rewritten | [World voice is relayed by the world server](../decisions/world-voice-chat.md) |
| `zones-and-regions` | rewritten | [Zones are 128 m, regions are 32 x 32 zones](../decisions/zones-and-regions.md) |

# project

| Old note | How | Now in |
| --- | --- | --- |
| `characters-and-content` | rewritten | [Characters](../content/character-catalogue.md) |
| `game-mode-ideas` | merged | [Roadmap](../status/roadmap.md) |
| `history` | rewritten | [Project timeline](history.md) |
| `overview` | rewritten | [Vox](vox.md) |
| `product-family` | rewritten | [The product family](product-family.md) |
| `prop-catalogue` | rewritten | [Props catalogue](../content/prop-catalogue.md) |
| `repository-layout` | rewritten | [Repository layout](repository-layout.md) |
| `vox-avatar-features` | rewritten | [Vox Stream (vox-stream)](../programs/vox-stream.md) |
| `vox-online` | merged | [vox.fail production](../services/vox-fail.md) |

# status

| Old note | How | Now in |
| --- | --- | --- |
| `current-state` | merged | [Current state](../status/current-state.md) |
| `documentation-drift` | merged | [Risk register](../status/risk-register.md) |
| `engine-rendering-audit-2026-12-19` | rewritten | [Engine and rendering audit of 2026-12-19](../measurements/audit-2026-12-19.md) |
| `m1-outcome-2026-12-24` | merged | [M1: the first playable slice](../status/m1-first-playable-slice.md) |
| `m1-plan-2026-12-20` | merged | [M1: the first playable slice](../status/m1-first-playable-slice.md) |
| `orbit-fall-capture-2026-12-09` | rewritten | [Far field](../systems/far-field.md) |
| `player-capacity-estimate` | rewritten | [Player capacity with bots](../measurements/player-capacity.md) |
| `project-audit-2026-11-28` | rewritten | [Audit of 2026-11-28](../measurements/audit-2026-11-28.md) |
| `project-audit-2026-12-05` | rewritten | [Audit of 2026-12-05](../measurements/audit-2026-12-05.md) |
| `props-phases-and-open-questions` | merged | [Props](../game/props.md) |
| `release-0-2` | merged | [Current state](../status/current-state.md), [Project timeline](history.md) |
| `render-hot-path` | merged | [Drawing a world](../systems/world-rendering.md) |
| `repository-hygiene` | merged | [Risk register](../status/risk-register.md) |
| `restructure-and-follow-on-work` | merged | [Libraries in crates, programs in bins, web apps in apps](../decisions/crates-bins-apps-layout.md), [Project timeline](history.md) |
| `risks-and-open-issues` | merged | [Risk register](../status/risk-register.md), [A sign-in token is valid on every world](../risks/risk-token-valid-on-every-world.md), [A holder of the world secret can mint Authority](../risks/risk-world-secret-can-mint.md), [Windows builds are not code-signed](../risks/risk-unsigned-windows-builds.md), [The ask page may trust a spoofed address](../risks/risk-ask-page-forwarded-address.md), [Default hotkeys can steal AltGr characters](../risks/risk-altgr-hotkeys.md) |
| `roadmap` | merged | [Roadmap](../status/roadmap.md) |
| `test-results` | merged | [Test and check a change](../playbooks/test-and-check-changes.md) |
| `topdown-frame-measurements-2026-12-19` | rewritten | [Frame times in the view from above](../measurements/topdown-frame-times.md) |
| `verification-gaps` | rewritten | [What has never been run](../status/verification-gaps.md) |

# technologies

| Old note | How | Now in |
| --- | --- | --- |
| `audio-and-speech` | rewritten | [Audio and speech](../technologies/audio-stack.md) |
| `bevy` | merged | [Bevy 0.20.1](../technologies/bevy.md) |
| `bevy-ecosystem` | merged | [Bevy 0.20.1](../technologies/bevy.md) |
| `bounding-volume-hierarchy` | merged | [Drawing a world](../systems/world-rendering.md) |
| `dev-and-agent-tooling` | rewritten | [Developer and agent tooling](../technologies/developer-tooling.md) |
| `media-and-asset-tools` | rewritten | [Media and asset tools](../technologies/media-tools.md) |
| `rust-workspace` | merged | [Rust and the Cargo workspace](../technologies/rust.md) |
| `serialization-and-crypto` | rewritten | [Serialization and cryptography](../technologies/serialization-and-cryptography.md) |
| `server-stack` | rewritten | [tokio and axum](../technologies/tokio-and-axum.md) |
| `sqlite-persistence` | rewritten | [SQLite (rusqlite)](../technologies/sqlite.md) |
| `stack-overview` | merged | [Rust and the Cargo workspace](../technologies/rust.md), [tokio and axum](../technologies/tokio-and-axum.md), [SQLite (rusqlite)](../technologies/sqlite.md), [Audio and speech](../technologies/audio-stack.md) |
| `webassembly-webgpu` | rewritten | [WebAssembly and WebGPU](../technologies/webassembly-and-webgpu.md) |
| `windows-integration` | rewritten | [Windows integration](../technologies/windows-integration.md) |
Source for every row: the old folder.[^s1]

[^s1]: [The old knowledge base, at the last commit that had it](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge)

## Related

- part-of: [Vox](vox.md)
- relates-to: [Change the knowledge base](../playbooks/change-the-knowledge-base.md)
- relates-to: [Project timeline](history.md)
