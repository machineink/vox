---
type: Decision
title: "Signed release downloads: vox-client, vox-server, vox-avatar"
description: "Every GitHub release file is packed reproducibly with a MANIFEST.sha256 inside, listed in a per-product SHA256SUMS signed keylessly with cosign, and given a GitHub build attestation; the avatar app ships as vox-avatar (its own Steam app is retired: see decisions/launcher-v2)."
tags: [decision, release, ci, signing, sigstore, steam]
generated: { by: agent/cli, at: "2026-12-07T19:25:25Z" }
status: stable
---

## Decision

- **Retired:** the avatar's separate Steam app. See [Launcher v2](launcher-v2.md) (decisions/launcher-v2).
- **Products:**
  - **vox-client** (the game): `steam.yml`, v* tags. Windows, Linux and macOS.
  - **vox-server** (self-hosting): new `servers.yml`, v* tags. Linux x64 and arm64.
    - Built in `rust:1.100-bookworm`, like the image, so glibc 2.36 or newer.
    - The site comes from the Dockerfile's `site` stage.
    - Layout: `bin/`, `web/`, `assets/`, `data/`, `systemd/` and a README.
  - **vox-avatar** (the avatar app, crate `vox_avatar`): `avatar.yml` (was `windows.yml`), avatar-v* tags.
    - Windows: a zip and an NSIS installer.
    - Linux: a native build in the Steam Linux Runtime SDK.
    - Retired (2026-12-07, see [Launcher v2](launcher-v2.md)): the avatar's own Steam app and `STEAM_AVATAR_APP_ID`. It is now part of the Vox Steam app's depots, and `avatar.yml` no longer uploads to Steam.
- **Packing:** `tools/release/pack.py` (standard library only).
  - One top folder per archive, with a `MANIFEST.sha256` usable by `sha256sum -c`.
  - Sorted entries, fixed owners and modes, `SOURCE_DATE_EPOCH` set to the tagged commit's time, and gzip without a name or time. The same files give the same bytes; the binaries themselves aren't reproducible yet.
- **Signing:** each product gets `<product>-<version>-SHA256SUMS.txt`.
  - It's signed with `cosign sign-blob` (keyless, `.sigstore.json` bundle).
  - All files get `actions/attest-build-provenance`.
  - Only release jobs have `id-token: write` and `attestations: write`.
  - Users check with `gh attestation verify` or cosign (`docs/help/verify-downloads.md`).
- **Publishing:** `tools/release/publish.sh` makes the release as a draft, fills it, and publishes it.
  - A v* release is published only when both the vox-client and vox-server sums are on it.
  - The two jobs share the concurrency group `release-files-<tag>`.
- **Upgrade path:** the installer keeps the old registry key and `%APPDATA%\Vox Avatar`. It removes the old exe, its shortcuts and its firewall rule.
- **CI:** the docs job runs `tools/release/test_pack.py` and `tools/ci/release_dry_run.sh`.

## Why

Downloads were flat files with, at best, an unsigned checksum list. Keyless Sigstore and GitHub attestations need no long-lived key.

## Not done

- Authenticode signing (SmartScreen still warns).
- Reproducible binaries.
- The workflows haven't run on real runners or a real tag yet.

# Related Concepts
- [Deployment](../architecture/deployment.md): release workflows
- [Testing and CI](../architecture/testing-and-ci.md): the dry runs in CI
