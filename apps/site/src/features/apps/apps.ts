// The apps signed in as you (/api/me/apps, bins/vox-directory/src/oauth.rs) and what each may do.

export interface SignedInApp {
  client_id: string;
  name: string;
  scopes: string[];
  /** Unix seconds: its first sign-in that still holds. */
  since: number;
}

export interface MyApps {
  apps: SignedInApp[];
}

// what a scope lets an app do, said plainly; a scope not listed here shows as itself
const SAYS: Record<string, string> = {
  "vox:profile": "See your Vox name and account",
  "vox:play": "Play in Vox worlds as you",
};

export const scopeSays = (scope: string) => (Object.hasOwn(SAYS, scope) ? SAYS[scope] : undefined) ?? scope;
