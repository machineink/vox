# vox.fail's edge Worker

A Cloudflare Worker on `vox.fail/*` (`vox-edge`). It serves the site itself, and sends only
what needs the servers on to them (docs/design/cloudflare-hosting.md).

| Request | Answered by |
| --- | --- |
| Pages (`/`, `/play`, …), `/chunks/`, `/static/` | The Worker's files (the built site), with the directory's security headers and `no-cache` |
| `/pkg/` (the browser client) | The Worker's files, in the brotli or gzip copy the browser takes, kept five minutes |
| `/assets/`, `/data/` | The Worker's files, kept five minutes |
| `/api/world/…`, `/api/host/…` | `404`: these are for the servers on localhost only. With `VOX_SHARDS` above 1, `/api/world/…` with `Authorization: Bearer <VOX_WORLD_SECRET>` goes to shard 0's directory (worlds on other shards report through it) |
| `/api/…`, `/auth/…`, `/w/…` | The servers, in a container run by the Durable Object `VoxServers` (`src/container.ts`): started on the first request, `/w/` to vox-host (7790), the rest to the directory (7700), asleep after 15 idle minutes. With `VOX_SHARDS` above 1 (`wrangler.jsonc`), `/w/<id>/…` goes to the Durable Object of `shardOf(id)` (`src/shard.ts`: `vox` for shard 0, `vox-<n>` for the others, each with its own container) and everything else to `vox` (docs/design/crossings-and-shards.md, section 6). When it can't start (530, 502, 504, a 52x), `/api/` answers `503 {"error": "vox is offline …"}`, a sign-in page gets the offline page, and a world socket gets the error |

The directory's own `503` ("busy") passes through. When the site's API client gets the
offline answer, it goes to the offline page (`/_offline/offline.html`, from `src/offline.tsx`):
what Vox is, the worlds' screenshots, and a Try again that goes back to the page you were on
(`src/back.ts`). The page shares its text with the home page
(`apps/site/src/features/home/Pitch.tsx`).

The browser client's `.wasm` is bigger than a Worker's 25 MiB file limit. So `build.ts` leaves
out any file that big when its `.br` and `.gz` copies are there (`tools/dev/build_web.sh` makes
them), and the Worker sends a copy with its `Content-Encoding`.

`/packs/` serves the signed packs from the `vox-packs` R2 bucket (the `PACKS` binding in
`wrangler.jsonc`; `deploy/cloudflare-setup.sh` makes the bucket). Only two names are read:
`/packs/<64 hex>`, a file or a signed manifest by its hash, kept a year, and
`/packs/heads/<64 hex>/<name>`, the latest version, kept a minute. Any other name under `/packs/`
is a `404`, and nothing lists. Only GET and HEAD are answered, with `Access-Control-Allow-Origin: *`.
The body is streamed from the bucket, not buffered; a missing object is a `404` that is not kept.
A GET whose `If-None-Match` matches the object's ETag is a `304` (the bucket's conditional read; no
body is read). If the bucket can't be read, the answer is a `503` that is not kept. A head name is
1 to 32 of `a-z`, `0-9` and `-`, not starting or ending with `-` (the rule `vox-core`'s `pack::check_name` uses).

```bash
(cd ../site && bun run build)   # the site first
bun test                        # the Worker against stand-in files and servers
bun run build                   # dist/: the site, assets/, data/, _offline/
VOX_SITE=… VOX_ASSETS=… VOX_DATA=… VOX_REQUIRE_PKG=1 bun run build   # a release: files from the image
bun run deploy                  # build, then wrangler deploy: builds the image from
                                # deploy/docker/Dockerfile (needs Docker) and pushes it
```

The Worker, the Durable Object, the container and the route `vox.fail/*` are set up in
`wrangler.jsonc`. It uses Wrangler, not `cf`, because `cf` 1.0's `cloudflare.config.ts` doesn't
take containers yet. The route needs vox.fail's proxied DNS record
(`deploy/cloudflare-setup.sh`). `src/cloudflare.d.ts` holds the few runtime types the Durable
Object uses.

Deploys come from releases, because only a release builds the browser client;
`.github/workflows/edge.yml` checks pull requests and `main`. Requests through a Worker count
against the Workers plan.

## Downloads (`/dl/`)

The launcher's files come from the R2 bucket `vox-dl`, bound to the Worker as `DL` (in
`wrangler.jsonc`). The Worker reads them and never sends `/dl/` to the servers. The layout and
the formats are in [docs/design/launcher.md](../../docs/design/launcher.md).

- `GET` and `HEAD` only. Anything else is `405` with `allow: GET, HEAD`.
- Only these keys are served; any other path is `404`: `index.json`, `index.json.sig`,
  `v/<id>/<platform>.json`, `o/<sha256>`, `launcher/latest.json` and `launcher/<id>/<file>`.
- `index.json`, `index.json.sig` and `launcher/latest.json` are kept a minute (`max-age=60`).
  The rest are immutable for a year, since their names carry a hash or a version.
- A matching `if-none-match` gets `304`. A Worker without the binding answers a JSON `503`.
