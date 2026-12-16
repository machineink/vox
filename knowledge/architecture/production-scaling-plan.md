---
type: Design
title: "Plan (proposed): Scaling vox.fail in Production"
description: "Four steps in order (cap and protect, fix the pose fan-out in software, right-size the container, split services), with Cloudflare's prices and the three production-specific load problems found; nothing built or measured."
tags: [architecture, design, proposed, scaling, cloudflare, operations, networking, costs]
generated: { by: agent/mcp, at: "2026-12-16T07:42:00Z" }
status: draft
stale_after: 2027-01-28
---

# Plan (proposed): Scaling vox.fail in Production

Proposed 2026-11-28. Read from the code and arithmetic; nothing here is built, measured or load-tested. Work: epic `vox-6iq.5` (15 beads), plus `vox-6iq.1.16` to `.1.18`, `.1.9` and `.1.10`.

## The order, and why
Software first, then a bigger container, then splitting services. The limit is traffic that grows with the square of the player count (`status/player-capacity-estimate`); a bigger container barely moves that, and fixing it first keeps the bill small.

## Three production-specific problems (read from code)
- **The front page is a load source.** Every eligible visitor calls `/api/worlds`, which the Worker passes to the container uncached, then opens a watcher socket to the first world (`apps/site/src/components/LiveWorld.tsx`). That wakes the container, holds it awake while the tab is open, and sends the visitor every pose. A watcher with no view gets everything; the cap is 200 a world. This contradicts the hosting design's "browsing vox.fail never wakes the container".
- **Every message crosses a JavaScript relay.** World sockets are relayed message by message through the Durable Object (`apps/edge/src/container.ts:110-111`): about 27,000 messages a second at 30 players, through one isolate.
- **Sign-ins compete with the worlds.** Argon2 runs four at a time (`HASHING_AT_ONCE`, `bins/vox-directory/src/lib.rs:74`) on the same quarter of a vCPU as every world thread.

## Step 1: cap and protect (configuration, about a day)
- `--max-players 24` and `--max-watchers 20` in `deploy/docker/host.args` (the defaults are 100 and 200), so a world refuses rather than degrades. `vox-6iq.5.1`.
- The front page's live view becomes opt-in or connects only when a world has players; the Worker answers `/api/worlds` from a 60 s cache and never starts the container for it. `vox-6iq.5.2`.
- Password hashing concurrency as a flag, one at a time in production. `vox-6iq.5.3`.

## Step 2: fix the fan-out (software, the largest gain)
- Poses by interest: only to players within view, thinned with distance. `vox-6iq.1.16`.
- A still player sends one pose a second, not 30. `vox-6iq.5.5`.
- One frame a tick per recipient holding all its poses, so messages through the relay grow with players, not their square. `vox-6iq.5.6`.
- Watchers with no view get a default one. `vox-6iq.5.7`.
- A world pose rate of 15 a second with interpolation, kept only if it looks right; the avatar app's shows stay at 30. `vox-6iq.5.8`.
- One chunk-stream budget per world shared by the players joining (each has 1 MB/s today). `vox-6iq.5.9`.
- The bot load test before and after, and the caps set from it. `vox-6iq.1.17`, `.1.18`.

Expected together: a world from 25 to 40 players to 150 to 300 on a full core. An estimate.

## Step 3: right-size the container
A busy world thread wants a whole core; today everything shares a quarter of one (`instance: "basic"`, `apps/edge/src/container.ts:152`). Cloudflare's list (pricing page dated 2026-11-13); the hourly figure is our arithmetic, awake with the CPU fully used:

| Instance | vCPU | Memory | Cost an hour |
|---|---|---|---|
| basic (today) | 1/4 | 1 GiB | $0.03 |
| standard-1 | 1/2 | 4 GiB | $0.07 |
| standard-2 | 1 | 6 GiB | $0.13 |
| standard-3 | 2 | 8 GiB | $0.22 |
| standard-4 | 4 | 12 GiB | $0.40 |

Rates: $0.0000025 a GiB-second of memory (billed while awake), $0.000020 a vCPU-second (billed when used), egress $0.025 a GB after 1 TB a month in North America and Europe. Durable Objects: $0.15 a million requests, incoming WebSocket messages counted 20 to 1, outgoing free.

- Recommendation: standard-2 once more than about ten players at once is usual. The owner decides, with the load test and per-world numbers. `vox-6iq.5.11`.
- Egress is the larger cost as built: 30 players send about 22 GB an hour, so the included terabyte lasts about 45 hours, then about $0.55 an hour. Step 2 cuts this several times over.

## Step 4: split when one container is not enough
- The directory in its own small container, so sign-ins never stall worlds and it wakes fast. `vox-6iq.5.12`.
- Worlds in shards: a Durable Object and container per group of worlds. A container tops out at 4 vCPU, about three busy worlds. `vox-6iq.5.13`.
- What has to change: worlds reach the directory over an internal authenticated route, not localhost (`/api/world/*` stays refused from outside); a Litestream prefix per shard; neighbouring worlds on different hosts need the gateway links of `docs/design/gateway.md` (`vox-7jh.6`). Portal tickets already work across hosts.
- Escape hatch: a world busy for hours every day belongs on a plain server with dedicated cores and bundled egress; the systemd units and Helm chart are still in `deploy/`. `vox-6iq.5.14`.

## Cost and alternatives (added after the owner said cost is the constraint)
Steps 3 and 4 are where the money goes; the cheaper path is to stop after step 2 and, when the small container is no longer enough, move the worlds to a flat-price server. Decision bead `vox-6iq.5.15`; the container-size, directory-split, shard and dedicated-server beads (`vox-6iq.5.11` to `.5.14`) now wait on it.

Prices read from the providers' pages on 2026-11-28; the Cloudflare monthly figures are our arithmetic and include the $5 plan.

| Option | A month | Outbound data |
|---|---|---|
| Cloudflare basic, awake all month | about $24 | 1 TB included, then $25 a TB |
| Cloudflare standard-2, awake and busy all month | about $97 | same |
| Hetzner shared server | from EUR 5.49 | bundled; allowance not confirmed |
| Hetzner dedicated-vCPU server | from EUR 36.99 | same |
| Fly.io shared 2 vCPU, 2 GB | $13.39 | $0.02 a GB |
| Oracle ARM (A1), 2 cores and 12 GB | free | first 10 TB free, then $0.0085 a GB (North America, Europe, UK); $0.025 APAC, Japan, South America; $0.05 Middle East, Africa; inbound free |
| Oracle ARM (A1), 4 cores and 24 GB | about $27 (at $0.01 an OCPU-hour, $0.0015 a GB-hour, after the free part) | same |
| A machine the owner has, behind a tunnel | electricity | the uplink |

- **Stay small on Cloudflare:** only the software steps; about $5 to $25 a month for a few dozen players at once.
- **A flat-price server behind a Cloudflare Tunnel**, the site still on Cloudflare: the systemd units, tunnel config, image and Helm chart are still in `deploy/`. No per-message relay, no sleep-when-idle, Litestream to R2 kept as backup. The tunnel's terms were not confirmed. `vox-6iq.5.16`.
- **Oracle's free ARM instance:** may be reclaimed after a week idle, and needs an ARM build not yet tried. `vox-6iq.5.17`.
- **Owner-hosted worlds:** the only path where cost does not grow with players; needs a credential per host in place of the shared world secret, and the token audience. `vox-6iq.5.18`.
- **Pose fan-out at the Durable Object:** outgoing messages there are not billed; contradicts `docs/design/gateway.md`; a spike. `vox-6iq.5.19`.
- **Peer-to-peer poses and voice:** rejected (addresses exposed, moves unchecked, relay costs return). `vox-6iq.5.20`.
- **A billing notification and a monthly cost note.** `vox-6iq.5.21`.

## Alongside
Per-world numbers (players, watchers, bytes out, tick time) on the host's page and in the log, and health routes: without them there is no telling which step is needed next. `vox-6iq.5.10`, `.1.9`, `.1.10`.

Related: `status/player-capacity-estimate`, `architecture/deployment`, `status/project-audit-2026-11-28`.

# Related Concepts
- [Decision: Promote the Prepared Socket, Warm Neighbour Tiles, Resume Tokens, and Shards by Tile Region](../decisions/seamless-crossings-and-shards.md): Step 4 (split services/shards) built as VOX_SHARDS by tile region, 2026-12-16
