// The site admin's API (bins/vox-directory/src/site.rs): settings, roles and the audit log.

export interface Setting {
  key: string;
  says: string;
  kind: "bool" | "number";
  default: boolean | number;
  value: boolean | number;
  least?: number;
  most?: number;
}

export interface RoleHeld {
  account: string;
  name: string;
  role: string;
}

export interface AuditEntry {
  id: number;
  /** Unix seconds */
  at: number;
  /** a user URN, or "operator" */
  actor: string;
  action: string;
  target: string;
  detail: string;
}

/** The roles a site account may hold, in the order the page lists them. */
export const ROLES = ["site_admin", "staff", "moderator", "review_agent"] as const;

/** Whether the roles /api/me lists let the page show the admin tools at all. */
export const mayRead = (roles: string[] | undefined) => (roles ?? []).some((r) => r === "site_admin" || r === "staff");
export const mayChange = (roles: string[] | undefined) => (roles ?? []).includes("site_admin");

/** A whole-number setting's value from what was typed, or undefined when it is not allowed. */
export function numberFrom(text: string, s: Pick<Setting, "least" | "most">): number | undefined {
  if (!/^\d{1,9}$/.test(text.trim())) return undefined;
  const n = Number(text);
  return n >= (s.least ?? 0) && n <= (s.most ?? Number.MAX_SAFE_INTEGER) ? n : undefined;
}
