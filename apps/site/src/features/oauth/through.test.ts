// Signing in to this site through the directory on another host (ADR 0009).

import { expect, test } from "bun:test";
import { directoryUrl, finishSignIn, safeBack, startSignIn, throughFor, type Store, type Through } from "./through";

const T0 = 1_700_000_000_000;
const SITE = "https://vox.fail";
const T: Through = { authorize: "https://vox.directory/auth/oauth/authorize", client_id: "vox-fail", redirect_uri: "https://vox.fail/signed-in" };

class Memory implements Store {
  items = new Map<string, string>();
  getItem(k: string): string | null {
    return this.items.get(k) ?? null;
  }
  setItem(k: string, v: string): void {
    this.items.set(k, String(v));
  }
  removeItem(k: string): void {
    this.items.delete(k);
  }
}

test("only a site whose redirect is here and whose directory is elsewhere goes through", () => {
  expect(throughFor([T], SITE)).toEqual(T);
  // on the directory itself (and on vox.fail while it is the directory), sign in here
  expect(throughFor([{ ...T, authorize: "https://vox.fail/auth/oauth/authorize" }], SITE)).toBeUndefined();
  expect(throughFor([T], "https://vox.directory")).toBeUndefined();
  expect(throughFor([T], "https://other.example")).toBeUndefined();
  expect(throughFor([{ ...T, authorize: "http://vox.directory/auth/oauth/authorize" }], SITE)).toBeUndefined();
  expect(throughFor([{ ...T, authorize: "https://vox.directory/elsewhere" }], SITE)).toBeUndefined();
  expect(throughFor([{ ...T, authorize: "javascript:alert(1)//auth/oauth/authorize" }], SITE)).toBeUndefined();
  expect(throughFor(undefined, SITE)).toBeUndefined();
  expect(throughFor("x", SITE)).toBeUndefined();
  expect(throughFor([null, 1, { authorize: 2 }, T], SITE)).toEqual(T);
});

test("the way back is a path on this site", () => {
  expect(safeBack("/launcher?code=x")).toBe("/launcher?code=x");
  for (const bad of ["//evil.example", "/\\evil.example", "https://evil.example", "", "/signed-in?code=1"]) expect(safeBack(bad)).toBe("/");
});

async function started(store: Memory, back = "/launcher") {
  const to = await startSignIn(T, back, store, T0);
  expect(to).toBeDefined();
  const u = new URL(to as string);
  expect(u.origin + u.pathname).toBe(T.authorize);
  return u.searchParams;
}

test("start asks with PKCE and keeps the verifier; coming back makes the form once", async () => {
  const store = new Memory();
  const q = await started(store);
  expect(q.get("client_id")).toBe("vox-fail");
  expect(q.get("redirect_uri")).toBe(T.redirect_uri);
  expect(q.get("code_challenge_method")).toBe("S256");
  expect(q.get("code_challenge")).toHaveLength(43);
  expect(q.has("resource")).toBe(false);
  expect(q.has("scope")).toBe(false);
  const state = q.get("state") as string;
  const back = new URLSearchParams({ code: "abc", state, iss: "https://vox.directory" });
  const done = finishSignIn("?" + back, store, T0 + 1000);
  expect("form" in done).toBe(true);
  if (!("form" in done)) return;
  expect(done.back).toBe("/launcher");
  expect(done.form.get("code")).toBe("abc");
  expect(done.form.get("client_id")).toBe("vox-fail");
  expect(done.form.get("redirect_uri")).toBe(T.redirect_uri);
  const verifier = done.form.get("code_verifier") as string;
  expect(verifier).toHaveLength(43);
  const challenge = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier)));
  expect(Buffer.from(challenge).toString("base64url")).toBe(q.get("code_challenge") as string);
  // once
  expect("problem" in finishSignIn("?" + back, store, T0 + 2000)).toBe(true);
});

test("a wrong state, issuer, an error, an old start or none at all is refused", async () => {
  const queries: ((s: string) => string)[] = [
    (s) => `?code=abc&state=${s}x&iss=https://vox.directory`,
    (s) => `?code=abc&state=${s}&state=${s}&iss=https://vox.directory`,
    (s) => `?code=abc&state=${s}&iss=https://evil.example`,
    (s) => `?code=abc&state=${s}`,
    (s) => `?error=login_required&state=${s}&iss=https://vox.directory`,
    (s) => `?state=${s}&iss=https://vox.directory`,
  ];
  const cases: [(s: string) => string, number][] = queries.map((f) => [f, T0 + 1000]);
  cases.push([(s) => `?code=abc&state=${s}&iss=https://vox.directory`, T0 + 11 * 60_000]);
  for (const [query, at] of cases) {
    const store = new Memory();
    const state = (await started(store)).get("state") as string;
    const done = finishSignIn(query(state), store, at);
    expect("problem" in done).toBe(true);
    expect(store.items.size).toBe(0);
  }
  expect("problem" in finishSignIn("?code=abc&state=s&iss=https://vox.directory", new Memory(), T0)).toBe(true);
  expect("problem" in finishSignIn("?code=abc&state=s&iss=https://vox.directory", undefined, T0)).toBe(true);
});

test("an error the page doesn't know is said generally, whatever its name", async () => {
  const store = new Memory();
  const state = (await started(store)).get("state") as string;
  const done = finishSignIn(`?error=toString&state=${state}&iss=https://vox.directory`, store, T0 + 1000);
  expect(done).toEqual({ problem: "That didn't work. Try again." });
});

test("without storage there is no start", async () => {
  expect(await startSignIn(T, "/", undefined, T0)).toBeUndefined();
});

test("the directory's own pages are on its host when this site signs in through it", () => {
  expect(directoryUrl([T], SITE, "/apps")).toBe("https://vox.directory/apps");
  expect(directoryUrl([T], SITE, "/auth/steam")).toBe("https://vox.directory/auth/steam");
  // on the directory itself, or with nothing listed (vox.fail while it is the directory): here
  expect(directoryUrl([T], "https://vox.directory", "/apps")).toBe("/apps");
  expect(directoryUrl([], SITE, "/apps")).toBe("/apps");
  expect(directoryUrl(undefined, SITE, "/auth/discord")).toBe("/auth/discord");
  // an odd entry is ignored
  expect(directoryUrl([{ authorize: "javascript:alert(1)", client_id: "x", redirect_uri: "https://vox.fail/signed-in" }], SITE, "/apps")).toBe("/apps");
});
