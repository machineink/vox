# vox.directory: handoff for the next harness

Status: 2026-12-06. Where the vox.directory build stands, what is in flight, and the rules that
came with it, so another agent harness can pick it up. The task list itself is
[vox-directory-build.md](vox-directory-build.md); the beads for what is left are in
[vox-directory-beads.jsonl](vox-directory-beads.jsonl) (epic `vox-vdir`).

## Load the plan

```bash
bd import docs/design/vox-directory-beads.jsonl   # 23 beads: the epic vox-vdir and its children
bd ready                                          # what can start now
bd show vox-vdir.4                                # one bead: files, steps, acceptance command
```

The import is an upsert, so running it again updates the beads rather than adding copies. After
the import, beads are the source of truth: close them with a reason, don't edit the JSONL to track
progress.

## Where it stands

| Task | State |
| --- | --- |
| A1-A3, A5, A6 | Merged: account URNs, the OAuth 2.1 server, the `/oauth` page, `crates/vox-oauth`, key rotation (`VOX_OAUTH_KEYS`). |
| A4 | Live on vox.fail since release 0.5.2. Issuer `https://vox.fail`; one first-party app registered (its registration is a Worker secret, not in this repository). |
| B1b | Merged in [PR #129](https://github.com/machineink/vox/pull/129): session clients, `POST /api/oauth/session`, `sign_in_through`, the "Sign in to Vox" button and `/signed-in` (ADR 0019). Inert until B1c. Bead `vox-vdir.1` (closed). |
| A9 (apps page) | Built: `/apps`, `GET /api/me/apps`, `POST /api/me/apps/sign-out`, in the pull request from branch `claude/oauth-apps-page`. Bead `vox-vdir.2`. The consent step is `vox-vdir.11`. |
| B1a | Blocked on the owner: is vox.directory a zone in the same Cloudflare account as vox.fail? (`vox-vdir.3`). |
| B1c | Planned: `vox-vdir.6` (links on vox.fail), `.7` (config and runbook), `.8` (the release, owner-gated). |
| A7, A8, A10, A11 | Planned: `vox-vdir.9`, `.12`, `.10`, `.13`. A7's endpoint protection needs the owner's yes. |
| B2-B9 | One bead each (`vox-vdir.15` to `.22`); split them into writer beads before starting. |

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
cargo test -p vox-directory                     # 17 OAuth tests in tests/oauth.rs on the B1b branch
cargo clippy -p vox-directory --all-targets     # CI runs clippy only on added lines (tools/ci/clippy_new.sh)
cd apps/site && bun test && bun run typecheck && bun run build
cd apps/edge && bun test && bun run typecheck
```

`tools/ci/clippy_new.sh` needs a toolchain new enough for every crate in the workspace (some
need rustc 1.97.1); on an older one, run clippy on `-p vox-directory` and read the warnings for
the files you changed. `cargo fmt --check` reports the whole tree; the repository isn't
rustfmt-clean, so don't reformat files you didn't change.
