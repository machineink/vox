// The Durable Object that runs vox.fail's servers in one container (docs/design/cloudflare-hosting.md).
// It starts the container on the first request (deploy/docker/start.sh: restore from R2, then the
// directory and vox-host under Litestream), waits until both servers answer, and passes requests
// on: /w/ to vox-host (7790), the rest to the directory (7700). Cloudflare stops the container
// after IDLE_MS with no requests; it saves and syncs to R2 on the way out.
//
// With VOX_SHARDS > 1 (docs/design/crossings-and-shards.md, section 6) each shard has its own object
// and container: shard 0 as above, shard n > 0 runs vox-host alone (VOX_ROLE=host) for its worlds.
//
// World sockets are relayed here, so it knows how many are open: while any are, an alarm keeps
// the container awake, since a quiet game may send nothing Cloudflare counts as a request.
//
// When it can't start the servers it answers 530, which the Worker turns into its offline answers.
// Servers that stop answering (a plain request unanswered for ANSWER_MS, then both ports silent)
// get their container replaced: Cloudflare would keep a hung one running while requests come in.

import { DurableObject } from "cloudflare:workers";
import { DIRECTORY_PORT as DIRECTORY, HOST_PORT as HOST, portFor, toContainer, within } from "./ports";
import { shardCount, shardRegion } from "./worker";

/** The Worker's secrets and settings the container needs (set by deploy/cloudflare-setup.sh). */
export const CONTAINER_ENV = [
  "VOX_WORLD_SECRET",
  "VOX_DISCORD_CLIENT_ID",
  "VOX_DISCORD_CLIENT_SECRET",
  "VOX_STEAM_KEY",
  "VOX_GITHUB_TOKEN",
  "VOX_OAUTH_CLIENTS",
  "VOX_OAUTH_RESOURCES",
  "VOX_OAUTH_KEYS",
  "VOX_OAUTH_INTROSPECT",
  "VOX_MAIL_TOKEN",
  "VOX_MAIL_CLOUDFLARE_ACCOUNT",
  "VOX_MAIL_FROM",
  "VOX_PASSKEY_RP",
  "VOX_DIRECTORY_KEY",
  "LITESTREAM_ACCESS_KEY_ID",
  "LITESTREAM_SECRET_ACCESS_KEY",
  "VOX_R2_BUCKET",
  "VOX_R2_ENDPOINT",
  "VOX_SHARDS",
  "VOX_SHARD_REGION",
  "VOX_DIRECTORY_PUBKEY",
] as const;
export type ContainerEnv = Partial<Record<(typeof CONTAINER_ENV)[number], string>>;

const IDLE_MS = 15 * 60 * 1000; // asleep after a quarter of an hour without requests or players
const READY_MS = 120 * 1000; // restoring from R2 and starting both servers
const BOOT_MS = 10 * 1000; // how long `running` may stay false right after start()
const KEEPALIVE_MS = 5 * 60 * 1000; // while sockets are open, renew the timeout this often
const ANSWER_MS = 30 * 1000; // a plain request the servers don't answer in this long sets off a health check
const PROBE_MS = 5 * 1000; // how long each server has to answer the health check
const PROBE_GAP_MS = 3 * 1000; // a second check after this, so one busy moment is not taken for a hang
const TERM_MS = 20 * 1000; // after SIGTERM, how long the servers get to save before the stop is forced
/**
 * The container's size. A planet tile alone holds about 1 GB once a player is on it (measured
 * 2026-12-04, docs/design/cloudflare-hosting.md), so basic's 1 GiB froze the servers: standard-1
 * has 4 GiB.
 */
export const INSTANCE = "standard-1" as const;

const isUpgrade = (req: Request) => req.headers.get("upgrade")?.toLowerCase() === "websocket";

export class VoxServers extends DurableObject<ContainerEnv> {
  /** The current start, and which one it is (a late result from an older one is ignored). */
  private ready: Promise<void> | undefined;
  private generation = 0;
  private settled = false;
  /** Open world sockets relayed through here. */
  private sockets = 0;
  /** The replacement under way, if any: requests that time out together share it. */
  private replacing: Promise<void> | undefined;

  /** This object's shard, as the Worker last said it (learnShard). 0 is "vox", the directory's object. */
  private shard = 0;

  constructor(ctx: DurableObjectState, env: ContainerEnv) {
    super(ctx, env);
    // after a deploy restarts this object, a running container still needs its timeout
    const c = ctx.container;
    if (c?.running) void ctx.blockConcurrencyWhile(() => c.setInactivityTimeout(IDLE_MS));
    // the shard kept from before the restart, read back before the first request is let in
    void ctx.blockConcurrencyWhile(async () => {
      const s = await ctx.storage.get<number>("shard");
      if (typeof s === "number") this.shard = s;
    });
  }

  /** Whether this object's container runs vox-host alone (shard n > 0 of more than one): no directory there. */
  private get hostOnly(): boolean {
    return this.shard > 0 && shardCount(this.env) > 1;
  }

  /**
   * Takes the shard from the Worker's x-vox-shard and keeps it in storage when it changes. Only the
   * Worker can send requests here, and it replaces any x-vox-shard a visitor sent. A request without
   * the header keeps the shard the object had.
   */
  private async learnShard(req: Request): Promise<void> {
    const h = req.headers.get("x-vox-shard");
    if (h === null || !/^[0-9]{1,2}$/.test(h)) return;
    const n = Number(h);
    if (n === this.shard) return;
    this.shard = n;
    await this.ctx.storage.put("shard", n);
  }

  /**
   * Whether the container runs now. The Worker asks this before it decides to wake the servers
   * for a page view (worker.ts, worldsList). It must not start anything: a read of the state only.
   */
  isRunning(): boolean {
    return this.ctx.container?.running ?? false;
  }

  override async fetch(req: Request): Promise<Response> {
    await this.learnShard(req);
    // a shard's object serves its worlds only: the directory and the rest are on shard 0
    if (this.hostOnly && !new URL(req.url).pathname.startsWith("/w/")) {
      return new Response("not found", { status: 404 });
    }
    // the container is being replaced: say so now rather than send to the one that is stopping
    if (this.replacing) {
      return new Response("the servers are restarting; try again in a minute", { status: 503, headers: { "retry-after": "30" } });
    }
    const upgrade = isUpgrade(req);
    const ready = this.ensureReady();
    if (upgrade && !this.settled) {
      // a world socket mustn't hang through a cold start: start in the background, ask to retry
      this.ctx.waitUntil(ready.catch(() => {}));
      return new Response("the worlds are starting; try again in a few seconds", {
        status: 503,
        headers: { "retry-after": "5" },
      });
    }
    try {
      await ready;
    } catch (e) {
      console.error("vox: the servers didn't start:", e);
      return new Response("the servers didn't start", { status: 530 });
    }
    // the container this request is sent to: a check or a stop for it never touches a newer one
    const gen = this.generation;
    try {
      const sent = this.ctx.container!.getTcpPort(portFor(new URL(req.url).pathname)).fetch(toContainer(req));
      if (upgrade) return this.relay(await sent);
      const res = await within(sent, ANSWER_MS);
      if (res) return res;
      // no answer: a slow request, or servers that have stopped answering (out of memory, say).
      // Ask both servers; a container whose servers don't answer is replaced, as no request or
      // idle stop would ever end it while visitors keep knocking
      if (gen === this.generation && !this.replacing && !(await this.healthy(gen))) {
        await this.replace(gen);
      }
      if (gen !== this.generation || this.replacing) {
        return new Response("the servers are restarting; try again in a minute", {
          status: 503,
          headers: { "retry-after": "30" },
        });
      }
      return (await sent) ?? new Response("the servers can't be reached", { status: 502 });
    } catch (e) {
      console.error("vox: the servers can't be reached:", e);
      return new Response("the servers can't be reached", { status: 502 });
    }
  }

  /**
   * Whether container `gen`'s servers answer. Each check asks both for `/` within PROBE_MS; one
   * failed check is tried again after PROBE_GAP_MS, since vox-host's `/` asks every world and a
   * world busy for a few seconds (a planet tile being made) is not a hang. A newer container counts
   * as healthy: this check is only about the one the request went to.
   */
  private async healthy(gen: number): Promise<boolean> {
    const check = async () => {
      const c = this.ctx.container;
      if (!c?.running) return false;
      for (const port of this.hostOnly ? [HOST] : [DIRECTORY, HOST]) {
        const r = await within(c.getTcpPort(port).fetch("http://container/").catch(() => undefined), PROBE_MS);
        if (!r || r.status >= 500) return false;
      }
      return true;
    };
    if (await check()) return true;
    await new Promise((r) => setTimeout(r, PROBE_GAP_MS));
    if (gen !== this.generation) return true;
    return check();
  }

  /**
   * Stops container `gen`, whose servers no longer answer; the next request starts a new one. Only
   * once, however many requests found it hung. SIGTERM first, so vox-host saves the worlds and
   * Litestream sends the last changes (start.sh); if the servers don't stop within TERM_MS, the
   * stop is forced (destroy), which can lose the last second of writes, as a hard kill does.
   */
  private replace(gen: number): Promise<void> {
    if (gen !== this.generation) return Promise.resolve();
    if (this.replacing) return this.replacing;
    console.error("vox: the servers stopped answering; the container is replaced");
    this.replacing = (async () => {
      try {
        await this.stop();
      } finally {
        // a new start begins with the next request
        this.generation++;
        this.ready = undefined;
        this.settled = false;
        this.replacing = undefined;
      }
    })();
    return this.replacing;
  }

  /** SIGTERM, up to TERM_MS for the servers to save and exit, then a forced stop. */
  private async stop(): Promise<void> {
    const c = this.ctx.container;
    try {
      if (!c?.running) return;
      try {
        c.signal(15);
      } catch {
        // already stopping
      }
      await within(c.monitor().catch(() => {}), TERM_MS);
      if (c.running) await c.destroy("the servers stopped answering");
    } catch (e) {
      console.error("vox: the container couldn't be stopped:", e);
    }
  }

  /** While world sockets are open, keep the container from its idle stop. */
  override async alarm(): Promise<void> {
    const c = this.ctx.container;
    if (this.sockets > 0 && c?.running) {
      await c.setInactivityTimeout(IDLE_MS);
      await this.ctx.storage.setAlarm(Date.now() + KEEPALIVE_MS);
    }
  }

  /** Pass a world socket through, counting it while it's open. */
  private relay(res: Response): Response {
    const upstream = res.webSocket;
    if (!upstream) return res; // refused (a bad ticket, say): the answer as it is
    const pair = new WebSocketPair();
    const [client, server] = [pair[0], pair[1]];
    upstream.accept();
    server.accept();
    this.sockets++;
    void this.ctx.storage.setAlarm(Date.now() + KEEPALIVE_MS);
    let open = true;
    const close = (code?: number, reason?: string) => {
      if (!open) return;
      open = false;
      this.sockets--;
      const c = code === 1005 || code === 1006 || code === undefined ? 1000 : code;
      for (const ws of [upstream, server]) {
        try {
          ws.close(c, reason ?? "");
        } catch {
          // already closed
        }
      }
    };
    server.addEventListener("message", (e) => upstream.send(e.data));
    upstream.addEventListener("message", (e) => server.send(e.data));
    for (const ws of [upstream, server]) {
      ws.addEventListener("close", (e) => close(e.code, e.reason));
      ws.addEventListener("error", () => close(1011, "relay error"));
    }
    return new Response(null, { status: 101, webSocket: client });
  }

  /** One start at a time; every request waits on the same one until it settles. */
  private ensureReady(): Promise<void> {
    const running = this.ctx.container!.running;
    // a settled start whose container has since stopped is over: begin a new one
    if (this.ready && this.settled && !running) this.ready = undefined;
    if (!this.ready) {
      const gen = ++this.generation;
      this.settled = false;
      this.ready = this.start(gen).then(
        () => {
          if (gen === this.generation) this.settled = true;
        },
        (e) => {
          if (gen === this.generation) this.ready = undefined;
          throw e;
        },
      );
    }
    return this.ready;
  }

  private async start(gen: number): Promise<void> {
    const c = this.ctx.container!;
    const began = Date.now();
    // a container this start did not begin was adopted (after a deploy, say): it may be hung
    const adopted = c.running;
    if (!c.running) {
      const env: Record<string, string> = {};
      for (const k of CONTAINER_ENV) {
        const v = this.env[k];
        if (v) env[k] = v;
      }
      // with more than one shard the container says which one it is (crossings-and-shards.md, section 6)
      const shards = shardCount(this.env);
      if (shards > 1) {
        env.VOX_SHARD = String(this.shard);
        env.VOX_SHARDS = String(shards);
        env.VOX_SHARD_REGION = String(shardRegion(this.env));
        if (this.hostOnly) {
          // a shard's container runs its worlds only, with a Litestream prefix of its own (fresh)
          env.VOX_ROLE = "host";
          env.VOX_R2_PREFIX = `vox-s${this.shard}`;
        }
      }
      try {
        c.start({
          image: c.images.vox,
          instance: INSTANCE,
          enableInternet: true, // R2, and Steam and Discord for sign-in
          entrypoint: ["/usr/bin/tini", "--", "/opt/vox/bin/start.sh"],
          env,
        });
      } catch (e) {
        // started by someone else meanwhile: wait for it like everyone else
        if (!c.running) throw e;
      }
    }
    // every start (or adoption of a running container) sets the timeout and watches the exit
    await c.setInactivityTimeout(IDLE_MS);
    this.ctx.waitUntil(
      c
        .monitor()
        .then(() => console.log("vox: the container stopped"))
        .catch((e) => console.error("vox: the container failed:", e))
        .finally(() => {
          // only this start's: a newer one has its own
          if (gen === this.generation) {
            this.ready = undefined;
            this.settled = false;
          }
        }),
    );
    // start.sh restores from R2 first, so the servers come up after a few seconds
    for (const port of this.hostOnly ? [HOST] : [DIRECTORY, HOST]) {
      for (;;) {
        try {
          // time-limited: a hung server accepts the connection and never answers
          const r = await within(c.getTcpPort(port).fetch("http://container/"), PROBE_MS);
          if (r && r.status < 500) break;
        } catch {
          // not listening yet
        }
        const waited = Date.now() - began;
        if (!c.running && waited > BOOT_MS) throw new Error("the container stopped while starting");
        if (waited > READY_MS) {
          // an adopted container that runs but doesn't answer (hung) would be adopted again by
          // every request: stop it, so the next starts afresh. One this start began is left to
          // finish a slow restore, as before
          if (adopted) {
            console.error(`vox: port ${port} didn't answer within ${READY_MS / 1000} s; the container is stopped`);
            await this.stop();
          }
          throw new Error(`port ${port} didn't answer within ${READY_MS / 1000} s`);
        }
        await new Promise((r) => setTimeout(r, 500));
      }
    }
  }
}
