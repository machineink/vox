---
type: Technology
id: serialization-and-cryptography
title: Serialization and cryptography
description: postcard carries wire messages and token claims, JSON and RON hold data, Ed25519 signs, BLAKE3 and SHA-256 name content, and Argon2 hashes passwords.
tags:
  - technology
  - serialization
  - cryptography
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L1-L18"
    title: The world wire format
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L77-L81"
    title: Protocol number
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L30"
    title: Signed tokens and tickets
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L65-L75"
    title: Password hashing
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L1-L10"
    title: Sessions and passwords
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L118"
    title: Hashing concurrency
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L8-L15"
    title: Signed pack layout
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L39-L47"
    title: Blob names
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/Cargo.toml#L10-L20"
    title: Compression and RON
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml#L22-L34"
    title: Directory crypto libraries
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L204-L220"
    title: Neighbour link proofs
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/Cargo.toml#L7-L12"
    title: Download format libraries
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L41-L45"
    title: Browser random numbers
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/item.rs#L1-L3"
    title: A data file in JSON
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L59-L59"
    title: A web API handler takes JSON
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L1-L6"
    title: world.ron in a world folder
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L13-L25"
    title: A zone blob's zstd frames
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L33-L33"
    title: When the protocol number is bumped
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L65-L65"
    title: The pack signing domain
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L175-L176"
    title: Files are stored by hash
  - id: s21
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L41-L41"
    title: getrandom version
links:
  - rel: relates-to
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: network-input-is-untrusted
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Formats

| Need | Choice |
| --- | --- |
| World messages, one per WebSocket binary message | `postcard` over serde[^s1] |
| Token and ticket claims | `postcard`, then base64url[^s3] |
| Data files and the web API | JSON (`serde_json`)[^s14][^s15] |
| World folders | RON for the readable part (`world.ron`)[^s9][^s16] |
| Zone blobs | zstd to encode natively; `ruzstd` to decode, also in wasm[^s9][^s17] |

The wire has a protocol number (22). A change that older builds would misread raises it.[^s2][^s18]

# Signing and hashing

| Use | Algorithm |
| --- | --- |
| Sign-in tokens and tickets | Ed25519 (`ed25519-dalek`); world servers hold only the public key[^s3] |
| OAuth access tokens | Ed25519[^s10] |
| Signed packs | Ed25519 over `vox-pack-v1` and the body; files named and checked by BLAKE3[^s7][^s19][^s20] |
| Launcher downloads | Ed25519 and SHA-256 libraries in `vox-dist`[^s12] |
| World blobs | first 16 bytes of BLAKE3[^s8] |
| Neighbour link proofs | BLAKE3 keyed hash of the side, a nonce and both world ids, under a key derived from the world secret[^s11] |
| Web session cookie | only its SHA-256 is stored[^s5] |

# Passwords and passkeys

Passwords use the `argon2` crate's default (Argon2id).[^s4][^s5] At most four hashes run at once.[^s6] Passkeys are checked by `webauthn-rs`.[^s10]

# Randomness

`getrandom` 0.3 supplies random bytes; the browser build uses its `wasm_js` backend (see [WebAssembly and WebGPU](webassembly-and-webgpu.md)).[^s10][^s13][^s21]

[^s1]: [The world wire format](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L1-L18)
[^s2]: [Protocol number](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L77-L81)
[^s3]: [Signed tokens and tickets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L30)
[^s4]: [Password hashing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L65-L75)
[^s5]: [Sessions and passwords](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L1-L10)
[^s6]: [Hashing concurrency](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L118)
[^s7]: [Signed pack layout](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L8-L15)
[^s8]: [Blob names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L39-L47)
[^s9]: [Compression and RON](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/Cargo.toml#L10-L20)
[^s10]: [Directory crypto libraries](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml#L22-L34)
[^s11]: [Neighbour link proofs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L204-L220)
[^s12]: [Download format libraries](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/Cargo.toml#L7-L12)
[^s13]: [Browser random numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L41-L45)
[^s14]: [A data file in JSON](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/item.rs#L1-L3)
[^s15]: [A web API handler takes JSON](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L59-L59)
[^s16]: [world.ron in a world folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L1-L6)
[^s17]: [A zone blob's zstd frames](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L13-L25)
[^s18]: [When the protocol number is bumped](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L33-L33)
[^s19]: [The pack signing domain](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L65-L65)
[^s20]: [Files are stored by hash](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L175-L176)
[^s21]: [getrandom version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L41-L41)

## Related

- relates-to: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
- relates-to: [Signed pack](../formats/signed-pack.md)
- supports: [Everything from the network is untrusted](../constraints/network-input-is-untrusted.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
