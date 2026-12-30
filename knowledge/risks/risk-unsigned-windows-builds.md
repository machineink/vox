---
type: Risk
id: risk-unsigned-windows-builds
title: Windows builds are not code-signed
description: Windows programs and installers carry no Authenticode signature, so SmartScreen may warn players; downloads can still be checked with cosign and attestations.
tags:
  - release
  - windows
  - distribution
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-03-31
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md#L1-L69"
    title: How players check a download, and the Windows warning
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L26-L29"
    title: No Windows certificate yet
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L378"
    title: The deploy notes say the same
links:
  - rel: relates-to
    to: vox-launcher
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: signed-release-downloads
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: download-channel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-severity: low
---

# What could happen

Windows SmartScreen may say a downloaded program or installer is unrecognised. A player may give up at that screen, or get used to clicking past warnings.[^s1]

# Evidence

The player help says the Windows programs are not signed with an Authenticode certificate.[^s1] The launcher's release workflow says the same of its installer: there is no certificate yet.[^s2][^s3]

# What limits it

- Every GitHub release has a checksum list signed with cosign (keyless).[^s1]
- `gh attestation verify` shows that a file was built by this repository's release workflow.[^s1]
- The player chooses **More info**, then **Run anyway**.[^s1]

These checks help someone who runs them. Windows itself does not use them.[^s1]

# What would close it

Get an Authenticode certificate (or a signing service) and sign the Windows executables and installers in the release workflows. Which one, and the cost, is the owner's choice. No decision is recorded in the files above.[^s2]

[^s1]: [How players check a download, and the Windows warning](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md#L1-L69)
[^s2]: [No Windows certificate yet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L26-L29)
[^s3]: [The deploy notes say the same](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L378)

## Related

- threatens: [vox-launcher](../programs/vox-launcher.md)
- threatens: [vox-client](../programs/vox-client.md)
- threatens: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- relates-to: [Release downloads are packed reproducibly and signed](../decisions/signed-release-downloads.md)
- relates-to: [Launcher downloads (/dl/)](../services/download-channel.md)
