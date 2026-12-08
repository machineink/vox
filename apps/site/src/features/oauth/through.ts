// Signing in to this site through vox.directory when the directory is on another host (ADR 0009).
// The directory lists its first-party sites in /api/me's sign_in_through; a page whose origin is
// one site's redirect, and not the directory's, sends the visitor there with PKCE. The directory
// sends them back to /signed-in with a code, which this site's own page trades at
// /api/oauth/session for its session cookie. On the directory's own host (and before the move,
// vox.fail is that host) nothing here applies and the usual sign-in form shows.

/** One of /api/me's sign_in_through entries (bins/vox-directory/src/oauth.rs). */
export interface Through {
  authorize: string;
  client_id: string;
  redirect_uri: string;
}

const AUTHORIZE_PATH = "/auth/oauth/authorize";
const KEY = "vox.siteSignIn";
const MAX_AGE_MS = 10 * 60 * 1000;

export type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;

function tabStore(): Store | undefined {
  try {
    return typeof sessionStorage === "undefined" ? undefined : sessionStorage;
  } catch {
    return undefined;
  }
}

function urlOf(s: string): URL | undefined {
  try {
    return new URL(s);
  } catch {
    return undefined;
  }
}

const loopback = (u: URL) => ["localhost", "127.0.0.1", "[::1]"].includes(u.hostname);
const webUrl = (u: URL) => u.protocol === "https:" || (u.protocol === "http:" && loopback(u));

/**
 * The entry for a page at `origin`: its redirect is on this origin, its directory on another.
 * Undefined when there is none, which means: sign in here.
 */
export function throughFor(list: unknown, origin: string): Through | undefined {
  if (!Array.isArray(list)) return undefined;
  for (const t of list as Partial<Through>[]) {
    if (typeof t?.authorize !== "string" || typeof t.client_id !== "string" || typeof t.redirect_uri !== "string") continue;
    const at = urlOf(t.authorize);
    const back = urlOf(t.redirect_uri);
    if (!at || !back || !webUrl(at) || !webUrl(back) || at.search || !at.pathname.endsWith(AUTHORIZE_PATH)) continue;
    if (back.origin === origin && at.origin !== origin) return t as Through;
  }
  return undefined;
}

/** The issuer an authorize endpoint belongs to: the endpoint without its fixed path. */
export const issuerOf = (t: Through) => t.authorize.slice(0, -AUTHORIZE_PATH.length);

/**
 * Where a page of the directory's own (`/apps`, `/auth/steam`) is, for the page at `origin`: on the
 * directory's host when this site signs in through it (the directory's cookie is the one that
 * counts there, and Steam and Discord come back to it), else on this site. `path` is a fixed path
 * of ours, never one taken from the address.
 */
export function directoryUrl(list: unknown, origin: string, path: `/${string}`): string {
  const t = throughFor(list, origin);
  return t ? `${issuerOf(t)}${path}` : path;
}

const b64url = (bytes: Uint8Array) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");

function random(n: number): string {
  const bytes = new Uint8Array(n);
  crypto.getRandomValues(bytes);
  return b64url(bytes);
}

/** Only a path on this site to come back to: never another host. */
export function safeBack(path: string): string {
  return path.startsWith("/") && !path.startsWith("//") && !path.startsWith("/\\") && !path.startsWith("/signed-in") ? path : "/";
}

/**
 * Where to send the browser to sign in through `t`, keeping the verifier, state and the page to
 * come back to in this tab. Undefined when the tab can't keep them (then signing in can't finish).
 */
export async function startSignIn(t: Through, back: string, store: Store | undefined = tabStore(), now: number = Date.now()): Promise<string | undefined> {
  if (!store) return undefined;
  const verifier = random(32); // 43 characters
  const state = random(16);
  const challenge = b64url(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier))));
  try {
    store.setItem(KEY, JSON.stringify({ ...t, verifier, state, back: safeBack(back), at: now }));
  } catch {
    return undefined;
  }
  const q = new URLSearchParams({
    response_type: "code",
    client_id: t.client_id,
    redirect_uri: t.redirect_uri,
    code_challenge: challenge,
    code_challenge_method: "S256",
    state,
  });
  return `${t.authorize}?${q}`;
}

/** What coming back to /signed-in leads to: a form to post, or what went wrong. */
export type Finish = { form: URLSearchParams; back: string } | { problem: string };

// the directory's errors that the visitor can do something about (bins/vox-directory/src/oauth.rs)
const SAID: Record<string, string> = {
  login_required: "Sign in to Vox first.",
  access_denied: "Sign-in was cancelled.",
  temporarily_unavailable: "Too many sign-ins. Wait a few minutes, then try again.",
};

/** Checks the way back (`search`, the page's query) against what this tab kept, and forgets it. */
export function finishSignIn(search: string, store: Store | undefined = tabStore(), now: number = Date.now()): Finish {
  const q = new URLSearchParams(search);
  let kept: Record<string, unknown> | undefined;
  try {
    const raw = store?.getItem(KEY);
    store?.removeItem(KEY);
    const v: unknown = raw ? JSON.parse(raw) : undefined;
    kept = typeof v === "object" && v !== null ? (v as Record<string, unknown>) : undefined;
  } catch {
    kept = undefined;
  }
  const strings = ["authorize", "client_id", "redirect_uri", "verifier", "state", "back"];
  if (!kept || !strings.every((k) => typeof kept[k] === "string") || typeof kept.at !== "number") {
    return { problem: "This sign-in started in another tab or was already used. Try again." };
  }
  const age = now - kept.at;
  if (!(age >= 0 && age < MAX_AGE_MS)) return { problem: "That sign-in took too long. Try again." };
  const t = kept as unknown as Through & { verifier: string; state: string; back: string };
  // a code or error for some other sign-in than the one this tab started: not ours to use
  if (q.getAll("state").length !== 1 || q.get("state") !== t.state) {
    return { problem: "This sign-in started in another tab or was already used. Try again." };
  }
  if (q.get("iss") !== issuerOf(t)) return { problem: "That sign-in didn't come from Vox. Try again." };
  const error = q.get("error");
  if (error) return { problem: (Object.hasOwn(SAID, error) ? SAID[error] : undefined) ?? "That didn't work. Try again." };
  const code = q.get("code");
  if (!code || q.getAll("code").length !== 1) return { problem: "That didn't work. Try again." };
  const form = new URLSearchParams({ code, client_id: t.client_id, redirect_uri: t.redirect_uri, code_verifier: t.verifier });
  return { form, back: safeBack(t.back) };
}
