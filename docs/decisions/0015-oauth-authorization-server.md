# ADR 0015: An OAuth 2.1 authorization server inside vox-directory

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner

## Context

Machine Ink's apps (the first is a first-party app on web, iOS and Android), MCP clients and MCP
Apps need to act for a vox account. The [MCP authorization
spec](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization) (2026-07-28)
asks for OAuth 2.1 with Client ID Metadata Documents, resource indicators and protected resource
metadata.

## Decision

1. **vox.directory is an OAuth 2.1 authorization server** (issuer `https://vox.directory`):
   authorization code with PKCE (S256) only, exact redirect URIs, RFC 8414 metadata, RFC 9207
   `iss`, RFC 8707 resource indicators binding each token to one resource, revocation (RFC 7009)
   and introspection (RFC 7662). OpenID Connect is not needed and can be layered on later.
2. **Clients** are identified by Client ID Metadata Documents (an https URL), fetched with SSRF
   guards, or pre-registered for first-party apps. Dynamic client registration is left out; the
   spec deprecates it. Native apps use the system browser (RFC 8252).
3. **Tokens**: short JWT access tokens (10 minutes) whose `sub` is the user's URN; refresh tokens
   rotate on every use and are revoked as a family on reuse. Scopes are an upper bound;
   every call still runs `may()`.
4. **Built in Rust inside vox-directory**, sharing accounts, URNs, `may()` and the database.
   Cloudflare's [workers-oauth-provider](https://github.com/cloudflare/workers-oauth-provider/)
   is the reference design and a test oracle, not a dependency.
5. **Assurance** without a certification (there is none for plain OAuth 2.1): vetted JOSE and
   crypto crates only, the relevant OpenID conformance tests, a shared test suite run against
   both servers, and an external security review before third-party clients are admitted.
6. **A vox MCP server** publishes RFC 9728 metadata, answers scope challenges, and never passes
   a user's token on.

## Considered

- **workers-oauth-provider in production.** Fits the MCP profile, but keeps state in Workers KV
  and runs only on Workers, against ADR 0016.
- **A separate certified server (Ory Hydra).** Certified for OpenID Connect, not for what we
  need; adds a service and needs Postgres early.

## Consequences

- An authorization server is security-critical code we own; the review is a release gate.
- Signing keys live in the platform's secret store and rotate.
