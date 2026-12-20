---
type: Fact
title: "The Product Family: vox.pet First, Then vox.haus, vox.fail and vox.directory"
description: "The owner's 2026-12-05 framing: the first launch is vox.pet, one creature you keep and care for, browser and phone first (confirmed), which feeds people on to vox.haus and beyond; vox.fail is the worlds and vox.directory the accounts. vox.haus is still undefined."
tags: [project, products, vox-pet, vox-haus, vox-fail, vox-directory, launch, open-questions]
generated: { by: agent/mcp, at: "2026-12-20T03:04:04Z" }
status: draft
stale_after: 2027-01-05
---

# The Product Family

## What the owner said (2026-12-05)
"Consider first launch of game/application here is vox.pet, but these will feed as a mechanism for people to eventually play in vox.haus, etc."

Asked the same day whether vox.pet is "one creature you keep and care for, browser and phone first", the owner answered: "Yes, that's it".

## What the owner said (2026-12-19)
Asking for an engine audit: "This is going to be an action (top-down, or orbit camera) morpg except more like a MUD with ability to create your own areas/shops/quests/etc." How this relates to vox.pet, vox.haus and vox.fail was not said; do not infer it. The audit judged against it is `status/engine-rendering-audit-2026-12-19`.

## What is known
| Name | What it is | Source |
| --- | --- | --- |
| vox.pet | The first launch: one creature you keep and care for, in the browser and on phones first | the owner, 2026-12-05 |
| vox.haus | Where vox.pet's people go next | the owner's words only |
| vox.fail | The shared voxel worlds (Limbo, the planet `home`, islands, sea, orbit); live | the repository |
| vox.directory | Accounts and content platform for every product; proposed | ADRs 0009-0017, `decisions/vox-directory-platform` |
| Vox Avatar | The desktop streaming app | `project/vox-avatar-features` |

## Not known (ask the owner; do not invent)
- What vox.haus is: the 2026-12-05 audit **assumed** a home you build round the creature. Not confirmed.
- Whether each product is a separate client or a mode of `vox-client`, and what carries over between them.
- How vox.pet relates to the decision that the first agent release is animals (recorded 2026-12-05 in the main checkout's knowledge base, with `docs/design/animals.md`; not on the branch this was written on).

## What follows for vox.pet
The audit lists what it lacks, in blocking order (a creature entity, a four-legged body, a touch loop, lasting state, phone reach, its own clip set), and suggests one renderer at three bounds (a room, a house, a world) with the creature as a URN resource that travels between products; see `status/project-audit-2026-12-05`.

# Related Concepts
- [Engine and Rendering Audit (2026-12-19)](../status/engine-rendering-audit-2026-12-19.md): The audit against the top-down MORPG direction; epic vox-p2k.
- [Decision (proposed): vox.directory as the Platform (ADRs 0009-0017)](../decisions/vox-directory-platform.md): The shared account and content platform.
- [Project Audit (2026-12-05): A Week On, the Look, and What vox.pet Needs](../status/project-audit-2026-12-05.md): The audit that lists what vox.pet lacks; its follow-ups are epic vox-21n, for after release 0.5.0.
- [Decision (proposed): The Engine Is the Product, Realms Own Play, Planets of Earth Size](../decisions/engine-realms-and-planet-scale.md): 2026-12-19: the project is an engine; vox.fail is one realm.
