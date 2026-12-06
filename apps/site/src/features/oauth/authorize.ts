// An app's sign-in (OAuth 2.1, ADR 0015). The directory sends a browser that isn't signed in to
// /oauth with the app's authorize query; once signed in, the browser goes back to
// /auth/oauth/authorize with that query, where the directory checks every part of it again. Only
// the parameters an authorize request takes are carried, each once, and the path is fixed here:
// nothing from the query ever becomes a path.

/** The parameters an authorize request takes (bins/vox-directory/src/oauth.rs). */
const PARAMS = [
  "response_type",
  "client_id",
  "redirect_uri",
  "scope",
  "state",
  "code_challenge",
  "code_challenge_method",
  "resource",
  "prompt",
] as const;
/** The most any one value may be, in characters. */
const MOST = 2048;
const AUTHORIZE = "/auth/oauth/authorize";

/**
 * The authorize query from a query string (with or without its "?"), rebuilt from the known
 * parameters in a fixed order; undefined when it has no app or redirect, a parameter comes twice,
 * or a value is too long.
 */
export function authorizeQuery(search: string): string | undefined {
  const q = new URLSearchParams(search);
  const kept = new URLSearchParams();
  for (const name of PARAMS) {
    const values = q.getAll(name);
    if (values.length > 1) return undefined;
    const v = values[0];
    if (v === undefined || v === "") continue;
    if (v.length > MOST) return undefined;
    kept.set(name, v);
  }
  if (!kept.get("client_id") || !kept.get("redirect_uri")) return undefined;
  return kept.toString();
}

/** Where the browser goes to finish the app's sign-in. */
export function authorizeUrl(query: string): string {
  return `${AUTHORIZE}?${query}`;
}

// Steam and Discord sign-in leave this tab and come back to "/", so the query is kept in this
// tab's sessionStorage for a few minutes, as the launcher's link is.

const KEY = "vox.oauthQuery";
const MAX_AGE_MS = 10 * 60 * 1000;

export type QueryStore = Pick<Storage, "getItem" | "setItem" | "removeItem">;

function tabStore(): QueryStore | undefined {
  try {
    return typeof sessionStorage === "undefined" ? undefined : sessionStorage;
  } catch {
    return undefined;
  }
}

/** Keep the query if it checks. False when it is not kept. */
export function rememberQuery(search: string, store: QueryStore | undefined = tabStore(), now: number = Date.now()): boolean {
  const query = authorizeQuery(search);
  if (!store || !query) return false;
  try {
    store.setItem(KEY, JSON.stringify({ query, at: now }));
    return true;
  } catch {
    return false;
  }
}

/** The way back to a remembered app sign-in, or null; an old or odd stored value is cleared. */
export function pendingAuthorize(store: QueryStore | undefined = tabStore(), now: number = Date.now()): string | null {
  if (!store) return null;
  let raw: string | null;
  try {
    raw = store.getItem(KEY);
  } catch {
    return null;
  }
  if (raw === null) return null;
  const query = checkStored(raw, now);
  if (!query) {
    forgetQuery(store);
    return null;
  }
  forgetQuery(store);
  return authorizeUrl(query);
}

function checkStored(raw: string, now: number): string | undefined {
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return undefined;
  }
  if (typeof value !== "object" || value === null) return undefined;
  const { query, at } = value as { query?: unknown; at?: unknown };
  if (typeof query !== "string" || typeof at !== "number" || !Number.isFinite(at)) return undefined;
  const age = now - at;
  if (age < 0 || age >= MAX_AGE_MS) return undefined;
  return authorizeQuery(query);
}

export function forgetQuery(store: QueryStore | undefined = tabStore()): void {
  try {
    store?.removeItem(KEY);
  } catch {
    // blocked storage holds nothing to forget
  }
}
