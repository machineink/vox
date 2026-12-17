import { describe, expect, test } from "bun:test";
import { portFor, within } from "./ports";

describe("ports", () => {
  test("worlds go to vox-host, the rest to the directory", () => {
    expect(portFor("/w/7780/ws")).toBe(7790);
    expect(portFor("/api/worlds")).toBe(7700);
  });
  test("the MCP endpoint and its metadata go to vox-mcp", () => {
    expect(portFor("/mcp")).toBe(7710);
    expect(portFor("/.well-known/oauth-protected-resource")).toBe(7710);
    expect(portFor("/.well-known/oauth-protected-resource/mcp")).toBe(7710);
    expect(portFor("/mcpx")).toBe(7700);
    expect(portFor("/.well-known/oauth-authorization-server")).toBe(7700);
  });
});

describe("within", () => {
  test("an answer in time is passed on", async () => {
    expect(await within(Promise.resolve(7), 50)).toBe(7);
  });
  test("no answer in time is undefined, and does not wait for the late one", async () => {
    const began = Date.now();
    const never = new Promise<number>(() => {});
    expect(await within(never, 30)).toBeUndefined();
    expect(Date.now() - began).toBeLessThan(1000);
  });
  test("a failure in time is thrown", async () => {
    await expect(within(Promise.reject(new Error("no")), 50)).rejects.toThrow("no");
  });
});
