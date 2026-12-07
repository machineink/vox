import { expect, test } from "bun:test";
import { safeRedirect } from "./consent";

test("only an app's own kind of address is followed", () => {
  expect(safeRedirect("https://app.example/cb?code=x&state=s")).toBe("https://app.example/cb?code=x&state=s");
  expect(safeRedirect("http://127.0.0.1:8123/cb?code=x")).toBe("http://127.0.0.1:8123/cb?code=x");
  expect(safeRedirect("app.example.pets:/cb?code=x")).toBe("app.example.pets:/cb?code=x");
  for (const bad of ["http://app.example/cb", "javascript:alert(1)", "data:text/html,hi", "file:///etc/passwd", "myapp:/cb", "not a url", "", undefined, 3]) {
    expect(safeRedirect(bad)).toBeUndefined();
  }
});
