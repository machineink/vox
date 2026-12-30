Directory: `apps/`

# Web App

* [Edge Worker (apps/edge)](edge-worker.md) - The Cloudflare Worker for vox.fail and vox.directory: serves the site, packs and downloads, refuses internal paths, passes the rest to a Durable Object's container.
* [Launcher page (apps/launcher)](launcher-page.md) - The launcher's window: a React and Mantine page built with Bun, which talks only to the Rust commands of the Tauri app and makes no network requests.
* [vox.fail site (apps/site)](site.md) - The vox.fail pages in React and Mantine: sign-in, character, friends, help, account and admin pages, the world editor and the host of the browser client.
