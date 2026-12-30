---
type: Decision
id: authority-is-not-transferable
title: Authority cannot be sent
description: Authority, the shared currency, is earned and spent but cannot be sent to another player. Only per-world currencies can be traded.
tags:
  - economy
  - game-design
  - directory
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/authority-not-transferable.md
    title: "Old note: the inferred reason and the risk"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L16"
    title: The currencies and what they do
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L42-L67"
    title: Costs, earning rates and caps
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L290-L320"
    title: Sending refuses AUTH
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1050-L1093"
    title: Issuing a world currency
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L294-L302"
    title: Operator grants
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L224-L224"
    title: The `admin grant` command
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L383-L383"
    title: The send route
links:
  - rel: relates-to
    to: economy-and-authority
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-authority
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-world-secret-can-mint
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Authority (`AUTH`) is the one currency every world shares. A player earns it and spends it on feats. `POST /api/send` refuses it: "authority can't be sent: it's earned".[^s2][^s4][^s8]

# Why

The source records no reason from the owner. The older note infers one: a rate-capped currency that cannot move resists farming and selling, and keeps the price of land and portals tied to playing.[^s1]

# Today

| Way to get it | Amount |
| --- | --- |
| New account | 25 |
| Playing | 1 per 10 active minutes or per 200 net blocks placed, at most 60 a day |
| Winning a raid | 15, paid at most twice a day[^s3] |

Operators can also grant it from the command line.[^s3][^s6][^s7]

| Feat | Cost |
| --- | --- |
| Claim a plot | 20 |
| Open a portal | 30 |
| Issue a world currency | 100 |
| Start a raid | 10[^s3] |

Trade happens in world currencies. An owner of the world's workspace can issue one per world, with a supply fixed at issue and all minted to them. Those can be sent.[^s2][^s5]

World servers report play, and the directory trusts them, so a holder of the world secret could create authority with false reports (see [the risk](../risks/risk-world-secret-can-mint.md)).[^s1][^s2]

[^s1]: [Old note: the inferred reason and the risk](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/authority-not-transferable.md)
[^s2]: [The currencies and what they do](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L16)
[^s3]: [Costs, earning rates and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L42-L67)
[^s4]: [Sending refuses AUTH](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L290-L320)
[^s5]: [Issuing a world currency](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1050-L1093)
[^s6]: [Operator grants](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L294-L302)
[^s7]: [The `admin grant` command](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L224-L224)
[^s8]: [The send route](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L383-L383)

## Related

- relates-to: [Authority, currencies and the ledger](../game/economy-and-authority.md)
- relates-to: [Authority](../terms/term-authority.md)
- part-of: [vox-directory](../programs/vox-directory.md)
- relates-to: [A holder of the world secret can mint Authority](../risks/risk-world-secret-can-mint.md)
