# Christmas collection

Four things to wear (a festive hat, a holly garland, a knitted jumper, a candy cane) and three
emotes (Jingle, Cheer, Carol), as one `pack.json` schema 2 folder of look parts
(docs/decisions/0022-one-pack-format-world-and-look-parts.md).

Everything is an original voxel build in the project's style. Rebuild with
`python tools/assets/build_collections.py`; the voxel sources are in `source/vox/props/christmas/`.

The folder is unsigned. To publish it, upload it to the directory (a moderator approves its hash);
the launcher then lists it under Collections. Changing any file changes the hash, so a new
version is approved again.
