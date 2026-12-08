# OAuth server conformance run (A8), 2026-12-07

Status: partly run. This reports what was checked against which requirement, what could not be
run here, and what the run found. It is bead `vox-vdir.12` (task A8 in
[vox-directory-build.md](vox-directory-build.md)); the server is
[`bins/vox-directory/src/oauth.rs`](../../bins/vox-directory/src/oauth.rs) and `cimd.rs`
([ADR 0015](../decisions/0015-oauth-authorization-server.md)).

## What was not run, and why

| Planned | Result |
| --- | --- |
| The OpenID Foundation's conformance suite (the OAuth 2 / FAPI-style plans that apply) | **Not run.** The suite is a hosted service (or a Java stack with a browser driver) that needs the server reachable from the internet with a registered test client. This environment has neither; vox.directory is not live yet either (B1). Left for the A11 review window. |
| The same scripted suite against Cloudflare's `workers-oauth-provider` as an oracle | **Not run.** It needs a Workers runtime (wrangler/miniflare) and its own client registration. The cases below are written as plain HTTP expectations (they are the integration tests), so they can be pointed at the oracle later. |

So this is **our own scripted suite**: every case below is an integration test that runs against
the real HTTP server (`cargo test -p vox-directory --test oauth --test cimd`) or a unit test.
It is evidence for the review, not a certification (ADR 0015 item 5: there is none for plain
OAuth 2.1).

## Cases run (all pass)

`oauth` = `bins/vox-directory/tests/oauth.rs`, `cimd` = `tests/cimd.rs`, `lib` = unit tests.

### Discovery and keys (RFC 8414, RFC 7517)

| Case | Test |
| --- | --- |
| Metadata names issuer, endpoints, `code` only, `S256` only, `none` client auth, `iss` parameter supported | `oauth::metadata_and_key` |
| Metadata 404s until the server is configured | `oauth::off_until_set` |
| JWKS lists the OKP/Ed25519 key, which is not the player-token key | `oauth::metadata_and_key` |
| Several keys listed; old tokens pass until their key leaves; the first signs | `oauth::keys_rotate_and_old_tokens_pass_until_their_key_leaves`, `oauth::signing_key_lists` |
| `client_id_metadata_document_supported` is true only when third-party apps are on | `cimd::cimd_is_advertised_only_when_on` |

### Authorization endpoint (RFC 6749 4.1, RFC 7636, RFC 9207, RFC 8707, RFC 9700)

| Case | Test |
| --- | --- |
| Code with PKCE S256; `state` and `iss` come back | `oauth::code_for_tokens` |
| Unknown client or unregistered/empty/duplicated `redirect_uri`: shown to the person, never redirected (RFC 6749 4.1.2.1) | `oauth::bad_requests` |
| `response_type=token`, `plain` PKCE, missing/short challenge, unknown scope, missing/other/two resources: error redirected to the app with `error` | `oauth::bad_requests` |
| Native app private-use scheme redirect; no `scope` gives the client's scopes | `oauth::native_apps_and_no_scope` |
| Signed-out browser goes to the sign-in page with the same query; `prompt=none` gives `login_required` | `oauth::signed_out_browsers_go_to_the_sign_in_page` |
| Third party: consent first; `prompt=none` gives `consent_required`; deny gives `access_denied` | `cimd::cimd_a_third_party_asks_first_then_signs_in`, `cimd::cimd_no_is_access_denied_and_remembers_nothing` |
| A scope beyond what third parties may ask for is `invalid_scope` | `cimd::cimd_scopes_are_cut_to_what_third_parties_may_ask_for` |

### Token endpoint (RFC 6749 4.1.3, 6, 5; RFC 9068; RFC 9700 4.4, 4.14)

| Case | Test |
| --- | --- |
| Code for access + refresh token; JWT header `at+jwt`/`EdDSA`/`kid`; claims `iss`, `sub` (a URN, never the name), `aud` = the resource, `client_id`, `scope`, `iat`/`exp` (10 min), `jti` | `oauth::code_for_tokens` |
| An API checks it with `vox-oauth`: scope, audience, expiry (with leeway), tampering | `oauth::code_for_tokens` |
| Same account, same `sub`; new `jti` each time | `oauth::code_for_tokens` |
| Code used once; reuse revokes what it made; wrong client, redirect, verifier, expired, unknown code | `oauth::codes_are_checked_and_used_once` |
| Refresh tokens rotate; reuse of a spent one revokes the family | `oauth::refresh_tokens_rotate_and_reuse_revokes` |
| Refresh may narrow the scope, never widen it | `oauth::refresh_scope_only_narrows` |
| Form encoding only, repeated parameters refused, unknown grant, rate limiting | `oauth::bad_requests`, `lib::scopes_and_pairs` |
| **Answers (and errors) carry `Cache-Control: no-store` and `Pragma: no-cache`** (RFC 6749 5.1) | `oauth::token_answers_are_never_cached` (**found and fixed by this run**) |
| Third-party client id works at the token endpoint only for codes it was given; the endpoint fetches no document | `cimd::cimd_the_token_endpoint_fetches_nothing_and_checks_the_code_owner` |

### Revocation, CORS, sessions

| Case | Test |
| --- | --- |
| Revoking a refresh token ends its family; unknown tokens get the same answer (RFC 7009) | `oauth::revoking_signs_the_app_out` |
| CORS only for registered redirect origins (and, for third parties, origins of documents read lately); preflight | `oauth::browser_apps_may_read_the_answers`, `cimd::cimd_a_browser_app_may_read_the_token_answers_once_its_document_is_read` |
| Session clients: no tokens, no resource, trade only from their own page (login CSRF), kept apart from tokens | `oauth::a_site_signs_in_for_a_session`, `a_site_code_only_trades_from_its_own_page`, `sessions_and_tokens_stay_apart` |
| Apps page lists and signs out apps (refresh tokens, codes, consent) | `oauth::the_apps_page_lists_and_signs_out_apps`, `cimd::cimd_a_third_party_is_listed_and_signed_out_of` |

### Client ID Metadata Documents and SSRF (MCP authorization, 2026-07-28)

| Case | Test |
| --- | --- |
| Document read, cached, checked; wrong `client_id`, client secret, secret auth method, bad grants/response types, bad name, bad redirects all refused; errors never repeat remote text | `lib::cimd::tests::*`, `cimd::cimd_addresses_and_documents_that_are_refused` |
| Not fetched: http, userinfo, query, fragment, `..`, non-normalised ids, over 256 characters | `lib::cimd::tests::client_ids_that_are_not_fetched` |
| Not connected to: loopback, private, link-local (incl. the cloud metadata address), CGNAT, IPv6 forms, IPv4-mapped, 6to4/Teredo, a name that resolves inward | `lib::cimd::tests::inward_addresses_are_refused_after_dns`, `vox_core::netguard` tests, `cimd::cimd_addresses_and_documents_that_are_refused` |
| No redirect followed, 5 KiB, 5 s, JSON only, status 200 only | `lib::cimd::tests::bad_answers_are_refused` |
| Consent is per account and app, and tied to where the app sends the person | `cimd::cimd_consent_is_tied_to_where_the_app_sends_you` |

## Not covered, for the review (A11)

- **Introspection (RFC 7662)** is not built (A7, waits for the owner's decision on its
  endpoint protection), so `introspection_endpoint` is not advertised.
- **DNS rebinding between the address check and the connect** is closed by connecting to the
  checked addresses only (`resolve_to_addrs`), covered by reading the code and the unit tests of
  the check, but not by a test with a hostile resolver.
- **Dynamic client registration** is out by design (ADR 0015 item 2). **OpenID Connect** is not
  offered (no `id_token`, no `openid` scope).
- **Load and abuse limits** (per-address and per-account counters) are exercised only by the
  tests of the counters themselves.
- Nothing here has been run against a client library from outside this repository.
