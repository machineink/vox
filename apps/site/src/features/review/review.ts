// The moderators' review queue (bins/vox-directory/src/releases.rs and reviews.rs, ADR 0014, C6):
// releases waiting for a decision, the review agent's findings on each, and the decision with
// its reasons.

export interface Evidence {
  kind: "position" | "asset" | "script" | "screenshot";
  at: string;
}

export interface Finding {
  rule: string;
  says: string;
  /** 0 to 1 */
  confidence: number;
  evidence?: Evidence[];
}

export interface AgentReview {
  checklist: string;
  route: "clean" | "flagged" | "failed";
  findings: Finding[];
  at: number;
}

export interface Decision {
  decision: "live" | "held";
  reason: string;
  at: number;
}

export interface QueuedRelease {
  urn: string;
  listing: string;
  number: number;
  content: string;
  packs: string[];
  rating: string;
  descriptors: string[];
  state: "in_review" | "held";
  created: number;
  review: AgentReview | null;
  decision: Decision | null;
}

/** Who the page is for: the roles that may decide (the directory checks again). */
export const mayModerate = (roles: string[] | undefined) => (roles ?? []).some((r) => r === "site_admin" || r === "staff" || r === "moderator");

/** A statement of reasons the directory takes: 3 to 1000 characters once trimmed. */
export function reasonOk(text: string): boolean {
  const n = [...text.trim()].length;
  return n >= 3 && n <= 1000;
}

const ROUTE_ORDER = { failed: 0, flagged: 1, clean: 2 } as const;

/** What a moderator looks at first: the agent's flags and fails, then the unreviewed, oldest first. */
export function inOrder(list: QueuedRelease[]): QueuedRelease[] {
  const rank = (r: QueuedRelease) => (r.review ? ROUTE_ORDER[r.review.route] : 1.5);
  return [...list].sort((a, b) => rank(a) - rank(b) || a.created - b.created || a.number - b.number);
}

/** A confidence as people read it. */
export const sure = (c: number) => `${Math.round(Math.min(1, Math.max(0, c)) * 100)}% sure`;
