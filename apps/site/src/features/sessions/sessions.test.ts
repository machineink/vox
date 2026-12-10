import { expect, test } from "bun:test";
import { launchable, minutesLeft, whoJoins } from "./sessions";

test("a listing is launched from its newest live release", () => {
  expect(launchable([{ urn: "a", number: 1, state: "live" }, { urn: "b", number: 3, state: "draft" }, { urn: "c", number: 2, state: "live" }])?.urn).toBe("c");
  expect(launchable([{ urn: "a", number: 1, state: "withdrawn" }])).toBeUndefined();
  expect(launchable([])).toBeUndefined();
});

test("who a session lets in, in words", () => {
  expect(whoJoins({ visibility: "invite", mine: true, owner: "Ann" })).toBe("the people you invite");
  expect(whoJoins({ visibility: "invite", mine: false, owner: "Ann" })).toBe("the people they invite");
  expect(whoJoins({ visibility: "friends", mine: false, owner: "Ann" })).toBe("Ann's friends and the people they invite");
});

test("minutes left never go below zero", () => {
  expect(minutesLeft(1000, 1000 * 1000 - 90_000)).toBe(1);
  expect(minutesLeft(1000, 2000 * 1000)).toBe(0);
});
