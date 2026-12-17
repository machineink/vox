// Which of the container's servers a path goes to: the worlds (vox-host) or the directory.
export const DIRECTORY_PORT = 7700;
export const HOST_PORT = 7790;
/** The vox MCP server (bins/vox-mcp): the person's own AI reads their account and support bundles. */
export const MCP_PORT = 7710;
/** Whether `path` is the MCP server's: its endpoint and the RFC 9728 metadata that names it. */
export const isMcp = (path: string) =>
  path === "/mcp" || path.startsWith("/mcp/") || path === "/.well-known/oauth-protected-resource" || path.startsWith("/.well-known/oauth-protected-resource/");
export const portFor = (path: string) => (path.startsWith("/w/") ? HOST_PORT : isMcp(path) ? MCP_PORT : DIRECTORY_PORT);

/**
 * The visitor's request, addressed to the container: the servers inside speak plain HTTP, so a
 * request still addressed https://vox.fail/... would be tried over TLS and fail. Method, headers
 * and body (and a socket upgrade) go with it; only the address changes.
 */
export function toContainer(req: Request): Request {
  const url = new URL(req.url);
  return new Request(`http://container${url.pathname}${url.search}`, req);
}

/** `p`, or `undefined` when it takes longer than `ms` (the container's health check uses it). */
export async function within<T>(p: Promise<T>, ms: number): Promise<T | undefined> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<undefined>((r) => {
    timer = setTimeout(() => r(undefined), ms);
  });
  try {
    return await Promise.race([p, late]);
  } finally {
    clearTimeout(timer);
  }
}
