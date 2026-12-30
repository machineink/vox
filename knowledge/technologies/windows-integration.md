---
type: Technology
id: windows-integration
title: Windows integration
description: Windows-only pieces are Vox Stream's global hotkeys, its OBS virtual camera and NSIS installer, and the launcher's installer and keychain; builds are unsigned.
tags:
  - technology
  - windows
  - vox-stream
  - installer
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L1-L23"
    title: Hotkeys and defaults
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L209-L231"
    title: Loaded at every start
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L1-L18"
    title: Virtual camera
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L1-L40"
    title: Installer
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L34-L46"
    title: Windows-only dependencies
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L39-L62"
    title: Windows build of Vox Stream
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/pr-windows.yml#L1-L20"
    title: Windows client build on pull requests
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L26-L27"
    title: Signing status
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L34-L36"
    title: Keychain
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L356-L359"
    title: The hotkey thread
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L506"
    title: Ctrl+Alt is AltGr
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L115-L122"
    title: Firewall rule
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/build.rs#L1-L15"
    title: The icon
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md#L65-L69"
    title: Windows programs are unsigned
links:
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-altgr-hotkeys
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-unsigned-windows-builds
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Vox Stream

- **Global hotkeys** use `RegisterHotKey` on a thread with its own message loop. Bindings live in `hotkeys.txt` and work while a game has focus.[^s1][^s10] The app loads them at every start and writes the defaults if the file is missing.[^s2] The defaults use Ctrl+Alt, which is AltGr on many European layouts. See [the risk](../risks/risk-altgr-hotkeys.md).[^s1][^s11]
- **Virtual camera:** on Windows the app writes OBS's shared-memory queue `OBSVirtualCamVideo`, so OBS must be installed but not running its own camera. It resends the last frame during stalls. Linux now has its own output through a v4l2loopback device.[^s3]
- **Installer:** NSIS, to Program Files, keeping user files in `%APPDATA%\Vox\Stream` on uninstall. It offers a firewall rule for port 7778.[^s4][^s12]
- Code uses `windows-sys`; `--cfg winchk` lets Linux type-check it. `winresource` embeds the icon.[^s5][^s13]

# Other programs

The launcher stores its device credential in the Windows credential store through `keyring`.[^s9] Every pull request builds `vox-client` for Windows and uploads a zip for the owner to playtest.[^s7] `stream.yml` builds Vox Stream on a Windows runner.[^s6]

# Not proven

Windows installers have no Authenticode signature, so SmartScreen warns.[^s8][^s14] A CI build is not a test on a real Windows machine: nothing here says hotkeys or the virtual camera were tried on one.[^s6]

Older notes said the virtual camera was Windows only. Linux support exists in the code.[^s3]

[^s1]: [Hotkeys and defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L1-L23)
[^s2]: [Loaded at every start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L209-L231)
[^s3]: [Virtual camera](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L1-L18)
[^s4]: [Installer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L1-L40)
[^s5]: [Windows-only dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L34-L46)
[^s6]: [Windows build of Vox Stream](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L39-L62)
[^s7]: [Windows client build on pull requests](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/pr-windows.yml#L1-L20)
[^s8]: [Signing status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L26-L27)
[^s9]: [Keychain](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L34-L36)
[^s10]: [The hotkey thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L356-L359)
[^s11]: [Ctrl+Alt is AltGr](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L506)
[^s12]: [Firewall rule](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L115-L122)
[^s13]: [The icon](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/build.rs#L1-L15)
[^s14]: [Windows programs are unsigned](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md#L65-L69)

## Related

- relates-to: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- relates-to: [Vox Stream rendering and outputs](../systems/avatar-rendering.md)
- relates-to: [Default hotkeys can steal AltGr characters](../risks/risk-altgr-hotkeys.md)
- relates-to: [Windows builds are not code-signed](../risks/risk-unsigned-windows-builds.md)
