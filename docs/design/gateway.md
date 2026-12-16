# Design: the gateway

- **Status:** superseded in part (2026-12-16). The per-player gateway described in the first
  draft (2026-11-28, vox-7jh.6) is **not built**. What replaced its aims is in
  [crossings-and-shards.md](crossings-and-shards.md).
- **Implements:** [ADR 0005](../decisions/0005-traversing-servers.md) step 3 (a gateway holds each
  player's one connection when worlds span hosts): not done.
- **Builds on:** [ADR 0004](../decisions/0004-seamless-transitions.md) (make before break);
  [cloudflare-hosting.md](cloudflare-hosting.md) (the edge Worker, the Durable Object, the containers).

## What was built instead

The gateway was to give one socket across crossings and one socket across hosts. The first aim is
met without a gateway, and the second is deferred:

1. **A crossing promotes the prepared watcher socket.** The client keeps the socket it opened to
   the next world ahead of the crossing and sends `ToServer::Promote` on it, with the ticket, rather
   than reconnecting. Protocol 20 (crossings-and-shards.md, section 4).
2. **A world's resume token** lets a player whose socket dropped redial the same world and start
   where they were (`vox-core::resume`; protocol 20; section 5).
3. **Worlds are sharded across containers** by tile region. The Worker sends `/w/<id>/…` to the
   Durable Object of `shard_of(id)`, and each shard's host holds only its own tiles (section 6).
   A border between two shards is **unlinked**: no neighbour link, so no edits or ghosts cross it.
   Links through the container's outbound intercept are a follow-up (bead vox-b9h.26).

For the details, measurements and the Cloudflare spike, read
[crossings-and-shards.md](crossings-and-shards.md).

## What a gateway would still add

One socket across hosts: a player would not reconnect when a world moves to another host. This is
not needed now, because a crossing is promoted on its prepared socket and shards share one Worker.
It would come back with gateway links between hosts (ADR 0005 step 3), which need TLS or a session
key derived from the handshake before they carry player traffic.
