Directory: `terms/`

# Term

* [Agent](term-agent.md) - In Vox an agent is a person, animal or monster that the world server moves and decides for. It does not mean an AI coding agent.
* [Authority](term-authority.md) - Two different words: Authority is the shared currency (AUTH) spent on feats; "authoritative" means the server, not the client, decides what happens.
* [Block](term-block.md) - A block is one cube of the world grid, 0.25 m on a side in every production world. Tempest and its first place, sea-half, use 0.5 m blocks.
* [Chunk](term-chunk.md) - A chunk is a cube of 32 x 32 x 32 blocks (8 m at 0.25 m blocks). It is the unit for block storage in memory, sending to clients and meshing.
* [Instance](term-instance.md) - An instance is a private, temporary copy of a world, usually a dungeon for one party. It keeps nothing on disk and ends after an hour or when left empty.
* [Kit](term-kit.md) - A kit is a named set of combat abilities: warrior (cleave, shield bash, slam) or ranger (shoot, power shot, snare). The player picks it; warrior is the default.
* [Landing tile](term-landing-tile.md) - The landing tile is the planet tile that holds its first place, where the planet's id and port lead. Home's is (39, 154), id atlas-home-39-154.
* [Planet](term-planet.md) - A planet is a large map of 256 m tile worlds whose ground is generated from a seed and numbers in planet.ron, wrapping east to west with closed north and south ends.
* [Portal](term-portal.md) - A portal is a doorway in a world: a rectangle you walk through to another point, world, dungeon copy or host. The server checks the crossing.
* [Realm](term-realm.md) - A realm, in ADR 0023, is one server deployment under one operator, owning characters, items and rules. It is proposed, not built.
* [Ticket](term-ticket.md) - A ticket is a directory-signed pass for one trip: one account, one world, one arrival point, used once, valid for 60 seconds.
* [Tile (atlas and planet)](term-tile.md) - A tile is one world of a planet or atlas, 1,024 blocks (256 m at 0.25 m) across, named atlas-<name>-<i>-<j>. Far tiles are a different, drawing-only thing.
* [Witness](term-witness.md) - A witness is a test character that can go anywhere in any world and only look. It is driven by a script and is nearly invisible to players.
* [World](term-world.md) - A world is one server's shared space with its own blocks, players and edit order. It has an id, a path /w/<id>/ws and often a port alias.
* [Zone and region](term-zone-and-region.md) - A zone is 16 x 16 chunk columns (512 blocks, 128 m at 0.25 m); a region is 32 x 32 zones (4,096 m). They are units of storage and hashing in vox-format.
