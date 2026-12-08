import { expect, test } from "bun:test";
import { canGiveOwner, canManage, cleanRoles, urnFromSearch } from "./workspaces";

test("roles are cleaned into the table's order, once each, known only", () => {
  expect(cleanRoles(["builder", "admin", "builder", "god"])).toEqual(["admin", "builder"]);
  expect(cleanRoles([])).toEqual([]);
});

test("no role implies another", () => {
  expect(canManage(["owner"])).toBe(false);
  expect(canGiveOwner(["admin"])).toBe(false);
  expect(canManage(["admin"])).toBe(true);
  expect(canGiveOwner(["owner", "builder"])).toBe(true);
});

test("a workspace is asked for by its URN only", () => {
  const urn = "urn:vox:workspace:aaaaaaaaaaaaaaaaaaaaaaaaaa";
  expect(urnFromSearch(`?w=${urn}`)).toBe(urn);
  for (const bad of ["", "?w=", "?w=urn:vox:user:aaaaaaaaaaaaaaaaaaaaaaaaaa", "?w=../../x", "?w=urn:vox:workspace:AAAA"]) expect(urnFromSearch(bad)).toBeUndefined();
});
