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
- [x] **A4. Deploy it.** The clients file and the resource on vox.fail (and vox.directory once its
  domain is up): `deploy/` args and secrets, the container's start. Check: `curl
  https://vox.fail/.well-known/oauth-authorization-server` answers the issuer.
  Wired: the directory reads `VOX_OAUTH_CLIENTS` and `VOX_OAUTH_RESOURCES` when the flags are
  absent, and the Worker, `cloudflare-setup.sh`, `directory.env` and the Helm chart pass them as
  secrets. Live on vox.fail since release 0.5.2 (issuer `https://vox.fail` until B1c).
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
  - [x] **B1a.** The Worker answers on vox.directory too (route, DNS, setup script). The owner
    confirmed vox.directory is a zone in vox.fail's account. Built: the route in
    `apps/edge/wrangler.jsonc`, the zone's settings and placeholder record in
    `deploy/cloudflare-setup.sh`. Live after the setup script and the next release, once the CI
    token has Workers Routes Write and Zone Read on vox.directory.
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
  request and sends nothing. The mailer is Cloudflare Email Service (the owner's choice, 2026-12-08:
  `--mail-cloudflare <account id>`, `VOX_MAIL_FROM`, `VOX_MAIL_TOKEN`; deploy/README.md, "Email"), or
  the operators' own (`--mail-webhook <url>` with `VOX_MAIL_TOKEN`, https or loopback http);
  `--mail-log` for local play; none: 503. With the
  setting `require_verified_email` on (off by default), playing (launch tokens), inviting
  (friends, crews) and publishing (structures: make, copy, version, public; packs) need a verified address; asking is the same for every address (the code goes out in the background), and a code, not the ADR's link, is the proof. `GET /api/email`,
  `POST /api/email`, `POST /api/email/verify`; the home page has the form. *Still the owner's:*
  onboarding the sending domain in Email Sending and setting the three secrets, and taking
  an address from Google or Apple when they vouch for it (B3). Check: `cargo test -p vox-directory
  --test email`, `bun test` in `apps/site`.
- [ ] **B3. Google, Apple and passkey sign-in**, linked to one account as identities; password
  sign-in retired with the vox.fail data wipe. Built so far (B3.1, `identities.rs`): linking
  while signed in refuses an identity that belongs to another account (never merged, the session
  is kept), `GET /api/identities`, and `POST /api/identities/unlink`, which refuses the last way
  in (an identity, a passkey or a password) and is audited; the home page lists and unlinks.
  Passkeys built (B3.2, `passkeys.rs`, webauthn-rs 0.6, the owner's choice 2026-12-09): off
  unless `--passkey-rp <host>` / `VOX_PASSKEY_RP`; added while signed in (at most 16, named,
  audited; a credential registered to anyone is refused), signed in with no name (discoverable
  credentials naming the account by a random handle, `passkey_users`; the handle and the
  credential must lead to the same account; the counter must go up), the ceremony's state kept
  server-side for five minutes and used once, removed unless it is the last way in. The home page
  has "Sign in with a passkey" and a Passkeys list (`features/home/Passkeys.tsx`, `webauthn.ts`).
  *Still the owner's:* the relying party id, set once for good (recommended vox.directory, when
  sign-in moves there with B1c; deploy/README.md, "Passkeys"), Google and Apple (OpenID Connect:
  their developer accounts and credentials, and a dependency that verifies RS256 id tokens), and
  retiring passwords (the data wipe). Check: `cargo test -p vox-directory --test social --test
  passkeys`, `bun test` in `apps/site`.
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
  are not their personal one. **Known gaps:** a member is added without accepting (ADR 0012 lists invites under the admin; the invite-and-accept step comes with Phase C's invites), and the 20-workspaces cap counts such additions. **B9.3 (worlds, the owner's go-ahead 2026-12-08):** a world
  belongs to a workspace (`world_workspaces`, `bins/vox-directory/src/editors.rs`): its builders
  edit, its admins share it (`world_shares`), its owners move it (`POST /api/worlds/workspace`)
  and issue its currency, all through `may()`; `world_owners` and `world_editors` were folded in
  once (an owner's world to their personal workspace, editors to shares; the old tables kept,
  unread). Check: `cargo test -p vox-directory --test editors`. **B9.3b (structures):** a
  structure belongs to a workspace (`structure_workspaces`, `structures.rs`): any member uses it,
  its builders save versions, its admins share it with named accounts (the grants, as before), its
  content managers open it to everyone (use or copy), its owners delete it and move it (`POST
  /api/structures/workspace`, an owner of both, audited); it is made in the maker's personal
  workspace or one named where they may upload, and a copy goes to the copier's personal one; the
  old owners were folded in once (`structures.owner` stays, as who made it). Check: `cargo test
  -p vox-directory --test structures`. Check: `cargo test -p vox-directory --test workspaces`, `bun test` in
  `apps/site`.

## Phase C: invites, catalogue, sessions, and the MCP server

The decisions are ADRs 0009, 0012, 0013, 0014, 0015 (section 6) and 0017. Build in this order:
the data first (C1, C2, C3), then what people press (C4, C5), then the agents' doors (C6, C7).
Every new resource gets a URN in the transaction that makes it (B5), every change of rights goes to
the audit log (B8), and every check goes through `may()` (B9), which grows entitlements (C1) and
ratings (C2) here. Each task is one pull request with `cargo test -p vox-directory --test <its
file>` and, where it has a page, `bun test` in `apps/site`.

- [x] **C1. Entitlements** (ADR 0013). `bins/vox-directory/src/entitlements.rs`: `entitlements`
  (holder: account or workspace URN, grant such as `world.launch`, optional scope URN, source
  `free`/`admin`/`promo`, starts, ends) and the free defaults as data: while the site setting
  `free_content` is on (default on), every account holds launch and join on every live listing.
  `may()` asks `holds(db, account, grant, scope)` for launch and join from the first day. Reserve
  `products` (empty) and the fork grant `world.fork`; nothing sells. Admin grants and revokes
  (`/api/admin/entitlements`), audited. Check: `--test entitlements` (a free default, an admin
  grant with an end, a revoked one, the setting off refusing). Built: `entitlements.rs`; the
  settings `free_content` (on) and `free_sessions` (1); `Directory::holds` and
  `sessions_allowed`, which C4 calls on launch and join; a workspace's grants hold for its
  members; `GET /api/me/entitlements[?grant=&scope=]` (what the account holds, and whether it
  holds one grant, for a page's Play button); `GET/POST /api/admin/entitlements` and
  `POST /api/admin/entitlements/revoke`. Grants have URNs and are revoked, never deleted.
- [x] **C2. Listings and ratings** (ADR 0012, 0014). `listings` (URN, workspace, kind `world`,
  `pack` or `structure`, title, summary, visibility `internal`/`private`/`public`, rating
  `everyone`/`13_plus`/`16_plus`/`18_plus`, descriptors, featured, shares for `private`).
  Content managers make and change them; the rating comes from a questionnaire (the answers are
  kept, the rating derived). `may(view)` hides a listing above the viewer's age (from
  `birth_month`, B6; signed out sees `everyone` only) and 18+ from everyone until age
  verification exists (locked, not deleted). `GET /api/listings` (browse, by kind, featured
  first), `GET/POST /api/workspaces/{urn}/listings`. Check: `--test listings` (each visibility,
  each rating against each age, 18+ locked, a builder refused). Built: `listings.rs`, tables
  `listings` and `listing_shares` (holders are user or crew URNs). The questionnaire (`Answers`:
  violence none/mild/realistic/graphic, scary none/mild/intense, crude humour, user chat,
  user-made content, scripts, all required) gives the rating through `rate` (a first cut for the
  owner to tune: realistic violence or intense scares 16+, graphic violence 18+, mild scares or
  crude humour 13+; chat, user-made content and scripts are descriptors only), raised by an
  optional `at_least`. An account with no birth month counts as 13 (the youngest who may sign
  up). Members always see their workspace's listings, 18+ included (marked `locked`); browsing
  shows public listings and private ones shared with you. Featuring is site curation (`POST
  /api/admin/listings/feature`, site admins and staff), not a workspace's. Also `GET/POST
  /api/listings/{urn}`, `POST /api/listings/{urn}/shares {name | crew, share}`, and the URN
  card. No page yet.
- [x] **C3. Releases** (ADR 0012, 0013). `releases` (URN, listing, number, the content's hash: a
  world snapshot from `vox-format`, a signed pack's hash or a structure version; rating and
  descriptors as released, state `draft`/`in_review`/`live`/`held`/`withdrawn`, by whom, when;
  reserved `forked_from` and `fork_policy`). A content manager releases alone; a release is
  immutable once live; a world's rating is at least its packs' highest. Until the review agent
  (C6) exists, `in_review` goes live at once unless the setting `hold_releases` is on, then to the
  moderators' queue. Check: `--test releases` (numbering, immutability, the rating floor, the
  hold setting, a non-content-manager refused). Built: `releases.rs`. Content by kind: a world's
  snapshot hash (32 hex digits) and the packs it names, an approved pack a workspace member
  uploaded (64), or a version of one of the workspace's structures (32). Numbers are per listing
  and never reused. Drafts change; anything submitted is frozen (also by a table trigger). Rated at
  submit: the listing's rating raised to the highest live release of each named pack, with their
  descriptors; a pack with no live release adds nothing. `hold_releases` (off) keeps submissions
  `in_review` for site admins, staff and moderators: `GET /api/admin/releases[?state=held]`,
  `POST /api/admin/releases/review {release, live}` (live, or held, a live one too). Content
  managers withdraw. Others see live releases within their age, never 18+. Routes: `GET/POST
  /api/listings/{urn}/releases`, `GET/POST /api/releases/{urn}`, `.../submit`, `.../withdraw`,
  and the URN card.
- [ ] **C4. Sessions: launch and join** (ADR 0013). `world_sessions` generalises `instances`:
  launching a live world release makes a private copy on vox-host (the raid instance path:
  `POST /api/host/instance` from the release's snapshot), with visibility `crew`, `friends` or
  `invite`, a capacity, an owner, and an end when empty. `POST /api/sessions` (launch: `may`
  launch, `sessions.concurrent`), `POST /api/sessions/{urn}/join` (visibility, capacity, `may`
  join, then the single-use ticket worlds already take), `GET /api/sessions` (mine and my
  friends'). Raid parties' dungeons move onto it with their portals unchanged. Check: `--test
  sessions` and the existing raid tests.
  - [x] **C4a. Pinned releases and sessions on vox-host** (owner, 2026-12-10: a release's snapshot
    comes from the source world's store on the same host; R2 later). `vox-format`:
    `Snapshots::with_root` and `copy_to`. `vox-server`: `Config::start_from`, a restore before
    anyone is let in. `vox-host --releases <folder>`: `POST /api/host/release {world, root?}` copies
    the world's snapshot into `<releases>/<world>/`, never pruned, and answers its root (the
    release's content); `POST /api/host/instance {id, world, release, minutes, players?}` starts a
    session configured as that world, in memory, restored from the pin (release.rs). Built:
    `--test release`. Production runs `--no-snapshots` on a disk that is gone at each restart, so
    pins there wait on R2.
  - [x] **C4b. Sessions in the directory** (`sessions.rs`). `POST /api/releases/{urn}/pin {world}`:
    a content manager pins a world the listing's workspace owns (B9.3's `world_workspaces`) to a
    world draft; the host's root becomes its content (`release_pins`). `POST /api/sessions {release,
    visibility?, crew?, capacity?}` (live, visible, `world.launch`, under `sessions.concurrent`; the
    host is asked to pin again, then makes it), `POST /api/sessions/{urn}/join` (owner, friends or
    crew by visibility, `world.join`, the release still visible: a single-use ticket; a session the
    host let go is over), `GET /api/sessions`. A session's world is a known world. vox-server's
    `tickets_only` keeps a session to tickets, its players starting at the spawn. Built: `--test
    sessions`.
  - [ ] **C4c. Raid parties' dungeons onto sessions**, their portals unchanged (needs `game.rs` to
    shrink first: it is at the file budget).
- [ ] **C5. Invites: link, QR, landing, straight into a live world** (ADR 0009, 0012).
  `invites` (token stored hashed, kind `workspace`, `crew` or `session`, target URN, inviter,
  uses, expiry, an optional alpha code from the inviter's quota, B7). `POST /api/invites`,
  `GET /api/invites/{token}` (what the landing page shows: who, to what, nothing private),
  `POST /api/invites/{token}/accept`. A workspace member is added by accepting, closing B9's gap;
  a crew invite replaces `crew_invites`' direct path; a session invite accepts and joins in one
  step (C4's ticket). Pages: `/i/<token>` (sign in or sign up with the carried code, then accept)
  and a QR beside each invite link (a small QR encoder in `apps/site`, chosen in its pull
  request). Rate-limited per account; revocable; audited. Check: `--test invites`, `bun test`.
  - [x] **C5a. The directory's API** (`invites.rs`): `POST /api/invites {kind, target, uses?,
    days?, alpha?}` (the link once: `/i/<token>`, `?alpha=<code>` when it carries one; 1 to 100
    uses, 1 to 30 days, a session's link ends with it; 50 open links each), `GET /api/invites`
    (yours, without links), `POST /api/invites/revoke {id}` (spends its alpha code too),
    `GET /api/invites/{token}` (signed out: kind, name, inviter, expiry; a session's world named
    only by a public listing's title), `POST /api/invites/{token}/accept` (a use spent once per
    person; the inviter's right checked again; a session's answer carries the ticket). Inviting a
    crew by name stays beside it. Built: `--test invites`, `--test sessions`.
  - [x] **C5b. The pages** (`apps/site`): `/i/<token>` (`features/invite`: who invites you to
    what, sign in or up with the carried code, accept; a sign-in with Steam or Discord comes back
    to it; a session's invite asks for a character first, then plays it), a link maker with its
    QR code on a workspace's page (admins) and each crew's card (`components/InviteLink.tsx`), and
    `/play?session=<urn>` (joined with a ticket asked for once the client has loaded). The QR
    encoder is the site's own (`src/qr/qr.ts`: byte mode, level M, versions 1 to 10), every
    version and mask read back by zxing-cpp when written. The edge Worker serves `/i/<token>` the
    invite page. Built: `bun test` (site and edge). `/sessions` (`features/sessions`): the sessions
    you may join (a session's title is its listing's), each of yours with its invite link, and the
    world listings you may launch from their newest live release, invite-only or for friends.
- [x] **C6. The content review agent's queue** (ADR 0014). The directory side only: `reviews`
  (release or pack, checklist version, findings with confidence and evidence, route
  `clean`/`flagged`/`failed`), an agent role that reads `in_review` items and writes findings
  through the same checked API, and the moderators' queue page (`/review`, from the mock-ups)
  where a moderator decides, with reasons, and each decision is kept as a test case for the
  checklist. The agent itself (the model provider, its EU data processing agreement, the
  checklists' text) is the owner's. Check: `--test reviews`, `bun test`. Built: `reviews.rs`, the
  site role `review_agent` (granted at `/admin`), `GET /api/reviews/queue` (releases in review
  with their listing's claims, and pending packs) and `POST /api/reviews {item, checklist, route,
  findings}` (findings bounded: rule, says, confidence 0 to 1, evidence of kind position, asset,
  script or screenshot). A clean release goes live, a failed one is held with the findings as its
  reasons, a flagged one waits; for packs the review is kept and approval stays with the
  moderators. Moderators now give a reason with every decision (`POST
  /api/admin/releases/review {release, live, reason}`), kept with the agent's last review as a
  case (`GET /api/admin/review-cases`, nobody named). Members of the workspace see the latest
  review and decision on their releases. The page is `/review` (`features/review`); there were
  no mock-ups in the repository, so it follows the admin page.
- [ ] **C7. The vox MCP server** (ADR 0015 section 6, ADR 0017). A resource server, not part of
  the directory: `bins/vox-mcp` (Streamable HTTP), checking tokens with `vox-oauth` and
  introspection (A7), publishing RFC 9728 metadata, answering scope challenges, never passing
  tokens on. Its resource URL joins `VOX_OAUTH_RESOURCES`. In steps:
  - [x] **C7a.** Read tools: who am I, my workspaces, browse listings, my sessions. Built:
    `bins/vox-mcp` (Streamable HTTP, JSON answers, no sessions; MCP 2026-07-28 with
    `server/discover`, and `initialize` for older clients), its RFC 9728 metadata at
    `/.well-known/oauth-protected-resource[/mcp]`, 401 and 403 `insufficient_scope` challenges,
    and three read-only tools: `whoami` (`vox:profile`), `my_workspaces`
    (`vox:workspaces.read`) and `browse_listings` (`vox:listings.read`). It checks each token
    with `vox-oauth` and reads through the directory's `POST /api/oauth/reads/{me,workspaces,listings}`
    (`oauth/reads.rs`): its own introspection secret as the bearer and the person's token in the
    form, so the token goes back only to its issuer, which checks its sign-in is live and its
    scope before answering for that account (the same listings `GET /api/listings` shows them).
    "My sessions" waits on C4. Not yet deployed: the container, the edge route and the secret
    come with B1c. Check: `cargo test -p vox-mcp` (a client signing in against a local
    directory) and `cargo test -p vox-directory --test oauth_reads`.
  - [ ] **C7b.** Creation tools for builders (ADR 0017): a working copy from a template release,
    structures from recipes (`vox-graph`, `vox-art`), props, Luau triggers, a pack, a preview
    render; scopes `vox:content.write` and `vox:content.release`, per workspace, with `may()`.
    AI-made content carries the `ai_assisted` descriptor and its tool provenance.
  - [ ] **C7c.** The preview as an MCP App, then listing as a Claude connector and a ChatGPT app.
  Third-party clients wait for A11. Check: its own tests, and an MCP client signing in against a
  local directory.

Not in phase C: forking (`world.fork`), payments and stores, linking an AI provider (ADR 0017
step 2), community moderators, Postgres (ADR 0016).
