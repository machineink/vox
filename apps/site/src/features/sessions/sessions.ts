// Sessions (vox.directory C4): a private copy of a released world, launched by one person and joined
// by whom it lets in. What the directory's API gives, and the choices the page makes from it.

/** A live session you may join (`GET /api/sessions`). */
export interface Session {
  urn: string;
  title: string | null;
  release: string;
  owner: string | null;
  mine: boolean;
  visibility: "invite" | "friends" | "crew";
  capacity: number;
  ends: number;
}

/** A world listing you may see (`GET /api/listings?kind=world`). */
export interface WorldListing {
  urn: string;
  title: string;
  summary: string;
  rating: string;
  locked: boolean;
}

/** A listing's release (`GET /api/listings/{urn}/releases`), newest first. */
export interface Release {
  urn: string;
  number: number;
  state: string;
}

/** The release a listing is launched from: its newest live one, if any. */
export function launchable(releases: Release[]): Release | undefined {
  return [...releases].filter((r) => r.state === "live").sort((a, b) => b.number - a.number)[0];
}

/** Who a session lets in, in words. */
export function whoJoins(s: Pick<Session, "visibility" | "mine" | "owner">): string {
  const who = s.mine ? "you" : "they";
  if (s.visibility === "friends") return s.mine ? "your friends and the people you invite" : `${s.owner ?? "its launcher"}'s friends and the people they invite`;
  if (s.visibility === "crew") return `a crew and the people ${who} invite`;
  return `the people ${who} invite`;
}

/** Minutes left before `ends` (unix seconds), never below zero. */
export function minutesLeft(ends: number, nowMs: number = Date.now()): number {
  return Math.max(0, Math.floor((ends - nowMs / 1000) / 60));
}
