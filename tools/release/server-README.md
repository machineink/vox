# Vox servers

The programs that run vox.fail, for running Vox on your own Linux machine. Check the download
first: [docs/help/verify-downloads.md](https://github.com/machineink/vox/blob/main/docs/help/verify-downloads.md).
After unpacking, `sha256sum -c MANIFEST.sha256`, run inside this folder, checks every file
against the list that came in the download.

## What is here

- `bin/vox-directory`: accounts, characters, sign-in tokens, and this site (`web/`).
- `bin/vox-server`: one world.
- `bin/vox-host`: many worlds on one port.
- `bin/vox-relay`: lists and relays the stream app's network shows.
- `web/`: the site, with the browser client.
- `assets/`, `data/`: the game's files. The programs find them, and `web/`, one folder above
  `bin/`, so keep the folder together.
- `systemd/`: the units vox.fail used before it moved to Cloudflare. They expect this folder at
  `/opt/vox`, a `vox` user, and their settings in `/etc/vox/`.

## Trying it

```bash
bin/vox-directory --listen 127.0.0.1:7700 --db directory.db --key directory.key &
bin/vox-server --listen 127.0.0.1:7780 --db limbo.db --directory-key directory.key.pub
```

Then open http://127.0.0.1:7700/. The full guide, with sign-in sites, secrets and the
Cloudflare setup, is the repository's
[deploy/README.md](https://github.com/machineink/vox/blob/main/deploy/README.md).
