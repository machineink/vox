# ADR 0022: One pack format, with world parts and look parts

- **Status:** accepted and built, except the items under "Not built" (oracle review of draft 1 failed; fixes applied)
- **Date:** 2026-12-17
- **Decider:** the owner
- **Builds on:** [content-packs.md](../design/content-packs.md), [signed-packs.md](../design/signed-packs.md),
  [ADR 0003](0003-lua-triggers.md), [ADR 0013](0013-entitlements-and-sessions.md) and
  [ADR 0014](0014-ratings-and-agentic-moderation.md) (proposed)

## Context

There are three pack systems today, with no shared pipeline.

1. **Resource packs** (`kind: resource`): tiles, ambience, fonts. A local zip unpacked by the
   launcher (`bins/vox-launcher/src/packs.rs`). No directory, no review, no signature. Client only.
2. **Content packs** (`kind: content`): blocks, props, Luau scripts, triggers. Uploaded to the
   directory, approved by a moderator, required by worlds and fetched by the client. A client
   without a required pack refuses to join. Not signed.
3. **Signed packs** ([signed-packs.md](../design/signed-packs.md)): postcard and Ed25519, signed with
   the owner's offline key. The official `vox` and `vox-textures` use it. Its owner decision 1
   already covers characters, models, sounds and fonts.

The wardrobe sits outside all three. `data/wardrobe.json` and the GLBs in `assets/props/wardrobe/`,
and `data/characters.json` with its models, ship with the build. Emotes are clips in each model's
animation graph and ship with the build too. An account stores `Character { model, wear }` in its
token, and it is edited only on the website. The launcher has no wardrobe page.

Facts that shape the choice:

- Other players do not see your hat today. `Joined { player, name, avatar }` carries only
  `proto::Hello { model, nodes }` from the client's own Hello. `wear` never goes on the wire, and the
  server does not check that blob against the token.
- Emotes are streamed as poses, so everyone sees them whether or not they have the clip.
- Blocks, props and scripts change the rules of a world: everyone needs the same copy.
- Tiles, sounds, fonts, hats and clothes change only how things look.
- Emotes look like the second group but everyone sees them, so they need review like the first.

## Decision

1. **`pack.json` schema 2 drops `kind`.** Each file's folder decides its rules. Schema 1 stays
   readable. Old readers refuse schema 2 with a clear message. Community packs go through the
   directory. A signature is optional for them and required for official packs (the owner's offline
   key, not the ADR 0007 release key). Official packs keep the signed postcard format for now.
   Sideloading a local zip stays, for `look/tiles`, `look/ambience` and `look/fonts` only.
2. **World parts**: `blocks.json`, `blocks/`, `props/`, `scripts/`, `triggers.json`. They keep every
   rule of content-packs.md: id ranges, moderator approval, a world may require them, a client
   without them refuses to join. A pack's own block tiles stay in `blocks/tiles/`.
3. **Look parts** live in `look/`: `tiles` (replacements for base tiles only, content-packs.md
   section k), `ambience`, `fonts`, `wardrobe`, `emotes`, `characters`. A world never requires
   them. Look parts in a world-required pack are not turned on by joining.
4. **Wardrobe items and characters**: other players see them only if their client has the part,
   otherwise the default look, never an error. **Emotes** are streamed, so everyone sees them: they
   get pre-approval like world parts, plus caps on clip length and on bone translation and scale.
5. **Worn ids are bound to a hash.** Ids are `<pack id>:<name>`, but a sideloaded pack can claim any
   id. `Character.wear` therefore stores `pack:item` with the approved pack hash. The directory
   refuses ids of unapproved packs and strips them from accounts when a pack is rejected. A client
   draws a pack item only when its installed pack hash matches.
6. **The server sends the look.** The protocol is bumped. The server builds each player's look
   (model and wear) from the verified token and sends it in `Joined`. `Hello.avatar` is no longer
   trusted. The length of `wear` is capped, because it sits in the signed token.
7. **`Catalogue::check` becomes pack-aware.** It accepts an id only if it is built in or in an
   approved pack, allows one item per slot over six slots (hat, face, hand, body, back, neck), and
   caps the list. The website Character page keeps unknown ids on save. Web players see built-in
   items and the default look for the rest, and the UI says so.
8. **Review.** A moderator approves every pack with world parts, emotes, characters or wardrobe
   (content-packs.md section h; AGENTS.md hard constraints: no real people, no trademarked
   characters, no hate symbols). When the ADR 0014 agent ships it decides first and flags go to a
   moderator. Look-only tiles, ambience and fonts need no review, because they can only be
   sideloaded.
9. **Checks on look files.** GLB only, no external uri, an extension allow-list, and caps on
   triangles, nodes, joints, texture size (header-checked), bounds and file size. Characters need
   minimum and maximum bounds and must be opaque (no invisible or camouflaged players in damage
   worlds). Distributed (non-sideloaded) fonts come only from official packs. Sounds use the
   hardened `vox-voice::wav` reader and a duration cap.
10. **Attachment data ships in the pack**: parent joint (`Head`, `LowerArm_R`, `Torso`, ...), offset
    and scale per item, with no reliance on the hard-coded rules in `wardrobe.rs`. Packs carry head
    fit data for their models; none means `DEFAULT_FIT`. Emote clips are animation GLBs on a named
    rig, merged into the model's animation graph (a new merge step). The rig and the clip count come
    from the game's real rig, not from the avatar manual.
11. **Launcher.** Packs becomes **Collections**: install, update, remove, per-profile on/off, and
    featured seasonal collections through an optional, display-only `season` field. A new
    **Wardrobe** page shows the character, the installed look parts and what is worn, and saves to
    the account.
12. **Migration.** Schema 1 resource packs read as look parts and stay sideloadable. Schema 1 content
    packs are unchanged. The built-in wardrobe becomes the official signed pack `vox-wardrobe`. The
    first new pack is `vox-christmas`.

## Considered

- A third kind, `cosmetic`. Rejected: a Christmas pack with a tree block becomes two packs, and
  there are four systems instead of three.
- Folding everything into the old resource kind. Rejected: it loosens the rules for world parts.
- Merging all three pipelines at once. Too large; the narrower step above was adopted.
- Recoloured body textures for clothes. Rejected: they need a skin system. Attached parts match
  hats.

## Consequences

`pack.json`, `vox_dist::pack` (kind required, schema other than 1 refused today), the directory's
checks, the wire, the launcher, the site and the game all change and must ship together. Block id
ranges are untouched. Remote players render only what their client has, except emotes. A rejected
pack's items disappear from accounts.

Follow-ups: unify the signed manifest and `pack.json` (the owner's call: not now); "fetch what you
see" for web players; pricing and entitlements later (ADR 0013).

## As built

Build steps 1 to 5 are in this change, and step 6's first pack:

- `vox_dist::pack` reads schema 2; `vox_dist::look` checks GLBs and the small JSON files.
- The directory approves a pack's hash, binds worn ids to it, strips them if it is rejected, and
  lists approved look packs at `/api/collections`.
- Protocol 21: the server builds each player's `Look` from the verified token and sends it in `Joined`.
- The client draws a pack's items only when it has that exact hash, and merges pack emotes into the
  character's animations.
- The launcher's Packs tab is Collections (install from the directory) and a Wardrobe tab edits the
  account's character. The website's Character page keeps ids it does not know.
- `source/packs/vox-christmas/` (built by `tools/assets/build_collections.py`).

Not built:

- **`vox-wardrobe`** (the built-in wardrobe as an official pack). Hats of the built-in set are placed
  from each character's head fit (`data/head_fit.json`), which pack items do not use yet; moving
  them needs that fit in the pack format.
- **Signing and approval of `vox-christmas`.** The folder is unsigned and unapproved. The owner
  uploads it to the directory and approves its hash.
- Playing a pack emote from the emote wheel on the website's player (web players have no packs).

Found by the independent review and not fixed here (each is a follow-up):

- A collection the directory later rejects stays installed in the launcher, and its emotes keep
  playing; issued tokens (a day) still carry stripped ids until they expire.
- Updating a collection leaves `wear` naming the old hash; nothing moves it to the new one.
- The website and the launcher can send a kept pack id and a new pick for the same slot, and the
  directory answers 400.
- Remote players' pack characters use the default head fit.
- Fonts from community collections are not refused yet (decision 9); ambience length is read from
  the WAV header, not the hardened reader; emote channels match bones by name only.
- A mixed pack (world and look parts) a world requires is fetched whole but its look parts are not
  turned on by joining; that rule is not implemented, only not reachable.
