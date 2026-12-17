# Decisions

Architecture decision records: one file per decision that is hard to reverse or surprising
without its context, numbered in order. Each says what was decided, why, what else was
considered, and what follows. A later record that changes one says so at the top of both.

| ADR | Decision | Status |
| --- | --- | --- |
| [0001](0001-simulation-in-the-voxel-octree.md) | Simulation state in the sparse voxel octree: the octree as simulation's index (activity, summaries, sampling points), fields in octree-indexed bricks, sparse per-block state | accepted in part (0.2): state and the sim tick shipped as a world-level table, not in the octree; octree summaries proposed |
| [0002](0002-bsn-scenes-rooms-and-openings.md) | BSN (`bsn!`) for how the world's components are drawn on the client, components staying engine-free; authored rooms and openings for indoor (cells-and-portals) culling | proposed |
| [0003](0003-lua-triggers.md) | Lua (Luau) triggers in the world format: scripts as hashed blobs and a `Trigger` component, run only by the world server through a checked host API, with budgets; content packs carry scripts too | accepted, built (0.4 branch `feat/lua-scripting`, [scripting.md](../design/scripting.md)) |
| [0004](0004-seamless-transitions.md) | Seamless transitions: make-before-break crossings between worlds (prepared by time, the destination woken, a live echo, doorways showing whether the way is open); falling from orbit into the sea through a shared planet frame and a compressed descent | accepted, built (amended by 0007) |
| [0005](0005-traversing-servers.md) | Traversing servers without seams: make before break everywhere, neighbouring servers share a border margin with one owner per cell, a gateway holding each player's one connection, moving boundaries later | proposed |
| [0006](0006-driver-simulated-vehicles.md) | Vehicles simulated by their driver with avian, owned and checked by the world (budget, sense checks, no building while seated); the Fastback as the owner's exception to hard constraint 1 | proposed |
| [0007](0007-launcher-updates-and-links.md) | The desktop launcher trusts downloads by an Ed25519 release key signing its index (cosign kept for people), and owns the `vox://` scheme, taking sign-in links only with a state it issued | accepted |
| [0008](0008-the-planet-and-limbo.md) | The yard becomes `home`, a generated planet of 256 m tiles wrapping east to west, seen across tile edges, with planet weather (seasons, storms) over local simulations; worlds as RON files with binary blocks; the Void renamed Limbo, the white place before (re)spawning; the fall from orbit lands on the planet (amends 0004) | accepted, built |
| [0009](0009-vox-directory.md) | vox.directory is vox-directory extended; it owns every account, vox.fail signs in through it; vox.fail's data is wiped; sign-up gated by alpha codes; site roles and settings | proposed |
| [0010](0010-urns-for-every-resource.md) | Every resource has a lifelong random URN (`urn:vox:<type>:<id>`), used in APIs, tokens, logs and between services, resolved by a responder | proposed |
| [0011](0011-accounts-and-names.md) | Steam, Discord, Google, Apple and passkeys, no passwords; verified email; non-unique names with tags; rename waits of 7, 14, 30, 90 days that decay (supersedes name-change.md) | proposed |
| [0012](0012-workspaces-roles-and-visibility.md) | Workspaces own content; composable roles (owner, admin, content manager, builder) checked as permissions through `may()`; internal, private and public visibility | proposed |
| [0013](0013-entitlements-and-sessions.md) | Entitlements checked from day one with free defaults; launches are private copies of template releases | proposed |
| [0014](0014-ratings-and-agentic-moderation.md) | Content ratings with descriptors; 18+ locked until age verification; a content review agent; agentic moderation with human appeals | proposed |
| [0015](0015-oauth-authorization-server.md) | An OAuth 2.1 authorization server in vox-directory for apps, MCP clients and MCP Apps | proposed |
| [0016](0016-portable-hosting-and-postgres.md) | Cloudflare first with a thin Worker, portable to Kubernetes; Postgres later, prepared for now | proposed |
| [0017](0017-creating-with-your-own-ai.md) | Creating content with your own AI: creation tools in the vox MCP server first, linked AI providers later; AI-made content labelled and reviewed like any other | proposed |
| [0018](0018-agent-brains-as-data.md) | Agent brains (NPCs and automata) as JSON behaviour trees interpreted in `vox-core`, Luau only at the leaves, no Luau per path node; Luau allowed in signed packs as a `script` kind that a world runs only by a per-pack opt-in (amends signed-packs.md decision 2) | accepted, not built ([ai-navigation.md](../design/ai-navigation.md)) |
| [0019](0019-first-party-sites-sign-in-through-vox-directory.md) | First-party sites sign in through vox.directory with session clients: a code from PKCE traded at `/api/oauth/session` for a host-only cookie on the site's own host, `Origin` checked; the issuer moves to vox.directory in three steps (amends 0009 and 0015) | proposed (built in #129) |
| [0020](0020-one-world-portals-and-instances.md) | One connected world: a world graph of areas with host-free addresses, portal kinds (linked, one-way, edge, fall, instanced, summoned), instancing as policy on a template (scope, lifetime, persistence), and seamlessness in three steps starting with keeping the prepared connection | proposed ([one-world.md](../design/one-world.md)) |
| [0021](0021-indirect-light-probes-through-the-64-tree.md) | Indirect light from a camera-centred probe field traced through the 64-tree, behind `--gi`, off by default; the light field stays the baseline everywhere; Solari not now (amends teardown-look-and-light.md §5) | proposed |
| [0022](0022-one-pack-format-world-and-look-parts.md) | One pack format: `pack.json` schema 2 with no `kind`, the folder decides the rules (world parts need approval and may be required; look parts are optional); worn ids bound to an approved pack hash; the server sends each player's look; Collections and a Wardrobe page in the launcher | proposed |

Larger plans live in [../design/](../design/); decisions are also recorded in the project's
knowledge base (`knowledge/decisions/`, through the `okf_*` tools).
