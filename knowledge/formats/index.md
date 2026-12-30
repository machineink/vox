Directory: `formats/`

# Data Format

* [Avatar model (glTF rig)](avatar-model.md) - An avatar is a binary glTF of rigid voxel parts on one shared node rig, with swappable face and prop nodes and shared animation clips. No skinning and no blendshapes.
* [Content pack](content-pack-format.md) - A pack a world can require: blocks, props, Luau scripts and triggers, named by the BLAKE3 of pack.json, approved by a moderator. Block ids get ranges that are never reused.
* [Launcher download index](download-index.md) - The launcher's download documents: a signed index of versions and channels, a manifest per platform pinned by hash, and files fetched by SHA-256 from /dl/.
* [Level file (JSON)](level-file.md) - A level is a JSON file of boxes and single blocks by name, plus world settings, doorways and agents. Hand-built worlds are authored here and converted to world folders.
* [Prop file (VOXP) and prop definition](prop-file.md) - A prop is a PropDef (size, pivot, placement, collision, parts, states, a closed list of behaviours) plus voxels, stored as a VOXP blob named by its version hash.
* [Signed pack](signed-pack.md) - A signed pack is a postcard manifest plus an Ed25519 signature, listing data files by length and BLAKE3. Hosts are not trusted; the official key signs offline.
* [Support bundle](support-bundle-format.md) - A support bundle is one zip of at most 2 MiB with fixed entry names: manifest, summary, logs, crash records and performance files, scrubbed of names, tokens and addresses.
* [Witness script](witness-script.md) - A .witness file is a line-per-command script that drives the real client: teleport, walk, cross doorways, talk, fight, wait, check and take screenshots, with an exit code.
* [World folder (world.ron)](world-folder.md) - A world as a folder under data/worlds: a readable world.ron, planet.ron for a planet, zone blobs for blocks, scripts and agent files. Templates are folders of the same shape.
* [World snapshot (regions and zones)](world-snapshot.md) - Snapshots store changed zones as content-addressed zstd blobs, grouped into regions and listed by a manifest, kept a week. vox.fail runs with snapshots turned off.
