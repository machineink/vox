// An app's sign-in query: only the known parameters, each once, back to a fixed path.

import { expect, test } from "bun:test";
import { authorizeQuery, authorizeUrl, forgetQuery, pendingAuthorize, rememberQuery, type QueryStore } from "./authorize";

const T0 = 1_700_000_000_000;
const MINUTE = 60_000;
const GOOD = "response_type=code&client_id=app&redirect_uri=https%3A%2F%2Fapp.example%2Fcb&state=s&code_challenge=" + "A".repeat(43) + "&code_challenge_method=S256&resource=https%3A%2F%2Fapi.example";

class Memory implements QueryStore {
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

test("keeps the known parameters and drops the rest", () => {
  const q = authorizeQuery("?" + GOOD + "&next=//evil.example&host=evil.example");
  expect(q).toBeDefined();
  const p = new URLSearchParams(q);
  expect(p.get("client_id")).toBe("app");
  expect(p.get("redirect_uri")).toBe("https://app.example/cb");
  expect(p.has("next")).toBe(false);
  expect(p.has("host")).toBe(false);
  expect(authorizeUrl(q!)).toStartWith("/auth/oauth/authorize?");
});

test("refuses a query without an app, with a repeat, or with a huge value", () => {
  expect(authorizeQuery("response_type=code")).toBeUndefined();
  expect(authorizeQuery(GOOD.replace("client_id=app&", ""))).toBeUndefined();
  expect(authorizeQuery(GOOD + "&client_id=other")).toBeUndefined();
  expect(authorizeQuery(GOOD + "&state=" + "x".repeat(2049))).toBeUndefined();
});

test("remembers for ten minutes, once", () => {
  const s = new Memory();
  expect(rememberQuery(GOOD, s, T0)).toBe(true);
  expect(pendingAuthorize(s, T0 + 9 * MINUTE)).toStartWith("/auth/oauth/authorize?");
  // used up
  expect(pendingAuthorize(s, T0 + 9 * MINUTE)).toBeNull();
  rememberQuery(GOOD, s, T0);
  expect(pendingAuthorize(s, T0 + 10 * MINUTE)).toBeNull();
  rememberQuery(GOOD, s, T0);
  expect(pendingAuthorize(s, T0 - MINUTE)).toBeNull();
});

test("an odd stored value is cleared", () => {
  const s = new Memory();
  s.setItem("vox.oauthQuery", "not json");
  expect(pendingAuthorize(s, T0)).toBeNull();
  expect(s.items.size).toBe(0);
  s.setItem("vox.oauthQuery", JSON.stringify({ query: "client_id=app", at: T0 }));
  expect(pendingAuthorize(s, T0)).toBeNull();
  rememberQuery(GOOD, s, T0);
  forgetQuery(s);
  expect(s.items.size).toBe(0);
});
