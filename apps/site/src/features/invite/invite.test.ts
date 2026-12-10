import { expect, test } from "bun:test";
import { afterAccept, invitedTo, pendingInvite, rememberInvite, sessionFromSearch, tokenFromPath, type InviteStore } from "./invite";

const TOKEN = "0123456789abcdef0123456789abcdef";

function memory(): InviteStore & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return { data, getItem: (k) => data.get(k) ?? null, setItem: (k, v) => void data.set(k, v), removeItem: (k) => void data.delete(k) };
}

test("an invite page's token is 32 hex digits and nothing else", () => {
  expect(tokenFromPath(`/i/${TOKEN}`)).toBe(TOKEN);
  expect(tokenFromPath(`/i/${TOKEN.toUpperCase()}/`)).toBe(TOKEN);
  for (const bad of ["/i/", "/i/abc", `/i/${TOKEN}0`, `/i/${TOKEN}/x`, `/x/${TOKEN}`, "/i/../../api", `/i/${"g".repeat(32)}`]) expect(tokenFromPath(bad)).toBeUndefined();
});

test("accepting leads to the workspace, the session's world or your crews, never to a path from the answer", () => {
  const ws = "urn:vox:workspace:aaaaaaaaaaaaaaaaaaaaaaaaaa";
  const s = "urn:vox:session:bbbbbbbbbbbbbbbbbbbbbbbbbb";
  expect(afterAccept({ kind: "workspace", target: ws, joined: true })).toBe(`/workspaces?w=${encodeURIComponent(ws)}`);
  expect(afterAccept({ kind: "session", target: s, joined: true })).toBe(`/play?session=${encodeURIComponent(s)}`);
  expect(afterAccept({ kind: "crew", target: "urn:vox:crew:cccccccccccccccccccccccccc", joined: true })).toBe("/friends");
  expect(afterAccept({ kind: "session", target: "//evil.example/x", joined: true })).toBe("/friends");
  expect(sessionFromSearch(`?session=${encodeURIComponent(s)}`)).toBe(s);
  expect(sessionFromSearch("?session=urn:vox:workspace:aaaaaaaaaaaaaaaaaaaaaaaaaa")).toBeUndefined();
});

test("what an invite is to, in words", () => {
  expect(invitedTo({ kind: "workspace", name: "Ann Games" })).toBe("the workspace Ann Games");
  expect(invitedTo({ kind: "crew", name: "Night Owls" })).toBe("Night Owls");
  expect(invitedTo({ kind: "session", name: "a world" })).toBe("a world they're playing");
});

test("a remembered invite comes back once, within ten minutes, and only a well-formed one", () => {
  const s = memory();
  expect(rememberInvite(TOKEN, s, 1000)).toBe(true);
  expect(pendingInvite(s, 2000)).toBe(`/i/${TOKEN}`);
  expect(pendingInvite(s, 2000)).toBeNull();
  rememberInvite(TOKEN, s, 0);
  expect(pendingInvite(s, 10 * 60 * 1000)).toBeNull();
  expect(rememberInvite("nope", s, 0)).toBe(false);
  s.setItem("vox.invite", JSON.stringify({ token: "../../x", at: 0 }));
  expect(pendingInvite(s, 1)).toBeNull();
  expect(s.data.size).toBe(0);
  s.setItem("vox.invite", "{not json");
  expect(pendingInvite(s, 1)).toBeNull();
  expect(pendingInvite(undefined)).toBeNull();
});
