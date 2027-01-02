# Design: signed signed packs

Status: **built** · 2026-12-01, built on the branch released as 0.4.0 · `vox_core::signed_pack`, the
`vox-pack` tool, packs in the world server and the client (protocol 17), the signed official packs
(`data/packs/vox.signed` version 16 and `data/packs/vox-textures.signed` version 3, re-signed in 0.10.3 with the crops' materials), the edge's `/packs/<hash>`
and the Steam depots are in. The browser's block tiles and materials (PNGs) are in the official pack,
fetched by hash; the page's copy stays as the fallback. A pack may carry `circuits.json` and `reactions.json` for its own blocks (below). What is left out: uploading a signed pack to R2 is
the owner's step (`deploy/README.md`, "Signed packs"); one texture index per world (section 12). The
text below is the design as it was written, with its phases. A lead turns each step into a bead for
`vox-writer` (see [AGENTS.md](../../AGENTS.md), "Models and subagents"). Every step below is sized
as one bead: at most eight files to read, a few to change, one acceptance command.

Related: [block-catalogue.md](block-catalogue.md) (its phase P3 is the first pack built on this),
[world-network.md](world-network.md) (worlds, portals, tickets),
[cloudflare-hosting.md](cloudflare-hosting.md) (the edge and R2),
[world-format.md](world-format.md) (zones and snapshots: a different thing, see section 4),
[props.md](props.md) (props), [verify-downloads](../help/verify-downloads.md) (how releases are
signed today).

## Summary

Today a world's art and data are whatever is in the client build and on the site: block tiles,
`data/blocks.json`, props, models, sounds, fonts. A world cannot name different art, and a new
block texture set would have to ship in a release.

A **signed pack** is a bundle of data files with a signed manifest. Every asset set is a pack:
block textures and block definitions, shapes, reaction rows, props, characters and models,
sounds, fonts and UI images. A world lists the packs it uses, apart from the packs themselves. The
files can be hosted anywhere, because the client checks every file against a hash in the signed
manifest before it decodes a byte.

Three rules hold the design together:

1. **Data only.** A pack never carries a shader, WASM, a script or anything that runs. Shaders stay
   in the client build.
2. **Signed by a key the directory approves.** The official vox.fail key is built into the client
   and the server. Other publishers are on a list the directory serves.
3. **Hosts are untrusted.** A file's hash, not where it came from, says whether it is good.

## 1. Status and owner decisions

These are fixed. Do not reopen them in a bead; ask the lead.

1. Packs cover **all** assets: block textures and block definitions (`blocks.json`-like data),
   shapes, reaction rows, props, characters and models, sounds, fonts and UI images.
2. Packs are **data only**: never shaders, WASM, scripts or anything executable. **Amended by
   the owner, 2026-12-05:** Luau scripts may ship as a new kind `script`, run only by world
   servers and only in worlds that opt in per pack; clients never fetch them. Not built yet; see
   [ai-navigation.md](ai-navigation.md), section 7, and [ADR 0018](../decisions/0018-agent-brains-as-data.md).
3. **Publishers:** only keys the directory approves. The official vox.fail publisher key is built
   into the client and the server. The directory publishes the approved keys and a revocation list.
   A key is replaced by a successor statement signed with the old key.
4. **Pinning:** a world accepts newer versions of a pack from the same publisher by default (a
   minimum version), with an optional exact pin by manifest hash.
5. **The official signing key lives offline** on the owner's machine, in a key file outside the
   repository, never in CI. The owner runs `vox-pack sign`. CI only verifies.

Choices made while drafting (the lead's recommendations, adopted): the manifest is postcard
(section 3); hashes are 32 bytes (section 3); the pack list reaches the client in `Welcome`, as
protocol 15 (section 6); a pack's names are namespaced (section 7). Numbers marked **proposed**
are my starting points, not measurements.

## 2. What a pack holds

A pack has a **name** (lowercase letters, digits and `-`, 1 to 32 characters; proposed), a
**version** (a `u32` that only goes up), and entries. Each entry is a file with a logical path
inside the pack (`textures/colour.256.bc.ktx2`, `models/dog.glb`) and a **kind**. The kinds are a
closed list in version 1:

| Kind | What it is | Examples today |
| --- | --- | --- |
| `blocks` | block definitions, the shape of `data/blocks.json` | `data/blocks.json` |
| `shapes` | block shape families (block-catalogue section 7) | not built |
| `reactions` | reaction rows (block-catalogue section 9; a pack's own blocks, section 7) | `data/reactions.json` |
| `circuits` | circuit parts (block-catalogue section 8; a pack's own blocks, section 7). Appended last: a pack that carries one needs a build that knows the kind (an older one refuses the manifest) | `data/circuits.json` |
| `materials` | the material index and table (block-catalogue section 5) | not built |
| `texture` | one texture array file, per size and format | not built |
| `prop` | a prop blob or the prop catalogue | `data/props/` |
| `model` | a character or object model | `assets/models/*.glb` |
| `sound` | a sound or an ambience loop | `assets/sounds/` |
| `font` | a font and its licence | `assets/fonts/` |
| `image` | a UI image | `assets/ui/` |
| `data` | other JSON data (wardrobe, head fits, biomes) | `data/wardrobe.json` |

A manifest naming a kind the verifier does not know **fails verification**. That is the point of
"data only": a new kind needs a new client, and an old client refuses what it cannot handle
instead of guessing. No kind runs: every entry goes only to a decoder the client already has
(the PNG and KTX2 readers, the glTF loader, the sound decoder, the JSON readers). Shaders
(`assets/shaders/`), `wasm` and script files are never packed; `vox-pack build` refuses them by
path and by format tag.

An entry also has a **format** tag (1 to 16 bytes of `a-z 0-9 -`, `pack::MAX_FORMAT_BYTES`: `json`, `png`, `glb`, `ktx2-bc`, `ktx2-astc`,
`ktx2-etc2`, `ktx2-raw`; proposed names; a texture array's tag is `ktx2-` and the format name of
block-catalogue section 4, while its file name carries the bare name, as in
`textures/colour.256.bc.ktx2`), a **px** (the texture size, 0 for anything else), its
**length** in bytes and its **hash**. A client fetches only the entries it uses: a desktop at 512
px asks for the 512 `bc` arrays and nothing else (section 9), and no models, sounds, images or
props, which it does not read from a pack (`USED_KINDS`). It fetches every manifest first, in list
order, then the files of the pack needing the fewest bytes first, so the textures are not held
behind a bigger pack (0.10.3). The block texture pack (block
catalogue P3) is the first with many entries of one kind that differ by `px` and `format`.

Paths are checked by the verifier: 1 to 128 bytes (proposed), only `a-z 0-9 . _ - /`, no empty
part, no part that is `.` or `..`, no part that ends in `.`, no part whose text before its first
`.` is a Windows device name (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`), no
leading or trailing `/`. The last two rules are for Windows clients: the desktop cache is by hash,
but a path must stay safe if one is ever written to disk there. Entries are sorted by path with no
duplicates.

## 3. The manifest, its signature and its id

**Encoding: postcard.** `vox-core` already encodes tokens, tickets and the wire protocol with it
(`crates/vox-core/src/auth.rs`, `wire.rs`). A struct has one byte form, with no key order, no
whitespace and no number formatting to argue about, which is what a signature needs. The decoder
re-encodes what it read and refuses the manifest unless the bytes are identical (this also
refuses trailing bytes, unsorted entries and padded numbers). JSON would need a canonical form
written and tested first. Postcard is not readable, so `vox-pack list` prints a manifest as text.
The first field is `format: u8` (1); a changed layout is `format` 2 and a new domain tag.

```text
Manifest {
  format: u8,                    // 1
  name: String,
  version: u32,                  // only goes up
  publisher: [u8; 32],           // Ed25519 public key
  depends: Vec<Depend>,          // { name, publisher, min_version }
  entries: Vec<Entry>,           // sorted by path
  mirrors: Vec<String>,          // optional base URLs, a hint
}
Entry { path: String, kind: Kind, format: String, px: u16, len: u64, hash: [u8; 32] }
```

**Signature.** The signed file is `body || signature`: the manifest's postcard bytes, then 64
bytes. The signature is Ed25519 over `b"vox-pack-v1\0" || body`, by the publisher's key. The
domain prefix works as `TICKET_DOMAIN` does for tickets (`auth.rs`): a signature made for one
purpose never verifies for another. The publisher key must also never be the directory's token
key; the domain is a second guard, not the first.

Pack code checks with `verify_strict`, which refuses small-order keys and non-canonical
signatures; `auth.rs` uses the plain `verify` for tickets, which is not enough for a file a
stranger signs. The order is fixed: check the total size against the cap, split off the last 64
bytes, decode the body (a bounded parse that only builds values) to read the publisher key, ask
whether that key is trusted, verify the signature, and only then re-encode and compare. No field
but the publisher key is used before the signature passes, and `verify` takes the trust check
as an argument, so a caller cannot forget it. A key is written as 64 **lower-case** hex characters
everywhere (levels, `Welcome`, lists); upper case is refused, so a pin or a key is the same string
in every place.

**Pack id.** `BLAKE3(body || signature)`, 32 bytes, written as 64 hex characters. The id names one
exact signed manifest, so it is the value a world pins to.

**Why 32-byte hashes.** `vox-format`'s `Hash` cuts BLAKE3 to 16 bytes (`crates/vox-format/src/store.rs`)
for blobs we write ourselves into our own store. That is enough to name them, but a pack's hashes
are what a signature promises about files from a host we do not trust, by a publisher who may
build both files. 16 bytes leave a 2^64 collision search, and a publisher could prepare two files
with one hash and swap them after approval. 32 bytes keep collisions out of reach, and match the
128-bit security of the signature. The pack code uses its own `[u8; 32]` types in `vox-core`
(`vox-format` depends on `vox-core`, not the other way round), and the two never mix.

**Caps (all proposed).** Manifest body at most 1 MiB (the signed file is that plus its 64-byte
signature; `pack::MAX_BODY_BYTES`); at most 4096 entries (the block texture
pack has about 80: 4 sizes, 4 formats, 5 maps); path at most 128 bytes; one file at most 256 MiB
(the 1024 px BC7 colour array is about 200 MiB: 1 byte a pixel, a third more for mips, about 150
layers; block-catalogue section 5); the entries of one pack add up to at most 4 GiB, summed with
`checked_add`; at most 4 `mirrors`, each at most 256 bytes; at most 8 `depends`. The total is an
estimate from block-catalogue section 4's figure of about 3 bytes a pixel over the five maps: with
about 150 layers, a third more for mips and four sizes, one compressed format comes to roughly
840 MB and the three (`bc`, `astc`, `etc2`) to about 2.5 GB, before the `raw` arrays. The build of
the texture pack (block-catalogue step P3.1) gives the real figures and step R1.1 fixes the
constants. On wasm32 one file is at most 128 MiB (proposed): the browser holds the bytes twice
while it copies them in, and a 32-bit `usize` has little room. The client there picks the largest
`px` whose entries fit, and hashes while the bytes arrive (step R4.5). All of these are checked
before anything is decoded, and on wasm32 too: a `len` that does not fit `usize` is refused there,
not wrapped (AGENTS.md, "Conventions").

## 4. Hosting and fetching

A file is stored by hash at `<base>/<hash>` (64 hex characters), and so is a signed manifest, by
its pack id. A base is any URL prefix that serves such names: the official R2 bucket behind the
edge Worker (`https://vox.fail/packs`), a GitHub release whose assets are named by hash, a self-
hosted folder, a mirror. A host that can serve static files can host packs; it needs no code and
no trust.

**Reading a file.** The client fetches the URL, reading at most `len + 1` bytes (never more than
the entry declares), then checks `len`, then the BLAKE3 hash, and only then hands the bytes to a
decoder. A file that fails is dropped and the next base is tried. For a pack signed by the
official key the order is the built-in official host (`https://vox.fail/packs`), then the world's
`urls` in order, then the manifest's `mirrors`. For any other pack it is the world's `urls`, then
the `mirrors`. A file that fails everywhere is "missing": the client keeps
drawing the fallback, says so with `crate::note!`, and tries again later. It never uses an
unverified byte.

**Browsers.** A page can fetch another origin only if that host sends CORS headers. The official
host is the same origin, so it needs none; other hosts must send `Access-Control-Allow-Origin`.
Whether browsers can fetch GitHub release assets this way is **to check**. A host that cannot
serve the browser still serves the desktop.

**Latest version.** The server (not the client) finds the newest version: a pointer file
`<base>/heads/<publisher hex>/<name>` is a signed manifest like any other and is checked the same
way. For a pack signed by the official key, **only the built-in official host answers head
pointers**: a world's `urls` and the manifest's `mirrors` serve official content by hash only (the
manifest by its id, and files), never a head, so a world's owner cannot steer which official
version is the newest. For any other publisher the world's `urls` answer heads. A host can still
serve an older real manifest, and the next rule stops that. The pointer is short-lived in caches;
everything else is immutable. A world with a `min_version` refuses a manifest below it.

**High-water mark.** The server and the client each keep, for every `(publisher, name)`, the
highest version they have verified and accepted, written to disk: the server beside its pack
folder, the desktop client in its cache folder (where the browser keeps it is **to check**; a
browser follows the server's resolved list in `Welcome`, so the server's mark protects it). They
refuse any manifest below the mark, from a head, from a pin or from `Welcome`. The mark moves up
only after a manifest has verified and been accepted. It is what defends a world with no `signed_packs`
key, which takes the official packs at any version.

**Different from the world format.** `vox-format` zones and snapshots hold a world's blocks and
live in the server's store. Packs hold art and rules that many worlds share. They share only the
idea of naming bytes by BLAKE3.

## 5. Who may publish

**The official key.** One Ed25519 key, public half compiled into `vox-core` as the official
publisher key (step R2.4), is trusted by every client and server. Its private half is a key file
on the owner's machine. `vox-pack sign --key <file>` reads it; `vox-pack keygen` makes it and
refuses to write inside a git work tree. CI runs `vox-pack verify` and never has the key.

**Approved publishers.** The directory serves one signed list at `GET /api/signed-packs/publishers`:

```text
PublisherList {
  serial: u32,                   // only goes up; a client refuses a lower one than it holds
  issued: u64,                   // Unix seconds, signed
  publishers: Vec<{ name, key: [u8; 32], prefix: String }>,
  revoked: Vec<[u8; 32]>,
  successions: Vec<Succession>,  // { old, new, signature by old }
}
```

The list is signed by the official key over `b"vox-publishers-v1\0" || body`, **offline**, by
`vox-pack publishers sign`. The directory only stores and serves the file; it never holds a key
that can approve anyone. Approving a publisher is the owner adding a line to the list and
signing it again. Clients and servers cache the last list they verified. With no list (offline,
first run), only the official key is trusted, so official packs always load. The `prefix` is the
name a publisher's packs must start with (section 7); the owner never gives a prefix that has been
used to another key.

**Freshness.** A server refuses to resolve a pack from any publisher but the official one when
the list it holds is more than 30 days past `issued` (proposed). It fetches the list each time a
world opens, not on a timer, so a list that revokes a key stops the next open of a world with a pack
by that key: the world does not open, and a problem line is logged. A running world is not
re-checked; it keeps the packs and trust it opened with until it is reopened (vox-host reopens a
world it stopped when idle, on its next connection). Official packs need no list. The age rule is
the server's; the client checks `serial` and `revoked`.

**Revocation.** A key in `revoked` is refused everywhere: its new packs, and its packs already in
the cache, when they are next used. A list that revokes the official key is refused, since the official key changes only by a new client build (see Rotation).

**Rotation.** A `Succession` says `new` replaces `old`. Its signature is by `old` over
`b"vox-succession-v1\0" || old || new`. A pack signed by `new` meets a reference naming `old`
when the statement verifies, and `new` is on the approved list and not revoked. The second
condition is what stops someone who has stolen `old` from naming their own key. A list holds at
most one succession for each `old`, and `new` must not itself be an `old` in the list (one step
only), so an old key cannot name two successors; a list that breaks either rule is refused. A list is also refused when a succession names the official key as its `old`, for the same reason. A stolen
**official** key is the exception: it could approve anything, so the answer is a new client build
with a new built-in key. This is a known limit.

## 6. How a world names packs

**In the level.** The world's settings (`vox_core::entity::Settings`, the level's `world` object)
gain a `signed_packs` key (`packs` is the content packs' key, docs/design/content-packs.md):

```json
"signed_packs": [
  { "name": "vox", "publisher": "<64 hex>", "min_version": 3, "urls": ["https://vox.fail/packs"] },
  { "name": "acme-castle", "publisher": "<64 hex>", "pin": "<64 hex>",
    "urls": ["https://example.org/packs", "https://github.com/…/releases/download/…"] }
]
```

`pin` is a pack id; with it, only that exact manifest is accepted, whatever `min_version` says.
A world with no `signed_packs` key uses the official default list: `vox` and `vox-textures`, any
version, from the built-in official host. A world with a `signed_packs` key lists what it wants, except
that `vox` is always loaded (every palette's bare names are its blocks), so listing it only sets a
version or a pin. A world that does not list `vox-textures` draws the 128 px fallback tiles. `vox`
does not depend on `vox-textures`: a block definition names a material, and the client looks the
slot up in the index of the texture pack the world lists (block-catalogue section 6). At most 16
packs, 4 `urls` each, each URL at most 256 bytes and `https` (proposed; `http` to a loopback
address only in local play; the fetch rules are in section 10). The list must include every pack a
listed pack `depends` on (at most 4 deep, no cycles, proposed); a world whose list lacks one fails
to open.

**On the server.** The server needs the block rules (burning, soak, shape), so it loads and
verifies the same packs. It verifies each manifest whole, but checks and fetches only the files it
reads: the `blocks`, `circuits` and `reactions` entries (`server_reads`). The textures, models and
sounds are the clients', and each client checks every file it fetches against the same signed
manifest; a server holding them would download a pack's hundreds of megabytes and hash them again
at each world's open, a planet's tiles included (0.10.3). It resolves each reference once, when the world opens: the newest
version that is allowed, or the pinned one. A listed pack it cannot get or verify stops the world
opening, with a `crate::problem!` line. It does not re-resolve while running; a restart does. The
`signed_packs` key is read when the world opens and an editor's `Put` of the world's `Settings` cannot
change it (the server refuses an edit that does, judged against the Settings the world opened with): an editor could otherwise make the server
fetch from an address of their choosing. The list changes in the level file, at the next open.

**Loading rules.** The official key is built in (`vox_core::signed_pack::official_key`, step R2.4);
`--signed-packs-official-key <hex>` replaces it for tests and local play. A world with no `signed_packs` key gets its defaults `vox` and `vox-textures` from the pack folder,
and a default the folder lacks is fetched from the official host once and kept there (0.10.3;
before, a server whose folder was empty, as production's was, sent no packs and every client drew
the 128 px fallback tiles). Any it cannot get or verify (a bad signature, a revoked key, a damaged file) is skipped with a note, so the world runs on its built-in data. The defaults that load are used together: if one needs another that did not load, the world uses its built-in data for both. A
world with a `signed_packs` key must get each listed pack: one that cannot be fetched or verified stops the
world opening, with the name in the error, and so does a world that lists packs when there is no
official key (its list always includes `vox`). Fetching happens in the open, before the world runs,
never in the tick loop. With the publisher list (R5.3, section 5) a listed pack by an approved publisher opens; with no list only the official key is trusted, so a world can name only packs the official key signs (such as `vox` and `vox-textures`). `--signed-packs-allow-loopback` (local play, refused with a directory) lets the pack fetch reach loopback; the list fetch from `--directory-url` is not held to that flag.

A world cannot use content packs (`packs`, content-packs.md) and signed packs that add blocks together:
the server refuses to open it, because both would claim the same block ids.

**On the wire.** `ToClient::Welcome` gets a `signed_packs` field: the **resolved** list, one
`{ name, publisher, version, id, urls }` for each pack, so every player in a world uses exactly
the versions the server uses, however fast the publisher moves. The client checks that the
manifest it fetched has that `id` and a publisher it trusts, then fetches entries. The server
sends no manifests and no file bytes.

**Protocol 15 is shared.** [block-catalogue.md](block-catalogue.md) already moves `PROTOCOL` from
14 to 15 for `Use`, `Charged` and the reserved players (its step P7.1). This is the same bump.
(Shipped as protocol 17, after main's 15 and 16.)
**Step R4.1 owns it**: it sets `PROTOCOL` to 15 and writes the doc line for `Welcome`'s `signed_packs`,
and it comes first. Step P7.1 then adds its messages under 15 and extends that doc line; it must
not bump again. If a release is cut between the two, P7.1 bumps to 16 instead and the lead
rewrites its text. Both steps change `crates/vox-core/src/wire.rs`, so they never run at once.

## 7. Names

Blocks from a pack are named `<pack>:<name>` in palettes, levels and `Welcome`'s palette
(`grass` in `vox` stays `grass`; `acme-castle:tower` is the pack's `tower`). The official base
pack `vox` keeps today's **bare names**, so every saved palette stays valid (block-catalogue
section 1, item 5). Other asset references work the same way: `models/dog.glb` is the base
pack's, `acme-castle:models/fox.glb` is another's. Rules:

- A block name has no `:`.
- **A pack name belongs to a publisher by prefix.** In the signed `PublisherList` each publisher
  has a `prefix` (lowercase letters, digits and `-`). A pack name must equal the prefix or start
  with `<prefix>-`. The official key's prefix is built in and is `vox`, so `vox` and
  `vox-textures` are official and no other publisher can have them. No two prefixes in a list
  may be equal, and none may start with another followed by `-`; the built-in `vox` counts as one of them, so a listed prefix `vox` or `vox-x` is refused (`acme` and `acme-castle` cannot
  belong to two publishers). A reference is accepted only when its pack name fits the prefix of
  the publisher it names (a successor stands in for the old key, section 5). So a name cannot move
  to another publisher, and a saved `acme-castle:tower` always means the pack of the key that
  holds `acme`.
- A world's packs have unique names. No pack overrides another's files; each file has one
  owner. (A pack that re-textures `stone` would need an overlay rule. Not in version 1.)
- A player's character from a pack their world does not list shows as the default model.
- A pack may carry `circuits.json` and `reactions.json` next to its `blocks.json` (kinds `circuits`
  and `reactions`). Each is `{"version": 1, "parts": [...]}` or `{"version": 1, "reactions": [...]}`
  with no other top-level key, capped at 64 KiB as the base files are; a larger file refuses the
  pack before it is read. A pack adds rows for its own blocks only: a circuit part's `name` is
  `<pack>:<name>`; a reaction row's `when.block` and every `set_block` name the pack's own blocks,
  and its actions act on the cell decided (`on` is `cell` or absent), while its `near` may read
  base blocks and tags. At world open the server merges the base files with each pack's rows in
  pack load order. A salt or row id already used by the base or an earlier pack refuses the open
  and names the owner; a pack row or part that does not check refuses the open, while a bad base
  file only logs, as before.

## 8. The tool: `vox-pack`

A new native program, `bins/vox-pack` (the workspace already takes `bins/*`). It uses
`vox_core::signed_pack` and nothing else of ours; no Bevy.

| Command | Does |
| --- | --- |
| `vox-pack build <dir> --name <n> --version <v> --publisher <hex> [--out <file>]` | Hashes the files under `<dir>`, assigns each a kind by its path and extension, writes the unsigned manifest (the body only) to `--out`, by default `<dir>.manifest` beside the folder (`build/packs/vox-textures/` gives `build/packs/vox-textures.manifest`). A file named `textures/<map>.<px>.<format>.ktx2` gets kind `texture`, that `px` and the tag `ktx2-<format>`. Refuses shaders, WASM and scripts. |
| `vox-pack sign <manifest> --key <file>` | Reads the key file (a 32-byte seed in hex; it is the `key_from_seed` input of `auth.rs`), refuses one inside a git work tree, writes the signed manifest to `<manifest>.signed` and prints the pack id. |
| `vox-pack verify [--unsigned] [--official [--official-key <hex>]] <file> [<dir>]` | Checks the signature, the canonical encoding and the caps, and, with a folder, every file's length and hash. `--unsigned` takes the unsigned manifest `build` wrote and skips the signature (for dry runs and fixtures). `--official` also demands the official key (the built-in one; `--official-key` replaces it). Exit non-zero on any failure. CI runs it on each signed manifest with `--official` and no folder, because the files are too many for CI (step R6.4). |
| `vox-pack list [--unsigned] <file>` | Prints a manifest as text. |
| `vox-pack upload <signed> <dir> --dry-run` | Prints the commands that would put each file under its hash name in R2 (the manifest last). It does not run them; the owner does. |
| `vox-pack keygen --out <file>` | Makes a key file and prints the public key. |
| `vox-pack publishers sign` | Builds and signs the publisher list from a text file (step R5.1). |

The owner runs `sign`, `publishers sign` and the uploads; they need the key and Cloudflare
credentials, which never go in the repository.

## 9. Caching, devices and Steam

- **Browser:** files are fetched with their hash name, and the Worker sends
  `Cache-Control: public, max-age=31536000, immutable` for them, so the browser's own cache
  keeps them. The same URL later costs nothing. Verified bytes go into `files::put` under
  `signed-packs/<id hex>/<path>`, where `<id hex>` is the pack id and not its name: `files::read` does
  no hash check (`crates/vox-world/src/files.rs`), so the key is the guard, and two packs of one
  name from different publishers or versions never share an entry. When a world's list changes
  (a `Travel`), the entries of ids the new list does not hold are removed (step R4.4 adds
  `files::forget`).
- **Desktop:** a cache directory of files by hash (`<cache>/signed-packs/<hash>`; where it sits is
  **to check** against `files::user_dir`), checked again when first read in a run, so a damaged
  file is deleted and fetched again; the high-water marks (section 4) sit beside it. A size limit with least-recent removal is wanted, at a
  number to measure (not set here).
- **Steam:** the depot ships the official pack in the same layout, so a desktop player downloads
  nothing at run time (step R8.1).
- **Device sizes:** the client picks entries with `kind == texture`, the `px` from `Detail` and
  the `format` from the GPU (block-catalogue section 5; `pick_format`, `texture_px`), and
  fetches nothing else from the pack. The block tiles and materials are in the pack too (the
  browser fetches them by hash, step R6.3); the site copy stays as the fallback when the pack
  can't be had.
- **Before packs:** the files the browser fetches one by one today
  (`bins/vox-client/src/lib.rs`, `start`: `data/blocks.json`, the wardrobe files, the tiles)
  keep working until step R6.3 replaces them with the official pack.

## 10. Security notes

- A host, a mirror and a network path are untrusted. A file that does not match its hash is
  thrown away; a manifest that does not verify is thrown away.
- A world's `urls` come from a world's owner, so a world can make the server or your client
  request a URL. For the server and the desktop client alike: `https` only (`http` to loopback
  only in local play); the host's address is resolved first and refused when it is loopback,
  private, link-local, unique-local, carrier-grade NAT (100.64.0.0/10), unspecified or multicast, also when written as an IPv4-mapped IPv6 address (`::ffff:127.0.0.1`) or a NAT64 address (64:ff9b::/96) of one, and the connection goes to the
  address that was checked, so a name that changes its answer later gains nothing; at most 3
  redirects, each under the same rules; a time cap (10 seconds to connect, 10 minutes a file;
  proposed); nothing sent but a GET for a hash name the manifest lists. The server reads `signed_packs`
  when the world opens and an editor's `Put` cannot change it (section 6). The IP address a host
  sees is still visible to it; this is the same as any web page.
- Rollback: a host can serve an older real manifest. Four things stop it. The official pack's
  head pointers come only from the built-in host (section 4). The high-water mark refuses a
  version below the highest the server or client has verified, from any source. `min_version`
  stops one below the minimum, and `pin` stops all but the pinned one. The server's resolved id in
  `Welcome` stops any difference between players. A server or client with no mark yet (first run,
  a new cache folder) takes what a non-official host gives it first; official packs come from
  the built-in host. A `pin` below the mark fails to open the world; its owner must update the
  pin. A browser keeps no mark of its own (to check, section 4) and follows the server's
  `Welcome`, so a malicious world server could send an old but real official manifest. Each
  client build carries a per-pack `OFFICIAL_MIN_VERSION` for the official packs (proposed), so it
  never takes one older than it shipped with; beyond that this is an accepted limit, since packs
  are data only. The browser cannot check addresses: it relies on `https` and the host's CORS.
- A pack cannot run code (section 2), so the worst a malicious pack can do is bad data: a decode
  failure, an image or model that is large. The existing decoders keep their size checks; the
  caps in section 3 keep a manifest from promising more than the client will take.
- Names: a pack name belongs to a publisher by a prefix in the signed list (section 7), so no
  other publisher can take a name over, `vox` and `vox-…` included. Publishers are approved, and
  `(name, publisher)` is what a world refers to.

## 11. Phases

Every step is one bead. "Read" is at most eight files. "Change" lists files (**new** marks a new
one). Standing rules (from block-catalogue section 10): run `cargo check --workspace` and
`cargo clippy -p <crate>` (no new warnings) before reporting a Rust step done; an acceptance
line holds one `cargo test` filter per command and chains commands with `&&`; prose is plain.
A `cargo test` filter is a substring of the full test path, so the tests for a filter such as
`pack::sign` live in a `#[cfg(test)] mod sign` inside `pack` (their paths read `pack::sign::…`). A
filter that matches nothing still exits 0, so the lead reads the "N passed" line and refuses an N
of 0.
`vox-core` has no Bevy and the `pack` module must build for wasm32: check with
`cargo check -p vox-core --target wasm32-unknown-unknown` (the target installed: to check).

### R1: the pack module in `vox-core`

1. **R1.1 Manifest and its canonical encoding.**
   Depends on: nothing.
   Read: `crates/vox-core/src/auth.rs`; `crates/vox-core/src/lib.rs` (the `mod` list);
   `crates/vox-core/Cargo.toml`; this document sections 2 and 3.
   Change: **new** `crates/vox-core/src/signed_pack.rs` (`//!` doc; `Manifest`, `Entry`, `Kind`,
   `Depend`; the caps as constants; `encode`; `decode`, which re-encodes and compares; path and
   name checks), `crates/vox-core/src/lib.rs` (one `mod` line).
   Acceptance: `cargo test -p vox-core pack::manifest` -> ok (tests: a round trip; an unsorted,
   duplicated, over-long, `..` or absolute path is refused; trailing bytes are refused; too many
   entries and a `len` over the cap are refused; an unknown `Kind` byte is refused; a part that
   is `con`, `nul.txt` or `foo.` is refused).
   The tests sit in `mod manifest` inside `pack`.
2. **R1.2 Sign and verify.**
   Depends on: R1.1.
   Read: `crates/vox-core/src/auth.rs` lines 1-30 and 95-160 (the ticket's domain, `key_from_seed`,
   `public_hex`); `crates/vox-core/src/signed_pack.rs`; section 3.
   Change: `crates/vox-core/src/signed_pack.rs` (`PACK_DOMAIN = b"vox-pack-v1\0"`; `sign(&Manifest,
   &SigningKey) -> Vec<u8>`; `verify(&[u8], trusted: impl Fn(&[u8; 32]) -> bool) ->
   Result<Verified, String>` with the manifest and its `PackId`, in the order of section 3 and with
   `verify_strict`; `PackId` and key hex in and out, lower case only; `check_file(&Entry, &[u8])`:
   length, then hash; `FileCheck`, the same check fed in pieces, for streaming).
   Acceptance: `cargo test -p vox-core pack::sign && cargo check -p vox-core --target
   wasm32-unknown-unknown` -> ok, then finishes (tests: a good file verifies; a changed manifest
   byte fails; a changed entry hash fails; a signature made over the ticket's domain, or over no
   domain, fails; a key the `trusted` check refuses fails before the signature is read; upper-case
   hex is refused; a changed file fails `check_file` and `FileCheck`; the id changes with any
   byte). The tests sit in `mod sign`.
3. **R1.3 Publisher list, revocation and succession.**
   Depends on: R1.2.
   Read: `crates/vox-core/src/signed_pack.rs`; `crates/vox-core/src/auth.rs` (key helpers); section 5.
   Change: `crates/vox-core/src/signed_pack.rs` (`PublisherList` with `issued` and each publisher's
   `prefix`, `Succession`, their domains; `sign_list`, `verify_list(bytes, official)`; `Trust {
   official, list }` with `trusts(key)`, `speaks_for(old, new)`, `name_ok(publisher, name)` for
   the prefix rule of section 7 and `fresh(now, max_age)`).
   Acceptance: `cargo test -p vox-core pack::trust` -> ok (tests: an approved key is trusted;
   an unlisted key is not; a revoked key is not, even if listed; a succession by the old key
   lets the new key stand for it only when the new key is approved; a forged succession and a
   succession to an unapproved key are refused; a list with a lower serial is refused; the
   official key works with no list; two successions for one `old`, a `new` that is also an
   `old`, and clashing prefixes are refused; a name outside its publisher's prefix is refused;
   `vox-textures` is official only; a listed prefix `vox` or `vox-x` is refused; an old list fails `fresh`). The tests sit in `mod trust`.
4. **R1.4 References, resolution and a world's list.**
   Depends on: R1.3.
   Read: `crates/vox-core/src/signed_pack.rs`; `crates/vox-core/src/entity.rs` lines 112-125
   (`Settings`); section 6.
   Change: `crates/vox-core/src/signed_pack.rs` (`PackRef` { name, publisher, min_version, pin, urls };
   `refs_from_settings(&str)` with the caps of section 6; `accepts(&PackRef, &Verified, &Trust)`:
   publisher or successor, name (and `name_ok`), `version >= min_version`, pin equals the id;
   `HighWater`: `check(&Verified)`, `note(&Verified)` and a text form to write to disk and read
   back, refusing a version below the mark of its `(publisher, name)`; `check_deps`: every
   dependency listed, depth, cycles, minimum versions).
   Acceptance: `cargo test -p vox-core pack::refs` -> ok (tests: an older version than the
   minimum is refused; a pin to another id is refused; a missing dependency is refused; a cycle
   is refused; 17 packs, 5 urls and an `http` URL are refused; a world with no `signed_packs` key gets
   the two official ones, `vox` and `vox-textures`; `vox` is loaded when a list leaves it out;
   an upper-case key is refused; a manifest below the high-water mark is refused, also when
   pinned, and the mark survives a write and read back). The tests sit in `mod refs`.

### R2: the `vox-pack` tool

1. **R2.1 Build, list and verify.**
   Depends on: R1.2.
   Read: `crates/vox-core/src/signed_pack.rs`; `bins/vox-props/Cargo.toml` (a small native bin's
   manifest); `bins/vox-props/src/main.rs` (its argument style: read the first 40 lines); section 8.
   Change: **new** `bins/vox-pack/Cargo.toml`, **new** `bins/vox-pack/src/main.rs` (`//!` doc;
   the `build`, `list` and `verify` commands with `--out`, `--unsigned` and `--official`; the
   path-to-kind table, including the `textures/<map>.<px>.<format>.ktx2` rule; refusal of
   shaders, WASM and scripts), `Cargo.lock`.
   Acceptance: `cargo test -p vox-pack` -> ok (tests on a temporary folder: build writes
   `<dir>.manifest` and `verify --unsigned` passes with the folder; a changed file fails verify; a
   `.wgsl`, `.wesl`, `.wasm` and `.js` file is refused; a texture file gets its `px` and
   `ktx2-<format>` tag).
2. **R2.2 Sign and keygen.**
   Depends on: R2.1.
   Read: `bins/vox-pack/src/main.rs`; `crates/vox-core/src/auth.rs` lines 140-160; section 8.
   Change: `bins/vox-pack/src/main.rs` (`sign --key <file>`, writing `<manifest>.signed`;
   `keygen --out <file>`: file mode
   0600 on Unix, refuses a path inside a git work tree by looking for `.git` in its parents;
   the file holds 32 bytes of seed in hex).
   Acceptance: `cargo test -p vox-pack sign` -> ok (tests: sign then `verify` passes; a key file
   under a folder with `.git` is refused; the file is not world-readable).
3. **R2.3 Upload, dry run.**
   Depends on: R2.1.
   Read: `bins/vox-pack/src/main.rs`; `deploy/cloudflare-setup.sh` lines 100-160 (how R2 is
   reached today); `apps/edge/wrangler.jsonc`; section 4.
   Change: `bins/vox-pack/src/main.rs` (`upload --dry-run`: one command per file, the manifest
   last, names `<hash>`; without `--dry-run` it refuses and says the owner runs the printed
   commands; reads no credentials). Which command line (`wrangler r2 object put` or the tool the
   setup script calls `$CF`) is **to check**.
   Acceptance: `cargo test -p vox-pack upload` -> ok (a test: the printed plan has one line per
   entry, the manifest last, and no credential text).
4. **R2.4 The official key in the code.**
   Depends on: R1.3, R2.2, and the owner: the owner runs `vox-pack keygen --out <file outside
   the repo>` and gives the lead the public key in hex, which the task message then carries.
   Read: `crates/vox-core/src/signed_pack.rs`; `crates/vox-core/src/auth.rs` lines 140-160.
   Change: `crates/vox-core/src/signed_pack.rs` (`OFFICIAL_KEY_HEX` and `official_key()`; a test that
   it parses; a doc comment saying the private half is offline).
   Acceptance: `cargo test -p vox-core pack::official` -> ok.
   Done: the built-in key is `OFFICIAL_KEY_HEX` in `vox-core`; the server, the directory, `vox-pack` and CI use it by default (the flags remain as overrides).

### R3: the server loads the packs a level names

1. **R3.1 A pack folder and verified loading.**
   Depends on: R1.4, R2.4.
   Read: `bins/vox-server/src/flags.rs`; `bins/vox-server/src/lib.rs`; `crates/vox-core/src/signed_pack.rs`;
   sections 4 and 6.
   Change: **new** `bins/vox-server/src/signed_packs.rs` (`//!` doc; `PackStore` over a folder of
   `<hash>` files and a `highwater` file: `load(&PackRef, &Trust) -> Result<Loaded, String>` reads
   the head or the pinned manifest, verifies it, refuses a version below the high-water mark,
   checks every file it opens with `check_file`, and moves the mark up after it accepts),
   `bins/vox-server/src/flags.rs` (`--signed-packs <dir>`), `bins/vox-server/src/lib.rs` (`mod packs`).
   Acceptance: `cargo test -p vox-server packs::` -> ok (tests: a good pack loads; a missing
   file, a changed file and a manifest below the minimum are refused; a version below the mark
   is refused after a restart of the store).
2. **R3.2 Fetch what the folder lacks.**
   Depends on: R3.1.
   Read: `bins/vox-server/src/signed_packs.rs`; `bins/vox-server/Cargo.toml` (it already has `reqwest`);
   sections 4 and 10.
   Change: `bins/vox-server/src/signed_packs.rs` (fetch in the order of section 4, reading at most
   `len + 1` bytes, store by hash only after the check; head pointers of official packs only from
   the built-in host; the address rules of section 10: refuse loopback, private, link-local,
   unique-local, carrier-grade NAT, unspecified and multicast addresses, also IPv4-mapped and NAT64
   forms, and connect to the address checked, at most 3
   redirects under the same rules, a time cap; a flag, named in this step, allows loopback for
   local play).
   Acceptance: `cargo test -p vox-server packs::fetch` -> ok (tests against a local test server
   or a fake fetcher trait: a bad file from the first base is dropped and the second is used; a
   loopback, private or link-local address, and a redirect to one, are refused; an official head
   is asked only of the built-in host).
3. **R3.3 A world opens with its packs, or does not.**
   Depends on: R3.1.
   Read: `bins/vox-server/src/world.rs` lines 71-135 (`open`) and 700-730 (`Welcome`);
   `bins/vox-server/src/signed_packs.rs`; `crates/vox-core/src/signed_pack.rs`.
   Change: `bins/vox-server/src/world.rs` (resolve the level's `signed_packs` when opening; keep the
   resolved list; a pack that cannot be loaded stops the world with `crate::problem!`; an editor's
   `Put` of `Settings` that changes `signed_packs` is refused; where the server checks a `Settings` `Put`
   is **to check**, and the step splits if it needs another file).
   Acceptance: `cargo test -p vox-server packs::world` -> ok (a world naming a missing pack does
   not open; a world with no `signed_packs` key opens with `vox` and `vox-textures`; a `Put` that
   changes `signed_packs` is refused).
4. **R3.4 Pack blocks join the palette.**
   Depends on: R3.3.
   Read: `bins/vox-server/src/world.rs` lines 71-135; `crates/vox-core/src/lib.rs`
   (`palette_names`); `crates/vox-world/src/blocks.rs` lines 39-135 (`BlockDef`); section 7.
   Change: `bins/vox-server/src/world.rs` and `bins/vox-server/src/signed_packs.rs` (a pack's `blocks`
   entries add `<pack>:<name>` blocks at the end of the world's stored palette, as P4.9 of the
   block catalogue pins; the server's rules tables read them). Where the server reads its block
   rules (burn, soak) is **to check**; split the step if it needs more than a few files.
   Acceptance: `cargo test -p vox-server packs::palette` -> ok (a pack's block gets an id at
   the end; the ids of older blocks do not move; a bare name from a non-official pack is refused).

### R4: the client gets packs (protocol 15)

1. **R4.1 Protocol 15: `Welcome` carries packs.**
   Depends on: R1.4.
   Read: `crates/vox-core/src/wire.rs` lines 30-60, 220-260 and its tests that pin message
   numbers; `crates/vox-core/src/signed_pack.rs`; section 6.
   Change: `crates/vox-core/src/wire.rs` (`PROTOCOL` 15 and the doc line; `Welcome` gets
   `packs: Vec<PackUse>`; `PackUse` { name, publisher, version, id, urls } in `pack.rs` with the
   caps), `crates/vox-core/src/signed_pack.rs` (`PackUse`), and every place that builds or matches
   `Welcome` so the workspace compiles (`grep -rn "Welcome {"`: `bins/vox-server/src/world.rs`,
   `crates/vox-world/src/client/mod.rs`, tests). This step owns the bump (section 6).
   Acceptance: `cargo test -p vox-core wire:: && cargo check --workspace` -> ok (a round trip
   of `Welcome` with two packs; `PROTOCOL` is 15).
2. **R4.2 The server sends the resolved list.**
   Depends on: R3.3, R4.1.
   Read: `bins/vox-server/src/world.rs` lines 700-730; `bins/vox-server/src/signed_packs.rs`.
   Change: `bins/vox-server/src/world.rs` (the resolved list into `Welcome`).
   Acceptance: `cargo test -p vox-server packs::welcome` -> ok.
3. **R4.3 Choosing entries.**
   Depends on: R1.2.
   Read: `crates/vox-core/src/signed_pack.rs`; `crates/vox-world/src/detail.rs` (the `Detail` profile);
   `crates/vox-world/src/materials.rs` if P2.3 has landed (else section 9 of this document).
   Change: **new** `crates/vox-world/src/signed_packs.rs` (`//!` doc; `select(&Manifest, kind, px,
   format) -> Vec<&Entry>`; the entries a client uses and no others), `crates/vox-world/src/lib.rs`
   (one `mod` line).
   Acceptance: `cargo test -p vox-world packs::select` -> ok (a manifest with 4 sizes and 4
   formats: asking for 256 `bc` gives only those; a kind the client has no use for gives none).
4. **R4.4 The fetch state machine and the desktop cache.**
   Depends on: R4.3, R1.4.
   Read: `crates/vox-world/src/signed_packs.rs`; `crates/vox-world/src/files.rs`;
   `crates/vox-world/Cargo.toml`; sections 4 and 9.
   Change: `crates/vox-world/src/signed_packs.rs` (per pack: needed, fetching, verified, ready,
   missing; a `Fetcher` trait so tests need no network; the cache folder by hash with a check on
   read; the high-water file beside it, refusing a lower version; `files::put` of verified bytes
   under `signed-packs/<id hex>/<path>`; a per-world byte budget; the entries of ids a new world's list
   does not hold are forgotten), `crates/vox-world/src/files.rs` (`forget(prefix)`, removing the
   fetched entries under a path prefix).
   Which HTTP client the native client uses is **to check** (`reqwest` is a workspace dependency
   used by `vox-server` and `vox-directory`).
   Acceptance: `cargo test -p vox-world packs::state` -> ok (tests with a fake fetcher: a bad
   hash is dropped and the next base tried; a cached file is not fetched again; a file over its
   `len` is stopped; a pack of the same name but another id gets its own entries; a lower
   version than the mark is refused; the entries of a pack the new list lacks are forgotten).
5. **R4.5 Native and browser fetch.**
   Depends on: R4.4, R4.1.
   Read: `bins/vox-client/src/lib.rs` lines 620-665 (the browser `fetch` and `get`) and 798-828;
   `crates/vox-world/src/signed_packs.rs`; `crates/vox-world/src/files.rs`;
   `crates/vox-world/src/client/mod.rs` (where `Welcome` is handled: `grep -n Welcome`).
   Change: `bins/vox-client/src/lib.rs` (a `Fetcher` for the browser over `fetch_with_str`,
   streaming with a byte limit of the entry's `len` and, on wasm32, the 128 MiB file cap, and
   feeding `FileCheck` as the pieces arrive so the hash needs no second copy),
   `crates/vox-world/src/client/mod.rs` (keep `Welcome.packs` in a `WorldPacks` resource, cleared
   on `Travel`), `crates/vox-world/src/signed_packs.rs` (a native `Fetcher` with the address rules of
   section 10, when the check in R4.4 says which client; the list from `WorldPacks` handed to the
   state machine).
   Acceptance: `cargo check -p vox-client --target wasm32-unknown-unknown --lib && cargo check
   -p vox-client` -> finishes, twice.

### R5: the directory's key list and revocations

1. **R5.1 Build and sign the list.**
   Depends on: R1.3, R2.2.
   Read: `bins/vox-pack/src/main.rs`; `crates/vox-core/src/signed_pack.rs`; section 5.
   Change: `bins/vox-pack/src/main.rs` (`publishers sign --key <file> <list.txt>`: one line per
   approved key (`publisher <name> <hex> <prefix>`), `revoke <hex>`, `succeed <old> <new> <old key file>` signed
   with the old key's file; serial from the previous list plus one; `issued` from the clock; the
   rules of `verify_list` apply, so a clashing prefix is refused here too).
   Acceptance: `cargo test -p vox-pack publishers` -> ok.
2. **R5.2 The directory serves the list.**
   Depends on: R5.1.
   Read: `bins/vox-directory/src/state.rs` lines 230-245 (where routes are added);
   `bins/vox-directory/src/main.rs` (the flags); `crates/vox-core/src/signed_pack.rs`.
   Change: `bins/vox-directory/src/state.rs`, `bins/vox-directory/src/main.rs` (`--publishers
   <file>`; `GET /api/signed-packs/publishers` returns the file's bytes, `Cache-Control` short; the
   directory checks the signature on load with the built-in official key and refuses a bad file).
   Acceptance: `cargo test -p vox-directory packs` -> ok.
3. **R5.3 Client and server keep the list.**
   Depends on: R5.2, R4.4, R3.1.
   Read: `crates/vox-world/src/signed_packs.rs`; `bins/vox-server/src/signed_packs.rs`;
   `crates/vox-core/src/signed_pack.rs`.
   Change: `crates/vox-world/src/signed_packs.rs`, `bins/vox-server/src/signed_packs.rs` (fetch the list with
   the directory's address, verify, cache, refuse a lower serial; on failure use the cached
   list, or only the official key). The server fetches it each time a world opens, through
   `DirectoryFetcher`: plain http or https, no proxy, no redirect, 10 s to connect and 30 s in all,
   body capped at the list cap, since the directory address is the operator's own setting, not
   data a world names. It applies the age rule of section 5. A pack whose key the list in force
   revokes stops the world from opening, with a problem line. A running world is not re-checked;
   it is reopened on its next start.
   Acceptance: `cargo test -p vox-world packs::list && cargo test -p vox-server packs::list` ->
   ok.

### R6: the official pack

1. **R6.1 Lay out the official base pack.**
   Depends on: R2.2.
   Read: `deploy/steam/client-assets.txt`; `tools/dev/build_web.sh`; section 2.
   Change: **new** `tools/assets/pack_official.sh` (`--dry-run` prints the file list; otherwise
   copies into `build/packs/vox/` and runs `vox-pack build` then `verify --unsigned`: `data/blocks.json` and
   the other `data/*.json`, `data/props/`, `assets/models/`, `assets/props/`, `assets/sounds/`,
   `assets/fonts/`, `assets/ui/`, `assets/portraits/`; **never** `assets/shaders/`; what
   `assets/sets/` holds, and whether it belongs, is **to check**).
   Acceptance: `bash -n tools/assets/pack_official.sh && bash tools/assets/pack_official.sh
   --dry-run && ! bash tools/assets/pack_official.sh --dry-run | grep -q assets/shaders` -> exit 0.
2. **R6.2 The owner builds, signs and uploads. Owner-run.**
   Depends on: R6.1, R7.2.
   Read: nothing new.
   Change: nothing in the repository. The owner runs `pack_official.sh`, `vox-pack sign --key
   <key file>`, then the commands `vox-pack upload --dry-run` prints. The lead records the
   result in okf.
   The owner also adds each signed manifest (under 1 MiB) to git as `data/packs/<name>.signed`.
   Acceptance: `vox-pack verify --official <signed> build/packs/vox` -> exit 0; the file's URL on
   the edge answers 200.
3. **R6.3 The browser fetches the official pack.**
   Depends on: R4.5, R6.2.
   Read: `bins/vox-client/src/lib.rs` lines 620-665 and 798-828; `crates/vox-world/src/signed_packs.rs`;
   `crates/vox-world/src/files.rs`.
   Change: `bins/vox-client/src/lib.rs` (`start`: fetch the manifest, then the entries
   `files::want` names, in place of the one-by-one list; `fetch_wanted` maps a path to its entry's
   hash; the 128 px tiles stay as the fallback).
   Acceptance: `cargo check -p vox-client --target wasm32-unknown-unknown --lib` -> finishes.
   **Lead-run:** `tools/dev/build_web.sh` and a look at the page.
4. **R6.4 CI verifies the signed manifests.**
   Depends on: R6.2.
   Read: `.github/workflows/ci.yml`; section 8.
   Change: `.github/workflows/ci.yml` (a step that runs `cargo run -q -p vox-pack -- verify
   --official <file>` for each `data/packs/*.signed`, with no folder).
   Acceptance: `grep -n "vox-pack" .github/workflows/ci.yml` -> a line.

### R7: the edge serves `/packs/<hash>`

1. **R7.1 A bucket in the setup script.**
   Depends on: nothing.
   Read: `deploy/cloudflare-setup.sh` lines 100-160; `deploy/README.md` (the R2 part).
   Change: `deploy/cloudflare-setup.sh` (create the packs bucket, and a private one for
   originals; names as the owner chooses; idempotent, like `vox-data`), `deploy/README.md` (what
   they are for; the owner's step).
   Acceptance: `bash -n deploy/cloudflare-setup.sh` -> exit 0.
2. **R7.2 The Worker serves the packs.**
   Depends on: R7.1.
   Read: `apps/edge/wrangler.jsonc`; `apps/edge/src/worker.ts` (`index.ts` re-exports it; that it holds
   the routing is **to check**); `apps/edge/README.md`; `apps/edge/src/worker.test.ts`.
   Change: `apps/edge/wrangler.jsonc` (an `r2_buckets` binding), `apps/edge/src/worker.ts` (`/packs/<64
   hex>` from the binding with `Cache-Control: public, max-age=31536000, immutable`, an `ETag`
   from the name and `Access-Control-Allow-Origin: *`; `/packs/heads/<64 hex>/<name>` with a
   short cache; 404 for any other name; no listing), `apps/edge/src/worker.test.ts`.
   Whether a response of a few hundred MB streams and caches correctly is **to check**.
   Acceptance: `cd apps/edge && bun test` -> pass (a hash name gets the immutable header; `../`
   is refused; a head is cached for a short time; a name that is not 64 hex is 404).

### R8: Steam

1. **R8.1 The depot ships the official pack.**
   Depends on: R6.2.
   Read: `deploy/steam/client-assets.txt`; `deploy/steam/stage.sh`; `deploy/steam/README.md`;
   section 9.
   Change: `deploy/steam/client-assets.txt` (the official pack's files and signed manifest, in
   the cache layout the desktop client reads, with a comment saying where). The pack is built
   offline, so how `stage.sh` finds files outside git is **to check**.
   Acceptance: `grep -n "packs" deploy/steam/client-assets.txt` -> a line; `bash -n
   deploy/steam/stage.sh` -> exit 0.

## 12. Risks and open points

- **One texture index per world.** Material slots come from one `materials.json`; merging the
  indexes of several texture packs is not designed here. Version 1: a pack with its own blocks
  brings its own `materials` entry or depends on `vox-textures`; the world uses one pack's
  index for slots.
- **Re-texturing the official blocks** with another publisher's look needs an overlay rule
  (section 7). Left out of version 1.
- **Characters from packs.** A token names a model; a player in another world's pack list is
  shown as the default. Whether the directory should know packs is open.
- **Cache size and eviction** (section 9) wait for a measurement.
- **Browser fetch from other hosts** needs CORS; GitHub release assets are **to check**.
- **A stolen official key** needs a new client build (section 5).
- **Browser file cap.** At 128 MiB a file on wasm32 (section 3) the browser cannot take the
  1024 px arrays (about 200 MiB each); it picks a smaller `px`. Whether that is enough for the
  look is for the lead to judge at P4.6 of the block catalogue.
- **The caps** are proposals; step R1.1 fixes them in code and this document is updated to match.
- **Block catalogue wording.** Its sections 4 and P1.7 use "pack" for a built texture array file.
  Here that is an entry. Step P3.1 of the block catalogue joins the two.
