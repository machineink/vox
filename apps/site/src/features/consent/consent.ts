// The consent step for third-party apps (OAuth 2.1, ADR 0015; bins/vox-directory/src/oauth.rs).
// The directory sends a signed-in browser here the first time a third-party app (one named by a
// metadata document, not registered by us) asks to sign in. The page shows who is asking and what
// for, and the answer goes back to the directory, which says where to send the browser next.

/** What the directory says about the app asking (GET /api/oauth/consent). */
export interface Asking {
  client_id: string;
  /** what the app's metadata calls it: anyone can pick any name, so the host is shown beside it */
  name: string;
  /** where the app's metadata lives: the host that vouches for the name */
  host: string;
  client_uri?: string | null;
  /** where the browser goes next: an origin, or a private-use scheme such as "app.example:" */
  sends_to: string;
  scopes: string[];
}

/**
 * Where to send the browser with the directory's answer, or undefined when it is not an address
 * an app's sign-in comes back to: https, http on loopback, or a private-use scheme named after a
 * domain (RFC 8252) — never a script, data or file address.
 */
export function safeRedirect(to: unknown): string | undefined {
  if (typeof to !== "string") return undefined;
  let u: URL;
  try {
    u = new URL(to);
  } catch {
    return undefined;
  }
  const loopback = ["127.0.0.1", "[::1]", "localhost"].includes(u.hostname);
  if (u.protocol === "https:" || (u.protocol === "http:" && loopback)) return u.href;
  const scheme = u.protocol.slice(0, -1);
  if (scheme.includes(".") && !["javascript", "data", "file", "blob"].includes(scheme)) return to;
  return undefined;
}
