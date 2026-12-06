# ADR 0019: First-party sites sign in through vox.directory with session clients

- **Status:** proposed (built in pull request #129; takes effect when the issuer moves, B1c)
- **Date:** 2026-12-06
- **Decider:** the owner
- **Amends:** [0009](0009-vox-directory.md) (says how "vox.fail signs in through it" works) and
  [0015](0015-oauth-authorization-server.md) (adds a client kind that gets no tokens)

## Context

ADR 0009 makes vox.directory the home of every account and has vox.fail sign in through it.
ADR 0015 makes vox.directory an OAuth 2.1 authorization server whose issuer is
`https://vox.directory`. Today both hosts are one Worker and one container, and the issuer is
still `https://vox.fail`, because the vox.directory domain is not routed yet. Apps (the first is
vox.pet) name the issuer, so it should move before more apps depend on it. But the moment it
moves, vox.fail's own pages need a way to sign in that isn't a form on vox.fail.

Constraints:

- vox.fail and vox.directory are different sites. No cookie can be shared between them (no
  common parent domain), and third-party cookies can't be relied on.
- vox.fail's pages talk to `/api/...` on their own host with the `vox_session` cookie, and the
  game client's tokens come from those calls. Changing every call to bearer tokens is a rewrite.
- Login CSRF: nobody may be able to sign a visitor into vox.fail as an account the visitor
  didn't choose.

## Decision

1. **A session client.** A registered client may say `"session": true`. It is first-party only
   (operators register it in `VOX_OAUTH_CLIENTS`), its redirect URIs must be web pages, and it may
   list no scopes. It authorizes like any client (PKCE S256, exact redirect, `state`, `iss` in the
   answer) but names **no resource**; a resource is refused with `invalid_target`.
2. **A code buys a cookie, not tokens.** Its code is refused at `/api/oauth/token`
   (`unauthorized_client`). The site's return page posts code, `client_id`, `redirect_uri` and
   `code_verifier` to `POST /api/oauth/session` on its own host, and gets `204` with a host-only
   `vox_session` cookie (`HttpOnly`, `SameSite=Lax`, `Secure` in production). Other apps' codes
   are refused there. The code checks (used once, a replay revokes, expiry, owner, redirect,
   verifier) are one function for both endpoints (`spend_code` in `oauth.rs`).
3. **Only from the site's own page.** `/api/oauth/session` refuses a request whose `Origin`
   isn't the redirect URI's origin (403). A code traded anywhere else could sign someone in as
   another account. The same rate limit as the token endpoint applies.
4. **The site finds out where to sign in from the directory.** `/api/me` and `/api/worlds`
   list each session client's authorize URL, id and redirect as `sign_in_through`; the edge
   Worker carries the list in its signed-out `/api/me` answer. A page whose origin is one
   entry's redirect and **not** its issuer shows one "Sign in to Vox" button instead of the form
   (`apps/site/src/features/oauth/through.ts`); `/signed-in` checks `state` and `iss` and trades
   the code. On the directory's own host the usual form stays. Session clients' scopes stay out
   of `scopes_supported`.
5. **Two hosts, two sessions.** Signing in on vox.fail leaves a session on vox.directory too (the
   visitor signed in there first). Signing out of one doesn't sign out the other. Account
   settings that need the directory (linking Steam or Discord, the apps page) live on
   vox.directory's pages.
6. **The move happens in three steps** (tasks B1a, B1b, B1c in
   [vox-directory-build.md](../design/vox-directory-build.md)): the Worker answers on
   vox.directory; vox.fail can sign in through it (this record; inert while vox.fail is the
   issuer); then one release switches `--public-url` (and so the issuer, Steam's realm and
   Discord's redirect) to `https://vox.directory`, with `vox-fail` registered as a session client
   with the redirect `https://vox.fail/signed-in`, and every app that names the issuer switching
   in the same window.

## Alternatives considered

- **vox.fail as an ordinary OAuth client with tokens.** Its pages would call the API with bearer
  tokens kept in the page. Every call and the game client's token flow would change, and tokens
  in page script are easier to steal than an HttpOnly cookie. Rejected.
- **A shared cookie.** Impossible across two registrable domains.
- **vox.fail proxies the directory's session.** The directory would trust a header from the
  Worker naming the account. One more secret path, and nothing a code exchange doesn't already
  give. Rejected.
- **Keep the issuer on vox.fail.** Every app would then depend on the game's domain for
  accounts, which is what ADR 0009 moves away from.

## Consequences

- Nothing changes for visitors until B1c: while the issuer is vox.fail, no page sees an issuer
  on another origin, so the form stays.
- At B1c every app's sessions end once (their tokens name the old issuer), and Steam and Discord
  must send people back to vox.directory (Discord's redirect is registered in its developer
  portal; Steam's realm follows `--public-url`).
- vox.fail's Sign in with Steam and Discord, and linking them, go through vox.directory after
  B1c; the link buttons on vox.fail's home page must point there (task in the plan).
- Self-hosters with one host change nothing: with no session client registered, `sign_in_through`
  is empty and the form shows.
