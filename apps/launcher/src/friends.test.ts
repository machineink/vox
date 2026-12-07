// The Account and Friends pages' pure helpers (api.ts): where a friend is, when Join is offered,
// the rail's count, the wardrobe's count and a device's last use.

import { describe, expect, test } from "bun:test";
import {
  canJoin,
  friendWhere,
  friendsInWorld,
  inWorldChip,
  invitedLine,
  joinProfile,
  raidLine,
  usedAgo,
  wearCount,
  type CrewRaid,
  type Friend,
} from "./api";

// The launcher's `people` answer makes the directory's "/w/7781/ws" an absolute ws(s) address first
// (lib.rs world_address, tested in Rust), so the page only ever sees this form.
const home: Friend = { name: "Ada", model: null, where: { name: "Home", url: "wss://vox.fail/w/7781/ws" } };
const dungeon: Friend = { name: "Theo", model: null, where: { name: "a dungeon", url: null } };
const away: Friend = { name: "Mo", model: null, where: null };

describe("where a friend is (mock 5)", () => {
  test("a listed world, a dungeon and no world read as the mock does", () => {
    expect(friendWhere(home)).toBe("In Home");
    expect(friendWhere(dungeon)).toBe("In a dungeon");
    expect(friendWhere(away)).toBe("Not in a world");
  });

  test("Join only for a listed world: a dungeon is private to its party", () => {
    expect(canJoin(home)).toBe(true);
    expect(canJoin(dungeon)).toBe(false);
    expect(canJoin(away)).toBe(false);
  });

  test("the count of friends in a world, and the rail's chip", () => {
    expect(friendsInWorld([home, dungeon, away])).toBe(2);
    expect(friendsInWorld([])).toBe(0);
    expect(inWorldChip(3)).toBe("3 in a world");
  });
});

describe("the Account section's words", () => {
  test("the wardrobe count, for a list or a map", () => {
    expect(wearCount([1, 2, 3])).toBe(3);
    expect(wearCount({ hat: "x", shirt: "y" })).toBe(2);
    expect(wearCount(null)).toBe(0);
    expect(wearCount(undefined)).toBe(0);
  });

  test("a device's last use in words", () => {
    const now = 1_000_000;
    expect(usedAgo(now, now)).toBe("Now");
    expect(usedAgo(now - 30, now)).toBe("Now");
    expect(usedAgo(now - 60, now)).toBe("1 minute ago");
    expect(usedAgo(now - 7200, now)).toBe("2 hours ago");
    expect(usedAgo(now - 3 * 86400, now)).toBe("3 days ago");
    // A time in the future (a clock that is behind) is not "ago".
    expect(usedAgo(now + 500, now)).toBe("Now");
  });
});

describe("Join (mock 5)", () => {
  test("the friend's world becomes the profile's start world, the rest kept", () => {
    const profile: { id: string; name: string; world: string | null } = { id: "p1", name: "Main", world: null };
    expect(joinProfile(profile, home)).toEqual({ ...profile, world: "wss://vox.fail/w/7781/ws" });
  });

  test("no profile, or a friend with no listed world, joins nothing", () => {
    expect(joinProfile(null, home)).toBeNull();
    expect(joinProfile({ id: "p1", world: null }, dungeon)).toBeNull();
    expect(joinProfile({ id: "p1", world: null }, away)).toBeNull();
  });
});

describe("a crew's raid and invites (mock 5)", () => {
  const raid = (state: string, together = 2): CrewRaid => ({
    world_name: "Crypt",
    url: "wss://vox.fail/w/9/ws",
    state,
    together,
    needed: 4,
  });

  test("a raid in words by its state", () => {
    expect(raidLine(null)).toBeNull();
    expect(raidLine(raid("on"))).toBe("Raid in Crypt: 2 of 4 together");
    expect(raidLine(raid("over"))).toBe("Raid over in Crypt");
    expect(raidLine(raid("won"))).toBe("Raid won in Crypt");
    expect(raidLine({ ...raid("on"), world_name: null })).toBe("Raid in a world: 2 of 4 together");
  });

  test("the invites still waiting, or none", () => {
    expect(invitedLine([])).toBeNull();
    expect(invitedLine(["Mo", "Theo"])).toBe("Invited: Mo, Theo");
  });
});
