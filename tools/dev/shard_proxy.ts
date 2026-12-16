// A local stand-in for the edge Worker's routing (docs/design/crossings-and-shards.md, section 6):
// `/w/<id>/...` (HTTP and WebSocket) goes to the vox-host of `shardOfPath(path, N, R)`, everything else
// (/api/, /auth/, the pages) to the directory; `/w/<id>/link` is refused (404) as the Worker does.
//
//   bun tools/dev/shard_proxy.ts --listen 7800 --directory http://127.0.0.1:7796 \
//     --shards http://127.0.0.1:7797,http://127.0.0.1:7798 --region 8
//
// Env fallbacks: PROXY_LISTEN, PROXY_DIRECTORY, PROXY_SHARDS (comma-separated base URLs), PROXY_REGION.
// N is the number of shard URLs. Used by tools/dev/shards.sh.
import { shardOfPath } from "../../apps/edge/src/shard";

function option(name: string, env: string): string {
  const i = process.argv.indexOf(`--${name}`);
  const v = i >= 0 ? process.argv[i + 1] : process.env[env];
  if (!v) {
    console.error(`shard_proxy: --${name} (or ${env}) is required`);
    process.exit(2);
  }
  return v;
}

const listen = Number(option("listen", "PROXY_LISTEN"));
const directory = option("directory", "PROXY_DIRECTORY").replace(/\/+$/, "");
const shards = option("shards", "PROXY_SHARDS").split(",").map((s) => s.trim().replace(/\/+$/, ""));
const region = Number(option("region", "PROXY_REGION"));
const count = shards.length;

const LINK = /^\/w\/[^/]+\/link\/?$/;
const WORLD = /^\/w\//;

/** The backend base URL for a path: a world's shard, else the directory. */
function backendOf(path: string): string {
  return WORLD.test(path) ? (shards[shardOfPath(path, count, region)] ?? shards[0]!) : directory;
}

interface Pipe {
  backend: WebSocket;
  /** Frames from the backend that came before the client's socket was open. */
  early: (string | ArrayBuffer)[];
  /** The client's socket, once it is open. */
  client?: Bun.ServerWebSocket<Pipe>;
}

/** Opens the backend's socket; resolves when it is open, rejects if it fails first. */
function dial(url: string): Promise<WebSocket> {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(url);
    ws.binaryType = "arraybuffer";
    ws.onopen = () => resolve(ws);
    ws.onerror = () => reject(new Error(`backend ${url} did not accept the socket`));
    ws.onclose = () => reject(new Error(`backend ${url} closed before it opened`));
  });
}

/** 1005 and 1006 are never sent on the wire; close with a normal code instead. */
const closeCode = (code: number) => (code === 1005 || code === 1006 ? 1000 : code);

const server = Bun.serve<Pipe>({
  port: listen,
  hostname: "127.0.0.1",
  async fetch(req, srv) {
    const url = new URL(req.url);
    if (LINK.test(url.pathname) || url.pathname === "/link") return new Response("not found", { status: 404 });
    const target = backendOf(url.pathname) + url.pathname + url.search;
    if (req.headers.get("upgrade")?.toLowerCase() === "websocket") {
      let backend: WebSocket;
      try {
        backend = await dial(target.replace(/^http/, "ws"));
      } catch (e) {
        console.error(`shard_proxy: ${(e as Error).message}`);
        return new Response("backend unavailable", { status: 503 });
      }
      const pipe: Pipe = { backend, early: [] };
      // frames the backend sends before the client's socket is open are held, so none is lost
      backend.onmessage = (ev) => (pipe.client ? pipe.client.send(ev.data as string | ArrayBuffer) : pipe.early.push(ev.data as string | ArrayBuffer));
      backend.onclose = (ev) => (pipe.client ? pipe.client.close(closeCode(ev.code), ev.reason) : undefined);
      backend.onerror = () => pipe.client?.close(1011, "backend error");
      if (!srv.upgrade(req, { data: pipe })) {
        backend.close();
        return new Response("upgrade failed", { status: 400 });
      }
      return undefined;
    }
    const headers = new Headers(req.headers);
    headers.delete("host");
    try {
      return await fetch(target, {
        method: req.method,
        headers,
        body: req.method === "GET" || req.method === "HEAD" ? undefined : req.body,
        redirect: "manual",
        decompress: false,
      } as RequestInit);
    } catch (e) {
      console.error(`shard_proxy: ${req.method} ${target}: ${(e as Error).message}`);
      return new Response("backend unavailable", { status: 502 });
    }
  },
  websocket: {
    open(ws) {
      const pipe = ws.data;
      pipe.client = ws;
      for (const frame of pipe.early) ws.send(frame);
      pipe.early.length = 0;
      if (pipe.backend.readyState === WebSocket.CLOSED) ws.close(1000);
    },
    message(ws, message) {
      ws.data.backend.send(message);
    },
    close(ws, code, reason) {
      const b = ws.data.backend;
      if (b.readyState === WebSocket.OPEN || b.readyState === WebSocket.CONNECTING) b.close(closeCode(code), reason);
    },
  },
});

for (const [k, base] of shards.entries()) console.log(`shard_proxy: shard ${k} -> ${base}`);
console.log(`shard_proxy: directory -> ${directory}; ${count} shards, region ${region}; listening on ${server.port}`);
