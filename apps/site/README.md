# apps/site: the vox.fail pages

The pages people see at vox.fail: sign in, make your character (with the inventory as one of its tabs), friends and
raids, and playing in the browser. React 19 and Mantine 9, built with Bun. It replaces the
hand-written pages in `web/`; the URLs and the API it talks to are the same.

## Commands

From the repository root (`bun install` once):

```bash
bun install                      # dependencies for every app in apps/
cd apps/site
bun run build                    # build into dist/
bun run dev                      # build, then rebuild on every change
bun run typecheck                # TypeScript, no output
bun test                         # unit tests (*.test.ts)
```

Serve it with the directory, which also answers the API:

```bash
cargo run -p vox-directory -- --listen 127.0.0.1:7700 --web apps/site/dist
```

Then open http://127.0.0.1:7700/. For the play page and the front page's live view, also run
a world (`cargo run --release -p vox-server`, or `tools/dev/play-local.sh` for three) and build the
WebAssembly client with `tools/dev/build_web.sh` (see below).

## Layout

```
build.ts                 Bun.build over src/pages/*.html into dist/, then copies public/
src/
  pages/*.html           one HTML entry per URL: index (/), create, play, inventory (now a redirect to create#inventory), friends, help
  entries/*.tsx          each page's script: mount(<ThePage />)
  api/
    client.ts            fetch wrapper, errors, helpers (worldUrl, when, num)
    hooks.ts             useLoad, useApi, useSignedIn
    types.ts             what the directory's API returns
  components/            Shell (Mantine provider, the night backdrop), Backdrop (the dusk sky,
                         moon and blocky hills), Page (wordmark and nav),
                         Wordmark, Glyph (pixel pictures), Portrait, ConfirmButton, Problem,
                         LiveWorld (the front page's live view), Qr, InviteLink (making
                         an invite link, with its QR code)
  game/wasm.ts           loading and starting the WebAssembly client
  qr/qr.ts               a small QR encoder (byte mode, level M, versions 1 to 10), with tests
  features/
    home/                sign in or up (Steam, Discord, name and password); signed-in door
    character/           cast and wardrobe pickers; Three.js turntable (preview.ts)
    inventory/           the holdings' filters, detail, feats and ledger, shown on the Character page's Inventory tab (model.ts holds the filtering rules, with tests),
                         item detail, feats, ledger
    friends/             friends, groups, raid parties
    help/                the help pages: docs/help/*.md, imported as text (pages.ts)
    play/                starts the WebAssembly client on a full-window canvas
    invite/              /i/<token>: an invite link (who, to what), sign in, accept, go there
    sessions/            /sessions: sessions you may join, launching a world, inviting to yours
  styles/global.css      fonts (Inter, Space Grotesk, OFL), the backdrop, glass panels, nav
  theme.ts               Mantine theme, matching the game's menus: dark navy, amber for the one
                         action, ember for errors, moon greys, Space Grotesk and Inter
public/                  copied into dist/ as is; public/pkg/ is the wasm client (ignored by git)
```

## Notes

- **The WebAssembly client** is loaded at run time from `/pkg/vox_client.js`, not bundled
  (`src/game/wasm.ts`). `tools/dev/build_web.sh` writes it to `public/pkg/`; run it before
  `bun run build`. The play page and the front page both use it.
- **The front page's live view** (`components/LiveWorld.tsx`) starts the client in watch mode
  on the first world the directory lists: no sign-in, no avatar, a camera drifting round the
  spawn. The world server sends watchers everything players see except names, counts them
  apart from players and caps them (`vox-server --max-watchers`, 200 by default). The still
  backdrop stays instead on browsers without WebGPU, with reduced motion, on screens under 768 px
  and with data saver on, and when the world can't be reached.
- **Content Security Policy.** The directory sends `script-src 'self'` and allows inline styles,
  which is what Mantine needs. Nothing here uses inline scripts, so do not add Mantine's
  `ColorSchemeScript`; the site is dark only (`forceColorScheme="dark"`), dressed as the game's menus.
- **Assets and data** (`/assets/...`, `/data/...`) come from the directory, not from this
  build.
