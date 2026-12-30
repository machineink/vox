---
type: System
id: content-pack-delivery
title: Pack delivery
description: "Two delivery paths reach worlds and clients: uploaded content packs approved in the directory and fetched by hash, and signed packs served from vox.fail/packs."
tags:
  - packs
  - directory
  - server
  - client
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L1-L49"
    title: Registry, review and gate
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/packs.rs#L1-L13"
    title: World loading of content packs
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/packs.rs#L1-L60"
    title: Host fetch before start
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/packs.rs#L1-L22"
    title: Client fetch and check
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/signed_packs.rs#L1-L9"
    title: Signed pack folder
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L263-L320"
    title: How a world names signed packs
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/signed_packs.rs#L1040-L1052"
    title: Loading rules
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L418-L470"
    title: /packs/ on the edge
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L338"
    title: R2 buckets and upload
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md
    title: ADR 0022
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L150-L170"
    title: Pack limits on the wire
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L72-L72"
    title: Most packs waiting for review
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L129-L131"
    title: The manifest signature
links:
  - rel: derived-from
    to: adr-0022-one-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: depends-on
    to: content-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: content-packs
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Content packs (uploaded)

1. **Publish.** A signed-in account uploads a zip with `POST /api/packs`. The directory runs the pack rules and refuses a bad file at once. An account may have 20 waiting for review.[^s1][^s12]
2. **Approve.** A moderator, never the uploader, marks it approved or rejected, per hash (BLAKE3 of `pack.json`).[^s1]
3. **Require.** A world names packs in its settings and reports them. A listed (public) world may require approved packs only. A refused list leaves the old one in place and the report still counts.[^s1]
4. **Fetch.** A host gets missing packs from `/api/world/pack/<blake3>` before the world starts; failure stops that world only.[^s3] The world refuses to start on a missing or bad pack.[^s2]
5. **Join.** Travel answers name the packs. The client fetches each file from `/api/packs/<blake3>/files/…`, checks hash and size, and caches it. Without a required pack it refuses to join.[^s1][^s4][^s10]

The directory keeps each zip in its database, because the container disk is wiped at restart.[^s1] A world requires at most 16.[^s11]

# Signed packs (official and approved publishers)

The official packs `vox` and `vox-textures` are Ed25519-signed manifests with files named by hash.[^s5][^s6][^s13] They are served at `https://vox.fail/packs/` from the `vox-packs` R2 bucket.[^s8][^s9] Heads are cached for a minute, files for a year.[^s8] Uploading is the owner's step.[^s9]

- A world with no `signed_packs` setting uses `vox` and `vox-textures`, skipping any it cannot verify.[^s7]
- A world that lists packs must get each one, or it does not open.[^s7]
- The server resolves versions once, at open, and sends the resolved list in `Welcome`.[^s6]
- A store keeps high-water marks, so an older manifest is refused.[^s5]

A world cannot mix content packs and signed packs that add blocks.[^s6]

# One format

[ADR 0022](../decisions/adr-0022-one-pack-format.md) sets one `pack.json` with world parts and look parts. It is built except for the items it lists, such as the `vox-wardrobe` pack.[^s10]

[^s1]: [Registry, review and gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L1-L49)
[^s2]: [World loading of content packs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/packs.rs#L1-L13)
[^s3]: [Host fetch before start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/packs.rs#L1-L60)
[^s4]: [Client fetch and check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/packs.rs#L1-L22)
[^s5]: [Signed pack folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/signed_packs.rs#L1-L9)
[^s6]: [How a world names signed packs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L263-L320)
[^s7]: [Loading rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/signed_packs.rs#L1040-L1052)
[^s8]: [/packs/ on the edge](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L418-L470)
[^s9]: [R2 buckets and upload](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L338)
[^s10]: [ADR 0022](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md)
[^s11]: [Pack limits on the wire](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L150-L170)
[^s12]: [Most packs waiting for review](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L72-L72)
[^s13]: [The manifest signature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L129-L131)

## Related

- implements: [ADR 0022: One pack format](../decisions/adr-0022-one-pack-format.md)
- uses: [Content pack](../formats/content-pack-format.md)
- uses: [Signed pack](../formats/signed-pack.md)
- relates-to: [R2 buckets](../services/r2-storage.md)
- relates-to: [Content packs use id ranges that are never reused](../decisions/content-packs.md)
- relates-to: [The official pack (vox)](../content/official-pack.md)
