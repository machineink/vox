---
type: Decision
title: "Decision: The Client's Reconnect and Hello Rules (G1, 2026-12-06)"
description: "After the 2026-12-06 playtest's 'say hello first' death loop: link statuses are never held behind a pack load, only View then Hello or Watch may reach a fresh socket, a retryable Bye redials with a capped backoff, a world that never says Ready is rejoined or left, and the server logs why a socket ended without a Hello."
tags: [decision, vox-world, vox-link, vox-server, reconnect, playtest, g1]
generated: { by: agent/mcp, at: "2026-12-07T01:46:58Z" }
status: stable
---

# The client's reconnect and Hello rules

Owner's playtest, 2026-12-06 (Windows 11, 9800X3D, RTX 5080, vox.fail 0.5.2): going back through a portal the second time ended in "say hello first" and a reconnect loop that only sometimes recovered; respawns froze. Diagnosis (opus oracle, sonnet architect): during a Join or Base pack load the client held the link's `Connected` status with the data, so its Hello missed the server's 10 s (`HELLO_WITHIN`); `greeted` was per client, so a Pose queued before the main thread saw `Reconnecting` could reach the new socket first; and vox-link's thread ended on any Bye while the client kept the dead link. Built on branch `g1/unblock-and-observe` (PR #132), epic `vox-hdn`.

## Rules
1. **Statuses are never held.** While packs load only `Data` waits (`receive.rs` `holds`), except `Closed`, which waits behind the held Bye so a final reason is never overtaken. A lost socket's held data and load are let go.
2. **Hello first, per socket.** vox-link's `Dial::opening` gates a fresh socket (default unchanged for other dials). The world dial and the browser link let a `View` through, then open on `Hello` or `Watch`; anything else is dropped (`client/link.rs` `first_on_socket`).
3. **A Bye or a closed link is handled.** vox-link and the browser link end with a `Closed` status. `say hello first` and `the world is closing` are retryable: redial after 1, 2, 4, 8, 16 s, then `Lost the world: <why>`. Every other Bye (joined again elsewhere, version, full, witnesses, sign-in) is final and shown (`bye_is_final`). Ready resets the count. Respawn on a dead link rejoins (not during a refused crossing).
4. **Never frozen without a Ready.** 30 s connected with no Ready and no pack load: rejoin through the redial cap, or, welcomed after a portal, turn back like a refused world. A pause of more than 5 s between checks restarts the wait.
5. **Move corrections are said.** `ToClient::Correct` is logged with the distance and noticed at most every 5 s, not after a death or an asked respawn (the message has no reason at protocol 18; a script teleport still reads as a refusal).
6. **The server says why.** `connection.rs` logs `[conn N] no hello: timeout|closed|undecodable|first=<Variant> after <ms> ms`, and sends no Bye to a closed socket.

## Not yet
The session state machine (`client/session.rs`, typed link events) replaces these patches in G2 (epic `vox-wn9`); these rules' tests become its event table. The local witness `tools/witness/portal-return.witness` passes but runs without signed packs, so the pack-load path is only unit-tested.

## Related

- [The 2026-12-06 playtest's plan](playtest-2026-12-06-plan.md): the goals these rules came out of.
- [Support bundles](support-bundles.md): where the session record with these events goes.
- [Streaming by view, as built](streaming-by-view-as-built.md): the View that may precede the Hello.
