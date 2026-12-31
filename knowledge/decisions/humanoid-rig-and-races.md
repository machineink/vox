---
type: Decision
id: humanoid-rig-and-races
title: One humanoid rig, many bodies, all the MUD races
description: All characters share a rig of fifteen joints and are marked humanoid. Thirty folk of SMAUG and other MUDs are in, on bodies of seven proportions, as looks only.
tags:
  - animation
  - characters
  - rig
  - races
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T18:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/docs/design/humanoids.md"
    title: "Humanoids: the design"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/tools/assets/humanoid/body.py"
    title: "The rig and the solver"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/tools/assets/humanoid/carry.py"
    title: "How the first rig is carried over"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/tools/assets/humanoid/curves.py"
    title: "120 poses a second"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/crates/vox-dist/src/look.rs"
    title: "The rig a pack is checked against"
  - id: s6
    resource: "https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/crates/vox-core/src/wire.rs"
    title: "Protocol 23"
  - id: s93
    resource: "https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/docs/design/humanoids.md"
    title: The humanoid rig as built
links:
  - rel: relates-to
    to: character-catalogue
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T12:00:00Z
  - rel: relates-to
    to: social-emotes
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T12:00:00Z
  - rel: relates-to
    to: protocol-may-change-in-alpha
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T12:00:00Z
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T12:00:00Z
  - rel: relates-to
    to: official-pack
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T12:00:00Z
x-vox-state: built
---

# Decision

On 2026-12-31 the owner asked for a fuller rig, for humanoid characters to be marked as such, and for all the races of SMAUG and other MUDs, both to play and to meet. He settled that:

- a race is a look, with no strengths or weaknesses;[^s1]
- everyone who plays keeps the same 1.8 m body for walking and being hit;[^s1]
- characters keep the plain block look for now. A finer, bump-mapped look was tried and is on the branch `fine-models`.[^s1]

# How it works

- Fifteen joints: the first ten, and a chest, two hands and two feet. No fingers.[^s1][^s2]
- Bodies and older clips are still written for ten joints. A last step cuts and carries them over.[^s3]
- Clips are smoothed to 120 poses a second, keeping only the keys a straight line would miss.[^s4]
- `data/body_fit.json` lists who is humanoid and which cut of clothes fits.[^s1]
- The protocol went to 23, because a pose names parts by number.[^s6]
- A pack character or emote made for the first rig is refused with a reason.[^s5]
- Only race names are used, and names known from one book, game or film are replaced.[^s1]

# State

Built: 71 characters, of whom 30 are the MUDs' folk, on seven bodies. Shared clips, social emotes and clothes are fitted to each body. Not begun: centaurs, dragons and insect folk, which need rigs of their own.[^s93]

[^s1]: [Humanoids: the design](https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/docs/design/humanoids.md)
[^s2]: [The rig and the solver](https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/tools/assets/humanoid/body.py)
[^s3]: [How the first rig is carried over](https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/tools/assets/humanoid/carry.py)
[^s4]: [120 poses a second](https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/tools/assets/humanoid/curves.py)
[^s5]: [The rig a pack is checked against](https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/crates/vox-dist/src/look.rs)
[^s6]: [Protocol 23](https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/crates/vox-core/src/wire.rs)
[^s93]: [The humanoid rig as built](https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/docs/design/humanoids.md)

## Related

- relates-to: [Characters](../content/character-catalogue.md)
- relates-to: [Social emotes named after SMAUG's socials](social-emotes.md)
- relates-to: [The protocol may change while Vox is in alpha](protocol-may-change-in-alpha.md)
- relates-to: [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md)
- relates-to: [The official pack (vox)](../content/official-pack.md)
