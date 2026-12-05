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
| [0009](0009-agent-brains-as-data.md) | Agent brains (NPCs and automata) as JSON behaviour trees interpreted in `vox-core`, Luau only at the leaves, no Luau per path node; Luau allowed in signed packs as a `script` kind that a world runs only by a per-pack opt-in (amends signed-packs.md decision 2) | accepted, not built ([ai-navigation.md](../design/ai-navigation.md)) |

Larger plans live in [../design/](../design/); decisions are also recorded in the project's
knowledge base (`knowledge/decisions/`, through the `okf_*` tools).
