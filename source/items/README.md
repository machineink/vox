# Item sources

The 80 items' models: one prop recipe each, written by `tools/assets/build_items.py` (the art is the
box lists in that script; edit it there, not these files). Build the models with

```sh
python3 tools/assets/build_items.py
cargo run -p vox-props -- --source source/items --out data/items
```

`data/items.json` (stacks and values, from the same script) and `data/items` (the built blobs and
thumbnails) are committed; `cargo test -p vox-props` fails if they are out of step.
