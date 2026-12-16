// The Worker with stand-ins for its files and the servers: the site comes from its files with the
// directory's headers, the browser client in its compressed copies, /api/ /auth/ /w/ go on to the
// servers, the internal routes never do, and the offline answers stand in only when the servers
// can't be reached.

import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { backTo } from "./back";
import { portFor, toContainer } from "./ports";
import { shardOfPath } from "./shard";
import worker, { doName, encodings, type DlBucket, type Env, type WorldsCache } from "./worker";

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
  container.running = false;
  container.probes = 0;
});

/** The servers answer every request with `status` (or can't be reached at all, with "throw"). */
function servers(status: number | "throw") {
  const seen: string[] = [];
  globalThis.fetch = (async (req: Request) => {
    seen.push(new URL(req.url).pathname);
    if (status === "throw") throw new Error("unreachable");
    return new Response(`server ${status}`, { status });
  }) as typeof fetch;
  return seen;
}

/** The servers' Durable Object, which hands requests to the stand-in servers (fetch above). */
const named: string[] = [];
const forwarded: Request[] = [];
/** Whether the container runs, as the Durable Object's isRunning says ("throw": that call fails). */
const container: { running: boolean | "throw"; probes: number } = { running: false, probes: 0 };
const SERVERS: Env["SERVERS"] = {
  idFromName(name) {
    named.push(name);
    return name;
  },
  get() {
    return {
      fetch(req: Request) {
        forwarded.push(req);
        return globalThis.fetch(req);
      },
      async isRunning() {
        container.probes++;
        if (container.running === "throw") throw new Error("the object is down");
        return container.running;
      },
    };
  },
};

/** The Worker's files: `files` by path; anything else is a 404. */
function files(have: Record<string, string>, packs: Env["PACKS"] = packBucket({}).bucket): Env {
  return {
    SERVERS,
    PACKS: packs,
    ASSETS: {
      async fetch(req) {
        const p = new URL(typeof req === "string" ? req : req.url).pathname;
        const body = have[p];
        return body === undefined ? new Response("not found", { status: 404 }) : new Response(body, { status: 200 });
      },
    },
  };
}

const env = files({
  "/": "index",
  "/play": "play page",
  "/invite": "invite page",
  "/assets/models/dog.glb": "dog",
  "/pkg/vox_client_bg.wasm.br": "wasm-br",
  "/pkg/vox_client_bg.wasm.gz": "wasm-gz",
  "/pkg/vox_client.js": "js",
  "/_offline/offline.html": "offline page",
});

const get = (path: string, headers: Record<string, string> = {}) => new Request(`https://vox.fail${path}`, { headers });
const page = (path: string) => get(path, { accept: "text/html" });

describe("the site's files", () => {
  test("pages come from the files, with the directory's headers, never from the servers", async () => {
    const seen = servers(200);
    for (const [path, body] of [
      ["/", "index"],
      ["/play", "play page"],
    ] as const) {
      const r = await worker.fetch(page(path), env);
      expect(r.status).toBe(200);
      expect(await r.text()).toBe(body);
      expect(r.headers.get("cache-control")).toBe("no-cache");
      expect(r.headers.get("x-frame-options")).toBe("DENY");
      expect(r.headers.get("x-content-type-options")).toBe("nosniff");
      expect(r.headers.get("content-security-policy")).toContain("'wasm-unsafe-eval'");
    }
    expect(seen).toEqual([]);
  });

  test("an invite link gets the invite page, never the servers; nothing deeper does", async () => {
    const seen = servers(200);
    for (const path of ["/i/0123456789abcdef0123456789abcdef", "/i/anything/"]) {
      const r = await worker.fetch(page(path), env);
      expect(r.status).toBe(200);
      expect(await r.text()).toBe("invite page");
      expect(r.headers.get("cache-control")).toBe("no-cache");
    }
    expect((await worker.fetch(page("/i/a/b"), env)).status).toBe(404);
    expect(seen).toEqual([]);
  });

  test("game files are kept five minutes; a missing file isn't", async () => {
    servers(200);
    const r = await worker.fetch(get("/assets/models/dog.glb"), env);
    expect(r.headers.get("cache-control")).toBe("public, max-age=300");
    const missing = await worker.fetch(get("/assets/nothing.glb"), env);
    expect(missing.status).toBe(404);
    expect(missing.headers.get("cache-control")).toBe("no-cache");
  });

  test("the browser client goes out in the compressed copy the browser takes", async () => {
    servers(200);
    const br = await worker.fetch(get("/pkg/vox_client_bg.wasm", { "accept-encoding": "gzip, deflate, br" }), env);
    expect(await br.text()).toBe("wasm-br");
    expect(br.headers.get("content-encoding")).toBe("br");
    expect(br.headers.get("content-type")).toBe("application/wasm");
    expect(br.headers.get("cache-control")).toBe("public, max-age=300");
    const gz = await worker.fetch(get("/pkg/vox_client_bg.wasm", { "accept-encoding": "gzip" }), env);
    expect(await gz.text()).toBe("wasm-gz");
    expect(gz.headers.get("content-encoding")).toBe("gzip");
    // a file without compressed copies comes as it is
    const js = await worker.fetch(get("/pkg/vox_client.js", { "accept-encoding": "br" }), env);
    expect(await js.text()).toBe("js");
    expect(js.headers.get("content-encoding")).toBeNull();
  });

  test("the offline page's own files get the site's headers", async () => {
    servers(200);
    const r = await worker.fetch(page("/_offline/offline.html"), env);
    expect(await r.text()).toBe("offline page");
    expect(r.headers.get("content-security-policy")).toContain("frame-ancestors 'none'");
  });

  test("only GET and HEAD for files", async () => {
    servers(200);
    const r = await worker.fetch(new Request("https://vox.fail/play", { method: "POST" }), env);
    expect(r.status).toBe(405);
  });
});

/**
 * The vox-packs bucket with `objects` by key; `gets` lists the keys asked for, in order. As R2 does,
 * a get whose If-None-Match matches the ETag gives the object's details with no body.
 */
function packBucket(objects: Record<string, string>) {
  const gets: string[] = [];
  const bucket: Env["PACKS"] = {
    async get(key, opts) {
      gets.push(key);
      const text = objects[key];
      if (text === undefined) return null;
      const httpEtag = `"${key.slice(0, 16)}"`;
      const size = new TextEncoder().encode(text).byteLength;
      if (opts?.onlyIf.get("if-none-match") === httpEtag) return { size, httpEtag };
      return { body: new Response(text).body!, size, httpEtag };
    },
  };
  return { bucket, gets };
}

/** A bucket that can't be read at all. */
const downBucket: Env["PACKS"] = {
  async get() {
    throw new Error("r2 is down");
  },
};

describe("/packs/: the signed packs", () => {
  const HASH = "ab".repeat(32); // a file or a signed manifest: 64 lower-case hex
  const PUB = "cd".repeat(32); // a publisher's key

  test("a file is read by its hash, kept a year, with its ETag and the CORS header, never from the servers", async () => {
    const seen = servers(200);
    const { bucket, gets } = packBucket({ [HASH]: "file bytes" });
    const r = await worker.fetch(get(`/packs/${HASH}`), { ...env, PACKS: bucket });
    expect(r.status).toBe(200);
    expect(await r.text()).toBe("file bytes");
    expect(r.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    expect(r.headers.get("etag")).toBe(`"${HASH.slice(0, 16)}"`);
    expect(r.headers.get("content-type")).toBe("application/octet-stream");
    expect(r.headers.get("content-length")).toBe("10");
    expect(r.headers.get("access-control-allow-origin")).toBe("*");
    expect(r.headers.get("x-content-type-options")).toBe("nosniff");
    expect(gets).toEqual([HASH]);
    expect(seen).toEqual([]);
  });

  test("a head is kept a minute, under its publisher and name", async () => {
    const { bucket, gets } = packBucket({ [`heads/${PUB}/vox-test`]: "signed head" });
    const r = await worker.fetch(get(`/packs/heads/${PUB}/vox-test`), { ...env, PACKS: bucket });
    expect(await r.text()).toBe("signed head");
    expect(r.headers.get("cache-control")).toBe("public, max-age=60");
    expect(r.headers.get("access-control-allow-origin")).toBe("*");
    expect(gets).toEqual([`heads/${PUB}/vox-test`]);
  });

  test("a head name may be 32 characters and start or end with a digit", async () => {
    for (const name of ["a".repeat(32), "0-x", "vox-1", "x"]) {
      const { bucket } = packBucket({ [`heads/${PUB}/${name}`]: "h" });
      const r = await worker.fetch(get(`/packs/heads/${PUB}/${name}`), { ...env, PACKS: bucket });
      expect(r.status).toBe(200);
    }
  });

  test("HEAD gets the same headers and no body", async () => {
    const { bucket, gets } = packBucket({ [HASH]: "file bytes" });
    const r = await worker.fetch(new Request(`https://vox.fail/packs/${HASH}`, { method: "HEAD" }), { ...env, PACKS: bucket });
    expect(r.status).toBe(200);
    expect(await r.text()).toBe("");
    expect(r.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    expect(r.headers.get("content-length")).toBe("10");
    expect(gets).toEqual([HASH]);
  });

  test("a GET whose If-None-Match matches the ETag is a 304 with no body; a file that differs is sent", async () => {
    const { bucket, gets } = packBucket({ [HASH]: "file bytes" });
    const e: Env = { ...env, PACKS: bucket };
    const same = await worker.fetch(get(`/packs/${HASH}`, { "if-none-match": `"${HASH.slice(0, 16)}"` }), e);
    expect(same.status).toBe(304);
    expect(await same.text()).toBe("");
    expect(same.headers.get("etag")).toBe(`"${HASH.slice(0, 16)}"`);
    expect(same.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    expect(same.headers.get("access-control-allow-origin")).toBe("*");
    const other = await worker.fetch(get(`/packs/${HASH}`, { "if-none-match": '"0000000000000000"' }), e);
    expect(other.status).toBe(200);
    expect(await other.text()).toBe("file bytes");
    expect(gets).toEqual([HASH, HASH]);
  });

  test("a head revalidates to a 304 the same way, kept a minute", async () => {
    const key = `heads/${PUB}/vox-test`;
    const { bucket } = packBucket({ [key]: "signed head" });
    const etag = `"${key.slice(0, 16)}"`;
    const again = await worker.fetch(get(`/packs/${key}`, { "if-none-match": etag }), { ...env, PACKS: bucket });
    expect(again.status).toBe(304);
    expect(again.headers.get("etag")).toBe(etag);
    expect(again.headers.get("cache-control")).toBe("public, max-age=60");
  });

  test("when the bucket can't be read, a pack is a 503 with the pack headers, not kept", async () => {
    const e: Env = { ...env, PACKS: downBucket };
    const r = await worker.fetch(get(`/packs/${HASH}`), e);
    expect(r.status).toBe(503);
    expect(r.headers.get("cache-control")).toBe("no-store");
    expect(r.headers.get("access-control-allow-origin")).toBe("*");
    expect(r.headers.get("x-content-type-options")).toBe("nosniff");
    const head = await worker.fetch(new Request(`https://vox.fail/packs/heads/${PUB}/vox-test`, { method: "HEAD" }), e);
    expect(head.status).toBe(503);
    expect(head.headers.get("cache-control")).toBe("no-store");
  });

  test("a missing object is a 404 that is not kept", async () => {
    const { bucket, gets } = packBucket({});
    const r = await worker.fetch(get(`/packs/${HASH}`), { ...env, PACKS: bucket });
    expect(r.status).toBe(404);
    expect(r.headers.get("cache-control")).toBe("no-store");
    expect(gets).toEqual([HASH]);
  });

  test("any other name under /packs/ is a 404: never read from the bucket, never sent to the servers, no listing", async () => {
    const seen = servers(200);
    const { bucket, gets } = packBucket({ [HASH]: "file bytes" });
    const e: Env = { ...env, PACKS: bucket };
    for (const path of [
      "/packs",
      "/packs/",
      `/packs/${HASH.slice(2)}`, // 62 hex
      `/packs/${HASH}0`, // 65 hex
      `/packs/${"AB".repeat(32)}`, // upper case
      `/packs/${HASH}/`,
      `/packs/${HASH}/extra`,
      `/packs/${HASH}/..`, // the URL drops the dot segments; what is left is not a name
      `/packs/${HASH}%00`,
      `/packs/heads/${PUB}`,
      `/packs/heads/${PUB}/`,
      `/packs/heads/${PUB}/Bad_Name`,
      `/packs/heads/${PUB}/-lead`,
      `/packs/heads/${PUB}/trail-`,
      `/packs/heads/${PUB}/${"a".repeat(33)}`,
      `/packs/heads/${PUB.slice(2)}/vox-test`,
      "/packs/..%2F..%2Fsecret",
      "/packs/%2e%2e%2fsecret",
    ]) {
      const r = await worker.fetch(get(path), e);
      expect({ path, status: r.status }).toEqual({ path, status: 404 });
    }
    expect(gets).toEqual([]);
    expect(seen).toEqual([]);
  });

  test("a pack name takes GET and HEAD only", async () => {
    const { bucket, gets } = packBucket({ [HASH]: "file bytes" });
    const r = await worker.fetch(new Request(`https://vox.fail/packs/${HASH}`, { method: "POST" }), { ...env, PACKS: bucket });
    expect(r.status).toBe(405);
    expect(r.headers.get("allow")).toBe("GET, HEAD");
    expect(gets).toEqual([]);
  });
});

describe("the servers", () => {
  test("/api/, /auth/ and /w/ go on to them, answers unchanged (the directory's 503 too)", async () => {
    for (const status of [200, 302, 404, 503]) {
      const seen = servers(status);
      for (const path of ["/api/me", "/auth/discord", "/w/void/ws"]) {
        const r = await worker.fetch(get(path), env);
        expect(r.status).toBe(status);
        expect(await r.text()).toBe(`server ${status}`);
      }
      expect(seen).toEqual(["/api/me", "/auth/discord", "/w/void/ws"]);
    }
  });

  test("the OAuth metadata goes on to them, and nothing else under /.well-known/", async () => {
    const seen = servers(200);
    const r = await worker.fetch(get("/.well-known/oauth-authorization-server"), env);
    expect(r.status).toBe(200);
    expect(await r.text()).toBe("server 200");
    await worker.fetch(get("/.well-known/oauth-authorization-server-other"), env);
    expect(seen).toEqual(["/.well-known/oauth-authorization-server"]);
  });

  test("vox.directory is served the same as vox.fail: pages from the files, the API from the servers (B1a)", async () => {
    const seen = servers(200);
    const p = await worker.fetch(new Request("https://vox.directory/play", { headers: { accept: "text/html" } }), env);
    expect(p.status).toBe(200);
    expect(await p.text()).toBe("play page");
    for (const path of ["/api/me", "/auth/discord", "/.well-known/oauth-authorization-server"]) {
      const r = await worker.fetch(new Request(`https://vox.directory${path}`), env);
      expect(r.status).toBe(200);
      expect(await r.text()).toBe("server 200");
    }
    expect(seen).toEqual(["/api/me", "/auth/discord", "/.well-known/oauth-authorization-server"]);
  });

  test("they're one Durable Object, told the visitor's address", async () => {
    servers(200);
    named.length = 0;
    forwarded.length = 0;
    await worker.fetch(get("/api/me", { "cf-connecting-ip": "203.0.113.7" }), env);
    expect(named).toEqual(["vox"]);
    expect(forwarded[0]?.headers.get("cf-connecting-ip")).toBe("203.0.113.7");
  });

  test("worlds go to vox-host, the rest to the directory", () => {
    expect(portFor("/w/void/ws")).toBe(7790);
    expect(portFor("/w/void/")).toBe(7790);
    expect(portFor("/api/me")).toBe(7700);
    expect(portFor("/auth/discord")).toBe(7700);
  });

  test("a request goes to the container over plain HTTP, otherwise unchanged", async () => {
    const req = new Request("https://vox.fail/api/signin?x=1", {
      method: "POST",
      headers: { "content-type": "application/json", "cf-connecting-ip": "203.0.113.7", cookie: "s=1" },
      body: '{"name":"a"}',
    });
    const out = toContainer(req);
    expect(out.url).toBe("http://container/api/signin?x=1");
    expect(out.method).toBe("POST");
    expect(out.headers.get("cf-connecting-ip")).toBe("203.0.113.7");
    expect(out.headers.get("cookie")).toBe("s=1");
    expect(await out.text()).toBe('{"name":"a"}');
    const ws = toContainer(new Request("https://vox.fail/w/void/ws", { headers: { upgrade: "websocket" } }));
    expect(ws.url).toBe("http://container/w/void/ws");
    expect(ws.headers.get("upgrade")).toBe("websocket");
  });

  test("the internal routes never reach them", async () => {
    const seen = servers(200);
    for (const path of ["/api/world/report", "/api/world/void/rules", "/api/host/instance", "/api/host/support-bundle", "/w/void/link", "/w/7781/link/", "/link"]) {
      const r = await worker.fetch(new Request(`https://vox.fail${path}`, { method: "POST" }), env);
      expect(r.status).toBe(404);
    }
    expect(seen).toEqual([]);
  });

  test("reports from the site's form go on to the directory (not mistaken for a world's report)", async () => {
    const seen = servers(200);
    const r = await worker.fetch(
      new Request("https://vox.fail/api/report", { method: "POST", headers: { "content-type": "application/json" }, body: "{}" }),
      env,
    );
    expect(r.status).toBe(200);
    expect(seen).toEqual(["/api/report"]);
    expect(portFor("/api/report")).toBe(7700);
  });

  for (const status of [530, 502, 522, "throw"] as const) {
    test(`when they can't be reached (${status}), the API says vox is offline`, async () => {
      servers(status);
      const r = await worker.fetch(get("/api/me", { accept: "application/json" }), env);
      expect(r.status).toBe(503);
      expect(((await r.json()) as { error: string }).error).toStartWith("vox is offline");
      expect(r.headers.get("cache-control")).toBe("no-store");
    });
  }

  test("a sign-in page while they're down gets the offline page", async () => {
    servers(530);
    const r = await worker.fetch(page("/auth/discord"), env);
    expect(r.status).toBe(503);
    expect(await r.text()).toBe("offline page");
  });

  test("a world's socket keeps Cloudflare's answer", async () => {
    servers(530);
    const r = await worker.fetch(get("/w/void/ws"), env);
    expect(r.status).toBe(530);
  });
});

test("the offline page's Try again goes back only to a page of this site", () => {
  const here = "https://vox.fail";
  expect(backTo("?back=%2Fplay%3Fworld%3Dvoid", here)).toBe("/play?world=void");
  expect(backTo("", here)).toBe("/");
  const bad = ["https://evil.example/", "//evil.example/", "/\\evil.example", "/\\/evil.example", "javascript:alert(1)",
    "/\t/evil.example", "/\n/evil.example", "/ /evil.example", "/_offline/offline.html"];
  for (const b of bad) expect(backTo(`?back=${encodeURIComponent(b)}`, here)).toBe("/");
  // an encoded backslash stays a harmless part of a path here
  expect(backTo("?back=%2F%255C%2Fx", here)).toBe("/%5C/x");
});

test("Accept-Encoding: q=0 refuses an encoding", () => {
  expect([...encodings("gzip, deflate, br")]).toEqual(["gzip", "deflate", "br"]);
  expect(encodings("br;q=0, gzip").has("br")).toBe(false);
  expect(encodings("br;q=0.5").has("br")).toBe(true);
  expect(encodings("").size).toBe(0);
});

/** A cache that keeps what it's given by URL, as the Cache API does (without the network). */
class FakeCache implements WorldsCache {
  kept = new Map<string, Response>();
  puts = 0;
  async match(req: Request) {
    return this.kept.get(req.url)?.clone();
  }
  async put(req: Request, res: Response) {
    this.puts++;
    this.kept.set(req.url, res.clone());
  }
}

describe("GET /api/worlds", () => {
  const LIST = '{"worlds":[{"id":"void","name":"The Void","url":"/w/void/ws"}],"downloads":[],"sign_in_with":["steam","discord"]}';
  const realNow = Date.now;
  let now = 0;
  beforeEach(() => {
    now = 1_000_000;
    Date.now = () => now;
  });
  afterEach(() => {
    Date.now = realNow;
  });

  /** The directory answers /api/worlds with the list (200) or `answer`; "throw" when unreachable. */
  function directory() {
    const seen: string[] = [];
    const state: { answer: number | "throw" } = { answer: 200 };
    globalThis.fetch = (async (req: Request) => {
      const path = new URL(req.url).pathname;
      seen.push(path);
      if (state.answer === "throw") throw new Error("unreachable");
      if (path === "/api/worlds" && state.answer === 200) {
        return new Response(LIST, { status: 200, headers: { "content-type": "application/json" } });
      }
      return new Response(`server ${state.answer}`, { status: state.answer });
    }) as typeof fetch;
    return { seen, state };
  }

  test("a copy under a minute old answers without the servers", async () => {
    const { seen } = directory();
    const cache = new FakeCache();
    const e: Env = { ...env, CACHE: cache };
    const first = await worker.fetch(get("/api/worlds"), e);
    expect(await first.text()).toBe(LIST);
    now += 30_000;
    const again = await worker.fetch(get("/api/worlds"), e);
    expect(again.status).toBe(200);
    expect(await again.text()).toBe(LIST);
    expect(again.headers.get("cache-control")).toBe("public, max-age=60");
    expect(again.headers.get("x-content-type-options")).toBe("nosniff");
    expect(seen).toEqual(["/api/worlds"]);
    // a minute on, the servers are asked again
    container.running = true;
    now += 31_000;
    await worker.fetch(get("/api/worlds"), e);
    expect(seen).toEqual(["/api/worlds", "/api/worlds"]);
  });

  test("a miss goes to the servers once and is kept under a synthetic key", async () => {
    const { seen } = directory();
    const cache = new FakeCache();
    const r = await worker.fetch(get("/api/worlds"), { ...env, CACHE: cache });
    expect(await r.text()).toBe(LIST);
    expect(seen).toEqual(["/api/worlds"]);
    expect(cache.puts).toBe(1);
    expect([...cache.kept.keys()]).toEqual(["https://vox.fail/__cache/api/worlds"]);
  });

  for (const down of [502, 530, "throw"] as const) {
    test(`when the servers are down (${down}), the last copy answers, marked no-store`, async () => {
      const { seen, state } = directory();
      const cache = new FakeCache();
      const e: Env = { ...env, CACHE: cache };
      await worker.fetch(get("/api/worlds"), e);
      container.running = true;
      now += 5 * 60_000;
      state.answer = down;
      const r = await worker.fetch(get("/api/worlds"), e);
      expect(r.status).toBe(200);
      expect(await r.text()).toBe(LIST);
      expect(r.headers.get("cache-control")).toBe("no-store");
      expect(r.headers.get("x-content-type-options")).toBe("nosniff");
      expect(seen).toEqual(["/api/worlds", "/api/worlds"]);
      expect(cache.puts).toBe(1);
    });
  }

  test("with no copy and the servers down, it's the offline 503", async () => {
    const { state } = directory();
    const cache = new FakeCache();
    state.answer = 530;
    const r = await worker.fetch(get("/api/worlds", { accept: "application/json" }), { ...env, CACHE: cache });
    expect(r.status).toBe(503);
    expect(((await r.json()) as { error: string }).error).toStartWith("vox is offline");
    expect(cache.puts).toBe(0);
  });

  test("only a plain GET of /api/worlds is kept: POST, a query, other /api/ paths and the directory's 503 are not", async () => {
    const { seen, state } = directory();
    const cache = new FakeCache();
    const e: Env = { ...env, CACHE: cache };
    await worker.fetch(new Request("https://vox.fail/api/worlds", { method: "POST" }), e);
    await worker.fetch(get("/api/worlds?x=1"), e);
    await worker.fetch(get("/api/me"), e);
    await worker.fetch(get("/api/me"), e);
    expect(seen).toEqual(["/api/worlds", "/api/worlds", "/api/me", "/api/me"]);
    expect(cache.puts).toBe(0);
    state.answer = 503;
    for (let i = 0; i < 2; i++) {
      const r = await worker.fetch(get("/api/worlds"), e);
      expect(r.status).toBe(503);
      expect(await r.text()).toBe("server 503");
    }
    expect(cache.puts).toBe(0);
    expect(seen.length).toBe(6);
  });

  test("with a stored copy, an anonymous /api/me answers from it and never reaches the servers", async () => {
    const { seen } = directory();
    const e: Env = { ...env, CACHE: new FakeCache() };
    await worker.fetch(get("/api/worlds"), e); // the one visit that stores the copy
    seen.length = 0;
    const r = await worker.fetch(get("/api/me", { accept: "application/json" }), e);
    expect(r.status).toBe(200);
    expect(await r.json()).toEqual({ name: null, sign_in_with: ["steam", "discord"] });
    expect(r.headers.get("cache-control")).toBe("no-store");
    expect(r.headers.get("x-frame-options")).toBe("DENY");
    expect(seen).toEqual([]);
    expect(container.probes).toBe(0);
  });

  test("the copy's sign_in_through list comes along; a malformed one sends /api/me to the directory", async () => {
    const { seen } = directory();
    const cache = new FakeCache();
    const e: Env = { ...env, CACHE: cache };
    const through = [{ authorize: "https://vox.directory/auth/oauth/authorize", client_id: "vox-fail", redirect_uri: "https://vox.fail/signed-in" }];
    const keep = (extra: object) =>
      cache.kept.set(
        "https://vox.fail/__cache/api/worlds",
        new Response(JSON.stringify({ worlds: [], downloads: [], sign_in_with: ["steam"], ...extra }), { headers: { "x-vox-stored": String(now) } }),
      );
    keep({ sign_in_through: through });
    let r = await worker.fetch(get("/api/me"), e);
    expect(await r.json()).toEqual({ name: null, sign_in_with: ["steam"], sign_in_through: through });
    expect(seen).toEqual([]);
    for (const bad of ["x", [1], [{ authorize: "a", client_id: "b" }], [{ ...through[0], redirect_uri: 3 }]]) {
      keep({ sign_in_through: bad });
      seen.length = 0;
      r = await worker.fetch(get("/api/me"), e);
      expect(seen).toEqual(["/api/me"]);
    }
  });

  test("any vox_session cookie, even a stale or empty one, sends /api/me to the directory", async () => {
    const { seen } = directory();
    const e: Env = { ...env, CACHE: new FakeCache() };
    await worker.fetch(get("/api/worlds"), e);
    seen.length = 0;
    for (const cookie of ["vox_session=abc", "theme=dark; vox_session=abc", "theme=dark;vox_session=", "vox_session=abc, theme=dark"]) {
      const r = await worker.fetch(get("/api/me", { cookie }), e);
      expect(await r.text()).toBe("server 200");
    }
    expect(seen).toEqual(["/api/me", "/api/me", "/api/me", "/api/me"]);
  });

  test("a bearer credential (the launcher's device) sends /api/me to the directory, not the signed-out copy", async () => {
    const { seen } = directory();
    const e: Env = { ...env, CACHE: new FakeCache() };
    await worker.fetch(get("/api/worlds"), e);
    seen.length = 0;
    const r = await worker.fetch(get("/api/me", { authorization: "Bearer vl1_" + "0".repeat(64) }), e);
    expect(await r.text()).toBe("server 200");
    expect(seen).toEqual(["/api/me"]);
  });

  test("other cookies, even ones whose name starts with vox_session, don't count as the session", async () => {
    const { seen } = directory();
    const e: Env = { ...env, CACHE: new FakeCache() };
    await worker.fetch(get("/api/worlds"), e);
    seen.length = 0;
    const r = await worker.fetch(get("/api/me", { cookie: "vox_sessions=1; theme=dark" }), e);
    expect(await r.json()).toEqual({ name: null, sign_in_with: ["steam", "discord"] });
    expect(seen).toEqual([]);
  });

  test("without a stored copy, or one from before sign_in_with was added, an anonymous /api/me goes to the directory", async () => {
    const { seen } = directory();
    const cache = new FakeCache();
    const e: Env = { ...env, CACHE: cache };
    await worker.fetch(get("/api/me"), e);
    expect(seen).toEqual(["/api/me"]);
    cache.kept.set("https://vox.fail/__cache/api/worlds", new Response(JSON.stringify({ worlds: [], downloads: [] }), { headers: { "x-vox-stored": String(now) } }));
    seen.length = 0;
    await worker.fetch(get("/api/me"), e);
    expect(seen).toEqual(["/api/me"]);
  });

  test("HEAD, POST and a query string always go to the directory", async () => {
    const { seen } = directory();
    const e: Env = { ...env, CACHE: new FakeCache() };
    await worker.fetch(get("/api/worlds"), e);
    seen.length = 0;
    await worker.fetch(new Request("https://vox.fail/api/me", { method: "HEAD" }), e);
    await worker.fetch(new Request("https://vox.fail/api/me", { method: "POST" }), e);
    await worker.fetch(get("/api/me?x=1"), e);
    await worker.fetch(new Request("https://vox.fail/api/worlds", { method: "HEAD" }), e);
    expect(seen).toEqual(["/api/me", "/api/me", "/api/me", "/api/worlds"]);
  });

  test("with a stored copy and the container asleep, /api/worlds answers from it without waking the container", async () => {
    const { seen } = directory();
    const e: Env = { ...env, CACHE: new FakeCache() };
    await worker.fetch(get("/api/worlds"), e); // the one visit that stores the copy
    seen.length = 0;
    now += 30_000;
    const fresh = await worker.fetch(get("/api/worlds"), e);
    expect(fresh.headers.get("cache-control")).toBe("public, max-age=60");
    expect(container.probes).toBe(0);
    now += 5 * 60_000;
    const stale = await worker.fetch(get("/api/worlds"), e);
    expect(await stale.text()).toBe(LIST);
    expect(stale.headers.get("cache-control")).toBe("no-store");
    expect(stale.headers.get("x-content-type-options")).toBe("nosniff");
    expect(seen).toEqual([]);
    expect(container.probes).toBe(1);
  });

  test("with the container running, a stale copy refreshes through the servers", async () => {
    const { seen } = directory();
    const cache = new FakeCache();
    const e: Env = { ...env, CACHE: cache };
    await worker.fetch(get("/api/worlds"), e);
    container.running = true;
    now += 5 * 60_000;
    seen.length = 0;
    const r = await worker.fetch(get("/api/worlds"), e);
    expect(await r.text()).toBe(LIST);
    expect(r.headers.get("cache-control")).toBe("public, max-age=60");
    expect(seen).toEqual(["/api/worlds"]);
    expect(cache.puts).toBe(2);
  });

  test("if the Durable Object can't say whether the container runs, a stale copy refreshes through the servers as before", async () => {
    const { seen } = directory();
    const e: Env = { ...env, CACHE: new FakeCache() };
    await worker.fetch(get("/api/worlds"), e);
    container.running = "throw";
    now += 5 * 60_000;
    seen.length = 0;
    const r = await worker.fetch(get("/api/worlds"), e);
    expect(r.headers.get("cache-control")).toBe("public, max-age=60");
    expect(seen).toEqual(["/api/worlds"]);
    expect(container.probes).toBe(1);
  });
});

describe("downloads under /dl/", () => {
  const HASH = "a".repeat(64);
  const objects: Record<string, string> = {
    "index.json": '{"schema":1}',
    "index.json.sig": "ab".repeat(64),
    "v/v0.3.0/linux-x64.json": '{"schema":1,"version":"v0.3.0"}',
    [`o/${HASH}`]: "file bytes",
    "launcher/latest.json": '{"schema":1}',
    "launcher/v0.3.0/vox-launcher": "launcher bytes",
    [`p/${HASH}`]: "zip bytes",
    [`p/${HASH}/pack.json`]: '{"schema":1}',
    [`p/${HASH}/blocks/tiles/cave_stone.height.png`]: "png bytes",
  };

  /** A stand-in for the R2 bucket DL: `objects` by key; `asked` lists every key it was read for. */
  function bucket(have: Record<string, string>) {
    const asked: string[] = [];
    const find = (key: string) => {
      asked.push(key);
      const body = have[key];
      if (body === undefined) return null;
      return { size: new TextEncoder().encode(body).byteLength, httpEtag: `"${key}"`, body: new Response(body).body };
    };
    const b: DlBucket & { asked: string[] } = {
      asked,
      async get(key) {
        return find(key);
      },
      async head(key) {
        const o = find(key);
        return o && { size: o.size, httpEtag: o.httpEtag };
      },
    };
    return b;
  }

  const dl = bucket(objects);
  const withBucket: Env = { ...env, DL: dl };

  beforeEach(() => {
    dl.asked.length = 0;
    named.length = 0;
    forwarded.length = 0;
  });

  test("the index is served with a minute's max-age, its type and etag", async () => {
    const seen = servers(200);
    const r = await worker.fetch(get("/dl/index.json"), withBucket);
    expect(r.status).toBe(200);
    expect(await r.text()).toBe('{"schema":1}');
    expect(r.headers.get("cache-control")).toBe("public, max-age=60");
    expect(r.headers.get("content-type")).toBe("application/json");
    expect(r.headers.get("etag")).toBe('"index.json"');
    expect(r.headers.get("content-length")).toBe("12");
    expect(r.headers.get("x-content-type-options")).toBe("nosniff");
    const sig = await worker.fetch(get("/dl/index.json.sig"), withBucket);
    expect(sig.headers.get("content-type")).toBe("text/plain; charset=utf-8");
    expect(sig.headers.get("cache-control")).toBe("public, max-age=60");
    const latest = await worker.fetch(get("/dl/launcher/latest.json"), withBucket);
    expect(latest.headers.get("cache-control")).toBe("public, max-age=60");
    expect(seen).toEqual([]);
  });

  test("an object is served immutable, as bytes, with its etag", async () => {
    servers(200);
    const r = await worker.fetch(get(`/dl/o/${HASH}`), withBucket);
    expect(await r.text()).toBe("file bytes");
    expect(r.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    expect(r.headers.get("content-type")).toBe("application/octet-stream");
    expect(r.headers.get("etag")).toBe(`"o/${HASH}"`);
    const manifest = await worker.fetch(get("/dl/v/v0.3.0/linux-x64.json"), withBucket);
    expect(manifest.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    expect(manifest.headers.get("content-type")).toBe("application/json");
    const launcher = await worker.fetch(get("/dl/launcher/v0.3.0/vox-launcher"), withBucket);
    expect(await launcher.text()).toBe("launcher bytes");
    expect(launcher.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
  });

  test("a content pack's zip and files are served immutable", async () => {
    const seen = servers(200);
    const zip = await worker.fetch(get(`/dl/p/${HASH}`), withBucket);
    expect(await zip.text()).toBe("zip bytes");
    expect(zip.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    expect(zip.headers.get("etag")).toBe(`"p/${HASH}"`);
    const json = await worker.fetch(get(`/dl/p/${HASH}/pack.json`), withBucket);
    expect(await json.text()).toBe('{"schema":1}');
    expect(json.headers.get("content-type")).toBe("application/json");
    expect(json.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    const tile = await worker.fetch(get(`/dl/p/${HASH}/blocks/tiles/cave_stone.height.png`), withBucket);
    expect(await tile.text()).toBe("png bytes");
    expect(tile.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    expect(seen).toEqual([]);
  });

  test("only the names a pack may hold are asked of the bucket under p/", async () => {
    servers(200);
    const voxp = `props/${"0123456789abcdef".repeat(2)}.voxp`;
    for (const name of ["blocks.json", "props/catalogue.json", "props/palette.json", "blocks/tiles/a.png", "blocks/tiles/a.glow.png", voxp]) {
      const r = await worker.fetch(get(`/dl/p/${HASH}/${name}`), withBucket);
      expect([name, r.status]).toEqual([name, 404]); // allowed, and absent from the stand-in bucket
    }
    expect(dl.asked.length).toBe(6);
    dl.asked.length = 0;
    for (const path of [
      `/dl/p/${"a".repeat(63)}`,
      `/dl/p/${"a".repeat(65)}`,
      `/dl/p/${"A".repeat(64)}`,
      `/dl/p/${HASH}/`,
      `/dl/p/${HASH}/..`,
      `/dl/p/${HASH}/../pack.json`,
      `/dl/p/${HASH}/other.json`,
      `/dl/p/${HASH}/blocks/tiles/Bad.png`,
      `/dl/p/${HASH}/blocks/tiles/a/b.png`,
      `/dl/p/${HASH}/blocks/tiles/a.txt`,
      `/dl/p/${HASH}/props/${"a".repeat(31)}.voxp`,
      `/dl/p/${HASH}/props/${"a".repeat(32)}.exe`,
      `/dl/p/${HASH}/props/other.json`,
      `/dl/p/${HASH}/pack.json/x`,
    ]) {
      const r = await worker.fetch(get(path), withBucket);
      expect([path, r.status]).toEqual([path, 404]);
    }
    expect(dl.asked).toEqual([]);
  });

  test("HEAD reads the head, not the body, and sends none", async () => {
    servers(200);
    const r = await worker.fetch(new Request("https://vox.fail/dl/index.json", { method: "HEAD" }), withBucket);
    expect(r.status).toBe(200);
    expect(r.body).toBeNull();
    expect(r.headers.get("content-length")).toBe("12");
    expect(r.headers.get("etag")).toBe('"index.json"');
    expect(r.headers.get("cache-control")).toBe("public, max-age=60");
    expect(dl.asked).toEqual(["index.json"]);
    const missing = await worker.fetch(new Request(`https://vox.fail/dl/o/${"b".repeat(64)}`, { method: "HEAD" }), withBucket);
    expect(missing.status).toBe(404);
  });

  test("a matching if-none-match gets 304 with no body; another etag gets the object", async () => {
    servers(200);
    const same = await worker.fetch(get("/dl/index.json", { "if-none-match": '"index.json"' }), withBucket);
    expect(same.status).toBe(304);
    expect(same.body).toBeNull();
    expect(same.headers.get("etag")).toBe('"index.json"');
    expect(same.headers.get("cache-control")).toBe("public, max-age=60");
    const listed = await worker.fetch(get("/dl/index.json", { "if-none-match": 'W/"old", "index.json"' }), withBucket);
    expect(listed.status).toBe(304);
    const other = await worker.fetch(get("/dl/index.json", { "if-none-match": '"old"' }), withBucket);
    expect(other.status).toBe(200);
    expect(await other.text()).toBe('{"schema":1}');
  });

  test("a key that isn't allowed is a 404, and the bucket is never asked", async () => {
    const seen = servers(200);
    for (const path of [
      "/dl/o/XYZ",
      `/dl/o/${"a".repeat(63)}`,
      `/dl/o/${"a".repeat(65)}`,
      "/dl/v/v1/linux-arm.json",
      "/dl/index.json.bak",
      "/dl/launcher/v1/.",
      "/dl/launcher/v1/..",
      "/dl/launcher/v1/a/b",
      "/dl/../index.json", // the URL is normalised to /index.json, which is not under /dl/
      "/dl/nothing.json",
    ]) {
      const r = await worker.fetch(get(path), withBucket);
      expect([path, r.status]).toEqual([path, 404]);
    }
    expect(dl.asked).toEqual([]);
    expect(seen).toEqual([]);
  });

  test("a missing object is a 404", async () => {
    servers(200);
    const r = await worker.fetch(get(`/dl/o/${"b".repeat(64)}`), withBucket);
    expect(r.status).toBe(404);
    expect(dl.asked).toEqual([`o/${"b".repeat(64)}`]);
  });

  test("only GET and HEAD: anything else is a 405 that says so", async () => {
    servers(200);
    const r = await worker.fetch(new Request("https://vox.fail/dl/index.json", { method: "POST" }), withBucket);
    expect(r.status).toBe(405);
    expect(r.headers.get("allow")).toBe("GET, HEAD");
    expect(dl.asked).toEqual([]);
  });

  test("with no bucket bound, it's a JSON 503", async () => {
    servers(200);
    const r = await worker.fetch(get("/dl/index.json"), env);
    expect(r.status).toBe(503);
    expect(r.headers.get("content-type")).toContain("application/json");
    expect(await r.json()).toEqual({ error: "downloads are not set up" });
  });

  test("nothing under /dl/ reaches the servers", async () => {
    const seen = servers(200);
    for (const path of ["/dl/index.json", `/dl/o/${HASH}`, "/dl/nothing", "/dl/launcher/v1/.."]) {
      await worker.fetch(get(path), withBucket);
      await worker.fetch(get(path), env);
    }
    await worker.fetch(new Request("https://vox.fail/dl/index.json", { method: "POST" }), withBucket);
    expect(seen).toEqual([]);
    expect(named).toEqual([]);
    expect(forwarded).toEqual([]);
  });
});

describe("the launcher's installers at /download/<platform>", () => {
  function pointer(latest: string | undefined): Env {
    return {
      ...env,
      DL: {
        async get(key) {
          if (key !== "launcher/latest.json" || latest === undefined) return null;
          return { size: latest.length, httpEtag: '"l"', body: new Response(latest).body };
        },
        async head() {
          return null;
        },
      },
    };
  }

  test("each platform goes to the installer of the version latest.json names", async () => {
    const seen = servers(200);
    const withLatest = pointer('{"version":"0.2.0","platforms":{}}');
    const base = "https://github.com/machineink/vox/releases/download/launcher-v0.2.0/vox-launcher-v0.2.0-";
    for (const [platform, file] of [
      ["windows", "windows-x64-setup.exe"],
      ["macos", "macos-universal.dmg"],
      ["linux", "linux-x64.AppImage"],
      ["linux-deb", "linux-x64.deb"],
    ] as const) {
      const r = await worker.fetch(get(`/download/${platform}`), withLatest);
      expect(r.status).toBe(302);
      expect(r.headers.get("location")).toBe(base + file);
      expect(r.headers.get("cache-control")).toBe("public, max-age=60");
    }
    expect(seen).toEqual([]);
  });

  test("with no launcher released yet, or a pointer that doesn't read, the releases page", async () => {
    servers(200);
    for (const e of [env, pointer(undefined), pointer("not json"), pointer('{"version":"../x"}'), pointer("{}")]) {
      const r = await worker.fetch(get("/download/windows"), e);
      expect(r.status).toBe(302);
      expect(r.headers.get("location")).toBe("https://github.com/machineink/vox/releases");
    }
  });

  test("an unknown platform is a 404, and only GET and HEAD are taken", async () => {
    servers(200);
    const withLatest = pointer('{"version":"0.2.0"}');
    expect((await worker.fetch(get("/download/amiga"), withLatest)).status).toBe(404);
    const post = await worker.fetch(new Request("https://vox.fail/download/windows", { method: "POST" }), withLatest);
    expect(post.status).toBe(405);
  });
});

describe("page CSP", () => {
  test("a page gets a fresh script nonce, and nothing looser", async () => {
    const { pageCsp } = await import("./worker");
    const a = pageCsp(), b = pageCsp();
    expect(a).toMatch(/script-src 'self' 'nonce-[A-Za-z0-9+/=]{24}' 'wasm-unsafe-eval'/);
    expect(a).not.toBe(b);
    const script = a.split(";").find((d) => d.trim().startsWith("script-src")) ?? "";
    expect(script).not.toContain("unsafe-inline");
    expect(a).toContain("frame-ancestors 'none'");
  });
  test("a page from the site has a nonce, and other files keep the plain CSP", async () => {
    const { siteHeaders, pageCsp } = await import("./worker");
    expect(siteHeaders("/assets/x.png", 200)["content-security-policy"]).not.toContain("nonce-");
    expect(pageCsp()).toContain("nonce-");
  });
});

// VOX_SHARDS (docs/design/crossings-and-shards.md, section 6). atlas-moon-40-19 is shard 1 of 4 with
// the default region (shard.test.ts).
describe("shards", () => {
  const TILE = "/w/atlas-moon-40-19/ws";
  const SECRET = "test-world-secret";
  const sharded: Env = { ...env, VOX_SHARDS: "4", VOX_WORLD_SECRET: SECRET };
  const bearer = { authorization: `Bearer ${SECRET}` };

  beforeEach(() => {
    named.length = 0;
    forwarded.length = 0;
  });

  test("with VOX_SHARDS unset a world goes to the one Durable Object, with no x-vox-shard", async () => {
    servers(200);
    await worker.fetch(get("/w/atlas-home-200-10/ws", { "x-vox-shard": "9" }), env);
    expect(named).toEqual(["vox"]);
    expect(forwarded[0]?.headers.has("x-vox-shard")).toBe(false);
  });

  test("with VOX_SHARDS set, a tile goes to its shard's object and the directory stays on vox", async () => {
    servers(200);
    await worker.fetch(get(TILE), sharded);
    expect(named).toEqual(["vox-1"]);
    named.length = 0;
    await worker.fetch(get("/api/me"), sharded);
    expect(named).toEqual(["vox"]);
  });

  test("the shard goes to the object as x-vox-shard, and a visitor's copy is replaced", async () => {
    servers(200);
    await worker.fetch(get(TILE, { "x-vox-shard": "9" }), sharded);
    expect(forwarded[0]?.headers.get("x-vox-shard")).toBe("1");
    await worker.fetch(get("/api/me", { "x-vox-shard": "3" }), sharded);
    expect(forwarded[1]?.headers.get("x-vox-shard")).toBe("0");
  });

  test("POST /w/<tile>/warm goes to its shard's object, not refused as internal, with no credentials", async () => {
    const seen = servers(204);
    const warm = (path: string) => new Request(`https://vox.fail${path}`, { method: "POST" });
    const res = await worker.fetch(warm("/w/atlas-moon-40-19/warm"), sharded);
    expect(res.status).toBe(204);
    expect(named).toEqual(["vox-1"]);
    expect(seen).toEqual(["/w/atlas-moon-40-19/warm"]);
    expect(forwarded[0]?.method).toBe("POST");
    expect(forwarded[0]?.headers.get("x-vox-shard")).toBe("1");
    // a tile of another shard goes to that shard's object
    named.length = 0;
    let other = "";
    for (let i = 0; !other || shardOfPath(other, 4, 16) === 1; i += 16) other = `/w/atlas-home-${i}-10/warm`;
    const shard = shardOfPath(other, 4, 16);
    await worker.fetch(warm(other), sharded);
    expect(named).toEqual([doName(shard)]);
  });

  test("/api/world/ with the world secret as bearer goes to the directory; without it or with another, 404", async () => {
    const seen = servers(200);
    const path = "https://vox.fail/api/world/x";
    const none = await worker.fetch(new Request(path, { method: "POST" }), sharded);
    expect(none.status).toBe(404);
    const wrong = await worker.fetch(new Request(path, { method: "POST", headers: { authorization: "Bearer nope" } }), sharded);
    expect(wrong.status).toBe(404);
    expect(seen).toEqual([]);
    expect(named).toEqual([]);
    const good = await worker.fetch(new Request(path, { method: "POST", headers: bearer }), sharded);
    expect(good.status).toBe(200);
    expect(seen).toEqual(["/api/world/x"]);
    expect(named).toEqual(["vox"]);
  });

  test("/api/world/ stays a 404 with one shard, and with no world secret set", async () => {
    const seen = servers(200);
    const path = new Request("https://vox.fail/api/world/x", { method: "POST", headers: bearer });
    expect((await worker.fetch(path, { ...sharded, VOX_SHARDS: "1" })).status).toBe(404);
    expect((await worker.fetch(path, { ...sharded, VOX_WORLD_SECRET: undefined })).status).toBe(404);
    expect(seen).toEqual([]);
  });

  test("/api/host/ and the link stay refused, whatever the bearer and the shards", async () => {
    const seen = servers(200);
    for (const path of ["/api/host/instance", "/api/host/support-bundle", "/w/atlas-moon-40-19/link"]) {
      const r = await worker.fetch(new Request(`https://vox.fail${path}`, { method: "POST", headers: bearer }), sharded);
      expect(r.status).toBe(404);
    }
    expect(seen).toEqual([]);
    expect(named).toEqual([]);
  });
});
