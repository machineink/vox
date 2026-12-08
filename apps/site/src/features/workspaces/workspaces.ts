// Workspaces (ADR 0012; bins/vox-directory/src/workspaces.rs): teams with composable roles.

export const ROLES = ["owner", "admin", "content_manager", "builder"] as const;
export type Role = (typeof ROLES)[number];

/** What each role is for, said plainly. No role includes another. */
export const ROLE_SAYS: Record<Role, string> = {
  owner: "Billing, transfer, delete; gives the owner role",
  admin: "Members, their roles (not owner), invites, settings",
  content_manager: "Listings, visibility, ratings, releases",
  builder: "Edits working copies, uploads packs and structures",
};

export interface WorkspaceRow {
  urn: string;
  name: string;
  personal: boolean;
  roles: string[];
}

export interface Member {
  account: string;
  name: string;
  roles: string[];
  joined: number;
}

export interface WorkspaceDetail extends WorkspaceRow {
  members: Member[];
}

/** Roles as the directory wants them: only known ones, each once, in the table's order. */
export function cleanRoles(roles: readonly string[]): Role[] {
  return ROLES.filter((r) => roles.includes(r));
}

/** Whether a member's roles let them manage members (admin), or only give the owner role (owner alone). */
export const canManage = (roles: readonly string[]) => roles.includes("admin");
export const canGiveOwner = (roles: readonly string[]) => roles.includes("owner");

/** A workspace's address on this site (its URN is the only identifier in it). */
export const workspaceUrl = (urn: string) => `/workspaces?w=${encodeURIComponent(urn)}`;

/** The URN a page address asks for, when it has the shape of a workspace's. */
export function urnFromSearch(search: string): string | undefined {
  const v = new URLSearchParams(search).get("w") ?? "";
  return /^urn:vox:workspace:[a-z2-7]{26}$/.test(v) ? v : undefined;
}
