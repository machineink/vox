---
type: Risk
id: risk-altgr-hotkeys
title: Default hotkeys can steal AltGr characters
description: Vox Stream's default global hotkeys all use Ctrl+Alt, which is AltGr on many European keyboards, so they can swallow characters the streamer is typing.
tags:
  - vox-stream
  - windows
  - keyboard
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-03-31
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L1-L23"
    title: The default bindings and file format
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L380-L420"
    title: How bindings are registered with Windows
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/risks-and-open-issues.md#L19"
    title: The old finding about AltGr
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L208-L238"
    title: The default file is written once; Windows only
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L91-L114"
    title: Which combinations are allowed
links:
  - rel: relates-to
    to: avatar-control
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
x-vox-severity: medium
---

# What could happen

Windows treats AltGr as Ctrl+Alt. On many European layouts AltGr types everyday characters, so a global hotkey on the same keys takes the press and the character is not typed.[^s3] The hotkeys are global: they work while another program has focus.[^s1][^s2]

# Where it stands

Rechecked at 0.9.3: still true. All the defaults use Ctrl+Alt: `1` to `4`, `T`, `C`, `H`, `S`, `M`, `E`, `N`, `D` and `Right`.[^s1] Each is registered with the Windows `RegisterHotKey` call with no test for AltGr.[^s2] I did not run it on a Windows machine with such a layout.

# What limits it

- Hotkeys exist only on Windows.[^s4]
- The user can change or delete any binding on the control page's Hotkeys tab or in `hotkeys.txt`. A line may use Shift or Win as the modifier, or an F key alone.[^s1][^s5]
- The default file is written only when none exists. A change of defaults would not alter an existing user's file.[^s4]

# What would close it

Choose defaults without Ctrl+Alt (for example Ctrl+Shift or F13 to F24), or detect the layout and warn. The choice of keys is a product decision.[^s1][^s3]

[^s1]: [The default bindings and file format](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L1-L23)
[^s2]: [How bindings are registered with Windows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L380-L420)
[^s3]: [The old finding about AltGr](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/risks-and-open-issues.md#L19)
[^s4]: [The default file is written once; Windows only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L208-L238)
[^s5]: [Which combinations are allowed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L91-L114)

## Related

- threatens: [Vox Stream control](../systems/avatar-control.md)
- threatens: [Vox Stream (vox-stream)](../programs/vox-stream.md)
