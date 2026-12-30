# ADR 0007: The launcher's release key, and `vox://` owned by the launcher

- **Status:** accepted
- **Date:** 2026-12-01
- **Decider:** the owner
- **Design:** [launcher.md](../design/launcher.md)

## Context

The desktop launcher installs and updates `vox-client` itself, outside Steam. It needs a way to
trust what it downloads, with no person checking.

Today's release files are listed in a `SHA256SUMS` signed with cosign keyless signing and given
GitHub build attestations (`knowledge/decisions/signed-release-downloads.md`). Those signatures were
chosen partly so that no long-lived key exists. Checking them inside an app means the Sigstore
client (`sigstore-rs`), its trust root kept up to date (TUF), and a pinned workflow identity: a
large dependency for one check.

The `vox://login/<code>` link brings a launch code to the client. Every installed app that
declares the scheme competes for it. On macOS the client never receives it at all, because it
reads only its command line, not Apple Events (`deploy/steam/README.md`).

## Decision

1. **An Ed25519 release key** signs the launcher's download index (`/dl/index.json`). Its public
   key is built into the launcher. The index pins each platform's manifest by SHA-256, and each
   manifest pins its files.
   - The private key is a CI secret, available only to the job that publishes the index.
   - Cosign signatures and attestations stay as they are, for people checking downloads by hand.
2. **The launcher owns the `vox://` scheme.** It is the only app that declares it
   (`deploy/steam/macos/Info.plist` drops its entry).
   - It accepts `vox://login/...` only with a `state` it issued for a sign-in it is waiting on.
   - It hands launch codes to the client in `VOX_TOKEN` with `VOX_TOKEN_NOSAVE=1`.
   - The client keeps parsing `vox://login` on its command line, for installs without the
     launcher.

## Considered

- **Verifying cosign bundles in the launcher.** Keeps the no-key property, but it's heavy, it needs
  the trust root to be kept up to date and a network round-trip, and it fails in ways that are hard
  to explain to a player.
- **The client keeping `vox://`.** It has no state to check a link against, so any page could
  start it signed in as someone else for that one start. And on macOS it doesn't work.

## Consequences

- A long-lived key now exists. Rotating it needs a launcher update that carries the next public
  key, ideally before the old key is retired. Losing it means shipping a launcher signed through
  the OS installer path.
- The launcher's self-update uses Tauri's own minisign key: a second secret.
- Players who installed the client by hand and rely on the link keep getting it on Windows and
  Linux only if they don't install the launcher.
