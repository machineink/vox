---
type: Playbook
id: add-an-avatar
title: Add an avatar
description: "Add an animal or creature avatar with the new-avatar skill: build it in build_animals.py, render and check both sheets, open an avatar pull request, and have it reviewed."
tags:
  - playbook
  - avatar
  - assets
  - review
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.agents/skills/new-avatar/SKILL.md#L11-L58"
    title: Design and build
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.agents/skills/new-avatar/SKILL.md#L59-L75"
    title: Rest of the pipeline
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.agents/skills/new-avatar/SKILL.md#L76-L88"
    title: Check and open the pull request
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L22-L34"
    title: Ways to start
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L53-L61"
    title: What complete means
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L76-L102"
    title: The bots
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L86-L95"
    title: data JSON is in the official pack
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1768-L1788"
    title: Test that the pack matches the tree
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L1682-L1698"
    title: The list of avatars built
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.agents/skills/new-avatar/SKILL.md
    title: The whole skill, which has no signing step
links:
  - rel: relates-to
    to: avatar-model
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: media-tools
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: publish-the-official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: github-actions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Ways to start

- In Pi: `/new-avatar <description or issue number>`.
- By hand: follow `.agents/skills/new-avatar/SKILL.md`.
- From an issue: a maintainer adds `avatar-go` and the bot builds it.[^s4][^s6]

Original designs only: no real people, no trademarked characters, no likenesses.[^s1][^s4]

# Steps

1. Pick an id, name, colours, 3 to 5 poses and up to 3 props.[^s1]
2. Add the function in `tools/assets/build_animals.py` (copy `capybara()`), add it to the lists in `main()`, and run `python3 tools/assets/build_animals.py <id>`. Every pose changes the face.[^s1] If it is not in the list, the command builds nothing and says nothing.[^s9]
3. Render: `cd tools/review && npm ci && cd -`, then `node tools/review/render_sheet.mjs <id>`. Fix until faces and props read.[^s1]
4. Run the rest of the pipeline (surfaces, catalogue, portraits, wardrobe fit). Keep only the new avatar's changes.[^s2]
5. Render the in-game sheet with `tools/review/ingame.py`, then add the manual row and counts.[^s2]
6. `python3 tools/review/avatar_pr.py check <id>` must print `<id>: ok`.[^s3]
7. Commit, push, write the body with `avatar_pr.py body`, and open a draft pull request labelled `avatar`.[^s3]

# It worked if

The model is under 8 MB with the 124 shared clips plus 1 to 25 of its own, and the portrait, both sheets and data entries exist. The review bot marks the pull request ready and asks the owner.[^s5][^s6]

# Watch out

`data/characters.json` and other `data/*.json` files are in the signed official pack, and a test compares them with the tree. Expect that test to fail until the owner signs the pack again ([publish the pack](publish-the-official-pack.md)). The skill does not mention this.[^s7][^s8][^s10]

[^s1]: [Design and build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.agents/skills/new-avatar/SKILL.md#L11-L58)
[^s2]: [Rest of the pipeline](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.agents/skills/new-avatar/SKILL.md#L59-L75)
[^s3]: [Check and open the pull request](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.agents/skills/new-avatar/SKILL.md#L76-L88)
[^s4]: [Ways to start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L22-L34)
[^s5]: [What complete means](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L53-L61)
[^s6]: [The bots](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L76-L102)
[^s7]: [data JSON is in the official pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L86-L95)
[^s8]: [Test that the pack matches the tree](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1768-L1788)
[^s9]: [The list of avatars built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L1682-L1698)
[^s10]: [The whole skill, which has no signing step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.agents/skills/new-avatar/SKILL.md)

## Related

- relates-to: [Avatar model (glTF rig)](../formats/avatar-model.md)
- relates-to: [Media and asset tools](../technologies/media-tools.md)
- relates-to: [Publish the official pack](publish-the-official-pack.md)
- relates-to: [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md)
- relates-to: [GitHub Actions](../technologies/github-actions.md)
