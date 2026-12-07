// The Settings page's far-setting rules (draft.ts): what a control shows, which rows stay as text,
// and where a changed row goes. These decide that nothing the file says is lost.

import { describe, expect, test } from "bun:test";
import { farListed, farSet, farShown } from "./draft";

describe("far settings a control cannot show", () => {
  test("an out-of-range view distance is listed, and the control shows the preset", () => {
    const rows: [string, string][] = [["view_m", "500"]];
    expect(farListed(rows, 0)).toBe(true);
    expect(farShown(rows, "view_m", "browser")).toBe("64");
    expect(farShown(rows, "view_m", null)).toBe("128");
  });

  test("a key with no control is listed", () => {
    expect(farListed([["march_m", "1500"]], 0)).toBe(true);
  });

  test("a repeated key lists the earlier row, and the control shows the last row", () => {
    const rows: [string, string][] = [["water", "0"], ["water", "2"]];
    expect(farListed(rows, 0)).toBe(true);
    expect(farListed(rows, 1)).toBe(false);
    expect(farShown(rows, "water", null)).toBe("2");
  });

  test("a control's own value is shown, not the preset's", () => {
    expect(farShown([["far", "true"]], "far", "mobile")).toBe("1");
    expect(farListed([["far", "true"]], 0)).toBe(false);
  });

  test("with no row, the control shows the preset", () => {
    expect(farShown([], "tex", "mobile")).toBe("128");
    expect(farShown([], "water", "browser")).toBe("1");
  });
});

describe("farSet", () => {
  test("a changed key goes back where its last row was", () => {
    const rows: [string, string][] = [["water", "0"], ["far", "1"], ["view_m", "64"]];
    expect(farSet(rows, "water", "2")).toEqual([["water", "2"], ["far", "1"], ["view_m", "64"]]);

    const middle: [string, string][] = [["far", "1"], ["water", "0"], ["view_m", "64"]];
    expect(farSet(middle, "water", "2")).toEqual([["far", "1"], ["water", "2"], ["view_m", "64"]]);
  });

  test("a repeated key becomes one row, where its last row was", () => {
    const rows: [string, string][] = [["water", "0"], ["far", "1"], ["water", "2"]];
    expect(farSet(rows, "water", "1")).toEqual([["far", "1"], ["water", "1"]]);
  });

  test("a key with no row is added at the end", () => {
    expect(farSet([["far", "1"]], "view_m", "64")).toEqual([["far", "1"], ["view_m", "64"]]);
  });

  test("undefined removes every row for that key", () => {
    const rows: [string, string][] = [["water", "0"], ["far", "1"], ["water", "2"]];
    expect(farSet(rows, "water", undefined)).toEqual([["far", "1"]]);
  });
});
