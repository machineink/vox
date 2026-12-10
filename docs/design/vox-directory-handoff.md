# vox.directory: handoff for the next harness

Status: 2026-12-09. Where the vox.directory build stands, what is in flight, and the rules that
came with it, so another agent harness can pick it up. The task list itself is
[vox-directory-build.md](vox-directory-build.md); the beads for what is left are in
[vox-directory-beads.jsonl](vox-directory-beads.jsonl) (epics `vox-vdir` for phases A and B,
`vox-vdc` for phase C).

## Load the plan

```bash
bd import docs/design/vox-directory-beads.jsonl   # the epics vox-vdir and vox-vdc and their children
bd ready                                          # what can start now
bd show vox-vdc.1                                 # one bead: files, steps, acceptance command
```

The import is an upsert, so running it again updates the beads rather than adding copies. After
the import, beads are the source of truth: close them with a reason, don't edit the JSONL to track
progress.

## Where it stands

| Task | State |
| --- | --- |
| A1-A6, A9, A10 | Merged. A4 is live on vox.fail since release 0.5.2 (issuer `https://vox.fail`; one first-party app registered as a Worker secret, not in this repository). |
| A7 | Built in [PR #161](https://github.com/machineink/vox/pull/161): `POST /api/oauth/introspect`, a secret per API (`VOX_OAUTH_INTROSPECT`), tokens carry `sid`. Off until an operator lists an API. |
| A8 | Partly done: our scripted suite ([oauth-conformance-2026-12-07.md](oauth-conformance-2026-12-07.md)). The hosted OIDF suite needs a reachable server (`vox-vdir.12`). |
| A11 | Not started: an external review, the owner's to arrange (`vox-vdir.13`). Third-party apps (A10's `VOX_OAUTH_CIMD_SCOPES`) stay off in production until it is done. |
| B1a | Built: the Worker route and the setup script (`vox-vdir.4`, `.5`). Live after `cloudflare-setup.sh` and a release, with the CI token extended to vox.directory. |
| B1b | Merged ([PR #129](https://github.com/machineink/vox/pull/129)); inert until B1c. |
| B1c | The site links and the runbook are merged (`.6`, `.7`). The release is the owner's (`.8`), with the Discord and Steam secrets (`.14`). |
| B2, B5-B8 | Merged. B2's mail provider (with an EU data processing agreement) and B6's EU consent ages are the owner's. |
| B3 | Identity linking and unlinking merged; passkeys built with webauthn-rs (off until the owner sets the relying party id, `VOX_PASSKEY_RP`). Google and Apple need the owner's credentials (`vox-vdir.16`). |
| B4 | Tags merged; the rename ladder is coded but not enforced until passwords go (`vox-vdir.17`). The owner should confirm the drop rule's reading. |
| B9 | Merged. B9.3 (owner's go-ahead 2026-12-08): worlds belong to workspaces, editors are shares; B9.3b: structures belong to workspaces too, grants are shares. |
| Phase C | Planned in [vox-directory-build.md](vox-directory-build.md) (C1-C7) and as beads under `vox-vdc`. C1 (entitlements), C2 (listings and ratings), C3 (releases), C4a and C4b (sessions: releases pinned on vox-host, launched and joined through the directory), C5 (invite links: the directory's API, the `/i/<token>` page and QR codes), C6 (the review queue, directory side) and C7a (the vox MCP server's read tools, `bins/vox-mcp`) built; C4c (raids onto sessions) open. |

## How the issuer moves (B1)

1. **B1a**: the Worker also answers on vox.directory (route, DNS). Nothing visible changes.
2. **B1b**: vox.fail can sign in through the directory with a session client (ADR 0019). It
   stays inert while vox.fail is the issuer, because `throughFor` only fires when the issuer is on
   another origin.
3. **B1c**: one release sets `--public-url https://vox.directory` (`deploy/docker/directory.args`),
   which moves the OAuth issuer, Steam's realm and the Discord redirect together. The operators
   add the session client `vox-fail` (redirect `https://vox.fail/signed-in`) to
   `VOX_OAUTH_CLIENTS`, and every app that names the issuer switches in the same window; their
   sessions end once. Tell the first-party app's thread before the release.

`--oauth-issuer` exists separately from `--public-url`, but don't move the issuer alone: Steam and
Discord return to `--public-url`, so a sign-in started on vox.directory would come back to
vox.fail without its cookie.

## Rules that came with the work

- **Merging:** the owner said to open pull requests and merge them once checks pass. The rust
  job's failure on the official pack's signature (#106) was accepted until 0.5; anything else
  red gets a root cause and a fix. Draft PRs, assigned to `johnbellone`, with the project's
  attribution header.
- **Production is the owner's:** cutting a release (pushing a `v*` tag), running
  `deploy/cloudflare-setup.sh` and changing Worker secrets happen on his computer with his
  approval. Cloud sessions can't push tags or reach vox.fail through their proxy; don't route
  around that.
- **Security findings stay open until the owner decides.** CodeQL's deserialization alert on
  `vox_oauth::Jwks::parse` was dismissed by him as a false positive (it is size-capped).
- **No secrets in the repository**, and errors and logs never echo the OAuth clients list or key
  text (they name entries by position). `*.db` and `directory.key*` never go in git.
- **The first-party app lives in its own repository.** Keep its specifics (names, settings,
  scopes) out of this public repository's docs and pull requests.
- The owner sometimes applies Copilot's review suggestions to a branch: run the tests again after.

## Checks

```bash
cargo test -p vox-directory                     # every directory test; tests/oauth.rs has the OAuth server's
cargo clippy -p vox-directory --all-targets     # CI runs clippy only on added lines (tools/ci/clippy_new.sh)
cd apps/site && bun test && bun run typecheck && bun run build
cd apps/edge && bun test && bun run typecheck
```

`tools/ci/clippy_new.sh` needs a toolchain new enough for every crate in the workspace (some
need rustc 1.97.1); on an older one, run clippy on `-p vox-directory` and read the warnings for
the files you changed. `cargo fmt --check` reports the whole tree; the repository isn't
rustfmt-clean, so don't reformat files you didn't change.
