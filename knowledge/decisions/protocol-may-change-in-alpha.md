---
type: Decision
id: protocol-may-change-in-alpha
title: The protocol may change while Vox is in alpha
description: While Vox is in alpha, the wire protocol version may be raised whenever that makes a better design. No need to ask the owner or to keep older clients working.
tags:
  - protocol
  - compatibility
  - alpha
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T00:30:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-core/src/wire.rs"
    title: "The wire protocol and its version"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-core/src/pose.rs"
    title: "Poses name joints by number"
links:
  - rel: relates-to
    to: world-wire-protocol
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T00:30:00Z
  - rel: relates-to
    to: clients-report-felt-pushes
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T00:30:00Z
x-vox-state: accepted
---

# Decision

The owner said on 2026-12-31 not to worry about protocol versions, because Vox is in alpha. Before that, a change that shut out older 0.9 clients needed his yes.

So a change may raise the version in `wire.rs` when that is the cleaner design.[^s1] Raise it whenever an older client would misread what is sent, so it is refused instead of drawing nonsense. A new character rig is one case: poses name joints by number, not by name.[^s2]

# Still true

- Say in the release notes that players must update.
- Do not raise it for nothing: every raise shuts out everyone who has not updated.
- Look at this again when Vox leaves alpha.

[^s1]: [The wire protocol and its version](https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-core/src/wire.rs)
[^s2]: [Poses name joints by number](https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-core/src/pose.rs)

## Related

- relates-to: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [Clients report the push they felt](clients-report-felt-pushes.md)
