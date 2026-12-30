---
type: Crate
id: vox-oauth
title: vox-oauth
description: Checks the OAuth 2.1 access tokens vox.directory issues (EdDSA JWTs) against its JWKS, with no I/O and no clock, for the APIs the tokens are meant for.
tags:
  - crate
  - oauth
  - auth
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/src/lib.rs#L1-L31"
    title: Acceptance rules and limits
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/src/lib.rs#L95-L137"
    title: Reading the JWKS
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/src/lib.rs#L179-L272"
    title: Header rules and the check
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/auth.rs#L55-L71"
    title: The MCP server's use
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth/introspect.rs#L85-L125"
    title: The directory's introspection
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/Cargo.toml
    title: Dependencies
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L18"
    title: The game's tokens and tickets
links:
  - rel: derived-from
    to: adr-0015-oauth-authorization-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: supports
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-oauth` is the check an API ("resource server") runs on a vox.directory access token. It fetches nothing and reads no clock: the caller passes the key set and the time, so it also builds for WebAssembly.[^s1] It depends on no other Vox crate.[^s6]

## A token is accepted only when

- The header says `alg` EdDSA and `typ` at+jwt, names a `kid` in the JWKS, and has no other member. A header with `jku`, `jwk`, `x5u` or `crit` is refused before any key is looked up.[^s1][^s3]
- The signature verifies strictly. It is checked before the claims are read.[^s3]
- `iss` is the directory, `aud` is this API and `sub` is present.[^s3]
- `exp` has not passed and `iat` is not in the future, each with 60 s leeway.[^s1][^s3]
- It carries the required scope, if one is asked for. A scope failure is the one refusal answered 403; the rest are 401.[^s1][^s3]

## Limits

A token is at most 8 KiB. A JWKS is at most 64 KiB and 16 keys, with `kid` at most 64 bytes.[^s1] Only Ed25519 signing keys are kept. Weak keys and a repeated `kid` refuse the whole document.[^s2]

## Who uses it

The [MCP server](../programs/vox-mcp.md) checks each request's bearer token with it.[^s4] The [directory](../programs/vox-directory.md) uses it for token introspection.[^s5]

It is not the game's sign-in: launch tokens and tickets are a separate format in [vox-core](vox-core.md), see [launch tokens and tickets](../protocols/launch-tokens-and-tickets.md).[^s7]

[^s1]: [Acceptance rules and limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/src/lib.rs#L1-L31)
[^s2]: [Reading the JWKS](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/src/lib.rs#L95-L137)
[^s3]: [Header rules and the check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/src/lib.rs#L179-L272)
[^s4]: [The MCP server's use](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/auth.rs#L55-L71)
[^s5]: [The directory's introspection](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth/introspect.rs#L85-L125)
[^s6]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/Cargo.toml)
[^s7]: [The game's tokens and tickets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L18)

## Related

- implements: [ADR 0015: An OAuth 2.1 authorization server](../decisions/adr-0015-oauth-authorization-server.md)
- supports: [OAuth 2.1 server](../protocols/oauth-server.md)
- part-of: [Vox](../project/vox.md)
