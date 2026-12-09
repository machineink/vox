# vox.directory: the build, task by task

Status: being built. The decisions are ADRs [0009](../decisions/0009-vox-directory.md) to
[0017](../decisions/0017-creating-with-your-own-ai.md). This page breaks them into tasks small
enough for one pull request each, in the order they are built. Each task names where it lands and
the check that says it is done. Token issuing comes first, because the first-party app's sign-in
waits on it; the rest follows the ADRs' phases.

Tick a task in the pull request that finishes it.

## Phase A: tokens for apps (ADR 0015, ADR 0010)

- [x] **A1. URN registry for accounts.** `urns` table (urn, kind, local, created, tombstoned);
  every account gets `urn:vox:user:<26 base32>` at open or on first use.
  `bins/vox-directory/src/urn.rs`. Check: `cargo test -p vox-directory --lib urn`.
- [x] **A2. Authorization server core.** RFC 8414 metadata, JWKS, authorize (code with PKCE
  S256, exact redirect URIs, one resource, `iss` in the answer), token (code and refresh grants),
  refresh rotation with family revocation on reuse, revocation, CORS for registered origins.
  Clients are registered by the operators (`--oauth-clients`, `--oauth-resource`).
  `bins/vox-directory/src/oauth.rs`. Check: `cargo test -p vox-directory --test oauth`.
- [x] **A3. The site's sign-in page for apps** (`/oauth`), kept across Steam and Discord sign-in,
  and the edge Worker passing the metadata path on. `apps/site/src/features/oauth/`,
  `apps/edge/src/worker.ts`. Check: `bun test` in `apps/site` and `apps/edge`.
- [ ] **A4. Deploy it.** The clients file and the resource on vox.fail (and vox.directory once its
  domain is up): `deploy/` args and secrets, the container's start. Check: `curl
  https://vox.fail/.well-known/oauth-authorization-server` answers the issuer.
  Wired: the directory reads `VOX_OAUTH_CLIENTS` and `VOX_OAUTH_RESOURCES` when the flags are
  absent, and the Worker, `cloudflare-setup.sh`, `directory.env` and the Helm chart pass them as
  secrets. Left: the operator sets the two secrets, and the next release deploys it.
- [x] **A5. A token checker for resource servers.** A small crate (`crates/vox-oauth`, no
  engine) that checks an access token against the JWKS: `alg` EdDSA only, `typ` at+jwt, `iss`,
  `aud`, `exp` with a minute's leeway, the scope. Check: its tests, with tokens from the
  directory's tests and tampered copies. Built: `vox_oauth::{Jwks, Checker, bearer}`, no I/O
  and no clock (the caller fetches the JWKS and passes the time), so it also builds for wasm32;
  `cargo test -p vox-oauth`, and `code_for_tokens` in the directory's OAuth tests.
- [x] **A6. Signing key rotation.** Keys from the platform's secret store with a `kid` each, the
  JWKS listing the current and the next, and a rotation runbook. Check: a test that tokens from
  the old key pass until it leaves the JWKS. Built: `VOX_OAUTH_KEYS` / `--oauth-keys` (`seed` or
  64 hex digits each, the first signs, at most 4), the runbook in `deploy/README.md`, and
  `keys_rotate_and_old_tokens_pass_until_their_key_leaves`.
- [x] **A7. Introspection (RFC 7662)** for resource servers that can't check JWTs. Check: an
  integration test. Built (owner's choice: a secret per resource server): `POST
  /api/oauth/introspect` (`oauth/introspect.rs`), the API's secret as a bearer token, its
  SHA-256 listed per resource in `--oauth-introspect <file>` / `VOX_OAUTH_INTROSPECT`; a caller
  learns only about tokens for its own resource. Access tokens now carry `sid` (their refresh
  family), so a token is live only while its sign-in is: revoking or signing the app out ends it at
  once. Named in the metadata only when on. Runbook: "Token introspection" in `deploy/README.md`;
  tests `introspection_*` and `signing_an_app_out_ends_its_tokens_for_introspection`.
- [ ] **A8. Conformance.** Run the OpenID Foundation's OAuth 2 conformance tests that apply, and
  the same scripted suite against Cloudflare's workers-oauth-provider as an oracle. Check: a
  report in `docs/design/`. Partly done: [oauth-conformance-2026-12-07.md](oauth-conformance-2026-12-07.md)
  lists every case our own scripted suite runs (all pass; it found and fixed the missing
  `Cache-Control: no-store` on token answers); the hosted OIDF suite and the oracle need a
  reachable server and a Workers runtime and are not run.
- [x] **A9. Consent and apps page** (`/me/apps`): what each app may do, and signing it out
  (revoking its families). Needed before any third-party client. Built: `/apps` on the site,
  `GET /api/me/apps` and `POST /api/me/apps/sign-out` (its refresh tokens, unspent codes and, for
  a third-party app, the person's consent go); and the consent step: a third-party app's first
  sign-in goes from `/auth/oauth/authorize` to the site's `/consent`, which reads
  `GET /api/oauth/consent?<the authorize query>` (who is asking, from which host, for what) and
  answers `POST /api/oauth/consent {query, allow}` with the address to send the browser to (the
  app with its code, or `access_denied`). What was allowed is remembered per account and app
  (`oauth_consents`) and listed on `/apps`. Check: `cargo test -p vox-directory --test cimd`,
  `bun test` in `apps/site`.
- [x] **A10. Client ID Metadata Documents** for third-party and MCP clients: an https client id is
  fetched (`bins/vox-directory/src/cimd.rs`) with the SSRF guards of `vox_core::netguard` (every
  resolved address public, the request sent to those addresses only, no redirect followed, 5 KiB,
  5 s, no secrets in the document), cached, and shown on the consent page. Off until the
  operators name the scopes third parties may ask for (`--oauth-cimd-scope`,
  `VOX_OAUTH_CIMD_SCOPES`); the metadata then says `client_id_metadata_document_supported`. The
  token endpoint fetches nothing. Check: `cargo test -p vox-directory --lib cimd` and
  `--test cimd`. A third-party app is still an open door until A11, the external review: leave
  the scopes unset in production until it is done.
- [ ] **A11. External security review** of A1 to A10. A release gate for third-party clients.

## Phase B: foundations (ADR 0009, 0011, 0012)

- [ ] **B1. vox.directory domain and edge**: the Worker answering on vox.directory, cookies
  scoped to it, vox.fail signing in through it. In three steps:
  - [ ] **B1a.** The Worker answers on vox.directory too (route, DNS, setup script).
  - [ ] **B1b.** vox.fail signs in through the directory (ADR 0009): a first-party *session
    client* (`"session": true` in the clients list) authorizes with PKCE and no resource, and
    its return page trades the code at `POST /api/oauth/session` for a host-only `vox_session`
    cookie. The page's `Origin` must be the redirect URI's origin (login CSRF). `/api/me` and
    `/api/worlds` list the session clients (`sign_in_through`); a page whose origin is one's
    redirect and not the issuer's shows one "Sign in to Vox" button, and `/signed-in` trades the
    code (`apps/site/src/features/oauth/through.ts`). Built; it takes effect at B1c, when the
    operators register `vox-fail` with the redirect `https://vox.fail/signed-in`.
  - [ ] **B1c.** `--public-url` and the issuer become https://vox.directory, released together
    with the apps that name the issuer.
- [x] **B2. Verified email** on every account: a code by email, `email_verified_at`, one address
  per account. Built: `bins/vox-directory/src/email.rs`. A six-digit code (hashed, 15 minutes, five
  wrong tries, five asks an hour per account and per address) verifies an address; a verified
  address belongs to one account (unique index) and asking for another's address looks like any
  request and sends nothing. The mailer is the operators' (`--mail-webhook <url>` with
  `VOX_MAIL_TOKEN`, https or loopback http; `--mail-log` for local play; neither: 503). With the
  setting `require_verified_email` on (off by default), playing (launch tokens), inviting
  (friends, crews) and publishing (structures: make, copy, version, public; packs) need a verified address; asking is the same for every address (the code goes out in the background), and a code, not the ADR's link, is the proof. `GET /api/email`,
  `POST /api/email`, `POST /api/email/verify`; the home page has the form. *Still the owner's:*
  the transactional email service with an EU data processing agreement (ADR 0011), and taking
  an address from Google or Apple when they vouch for it (B3). Check: `cargo test -p vox-directory
  --test email`, `bun test` in `apps/site`.
- [ ] **B3. Google, Apple and passkey sign-in**, linked to one account as identities; password
  sign-in retired with the vox.fail data wipe. Built so far (B3.1, `identities.rs`): linking
  while signed in refuses an identity that belongs to another account (never merged, the session
  is kept), `GET /api/identities`, and `POST /api/identities/unlink`, which refuses the last way
  in (an identity or a password) and is audited; the home page lists and unlinks. **Not built, the
  owner's:** Google and Apple (OpenID Connect: their developer accounts and credentials, and a
  dependency that verifies RS256 id tokens) and passkeys (WebAuthn: a dependency or a
  hand-written verifier), and retiring passwords (the data wipe). Check: `cargo test -p
  vox-directory --test social`.
- [ ] **B4. Names with tags** (`Sam#0420`, four digits that grow) and the rename cooldown (7, 14,
  30, 90 days, dropping one step after a quiet stretch as long as the wait). Built in part:
  `bins/vox-directory/src/names.rs`. Every account has a tag (`accounts.tag`, unique with the name
  ignoring case, four digits and a digit wider for a name whose tags of that width are half taken),
  a rename keeps it if free under the new name, and `/api/me` carries it. The cooldown ladder
  (`wait`, `effective`, `allowed_at`, `after_change`) is coded and tested as pure functions but
  **not yet enforced**: `routes::rename` keeps its single 30-day wait, and names stay unique, until
  password sign-in goes (B3). *For the owner:* the ADR's sentence about the drop reads two ways;
  the module takes the one under which the ladder can be climbed (a drop counted inside the wait
  would undo every raise), described in its doc. Check: `cargo test -p vox-directory --lib names`
  and `--test names`.
- [x] **B5. URNs for every resource** (crews, worlds, packs, structures, then the new tables)
  and the responder at `/urn/<urn>`. Built: the registry (`urns`: urn, kind, key text, created,
  tombstoned; databases from the first shape are rebuilt with every URN kept) covers `user`,
  `crew`, `structure`, `pack` and the listed `world`s: each is named in the transaction that makes
  it (and the ones that existed when the database opens get theirs), a delete tombstones the URN
  and releases its key so a reused row id is a new resource with a new URN. `GET /urn/<urn>`
  answers for whoever may see the resource (a person: themself and friends; a crew: its members;
  a structure: whoever may use it; a pack: once approved, or its uploader and the moderators; a
  listed world: everyone), a browser going to the page when it has one, and the same 404 for
  unknown, gone or hidden. Later tables (workspaces, listings, releases...) join with theirs.
  Check: `cargo test -p vox-directory --test urn` and `--lib urn`.
- [x] **B6. Age gate** (birth month, 13+ to sign up) and the consent age per EU country. Built:
  `bins/vox-directory/src/gate.rs` (the checks a new account passes: age, then the alpha code,
  inside the transaction that makes it). Behind the site setting `age_gate` (off by default): a
  birth month is asked at sign-up (password, Steam ticket, launcher, and `POST /api/age/hold`
  for Steam and Discord in the browser); under the least age, a missing or odd answer are all
  refused with one message that says nothing about why, and the browser is remembered for a day
  (`vox_gate`) so changing the answer doesn't help. Only the month is kept
  (`accounts.birth_month`); age counts from the month after the birthday month. The least age is
  13 and, per country (from `CF-IPCountry` behind Cloudflare), whatever
  `data/consent_ages.json` lists. **The EU's 13 to 16 are not filled in: the owner checks them
  before the EU opens.** Check: `cargo test -p vox-directory --test age`, `--test social`,
  `bun test` in `apps/site`.
- [x] **B7. Alpha codes**: staff and workspace owners issue them, invite links can carry one,
  per-account quotas. Built: `bins/vox-directory/src/alpha.rs`. With the setting `alpha_gate` on,
  a new account needs a code (password sign-up and the Steam ticket take `alpha` in the body;
  Steam and Discord in the browser hold it with `POST /api/alpha/hold` in a ten-minute cookie);
  it is spent in the same transaction that makes the account. Codes are stored hashed, shown
  once, have uses and an expiry, and no URN. Staff and site admins issue without limit; the
  workspace-owner quota (`alpha_quota_per_month`) counts owners of workspaces that aren't their
  personal one (B9). *Open policy:* anyone can make a workspace, so with the gate on every account
  can issue up to the quota; the owner may want a stricter rule (say a workspace with two members).
  `POST/GET /api/alpha/codes`, `POST /api/alpha/revoke`; `/?alpha=<code>` fills the form; the
  `/admin` page issues. Off by default. Check: `cargo test -p vox-directory --test alpha`,
  `--test social`, `bun test` in `apps/site`.
- [x] **B8. Site roles and settings** (`site_roles`, `site_settings`, `/admin`) and the audit
  log. Built: `bins/vox-directory/src/site.rs` (roles `site_admin`, `staff`, `moderator`; a fixed
  list of typed settings with defaults and bounds, read by features with `setting_bool` and
  `setting_num`; an append-only `audit_log` written in the same transaction as the change);
  `--site-admin <name>` makes the first admins; `GET/PUT /api/admin/settings`,
  `GET /api/admin/audit`, `GET/POST /api/admin/roles`; `/api/me` lists `site_roles`; the page is
  `/admin`. Staff read, site admins change, the last admin can't be removed. Check:
  `cargo test -p vox-directory --test site`, `bun test` in `apps/site`.
- [x] **B9. Workspaces** with composable roles (owner, admin, content manager, builder) and
  `may()`. Built: `bins/vox-directory/src/workspaces.rs`: every account has a personal workspace
  (yours alone); roles are a union and imply nothing (`allows`, `permits`, `may(db, account,
  action, workspace)`), a workspace's maker holds all four so somebody can add the first member,
  an owner who isn't an admin only gives and takes the owner role, and a workspace always keeps one
  owner. A workspace has a URN and the API names it by that; `GET/POST /api/workspaces`, `GET
  /api/workspaces/{urn}`, `POST .../members`, `POST .../members/remove`; member changes go to the
  audit log; the page is `/workspaces`. Alpha-code quotas (B7) count owners of workspaces that
  are not their personal one. **Known gaps:** a member is added without accepting (ADR 0012 lists invites under the admin; the invite-and-accept step comes with Phase C's invites), and the 20-workspaces cap counts such additions. **Left (B9.3, the owner's go-ahead):** folding `world_owners`,
  `world_editors` and structure grants into membership and shares, and sending every handler
  through `may()`. Check: `cargo test -p vox-directory --test workspaces`, `bun test` in
  `apps/site`.

## Phase C onwards

Invites (link and QR, landing page, straight into a live world), the catalogue and releases
(listings, ratings, the content review agent), entitlement plumbing, sessions (launch and join
private copies), and the vox MCP server with creation tools: each becomes its own list here when
phase B is under way. The order and contents are the ADRs'.
