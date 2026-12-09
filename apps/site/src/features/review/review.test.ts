import { expect, test } from "bun:test";
import { inOrder, mayModerate, reasonOk, sure, type QueuedRelease } from "./review";

test("who moderates", () => {
  expect(mayModerate(undefined)).toBe(false);
  expect(mayModerate(["review_agent"])).toBe(false);
  for (const r of ["moderator", "staff", "site_admin"]) expect(mayModerate([r])).toBe(true);
});

test("a decision says why", () => {
  expect(reasonOk("")).toBe(false);
  expect(reasonOk("  no ")).toBe(false);
  expect(reasonOk("ok!")).toBe(true);
  expect(reasonOk("x".repeat(1000))).toBe(true);
  expect(reasonOk("x".repeat(1001))).toBe(false);
});

test("flags and fails come first, then the oldest", () => {
  const r = (number: number, created: number, route?: "clean" | "flagged" | "failed"): QueuedRelease => ({
    urn: `u${number}`, listing: "l", number, content: "", packs: [], rating: "everyone", descriptors: [], state: "in_review", created,
    review: route ? { checklist: "v1", route, findings: [], at: 0 } : null, decision: null,
  });
  const order = inOrder([r(1, 5), r(2, 1, "flagged"), r(3, 9, "failed"), r(4, 0, "clean"), r(5, 0, "flagged")]).map((x) => x.number);
  expect(order).toEqual([3, 5, 2, 1, 4]);
});

test("confidence reads as a percentage, kept in range", () => {
  expect(sure(0.8)).toBe("80% sure");
  expect(sure(2)).toBe("100% sure");
  expect(sure(-1)).toBe("0% sure");
});
