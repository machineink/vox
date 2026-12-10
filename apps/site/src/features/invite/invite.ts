// Invite links (C5): /i/<token>, checked here before anything is asked of the directory, where
// accepting one leads, and remembering it across a sign-in with Steam or Discord (which leave the
// tab and come back to "/"). What comes back out is rebuilt from a checked token; stored text is
// never used as a path.

/** What an invite link shows before it is accepted (`GET /api/invites/{token}`). */
export interface InviteLook {
  kind: "workspace" | "crew" | "session";
  name: string;
  inviter: string | null;
  expires: number;
}

/** What accepting gives back (`POST /api/invites/{token}/accept`). */
export interface Accepted {
  kind: InviteLook["kind"];
  target: string;
  joined: boolean;
}

const TOKEN = /^[0-9a-f]{32}$/;

/** The token of an invite page's path (/i/<token>), or undefined when it isn't one. */
export function tokenFromPath(path: string): string | undefined {
  const m = /^\/i\/([^/]+)\/?$/.exec(path);
  const t = m?.[1]?.toLowerCase();
  return t && TOKEN.test(t) ? t : undefined;
}

const URN = { workspace: /^urn:vox:workspace:[a-z2-7]{26}$/, session: /^urn:vox:session:[a-z2-7]{26}$/ };

/** Where accepting an invite leads: the workspace, your friends and crews, or the world itself. */
export function afterAccept(a: Accepted): string {
  if (a.kind === "workspace" && URN.workspace.test(a.target)) return `/workspaces?w=${encodeURIComponent(a.target)}`;
  if (a.kind === "session" && URN.session.test(a.target)) return `/play?session=${encodeURIComponent(a.target)}`;
  return "/friends";
}

/** A session's URN from the play page's query (?session=...), or undefined. */
export function sessionFromSearch(search: string): string | undefined {
  const v = new URLSearchParams(search).get("session") ?? "";
  return URN.session.test(v) ? v : undefined;
}

/** What the invite is to, in words. */
export function invitedTo(l: Pick<InviteLook, "kind" | "name">): string {
  if (l.kind === "workspace") return `the workspace ${l.name}`;
  if (l.kind === "crew") return l.name;
  return l.name === "a world" ? "a world they're playing" : `${l.name}, which they're playing`;
}

const KEY = "vox.invite";
const MAX_AGE_MS = 10 * 60 * 1000;

export type InviteStore = Pick<Storage, "getItem" | "setItem" | "removeItem">;

function tabStore(): InviteStore | undefined {
  try {
    return typeof sessionStorage === "undefined" ? undefined : sessionStorage;
  } catch {
    return undefined;
  }
}

/** Keeps the invite being opened, so a sign-in elsewhere comes back to it. */
export function rememberInvite(token: string, store: InviteStore | undefined = tabStore(), now: number = Date.now()): boolean {
  if (!store || !TOKEN.test(token)) return false;
  try {
    store.setItem(KEY, JSON.stringify({ token, at: now }));
    return true;
  } catch {
    return false;
  }
}

/** Forgets it (accepted, or given up). */
export function forgetInvite(store: InviteStore | undefined = tabStore()): void {
  try {
    store?.removeItem(KEY);
  } catch {
    // nothing kept, nothing to forget
  }
}

/**
 * The path back to a remembered invite, or null: ten minutes at most, a well-formed token only, and
 * once (it is forgotten as it is read, so the start page doesn't keep sending you back to it).
 */
export function pendingInvite(store: InviteStore | undefined = tabStore(), now: number = Date.now()): string | null {
  let raw: string | null = null;
  try {
    raw = store?.getItem(KEY) ?? null;
  } catch {
    return null;
  }
  if (raw === null) return null;
  try {
    const v = JSON.parse(raw) as { token?: unknown; at?: unknown };
    const fresh = typeof v.at === "number" && now - v.at >= 0 && now - v.at < MAX_AGE_MS;
    forgetInvite(store);
    if (typeof v.token === "string" && TOKEN.test(v.token) && fresh) return `/i/${v.token}`;
  } catch {
    // not what rememberInvite wrote
  }
  forgetInvite(store);
  return null;
}
