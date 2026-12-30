Directory: `services/`

# Service

* [Directory service in production](directory-service.md) - vox-directory in vox.fail's container on port 7700: issuer https://vox.fail, database under /var/lib/vox, the list of worlds, and its secrets.
* [Launcher downloads (/dl/)](download-channel.md) - How builds reach players: CI puts signed indexes and files in R2 and GitHub releases, and the Worker serves /dl/. Stream's /dl/stream/ paths are not served.
* [Litestream backup to R2](litestream-backup.md) - Litestream streams every SQLite database in vox.fail's container to R2 and start.sh restores the listed ones on each start. Other files on disk are lost.
* [MCP service in production](mcp-service.md) - vox-mcp in vox.fail's container: started only when VOX_MCP_SECRET is set, reached at /mcp, and allowed to die without stopping the worlds.
* [R2 buckets](r2-storage.md) - Cloudflare R2 buckets behind vox.fail: database copies, launcher downloads, signed packs and their originals, support bundles and debug symbols.
* [vox.fail production](vox-fail.md) - The live site: a Cloudflare Worker, a Durable Object and one container with the directory, world host and MCP server, sleeping after 15 idle minutes.
* [World host service in production](world-host-service.md) - vox-host in vox.fail's container on port 7790: eight worlds, on-demand start, 24 players and 20 watchers per world, no local snapshots, shards off.
