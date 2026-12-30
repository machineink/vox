---
type: Program
id: vox-pack
title: vox-pack
description: The command-line tool that builds, lists, verifies and signs content packs and the publisher list. It prints upload commands but never uploads.
tags:
  - tools
  - packs
  - signing
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L1-L29"
    title: Commands and file kinds
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L44-L107"
    title: Usage, caps and exit codes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L206-L235"
    title: The verify command
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L548-L632"
    title: "Upload: dry run only"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L856-L875"
    title: Key files
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/Cargo.toml
    title: Dependencies
links:
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: publish-the-official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

`vox-pack` handles signed packs from the command line. The format rules are in `vox_core::signed_pack`; this tool reads files and prints.[^s1] Its only vox crate is `vox-core`.[^s6]

| Command | What it does |
| --- | --- |
| `build <dir> --name --version --publisher` | makes an unsigned manifest from a folder |
| `list <file>` | prints a manifest |
| `verify <file> [<dir>]` | checks the signature, and each file's length and hash when given the folder; `--official` checks against the built-in official key |
| `keygen --out <file>` | makes a key file |
| `sign <manifest> --key <file>` | signs a manifest |
| `publishers sign --key <file> <list>` | builds and signs the publisher list |
| `upload <signed> <dir> --dry-run` | prints the commands that would put the pack in R2 |

[^s1][^s2][^s3]

Exit code 2 means a bad command line, 1 a failed check.[^s2]

# What it will not do

- `build` refuses shaders and code (`.wgsl`, `.wasm`, `.js`, `.lua`, `.py`, `.sh` and similar) and any file that matches no known kind.[^s1]
- `upload` without `--dry-run` is refused. The owner runs the printed `wrangler` lines, so the tool never reads a credential or sends a file.[^s4]
- A key file belongs outside the repository.[^s1] `keygen` refuses a path inside a git work tree.[^s5]

# Upload order

The printed lines put each file under its hash, then the signed manifest under the pack id, then the head pointer `heads/<publisher>/<name>`, so nothing points at a missing object. The default bucket is `vox-packs`. The code notes that this name and the head pointer's one-minute cache time are still to be confirmed against the design.[^s4]

[^s1]: [Commands and file kinds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L1-L29)
[^s2]: [Usage, caps and exit codes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L44-L107)
[^s3]: [The verify command](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L206-L235)
[^s4]: [Upload: dry run only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L548-L632)
[^s5]: [Key files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L856-L875)
[^s6]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/Cargo.toml)

## Related

- depends-on: [vox-core](../crates/vox-core.md)
- uses: [Signed pack](../formats/signed-pack.md)
- relates-to: [R2 buckets](../services/r2-storage.md)
- supports: [Publish the official pack](../playbooks/publish-the-official-pack.md)
