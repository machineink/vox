// vox.fail's front door on Cloudflare (docs/design/cloudflare-hosting.md). The Worker serves the
// site itself: the pages, the browser client (/pkg/), /assets/ and /data/, from its static files,
// with the headers the directory used to set, and /packs/ (the signed packs) from the vox-packs
// bucket. Only /api/, /auth/ and /w/ (and the OAuth metadata) go on to the servers, which run in a container behind the Durable Object SERVERS (src/container.ts). When they can't
// be started, the API answers a JSON 503 that the site turns into the offline page, and a page
// request gets that page.

import { SUPPORT_ID, SUPPORT_MAX, checkZip } from "./support";
import { shardOfPath } from "./shard";
import { isMcp } from "./ports";

export interface Env {
  /** The site's files (dist/: the pages, pkg/, assets/, data/, _offline/). */
  ASSETS: { fetch(req: Request | string): Promise<Response> };
  /** The Durable Objects that run the servers' containers: "vox" for shard 0, "vox-<n>" for shard n (VOX_SHARDS). */
  SERVERS: {
    idFromName(name: string): unknown;
    get(id: unknown): {
      fetch(req: Request): Promise<Response>;
      /** Whether the container runs now. Asks without starting it (container.ts). */
      isRunning(): Promise<boolean>;
    };
  };
  /** The signed packs, the vox-packs R2 bucket (wrangler.jsonc's PACKS binding), at /packs/. */
  PACKS: PackBucket;
  /** The Worker's cache for the world list; production uses `caches.default`, tests a stand-in. */
  CACHE?: WorldsCache;
  /** The R2 bucket vox-dl (under /dl/): the launcher's downloads. Read only. */
  DL?: DlBucket;
  /** The private R2 bucket vox-support (support.ts; docs/design/support-bundles.md): never served as it is. */
  SUPPORT?: SupportBucket;
  /** How many shards hold the worlds (docs/design/crossings-and-shards.md, section 6). Unset or 1: one container. */
  VOX_SHARDS?: string;
  /** The side of a region of tiles, in tiles, that a shard holds (VOX_SHARD_REGION; 16 when unset). */
  VOX_SHARD_REGION?: string;
  /** The world secret (a secret). With more than one shard, a world's bearer credential for /api/world/. */
  VOX_WORLD_SECRET?: string;
}

/** The part of the private support bucket the Worker uses: a put of a checked zip, and a get by id. */
export interface SupportBucket {
  put(key: string, value: Uint8Array, opts?: { customMetadata?: Record<string, string> }): Promise<unknown>;
  get(key: string): Promise<{ size: number; body?: ReadableStream | null } | null>;
  delete(key: string): Promise<unknown>;
}

/** The part of an R2 object the downloads use (R2's own objects have these fields). */
export interface DlObject {
  size: number;
  httpEtag: string;
  body?: ReadableStream | null;
}

/** The part of the R2 bucket the downloads use: reads only. */
export interface DlBucket {
  get(key: string): Promise<DlObject | null>;
  head(key: string): Promise<DlObject | null>;
}

/**
 * The part of an R2 bucket that /packs/ uses: a get by key, with the body streamed (never buffered).
 * With `onlyIf` (R2's conditional read), a condition that fails gives the object's details with no
 * body, as R2 does for a matching If-None-Match.
 */
export interface PackBucket {
  get(key: string, opts?: { onlyIf: Headers }): Promise<{ body?: ReadableStream; size: number; httpEtag: string } | null>;
}

/** The part of the Cache API the world list uses (`caches.default` in production). */
export interface WorldsCache {
  match(req: Request): Promise<Response | undefined>;
  put(req: Request, res: Response): Promise<void>;
}

const OFFLINE_PAGE = "/_offline/offline.html";

/** What goes on to the servers. */
const DYNAMIC = ["/api/", "/auth/", "/w/"];
/** The directory's OAuth 2.1 metadata (RFC 8414, ADR 0015): one exact path, outside /api/. */
const OAUTH_METADATA = "/.well-known/oauth-authorization-server";
/**
 * For the servers on localhost only (world reports, travel, dungeon instances): never from outside, except
 * /api/world/ with the world secret from another shard (worldApiAllowed).
 */
const INTERNAL = ["/api/world/", "/api/host/"];
/** A world's link to its neighbours (`/w/<id>/link`, ADR 0005): between worlds inside the container only. */
const LINK = /^\/w\/[^/]+\/link\/?$/;
/** The directory's support answers (the admit and the moderator check): the Worker asks them itself. */
const SUPPORT_INTERNAL = /^\/api\/support\/(admit|may-read|grant)\/?$/;
const internal = (path: string) => starts(path, INTERNAL) || LINK.test(path) || path === "/link" || SUPPORT_INTERNAL.test(path);

// GET /api/worlds: the directory's list of worlds and downloads, the same for every visitor. The
// home page and the signed-in list ask for it on every visit, so a copy is kept: fresh for a
// minute, and kept for up to an hour to answer from when the servers are down. The copy is per
// Cloudflare location (caches.default is not shared across data centres), so each location misses
// once a minute at most while the servers run. A sleeping container is not woken for a copy (see
// worldsList), so only a location with no copy at all wakes it. The hour is the most a copy is
// kept, and Cloudflare may evict it sooner. Nothing else under /api/ is cached.
const WORLDS_PATH = "/api/worlds";
const WORLDS_FRESH_MS = 60 * 1000;
const WORLDS_KEPT_S = 60 * 60;
/** GET /api/me: answered signed out from the world list's copy (see signedOutMe). */
const ME_PATH = "/api/me";
const SESSION = "vox_session"; // the directory's sign-in cookie (bins/vox-directory/src/lib.rs)

// What says the servers aren't there: 530 (the container didn't start), 502 (it can't be
// reached), 504 and the 52x errors. Not 503: the directory itself says 503 when it's busy, and
// that should reach the page as it is.
const DOWN = new Set([502, 504, 520, 521, 522, 523, 524, 525, 526, 527, 530]);
export const isDown = (status: number) => DOWN.has(status);

// The directory's headers (bins/vox-directory/src/routes.rs), now set here for the files.
const CSP =
  "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; " +
  "img-src 'self' data: blob:; connect-src 'self' blob: data: ws: wss: http: https:; frame-ancestors 'none'";
const SECURITY: Record<string, string> = {
  "x-content-type-options": "nosniff",
  "x-frame-options": "DENY",
  "referrer-policy": "same-origin",
  "content-security-policy": CSP,
};
const KEPT = ["/pkg/", "/assets/", "/data/"]; // the game's files: five minutes in caches

const OFFLINE_HEADERS = { ...SECURITY, "cache-control": "no-store", "retry-after": "120" };

const starts = (path: string, prefixes: string[]) => prefixes.some((p) => path.startsWith(p));

/** The headers a file from the site gets, as the directory gave them. */
export function siteHeaders(path: string, status: number): Record<string, string> {
  const kept = starts(path, KEPT) && status >= 200 && status < 300;
  return { ...SECURITY, "cache-control": kept ? "public, max-age=300" : "no-cache" };
}

function withHeaders(res: Response, extra: Record<string, string>): Response {
  const out = new Response(res.body, res);
  for (const [k, v] of Object.entries(extra)) out.headers.set(k, v);
  // a page's CSP gets a fresh nonce: Cloudflare's bot checks (JavaScript Detections, on with Bot
  // Fight Mode) inject an inline script, and Cloudflare puts the CSP's nonce on it. Our own scripts
  // are files ('self'), so the nonce is theirs only
  if ((out.headers.get("content-type") ?? "").includes("text/html")) out.headers.set("content-security-policy", pageCsp());
  return out;
}

/** The CSP for a page: CSP with a fresh script nonce. */
export function pageCsp(): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  const nonce = btoa(String.fromCharCode(...bytes));
  return CSP.replace("script-src 'self'", `script-src 'self' 'nonce-${nonce}'`);
}

function wantsPage(req: Request): boolean {
  if (req.method !== "GET" && req.method !== "HEAD") return false;
  if (req.headers.get("sec-fetch-dest") === "document") return true;
  return (req.headers.get("accept") ?? "").includes("text/html");
}

const TYPES: Record<string, string> = {
  wasm: "application/wasm",
  js: "text/javascript; charset=utf-8",
  json: "application/json",
};

/**
 * /pkg/: the browser client. Its .wasm is bigger than a Worker's file limit, so the build keeps
 * only its brotli and gzip copies (tools/dev/build_web.sh makes them); this sends whichever the
 * browser takes, marked as such.
 */
/** The encodings an Accept-Encoding header takes, leaving out any it refuses with q=0. */
export function encodings(header: string): Set<string> {
  const out = new Set<string>();
  for (const part of header.split(",")) {
    const [name, ...params] = part.trim().toLowerCase().split(";");
    const q = params.map((p) => p.trim()).find((p) => p.startsWith("q="));
    if (name && !(q && Number(q.slice(2)) === 0)) out.add(name.trim());
  }
  return out;
}

async function pkg(req: Request, env: Env, url: URL): Promise<Response> {
  const accepts = encodings(req.headers.get("accept-encoding") ?? "");
  const ext = url.pathname.split(".").pop() ?? "";
  for (const [enc, suffix] of [
    ["br", ".br"],
    ["gzip", ".gz"],
  ] as const) {
    if (!accepts.has(enc)) continue;
    const r = await env.ASSETS.fetch(new URL(url.pathname + suffix, url).toString());
    if (!r.ok) continue;
    const headers = new Headers(r.headers);
    headers.set("content-encoding", enc);
    headers.set("content-type", TYPES[ext] ?? "application/octet-stream");
    headers.set("vary", "accept-encoding");
    for (const [k, v] of Object.entries(siteHeaders(url.pathname, 200))) headers.set(k, v);
    // the body is already compressed: Workers mustn't compress it again
    return new Response(req.method === "HEAD" ? null : r.body, { status: 200, headers, encodeBody: "manual" } as ResponseInit);
  }
  // A browser taking neither gets the file as it is; the .wasm itself isn't among the Worker's
  // files (too big), so that's a 404, but every browser that runs the client takes gzip.
  const plain = await env.ASSETS.fetch(req);
  return withHeaders(plain, siteHeaders(url.pathname, plain.status));
}

async function offline(req: Request, env: Env, url: URL, upstream: Response | undefined): Promise<Response> {
  if (url.pathname.startsWith("/api/")) {
    return Response.json({ error: "vox is offline right now; try again later" }, { status: 503, headers: OFFLINE_HEADERS });
  }
  if (wantsPage(req)) {
    const page = await env.ASSETS.fetch(new URL(OFFLINE_PAGE, url).toString());
    return new Response(req.method === "HEAD" ? null : page.body, {
      status: 503,
      headers: { ...OFFLINE_HEADERS, "content-type": "text/html; charset=utf-8", "content-security-policy": pageCsp() },
    });
  }
  // a world's socket: nothing useful to stand in for it
  return upstream ?? new Response("offline", { status: 503, headers: OFFLINE_HEADERS });
}

/** The most shards there can be: one container each. */
const SHARDS_MAX = 64;
/** The header the Worker sets on each request it forwards to a Durable Object: the shard that object is. */
const SHARD_HEADER = "x-vox-shard";

/**
 * How many shards hold the worlds (VOX_SHARDS): 1 when unset, invalid or below 1, and at most 64. With
 * one shard the worlds are in one container, as they always were.
 */
export function shardCount(env: { VOX_SHARDS?: string }): number {
  const n = parseInt(env.VOX_SHARDS ?? "1", 10);
  if (!Number.isFinite(n) || n < 1) return 1;
  return Math.min(n, SHARDS_MAX);
}

/**
 * The side of a region of tiles, in tiles (VOX_SHARD_REGION; 0 keeps a whole planet on one shard).
 * 16 when unset or not a whole number.
 */
export function shardRegion(env: { VOX_SHARD_REGION?: string }): number {
  const raw = env.VOX_SHARD_REGION ?? "";
  return /^[0-9]{1,9}$/.test(raw) ? Number(raw) : 16;
}

/** The Durable Object for a shard: shard 0 is "vox", the object the directory has always had. */
export const doName = (shard: number) => (shard === 0 ? "vox" : `vox-${shard}`);

/** The Durable Object (and so the container) for a shard. */
function serversFor(env: Env, shard: number) {
  return env.SERVERS.get(env.SERVERS.idFromName(doName(shard)));
}

/**
 * On to the servers of `shard` (0 for the directory and the rest); when they can't be reached, the
 * offline answers. The visitor's address goes with it: the directory counts sign-in tries by
 * cf-connecting-ip (--behind-proxy). With more than one shard it goes as x-vox-shard; any the visitor sent is dropped.
 */
async function reach(req: Request, env: Env, shard: number): Promise<Response | undefined> {
  const forward = new Request(req);
  const ip = req.headers.get("cf-connecting-ip");
  if (ip) forward.headers.set("cf-connecting-ip", ip);
  // the directory's fallback when cf-connecting-ip is missing; never let a visitor choose it
  forward.headers.delete("x-forwarded-for");
  // the header only says something when there is more than one shard; a visitor's copy never passes
  forward.headers.delete(SHARD_HEADER);
  if (shardCount(env) > 1) forward.headers.set(SHARD_HEADER, String(shard));
  try {
    return await serversFor(env, shard).fetch(forward);
  } catch {
    return undefined;
  }
}

/**
 * Whether a request to /api/world/ may pass to the directory (the other internal routes never may).
 * Worlds on other shards call it with the world secret as their bearer credential
 * (docs/design/crossings-and-shards.md, section 6), and only with more than one shard: with one, the
 * route stays a 404 as it was.
 */
async function worldApiAllowed(req: Request, env: Env, path: string): Promise<boolean> {
  if (!path.startsWith("/api/world/") || shardCount(env) <= 1 || !env.VOX_WORLD_SECRET) return false;
  return bearerIs(req.headers.get("authorization"), env.VOX_WORLD_SECRET);
}

/**
 * Whether the Authorization header is `Bearer <secret>`. Both sides are hashed first, so the bytes
 * compared are the same length, and every byte is compared whatever they hold.
 */
async function bearerIs(given: string | null, secret: string): Promise<boolean> {
  const enc = new TextEncoder();
  const [a, b] = await Promise.all([
    crypto.subtle.digest("SHA-256", enc.encode(given ?? "")),
    crypto.subtle.digest("SHA-256", enc.encode(`Bearer ${secret}`)),
  ]);
  const x = new Uint8Array(a);
  const y = new Uint8Array(b);
  let diff = 0;
  for (let k = 0; k < x.length; k++) diff |= x[k]! ^ y[k]!;
  return diff === 0;
}

async function toServers(req: Request, env: Env, url: URL): Promise<Response> {
  // a world's path goes to its shard; the directory's paths (and the rest) go to shard 0
  const shard = shardOfPath(url.pathname, shardCount(env), shardRegion(env));
  const upstream = await reach(req, env, shard);
  if (upstream && !isDown(upstream.status)) return upstream;
  return offline(req, env, url, upstream);
}

/** The Cache API's copy of the world list for this origin, with the cache it lives in. */
interface Kept {
  cache: WorldsCache;
  key: Request;
  copy: Response | undefined;
  /** When the copy was stored (ms since the epoch); NaN when there is none. */
  storedAt: number;
}

/** The copy of the world list, or undefined when there is no cache to keep one in (tests without one). */
async function keptWorlds(env: Env, url: URL): Promise<Kept | undefined> {
  const cache = env.CACHE ?? (typeof caches === "undefined" ? undefined : (caches as unknown as { default: WorldsCache }).default);
  if (!cache) return undefined;
  const key = new Request(new URL("/__cache" + WORLDS_PATH, url.origin).toString());
  const copy = await cache.match(key).catch(() => undefined);
  return { cache, key, copy, storedAt: Number(copy?.headers.get("x-vox-stored") ?? NaN) };
}

/**
 * Whether the container runs, asked of the Durable Object without starting anything. When that
 * can't be asked, it counts as running, so the request goes to the servers as it always did.
 */
async function serversRunning(env: Env): Promise<boolean> {
  try {
    return await serversFor(env, 0).isRunning();
  } catch {
    return true;
  }
}

/**
 * GET /api/worlds. A fresh copy answers without touching the servers. A stale copy answers too
 * while the container sleeps: the Durable Object says it sleeps, and nothing wakes it for a page
 * view. Only with the container running (or with no copy at all, the first visit at a location)
 * does the request go to the servers. When they are down, the last copy answers (marked no-store)
 * instead of the 503.
 */
async function worldsList(req: Request, env: Env, url: URL): Promise<Response> {
  const kept = await keptWorlds(env, url);
  const copy = kept?.copy;
  const storedAt = kept?.storedAt ?? NaN;
  if (copy && Date.now() - storedAt < WORLDS_FRESH_MS) {
    return worldsAnswer(await copy.text(), copy.headers.get("content-type"), "public, max-age=60");
  }
  if (copy && !(await serversRunning(env))) {
    return worldsAnswer(await copy.text(), copy.headers.get("content-type"), "no-store");
  }
  const upstream = await reach(req, env, 0);
  if (upstream?.status === 200) {
    const body = await upstream.text();
    const type = upstream.headers.get("content-type");
    if (kept) {
      const stored = new Response(body, {
        headers: { "content-type": type ?? "application/json", "cache-control": `public, max-age=${WORLDS_KEPT_S}`, "x-vox-stored": String(Date.now()) },
      });
      await kept.cache.put(kept.key, stored).catch(() => {});
    }
    return worldsAnswer(body, type, "public, max-age=60");
  }
  if (copy && (!upstream || isDown(upstream.status))) {
    return worldsAnswer(await copy.text(), copy.headers.get("content-type"), "no-store");
  }
  // the directory's own answer (a 404 or its 503) goes to the visitor as it is, never cached
  if (upstream && !isDown(upstream.status)) return upstream;
  return offline(req, env, url, upstream);
}

/** Whether the request carries the sign-in cookie, under any value: the directory decides if it still holds. */
function hasSession(req: Request): boolean {
  // cookies are split on ";" and "," (a cookie value holds neither, and a joined header may hold both)
  return (req.headers.get("cookie") ?? "").split(/[;,]/).some((part) => {
    const name = part.includes("=") ? part.slice(0, part.indexOf("=")) : part;
    return name.trim() === SESSION;
  });
}

/** One of the directory's sign_in_through entries: where a first-party site signs in (ADR 0009). */
const isThrough = (t: unknown) =>
  typeof t === "object" &&
  t !== null &&
  ["authorize", "client_id", "redirect_uri"].every((k) => typeof (t as Record<string, unknown>)[k] === "string");

/**
 * GET /api/me with no session: the signed-out answer, built from the world list's copy (which
 * carries the same sign_in_with and sign_in_through lists as the directory's answer). A page view
 * then never wakes the container. A session cookie, a bearer credential (the launcher's device
 * credential, which the directory answers for), a query, a request that isn't a plain GET, no copy
 * yet, a copy from before sign_in_with was added, or lists that aren't what they should be: all go
 * on to the directory.
 */
async function signedOutMe(req: Request, env: Env, url: URL): Promise<Response | undefined> {
  if (req.method !== "GET" || url.search !== "" || hasSession(req) || req.headers.has("authorization")) return undefined;
  const kept = await keptWorlds(env, url);
  if (!kept?.copy) return undefined;
  let copy: { sign_in_with?: unknown; sign_in_through?: unknown } | null;
  try {
    copy = JSON.parse(await kept.copy.text()) as typeof copy;
  } catch {
    return undefined;
  }
  const offered = copy?.sign_in_with;
  if (!Array.isArray(offered) || !offered.every((s) => typeof s === "string")) return undefined;
  const through = copy?.sign_in_through;
  if (through !== undefined && (!Array.isArray(through) || !through.every(isThrough))) return undefined;
  const me = through === undefined ? { name: null, sign_in_with: offered } : { name: null, sign_in_with: offered, sign_in_through: through };
  return Response.json(me, { headers: { ...SECURITY, "cache-control": "no-store" } });
}

function worldsAnswer(body: string, type: string | null, cacheControl: string): Response {
  return new Response(body, {
    status: 200,
    headers: { ...SECURITY, "content-type": type ?? "application/json", "cache-control": cacheControl },
  });
}

/**
 * /packs/: the signed packs (signed-packs.md section 4). A file and a signed manifest are named
 * by their hash, so they never change and are kept a year; a head (the latest version under
 * heads/<publisher>/<name>) moves, so it is kept a minute. Only those two name forms are read; any
 * other name under /packs/ is a 404, and nothing lists. The path is matched as the URL gives it,
 * never decoded: an escape such as %2F stays in the name and fails to match. (The URL parser
 * resolves a segment that is only %2e%2e before the Worker sees it, so no such name arrives here.)
 */
const PACK_FILE = /^\/packs\/[0-9a-f]{64}$/;
// the same name rule as vox-core's pack::check_name: 1 to 32 of a-z, 0-9 and -, not at either end a -
const PACK_HEAD = /^\/packs\/heads\/[0-9a-f]{64}\/[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$/;
const PACK_HEADERS = { ...SECURITY, "access-control-allow-origin": "*" };

async function pack(req: Request, env: Env, path: string): Promise<Response> {
  const head = PACK_HEAD.test(path);
  if (!head && !PACK_FILE.test(path)) {
    return new Response("not found", { status: 404, headers: { ...PACK_HEADERS, "cache-control": "no-store" } });
  }
  if (req.method !== "GET" && req.method !== "HEAD") {
    return new Response("method not allowed", { status: 405, headers: { ...PACK_HEADERS, allow: "GET, HEAD" } });
  }
  // the key is the name without /packs/: a file's hash, or heads/<publisher>/<name>
  // only If-None-Match goes to R2: a client that revalidates gets a 304 without the body being read
  const inm = req.headers.get("if-none-match");
  const onlyIf = inm ? new Headers({ "if-none-match": inm }) : undefined;
  let obj;
  try {
    obj = await env.PACKS.get(path.slice("/packs/".length), onlyIf ? { onlyIf } : undefined);
  } catch {
    // the bucket can't be read now: say so, and keep the answer from being cached
    return new Response("the pack store is down; try again later", {
      status: 503,
      headers: { ...PACK_HEADERS, "cache-control": "no-store" },
    });
  }
  // no-store: a file uploaded later must not be hidden behind a cached miss
  if (!obj) return new Response("not found", { status: 404, headers: { ...PACK_HEADERS, "cache-control": "no-store" } });
  const cacheControl = head ? "public, max-age=60" : "public, max-age=31536000, immutable";
  if (!obj.body) {
    return new Response(null, { status: 304, headers: { ...PACK_HEADERS, etag: obj.httpEtag, "cache-control": cacheControl } });
  }
  // a HEAD gets the headers only; the body is dropped, not read
  if (req.method === "HEAD") obj.body.cancel().catch(() => {});
  return new Response(req.method === "HEAD" ? null : obj.body, {
    status: 200,
    headers: {
      ...PACK_HEADERS,
      "content-type": "application/octet-stream",
      "content-length": String(obj.size),
      etag: obj.httpEtag,
      "cache-control": cacheControl,
    },
  });
}

// /dl/: the launcher's downloads, from the R2 bucket DL (docs/design/launcher.md, "Formats (as
// built)"), and the content packs' files (docs/design/content-packs.md, section h). Read only, and
// never sent to the servers. A key must match one of these in full, so nothing else in the bucket
// can be asked for.
const DL_PATH = "/dl/";
/** An invite link, `/i/<token>`: served the invite page. */
const INVITE_PATH = /^\/i\/[^/]+\/?$/;
const DL_KEYS: RegExp[] = [
  /^index\.json$/,
  /^index\.json\.sig$/,
  /^v\/v[A-Za-z0-9._-]{1,63}\/(windows-x64|linux-x64|macos-universal)\.json$/,
  /^o\/[0-9a-f]{64}$/,
  /^launcher\/latest\.json$/,
  /^launcher\/v[A-Za-z0-9._-]{1,63}\/[A-Za-z0-9._-]{1,128}$/,
  // a content pack's zip, named by the BLAKE3 of its pack.json
  /^p\/[0-9a-f]{64}$/,
  // and the files a pack may hold, unpacked, for the browser (section i's names, and no others)
  /^p\/[0-9a-f]{64}\/(pack\.json|blocks\.json|props\/catalogue\.json|props\/palette\.json|blocks\/tiles\/[a-z0-9_]{1,64}(\.height|\.glow)?\.png|props\/[0-9a-f]{32}\.(voxp|png))$/,
];
/** The index and the launcher's pointer change; everything else is named by a hash or a version. */
const DL_SHORT = new Set(["index.json", "index.json.sig", "launcher/latest.json"]);

function dlAllowed(key: string): boolean {
  if (!DL_KEYS.some((re) => re.test(key))) return false;
  // the file part of a launcher key may match the pattern yet be a path component, not a name
  const last = key.slice(key.lastIndexOf("/") + 1);
  return last !== "." && last !== "..";
}

function dlType(key: string): string {
  if (key.endsWith(".json")) return "application/json";
  if (key.endsWith(".sig")) return "text/plain; charset=utf-8";
  return "application/octet-stream";
}

/** If-None-Match names the object's etag (in a list, or as a weak copy, too). */
function notModified(req: Request, etag: string): boolean {
  const want = etag.replace(/^W\//, "");
  return (req.headers.get("if-none-match") ?? "").split(",").some((s) => s.trim().replace(/^W\//, "") === want);
}

async function download(req: Request, env: Env, path: string): Promise<Response> {
  if (req.method !== "GET" && req.method !== "HEAD") {
    return new Response("method not allowed", { status: 405, headers: { ...SECURITY, allow: "GET, HEAD" } });
  }
  const key = path.slice(DL_PATH.length);
  if (!dlAllowed(key)) return new Response("not found", { status: 404, headers: SECURITY });
  if (!env.DL) return Response.json({ error: "downloads are not set up" }, { status: 503, headers: SECURITY });

  const head = req.method === "HEAD";
  let obj: DlObject | null;
  try {
    obj = head ? await env.DL.head(key) : await env.DL.get(key);
  } catch {
    // R2 had a moment: a JSON 503 the launcher retries, not the Worker's own 500
    return Response.json({ error: "downloads are unavailable, try again" }, { status: 503, headers: { ...SECURITY, "retry-after": "30" } });
  }
  if (!obj) return new Response("not found", { status: 404, headers: SECURITY });

  const cache = DL_SHORT.has(key) ? "public, max-age=60" : "public, max-age=31536000, immutable";
  if (notModified(req, obj.httpEtag)) {
    // the body isn't wanted; let go of it rather than leave the stream open
    obj.body?.cancel().catch(() => {});
    return new Response(null, { status: 304, headers: { ...SECURITY, etag: obj.httpEtag, "cache-control": cache } });
  }
  return new Response(head ? null : (obj.body ?? null), {
    status: 200,
    headers: {
      ...SECURITY,
      etag: obj.httpEtag,
      "content-type": dlType(key),
      "content-length": String(obj.size),
      "cache-control": cache,
    },
  });
}

// /download/<platform>: a stable address for the launcher's installer, for the site's buttons.
// The current version is the one launcher/latest.json names (launcher.yml writes it on every
// launcher release that isn't a pre-release), and the file is the one that release attached on
// GitHub (tools/release/publish.sh), so the buttons never need a new site when a launcher ships.
// Before the first launcher release, or when the pointer can't be read, they go to the releases
// page instead of a broken link.
const DOWNLOAD_PATH = /^\/download\/([a-z-]{1,16})\/?$/;
export const RELEASES_PAGE = "https://github.com/machineink/vox/releases";
/** The installer each platform gets: the file suffix after "vox-launcher-<version>-". */
export const INSTALLERS: Record<string, string> = {
  windows: "windows-x64-setup.exe",
  macos: "macos-universal.dmg",
  linux: "linux-x64.AppImage",
  "linux-deb": "linux-x64.deb",
};
const LATEST_KEY = "launcher/latest.json";
/** The version shape latest.json holds (no leading v; launcher_latest.py strips it). */
const LAUNCHER_VERSION = /^[A-Za-z0-9._-]{1,63}$/;

/** The launcher version latest.json names, without its v; undefined when there is none to read. */
async function latestLauncher(env: Env): Promise<string | undefined> {
  if (!env.DL) return undefined;
  try {
    const obj = await env.DL.get(LATEST_KEY);
    if (!obj?.body) return undefined;
    const doc = (await new Response(obj.body).json()) as { version?: unknown } | null;
    const v = doc?.version;
    return typeof v === "string" && LAUNCHER_VERSION.test(v) ? v : undefined;
  } catch {
    return undefined;
  }
}

/** The GitHub address of a launcher release's installer for `platform`. */
export function installerUrl(version: string, platform: string): string {
  const tag = `launcher-v${version}`;
  return `${RELEASES_PAGE}/download/${tag}/vox-launcher-v${version}-${INSTALLERS[platform]}`;
}

async function installer(req: Request, env: Env, platform: string): Promise<Response> {
  if (req.method !== "GET" && req.method !== "HEAD") {
    return new Response("method not allowed", { status: 405, headers: { ...SECURITY, allow: "GET, HEAD" } });
  }
  if (!(platform in INSTALLERS)) return new Response("not found", { status: 404, headers: SECURITY });
  const version = await latestLauncher(env);
  const to = version ? installerUrl(version, platform) : RELEASES_PAGE;
  // short: the pointer moves with each launcher release
  return new Response(null, { status: 302, headers: { ...SECURITY, location: to, "cache-control": "public, max-age=60" } });
}

// POST /api/support: a support bundle from the game or the launcher (docs/design/support-bundles.md,
// section 6). The Worker checks the type and the length, asks the directory whether this sender may
// send one now (its limiter), then reads the body within the cap, checks the zip's central directory
// and keeps it in the private bucket SUPPORT under the id the directory gave. Nothing is served back
// from that bucket, and no address or account is kept with it. GET /api/support/<id> reads one, for a
// pack moderator only: the directory says yes or no before the bucket is touched.
const SUPPORT_PATH = "/api/support";
const SUPPORT_READ = /^\/api\/support\/(S-[0-9A-HJKMNP-TV-Z]{8})\/?$/;
const SUPPORT_GRANT = "x-support-grant";
const SUPPORT_OFFLINE = "support is offline right now; try again later";

function jsonError(status: number, error: string): Response {
  return Response.json({ error }, { status, headers: { ...SECURITY, "cache-control": "no-store" } });
}

/**
 * The directory's refusal, passed on as a JSON error with its own message. A 5xx from the directory
 * becomes the offline answer (503), as the rest of the API does.
 */
async function refusal(res: Response, fallback: string): Promise<Response> {
  const text = await res.text().catch(() => "");
  let error = fallback;
  try {
    const e = (JSON.parse(text) as { error?: unknown } | null)?.error;
    if (typeof e === "string" && e) error = e;
  } catch {
    // not JSON: the fallback says it
  }
  return jsonError(res.status >= 500 ? 503 : res.status, error);
}

/**
 * Asks the directory a question inside the container, with the visitor's cookie and address (as
 * `reach` sends them). Undefined when the servers can't be reached.
 */
async function askDirectory(req: Request, env: Env, path: string, body: unknown): Promise<Response | undefined> {
  const headers = new Headers({ "content-type": "application/json", [SHARD_HEADER]: "0" });
  const cookie = req.headers.get("cookie");
  if (cookie) headers.set("cookie", cookie);
  // the launcher's device credential: a bundle it sends is tied to its account (the directory reads it)
  const authorization = req.headers.get("authorization");
  if (authorization) headers.set("authorization", authorization);
  const ip = req.headers.get("cf-connecting-ip");
  if (ip) headers.set("cf-connecting-ip", ip);
  // addressed to the host the visitor used (vox.fail or vox.directory): the container is the same
  const forward = new Request(new URL(path, new URL(req.url).origin).toString(), { method: "POST", headers, body: JSON.stringify(body) });
  try {
    return await serversFor(env, 0).fetch(forward);
  } catch {
    return undefined;
  }
}

/**
 * The body, read up to `max` bytes. "long" when it is longer (the stream is let go); "broke" when the
 * client stopped sending (a read that throws, as when a visitor closes the connection mid-upload).
 */
async function readCapped(body: ReadableStream<Uint8Array> | null, max: number): Promise<Uint8Array | "long" | "broke"> {
  if (!body) return new Uint8Array(0);
  const reader = body.getReader();
  const parts: Uint8Array[] = [];
  let total = 0;
  for (;;) {
    const read = await reader.read().catch(() => undefined);
    if (!read) return "broke";
    if (read.done) break;
    total += read.value.byteLength;
    if (total > max) {
      reader.cancel().catch(() => {});
      return "long";
    }
    parts.push(read.value);
  }
  const out = new Uint8Array(total);
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.byteLength;
  }
  return out;
}

async function supportUpload(req: Request, env: Env): Promise<Response> {
  if (!env.SUPPORT) return jsonError(503, "support bundles are not set up");
  const type = (req.headers.get("content-type") ?? "").split(";")[0]!.trim().toLowerCase();
  if (type !== "application/zip") return jsonError(415, "send the bundle as application/zip");
  // the length is said before the body, so a too-big bundle is refused without being read
  const length = req.headers.get("content-length");
  if (length === null) return jsonError(411, "say how long the bundle is (Content-Length)");
  if (!/^[0-9]{1,10}$/.test(length)) return jsonError(400, "Content-Length is a number of bytes");
  const size = Number(length);
  if (size > SUPPORT_MAX) return jsonError(413, "a support bundle is at most 2 MiB");
  if (size === 0) return jsonError(400, "the bundle is empty");

  // the directory's limiter answers before the body is read: a refused sender costs this one call
  const admitted = await askDirectory(req, env, "/api/support/admit", { size });
  if (!admitted) return jsonError(503, SUPPORT_OFFLINE);
  if (admitted.status !== 200) return refusal(admitted, "support bundles can't be sent just now");
  const said = (await admitted.json().catch(() => null)) as { id?: unknown; evict?: unknown } | null;
  const id = said?.id;
  if (typeof id !== "string" || !SUPPORT_ID.test(id)) return jsonError(502, "the directory gave no bundle id");
  // an account's oldest bundles the directory dropped to make room: their bytes go too
  const evict = Array.isArray(said?.evict) ? said.evict.filter((e): e is string => typeof e === "string" && SUPPORT_ID.test(e)) : [];

  const bytes = await readCapped(req.body, SUPPORT_MAX);
  if (bytes === "long") return jsonError(413, "a support bundle is at most 2 MiB");
  if (bytes === "broke") return jsonError(400, "the upload broke off");
  if (bytes.byteLength !== size) return jsonError(400, "the bundle is not the length it said");
  const check = await checkZip(bytes);
  if (!check.ok) return jsonError(400, `not a support bundle: ${check.why}`);
  try {
    await env.SUPPORT.put(id, bytes, { customMetadata: { received: new Date().toISOString(), size: String(size) } });
  } catch {
    return jsonError(503, "couldn't keep the bundle just now; try again");
  }
  for (const old of evict) await env.SUPPORT.delete(old).catch(() => {});
  return Response.json({ id }, { headers: { ...SECURITY, "cache-control": "no-store" } });
}

/** GET /api/support/<id>: a pack moderator's read of a bundle, as an attachment that is never kept. */
async function supportRead(req: Request, env: Env, id: string): Promise<Response> {
  const deleting = req.method === "DELETE";
  if (req.method !== "GET" && req.method !== "HEAD" && !deleting) {
    return new Response("method not allowed", { status: 405, headers: { ...SECURITY, allow: "GET, HEAD, DELETE" } });
  }
  if (!env.SUPPORT) return jsonError(503, "support bundles are not set up");
  // an owner's own AI comes with a one-time grant the directory made for this bundle and this
  // action (it checked the person's token and scope); anyone else is a moderator, by their session
  const grant = req.headers.get(SUPPORT_GRANT);
  if (deleting && !grant) return jsonError(403, "deleting a bundle takes its owner's grant");
  const asked = grant
    ? await askDirectory(req, env, "/api/support/grant", { grant, id, action: deleting ? "delete" : "get" })
    : await askDirectory(req, env, "/api/support/may-read", { id });
  if (!asked) return jsonError(503, SUPPORT_OFFLINE);
  if (asked.status !== 200) return refusal(asked, grant ? "that grant is not good for this" : "only moderators read support bundles");
  if (deleting) {
    try {
      await env.SUPPORT.delete(id);
    } catch {
      return jsonError(503, SUPPORT_OFFLINE);
    }
    return Response.json({ deleted: id }, { headers: { ...SECURITY, "cache-control": "no-store" } });
  }
  let obj;
  try {
    obj = await env.SUPPORT.get(id);
  } catch {
    return jsonError(503, SUPPORT_OFFLINE);
  }
  if (!obj) return jsonError(404, "no such bundle (it may have expired)");
  const headers = {
    ...SECURITY,
    "content-type": "application/zip",
    "content-disposition": `attachment; filename="${id}.zip"`,
    "content-length": String(obj.size),
    "cache-control": "no-store",
  };
  if (req.method === "HEAD" || !obj.body) {
    obj.body?.cancel().catch(() => {});
    return new Response(null, { status: 200, headers });
  }
  return new Response(obj.body, { status: 200, headers });
}

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    const path = url.pathname;
    if (internal(path) && !(await worldApiAllowed(req, env, path))) {
      return Response.json({ error: "not found" }, { status: 404, headers: { ...SECURITY, "cache-control": "no-store" } });
    }
    // ahead of the servers and the site's files: nothing under /packs/ goes anywhere else
    if (path === "/packs" || path.startsWith("/packs/")) return pack(req, env, path);
    if (path.startsWith(DL_PATH)) return download(req, env, path);
    if (path === SUPPORT_PATH && req.method === "POST") return supportUpload(req, env);
    const read = SUPPORT_READ.exec(path);
    if (read?.[1]) return supportRead(req, env, read[1]);
    const wanted = DOWNLOAD_PATH.exec(path);
    if (wanted?.[1]) return installer(req, env, wanted[1]);
    if (path === WORLDS_PATH && req.method === "GET" && url.search === "") return worldsList(req, env, url);
    if (path === ME_PATH && req.method === "GET") {
      const me = await signedOutMe(req, env, url);
      if (me) return me;
    }
    if (starts(path, DYNAMIC) || path === OAUTH_METADATA || isMcp(path)) return toServers(req, env, url);

    // the site's files
    if (req.method !== "GET" && req.method !== "HEAD") {
      return new Response("method not allowed", { status: 405, headers: { ...SECURITY, allow: "GET, HEAD" } });
    }
    if (path.startsWith("/_offline/")) {
      const res = await env.ASSETS.fetch(req);
      return withHeaders(res, siteHeaders(path, res.status));
    }
    if (path.startsWith("/pkg/")) return pkg(req, env, url);
    // an invite link (vox.directory C5): the invite page, whatever the token (the page checks it)
    if (INVITE_PATH.test(path)) {
      const res = await env.ASSETS.fetch(new URL("/invite", url).toString());
      return withHeaders(res, siteHeaders("/invite", res.status));
    }
    const res = await env.ASSETS.fetch(req);
    return withHeaders(res, siteHeaders(path, res.status));
  },
};
