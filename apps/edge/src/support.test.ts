// Support bundles at the edge (docs/design/support-bundles.md, section 6): POST /api/support stores a
// checked zip under the id the directory gives, GET /api/support/<id> reads one for a moderator only,
// and the directory's own support routes never answer from outside. The directory is a stand-in that
// answers by path; the bucket is a Map.

import { afterEach, describe, expect, test } from "bun:test";
import worker, { type Env } from "./worker";
import { FIXED_NAMES, SUPPORT_ENTRIES_MAX, SUPPORT_ID, SUPPORT_MAX, SUPPORT_UNPACKED_MAX, allowedName, checkZip } from "./support";

const realFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = realFetch;
});

/** The directory's answers by path (anything else is a 404); returns the requests it was sent. */
function directory(answers: Record<string, (req: Request) => Response>): Request[] {
  const seen: Request[] = [];
  globalThis.fetch = (async (req: Request) => {
    seen.push(req);
    const answer = answers[new URL(req.url).pathname];
    return answer ? answer(req) : Response.json({ error: "no such route" }, { status: 404 });
  }) as typeof fetch;
  return seen;
}

/** The private bucket as a Map: what was put, and which keys were read. */
function bucketStub() {
  const objects = new Map<string, { bytes: Uint8Array; meta: Record<string, string> }>();
  const gets: string[] = [];
  const puts: string[] = [];
  const deletes: string[] = [];
  const bucket: NonNullable<Env["SUPPORT"]> = {
    async delete(key) {
      deletes.push(key);
      objects.delete(key);
      return undefined;
    },
    async put(key, value, opts) {
      puts.push(key);
      objects.set(key, { bytes: value, meta: opts?.customMetadata ?? {} });
      return undefined;
    },
    async get(key) {
      gets.push(key);
      const o = objects.get(key);
      if (!o) return null;
      return { size: o.bytes.byteLength, body: new Response(new Uint8Array(o.bytes)).body };
    },
  };
  return { objects, gets, puts, deletes, bucket };
}

const SERVERS: Env["SERVERS"] = {
  idFromName: (name: string) => name,
  get: () => ({
    fetch: (req: Request) => globalThis.fetch(req),
    isRunning: async () => true,
  }),
};

function envWith(support?: Env["SUPPORT"]): Env {
  return {
    SERVERS,
    PACKS: { get: async () => null },
    ASSETS: { fetch: async () => new Response("the site", { status: 404 }) },
    SUPPORT: support,
  };
}

// A zip made by hand, stored or deflated as the entry says, so the checks see what a bad archive looks like.
interface Entry {
  name: string;
  data?: Uint8Array;
  usize?: number;
  method?: number;
  attr?: number;
  flags?: number;
}

const enc = (s: string) => new TextEncoder().encode(s);

function makeZip(entries: Entry[]): Uint8Array<ArrayBuffer> {
  const parts: Uint8Array[] = [];
  const central: Uint8Array[] = [];
  let offset = 0;
  for (const e of entries) {
    const name = enc(e.name);
    const data = e.data ?? new Uint8Array(0);
    const method = e.method ?? 0;
    const usize = e.usize ?? data.byteLength;
    const local = new Uint8Array(30 + name.byteLength);
    const lv = new DataView(local.buffer);
    lv.setUint32(0, 0x04034b50, true);
    lv.setUint16(8, method, true);
    lv.setUint32(18, data.byteLength, true);
    lv.setUint32(22, usize, true);
    lv.setUint16(26, name.byteLength, true);
    local.set(name, 30);
    parts.push(local, data);
    const cd = new Uint8Array(46 + name.byteLength);
    const cv = new DataView(cd.buffer);
    cv.setUint32(0, 0x02014b50, true);
    cv.setUint16(8, e.flags ?? 0, true);
    cv.setUint16(10, method, true);
    cv.setUint32(20, data.byteLength, true);
    cv.setUint32(24, usize, true);
    cv.setUint16(28, name.byteLength, true);
    cv.setUint32(38, e.attr ?? 0x81a40000, true); // a regular file, mode 0644
    cv.setUint32(42, offset, true);
    cd.set(name, 46);
    central.push(cd);
    offset += local.byteLength + data.byteLength;
  }
  const dirSize = central.reduce((n, c) => n + c.byteLength, 0);
  const end = new Uint8Array(22);
  const ev = new DataView(end.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(8, entries.length, true);
  ev.setUint16(10, entries.length, true);
  ev.setUint32(12, dirSize, true);
  ev.setUint32(16, offset, true);
  const all = [...parts, ...central, end];
  const out = new Uint8Array(all.reduce((n, p) => n + p.byteLength, 0));
  let at = 0;
  for (const p of all) {
    out.set(p, at);
    at += p.byteLength;
  }
  return out;
}

/** A bundle the checks accept: the manifest first, then the fixed files and a crash record. */
const good = () =>
  makeZip([
    { name: "manifest.json", data: enc("{}") },
    { name: "summary.txt", data: enc("Vox 0.4.0") },
    { name: "log.txt", data: enc("a log line") },
    { name: "crash/1700000000.json", data: enc("{}") },
  ]);

const upload = (body: Uint8Array<ArrayBuffer>, headers: Record<string, string> = {}) =>
  new Request("https://vox.fail/api/support", {
    method: "POST",
    headers: { "content-type": "application/zip", "content-length": String(body.byteLength), ...headers },
    body,
  });

const admitted = (id = "S-ABCDEFGH") => (req: Request) => (req.method === "POST" ? Response.json({ id }) : Response.json({}, { status: 405 }));

/** The bytes of `data` as a raw deflate stream, the way the game's zip writer packs an entry. */
async function deflateRaw(data: Uint8Array): Promise<Uint8Array<ArrayBuffer>> {
  const source = new ReadableStream<BufferSource>({
    start(controller) {
      controller.enqueue(data.slice());
      controller.close();
    },
  });
  return new Uint8Array(await new Response(source.pipeThrough(new CompressionStream("deflate-raw"))).arrayBuffer());
}

/** A copy of the zip with one field of its end record changed (`at` counts from the record's start). */
function withEnd(z: Uint8Array<ArrayBuffer>, at: number, value: number, size: 16 | 32 = 16): Uint8Array<ArrayBuffer> {
  const out = z.slice();
  const view = new DataView(out.buffer);
  const base = out.byteLength - 22;
  if (size === 16) view.setUint16(base + at, value, true);
  else view.setUint32(base + at, value, true);
  return out;
}

describe("POST /api/support", () => {
  test("a checked bundle is kept under the id the directory gives, with only its time and size", async () => {
    const seen = directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    const bytes = good();
    const r = await worker.fetch(upload(bytes, { cookie: "vox_session=abc", "cf-connecting-ip": "203.0.113.9" }), envWith(b.bucket));
    expect(r.status).toBe(200);
    expect(await r.json()).toEqual({ id: "S-ABCDEFGH" });
    expect(r.headers.get("cache-control")).toBe("no-store");
    expect(b.puts).toEqual(["S-ABCDEFGH"]);
    const kept = b.objects.get("S-ABCDEFGH")!;
    expect(kept.bytes).toEqual(bytes);
    expect(Object.keys(kept.meta).sort()).toEqual(["received", "size"]);
    expect(kept.meta.size).toBe(String(bytes.byteLength));
    expect(JSON.stringify(kept.meta)).not.toContain("203.0.113.9");
    // the directory was asked with the size and the visitor's cookie, and never the bundle
    expect(seen.length).toBe(1);
    expect(seen[0]!.url).toBe("https://vox.fail/api/support/admit");
    expect(seen[0]!.headers.get("cookie")).toBe("vox_session=abc");
    expect(await seen[0]!.json()).toEqual({ size: bytes.byteLength });
  });

  test("the type must be application/zip (415), and the bundle is not read or asked for", async () => {
    const seen = directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    const r = await worker.fetch(upload(good(), { "content-type": "text/plain" }), envWith(b.bucket));
    expect(r.status).toBe(415);
    expect(seen).toEqual([]);
    expect(b.puts).toEqual([]);
  });

  test("a bundle with no length is refused (411)", async () => {
    directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    const r = await worker.fetch(new Request("https://vox.fail/api/support", { method: "POST", headers: { "content-type": "application/zip" } }), envWith(b.bucket));
    expect(r.status).toBe(411);
    expect(b.puts).toEqual([]);
  });

  test("a length over 2 MiB is refused (413) before the directory is asked", async () => {
    const seen = directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    const r = await worker.fetch(upload(good(), { "content-length": String(SUPPORT_MAX + 1) }), envWith(b.bucket));
    expect(r.status).toBe(413);
    expect(seen).toEqual([]);
    expect(b.puts).toEqual([]);
  });

  test("a bundle the directory's limiter refuses is answered 429 and nothing is kept", async () => {
    directory({ "/api/support/admit": () => Response.json({ error: "that's a lot of bundles: try again later" }, { status: 429 }) });
    const b = bucketStub();
    const r = await worker.fetch(upload(good()), envWith(b.bucket));
    expect(r.status).toBe(429);
    expect(await r.json()).toEqual({ error: "that's a lot of bundles: try again later" });
    expect(b.puts).toEqual([]);
  });

  test("a directory that can't be reached is the offline answer (503)", async () => {
    globalThis.fetch = (async () => {
      throw new Error("unreachable");
    }) as unknown as typeof fetch;
    const b = bucketStub();
    const r = await worker.fetch(upload(good()), envWith(b.bucket));
    expect(r.status).toBe(503);
    expect(b.puts).toEqual([]);
  });

  test("bytes that are not a zip are refused (400), and nothing is kept", async () => {
    directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    const r = await worker.fetch(upload(enc("hello, this is not a zip file at all")), envWith(b.bucket));
    expect(r.status).toBe(400);
    expect((await r.json()).error).toContain("not a support bundle");
    expect(b.puts).toEqual([]);
  });

  test("more than 16 entries is refused (400)", async () => {
    directory({ "/api/support/admit": admitted() });
    const entries: Entry[] = [{ name: "manifest.json", data: enc("{}") }];
    for (let i = 0; i < SUPPORT_ENTRIES_MAX; i++) entries.push({ name: `crash/${1700000000 + i}.json`, data: enc("{}") });
    const b = bucketStub();
    const r = await worker.fetch(upload(makeZip(entries)), envWith(b.bucket));
    expect(r.status).toBe(400);
    expect((await r.json()).error).toContain("more than 16 entries");
    expect(b.puts).toEqual([]);
  });

  test("a name outside the fixed list is refused (400), so is a path", async () => {
    directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    for (const name of ["evil.txt", "../manifest.json", "crash/../x.json", "manifest.json/"]) {
      const r = await worker.fetch(upload(makeZip([{ name: "manifest.json", data: enc("{}") }, { name, data: enc("x") }])), envWith(b.bucket));
      expect(r.status).toBe(400);
    }
    expect(b.puts).toEqual([]);
  });

  test("a bundle that declares more than 8 MiB unpacked is refused (400)", async () => {
    directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    const bomb = makeZip([
      { name: "manifest.json", data: enc("{}"), usize: SUPPORT_UNPACKED_MAX },
      { name: "log.txt", data: enc("x"), usize: 1 },
    ]);
    const r = await worker.fetch(upload(bomb), envWith(b.bucket));
    expect(r.status).toBe(400);
    expect((await r.json()).error).toContain("8 MiB");
    expect(b.puts).toEqual([]);
  });

  test("a symbolic link entry, an encrypted one and a manifest that is not first are refused (400)", async () => {
    directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    const link = makeZip([{ name: "manifest.json", data: enc("{}"), attr: 0xa1ff0000 }]);
    const encrypted = makeZip([{ name: "manifest.json", data: enc("{}"), flags: 1 }]);
    const late = makeZip([{ name: "log.txt", data: enc("x") }, { name: "manifest.json", data: enc("{}") }]);
    for (const z of [link, encrypted, late]) {
      expect((await worker.fetch(upload(z), envWith(b.bucket))).status).toBe(400);
    }
    expect(b.puts).toEqual([]);
  });

  test("a bundle the Worker has no bucket for is the not-set-up answer (503)", async () => {
    directory({ "/api/support/admit": admitted() });
    const r = await worker.fetch(upload(good()), envWith(undefined));
    expect(r.status).toBe(503);
  });
});

describe("POST /api/support: the contents", () => {
  test("a bundle whose entries are deflated, as the game writes them, is kept", async () => {
    directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    const z = makeZip([
      { name: "manifest.json", data: await deflateRaw(enc("{}")), method: 8, usize: 2 },
      { name: "log.txt", data: await deflateRaw(enc("a log line")), method: 8, usize: 10 },
    ]);
    const r = await worker.fetch(upload(z), envWith(b.bucket));
    expect(r.status).toBe(200);
    expect(b.puts).toEqual(["S-ABCDEFGH"]);
  });

  test("a body that breaks off mid-upload is a 400 (the upload broke off), and nothing is kept", async () => {
    directory({ "/api/support/admit": admitted() });
    const b = bucketStub();
    const bytes = good();
    const body = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(bytes.subarray(0, 40));
      },
      pull(controller) {
        controller.error(new Error("the client went away"));
      },
    });
    const req = new Request("https://vox.fail/api/support", {
      method: "POST",
      headers: { "content-type": "application/zip", "content-length": String(bytes.byteLength) },
      body,
      duplex: "half",
    } as RequestInit);
    const r = await worker.fetch(req, envWith(b.bucket));
    expect(r.status).toBe(400);
    expect(await r.json()).toEqual({ error: "the upload broke off" });
    expect(b.puts).toEqual([]);
  });
});

describe("checkZip: the central directory and the contents", () => {
  test("a bundle carrying the session record (perf.json) is taken", async () => {
    const z = makeZip([
      { name: "manifest.json", data: enc("{}") },
      { name: "log.txt", data: enc("a log line") },
      { name: "perf.json", data: enc('{"schema":1,"machine":null,"seconds":[],"events":[]}') },
    ]);
    expect((await checkZip(z)).ok).toBe(true);
  });

  test("a bundle carrying a performance capture (capture.json) is taken", async () => {
    const z = makeZip([
      { name: "manifest.json", data: enc("{}") },
      { name: "perf.json", data: enc('{"schema":1,"machine":null,"seconds":[],"events":[]}') },
      { name: "capture.json", data: enc('{"schema":1,"started_by":"menu","at_s":1.0}') },
    ]);
    expect((await checkZip(z)).ok).toBe(true);
  });

  test("a zip whose end record counts fewer entries than its directory holds is refused", async () => {
    const z = withEnd(withEnd(good(), 8, 3), 10, 3);
    const c = await checkZip(z);
    expect(c.ok).toBe(false);
    if (!c.ok) expect(c.why).toContain("do not end where it says");
  });

  test("a zip whose end record counts more entries than its directory holds is refused", async () => {
    const c = await checkZip(withEnd(withEnd(good(), 8, 5), 10, 5));
    expect(c.ok).toBe(false);
  });

  test("bytes after the end record are refused", async () => {
    const c = await checkZip(new Uint8Array([...good(), ...enc("junk")]));
    expect(c.ok).toBe(false);
    if (!c.ok) expect(c.why).toContain("follow the zip's end record");
  });

  test("a non-zero disk number is refused, for the disk or for the directory", async () => {
    for (const z of [withEnd(good(), 4, 1), withEnd(good(), 6, 1)]) {
      const c = await checkZip(z);
      expect(c.ok).toBe(false);
      if (!c.ok) expect(c.why).toContain("more than one disk");
    }
  });

  test("a central directory that starts before the first local header is refused", async () => {
    for (const at of [0, 20, 40]) {
      const c = await checkZip(withEnd(good(), 16, at, 32));
      expect(c.ok).toBe(false);
    }
  });

  test("a stored entry whose size is not its declared size is refused", async () => {
    const z = makeZip([{ name: "manifest.json", data: enc("{}"), usize: 5 }]);
    const c = await checkZip(z);
    expect(c.ok).toBe(false);
    if (!c.ok) expect(c.why).toContain("its size is not what it says");
  });

  test("a deflated entry that unpacks to more than it says is refused (a lying size)", async () => {
    const z = makeZip([{ name: "manifest.json", data: await deflateRaw(enc("x".repeat(100))), method: 8, usize: 1 }]);
    const c = await checkZip(z);
    expect(c.ok).toBe(false);
    if (!c.ok) expect(c.why).toContain("unpacks to more than its size says");
  });

  test("a deflated entry that unpacks to less than it says is refused (a lying size)", async () => {
    const z = makeZip([{ name: "manifest.json", data: await deflateRaw(enc("x")), method: 8, usize: 100 }]);
    const c = await checkZip(z);
    expect(c.ok).toBe(false);
    if (!c.ok) expect(c.why).toContain("its size is not what it says");
  });

  test("a small deflated entry that unpacks to megabytes is stopped at its declared size", async () => {
    const bomb = await deflateRaw(new Uint8Array(5 * 1024 * 1024));
    expect(bomb.byteLength).toBeLessThan(64 * 1024);
    const c = await checkZip(makeZip([{ name: "manifest.json", data: bomb, method: 8, usize: 1 }]));
    expect(c.ok).toBe(false);
  });

  test("a deflated bundle that is what it says is accepted, with its unpacked total", async () => {
    const z = makeZip([
      { name: "manifest.json", data: await deflateRaw(enc("{}")), method: 8, usize: 2 },
      { name: "crash/1700000000.json", data: await deflateRaw(enc("x".repeat(5000))), method: 8, usize: 5000 },
    ]);
    expect(await checkZip(z)).toEqual({ ok: true, entries: 2, unpacked: 5002 });
  });

  test("an entry whose data would run into the central directory is refused", async () => {
    const z = makeZip([{ name: "manifest.json", data: enc("{}") }]);
    const dirAt = new DataView(z.buffer).getUint32(z.byteLength - 22 + 16, true);
    // the first central record's compressed size, made longer than the file holds before the directory
    const lied = z.slice();
    new DataView(lied.buffer).setUint32(dirAt + 20, 100, true);
    const c = await checkZip(lied);
    expect(c.ok).toBe(false);
    if (!c.ok) expect(c.why).toContain("runs into the central directory");
  });
});

describe("GET /api/support/<id>: moderators only", () => {
  const id = "S-ABCDEFGH";

  test("a moderator is answered the bundle as an attachment, never kept", async () => {
    const seen = directory({ "/api/support/may-read": () => Response.json({ read: true }) });
    const b = bucketStub();
    const bytes = good();
    b.objects.set(id, { bytes, meta: {} });
    const r = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`, { headers: { cookie: "vox_session=mod" } }), envWith(b.bucket));
    expect(r.status).toBe(200);
    expect(r.headers.get("content-disposition")).toBe(`attachment; filename="${id}.zip"`);
    expect(r.headers.get("cache-control")).toBe("no-store");
    expect(r.headers.get("content-type")).toBe("application/zip");
    expect(r.headers.get("x-content-type-options")).toBe("nosniff");
    expect(new Uint8Array(await r.arrayBuffer())).toEqual(bytes);
    expect(seen[0]!.headers.get("cookie")).toBe("vox_session=mod");
    expect(await seen[0]!.json()).toEqual({ id });
    expect(b.gets).toEqual([id]);
  });

  test("anyone else is refused (403) and the bucket is not read", async () => {
    directory({ "/api/support/may-read": () => Response.json({ error: "only moderators read support bundles" }, { status: 403 }) });
    const b = bucketStub();
    b.objects.set(id, { bytes: good(), meta: {} });
    const r = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`, { headers: { cookie: "vox_session=player" } }), envWith(b.bucket));
    expect(r.status).toBe(403);
    expect(await r.json()).toEqual({ error: "only moderators read support bundles" });
    expect(b.gets).toEqual([]);
  });

  test("with no session the directory says 401, which is passed on, and the bucket is not read", async () => {
    directory({ "/api/support/may-read": () => Response.json({ error: "sign in first" }, { status: 401 }) });
    const b = bucketStub();
    const r = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`), envWith(b.bucket));
    expect(r.status).toBe(401);
    expect(b.gets).toEqual([]);
  });

  test("a moderator asking for an id that was never kept gets a 404", async () => {
    directory({ "/api/support/may-read": () => Response.json({ read: true }) });
    const b = bucketStub();
    const r = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`, { headers: { cookie: "vox_session=mod" } }), envWith(b.bucket));
    expect(r.status).toBe(404);
  });

  test("POST to a bundle's id is not a read (405)", async () => {
    const seen = directory({});
    const r = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`, { method: "POST" }), envWith(bucketStub().bucket));
    expect(r.status).toBe(405);
    expect(seen).toEqual([]);
  });
});

describe("an owner's own bundle, with a grant from the directory", () => {
  const id = "S-ABCDEFGH";
  const grantOk = (seen: { body?: unknown }) => async (req: Request) => {
    seen.body = await req.clone().json();
    return Response.json({ ok: true });
  };

  test("a grant reads the bundle once the directory says it is good for a get", async () => {
    const seen: { body?: unknown } = {};
    directory({ "/api/support/grant": (req) => (void grantOk(seen)(req), Response.json({ ok: true })) });
    const b = bucketStub();
    b.objects.set(id, { bytes: good(), meta: {} });
    const r = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`, { headers: { "x-support-grant": "g1" } }), envWith(b.bucket));
    expect(r.status).toBe(200);
    expect(b.gets).toEqual([id]);
  });

  test("a grant the directory refuses reads nothing and deletes nothing", async () => {
    directory({ "/api/support/grant": () => Response.json({ error: "that grant is not good for this" }, { status: 403 }) });
    const b = bucketStub();
    b.objects.set(id, { bytes: good(), meta: {} });
    const get = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`, { headers: { "x-support-grant": "bad" } }), envWith(b.bucket));
    expect(get.status).toBe(403);
    const del = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`, { method: "DELETE", headers: { "x-support-grant": "bad" } }), envWith(b.bucket));
    expect(del.status).toBe(403);
    expect(b.gets).toEqual([]);
    expect(b.deletes).toEqual([]);
  });

  test("DELETE takes a grant (a moderator's session is not enough) and removes the bytes", async () => {
    const seen = directory({ "/api/support/grant": () => Response.json({ ok: true }) });
    const b = bucketStub();
    b.objects.set(id, { bytes: good(), meta: {} });
    const none = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`, { method: "DELETE", headers: { cookie: "vox_session=mod" } }), envWith(b.bucket));
    expect(none.status).toBe(403);
    expect(b.deletes).toEqual([]);
    const r = await worker.fetch(new Request(`https://vox.fail/api/support/${id}`, { method: "DELETE", headers: { "x-support-grant": "g2" } }), envWith(b.bucket));
    expect(r.status).toBe(200);
    expect(await r.json()).toEqual({ deleted: id });
    expect(b.deletes).toEqual([id]);
    expect(await seen[0]!.json()).toEqual({ grant: "g2", id, action: "delete" });
  });
});

describe("a bundle sent with the launcher's credential", () => {
  test("the credential reaches the directory's admit, and the bundles it drops are deleted from the bucket", async () => {
    const seen = directory({ "/api/support/admit": () => Response.json({ id: "S-ABCDEFGH", evict: ["S-23456789", "not an id"] }) });
    const b = bucketStub();
    b.objects.set("S-23456789", { bytes: good(), meta: {} });
    const bytes = good();
    const r = await worker.fetch(
      new Request("https://vox.fail/api/support", { method: "POST", headers: { "content-type": "application/zip", "content-length": String(bytes.byteLength), authorization: "Bearer vl1_x" }, body: bytes }),
      envWith(b.bucket),
    );
    expect(r.status).toBe(200);
    expect(seen[0]!.headers.get("authorization")).toBe("Bearer vl1_x");
    expect(b.deletes).toEqual(["S-23456789"]);
    expect(b.puts).toEqual(["S-ABCDEFGH"]);
  });
});

describe("the directory's support routes are never answered from outside", () => {
  test("admit and may-read are refused (404) and the directory is not asked", async () => {
    const seen = directory({ "/api/support/admit": admitted(), "/api/support/may-read": () => Response.json({ read: true }) });
    const b = bucketStub();
    for (const [method, path] of [
      ["POST", "/api/support/admit"],
      ["GET", "/api/support/admit"],
      ["POST", "/api/support/may-read"],
      ["POST", "/api/support/may-read/"],
      ["POST", "/api/support/grant"],
    ] as const) {
      const r = await worker.fetch(new Request(`https://vox.fail${path}`, { method, headers: { "content-type": "application/json" }, body: method === "POST" ? "{}" : undefined }), envWith(b.bucket));
      expect(r.status).toBe(404);
    }
    expect(seen).toEqual([]);
    expect(b.puts.concat(b.gets)).toEqual([]);
  });
});

describe("the names and caps are the ones crates/vox-support/src/bundle.rs holds", () => {
  test("the fixed names, the caps and the entry count match the Rust constants", async () => {
    const rust = await Bun.file(new URL("../../../crates/vox-support/src/bundle.rs", import.meta.url)).text();
    const consts = new Map<string, string | number>();
    for (const m of rust.matchAll(/^pub const (\w+): (?:&str|usize|u64) = ([^;]+);/gm)) {
      const expr = m[2]!.trim();
      if (expr.startsWith('"')) consts.set(m[1]!, expr.slice(1, -1));
      else consts.set(m[1]!, expr.split("*").map((x) => Number(x.trim())).reduce((a, b) => a * b, 1));
    }
    expect([consts.get("MANIFEST"), consts.get("SUMMARY"), consts.get("LOG"), consts.get("LOG_PREV"), consts.get("PERF"), consts.get("CAPTURE"), consts.get("JOURNAL")]).toEqual([...FIXED_NAMES]);
    expect(consts.get("MAX_FILE")).toBe(SUPPORT_MAX);
    expect(consts.get("MAX_UNPACKED")).toBe(SUPPORT_UNPACKED_MAX);
    expect(consts.get("MAX_ENTRIES")).toBe(SUPPORT_ENTRIES_MAX);
  });

  test("the crash record names are digits, optionally with -digits, at most 40 characters", () => {
    expect(allowedName("crash/1700000000.json")).toBe(true);
    expect(allowedName("crash/1700000000-1.json")).toBe(true);
    expect(allowedName("crash/x.json")).toBe(false);
    expect(allowedName(`crash/${"1".repeat(41)}.json`)).toBe(false);
    expect(allowedName(`crash/${"1".repeat(40)}.json`)).toBe(true);
    expect(allowedName("crash/1.json.exe")).toBe(false);
    expect(allowedName("manifest.json.bak")).toBe(false);
  });

  test("a bundle id is S- and eight of the crockford alphabet", () => {
    expect(SUPPORT_ID.test("S-ABCDEFGH")).toBe(true);
    expect(SUPPORT_ID.test("S-23456789")).toBe(true);
    expect(SUPPORT_ID.test("S-abcdefgh")).toBe(false);
    expect(SUPPORT_ID.test("S-ABCDEFGI")).toBe(false);
    expect(SUPPORT_ID.test("S-ABCDEFG")).toBe(false);
    expect(SUPPORT_ID.test("S-ABCDEFGH\n")).toBe(false);
  });

  test("checkZip accepts the bundle the tests make", async () => {
    expect(await checkZip(good())).toEqual({ ok: true, entries: 4, unpacked: 23 });
  });
});
