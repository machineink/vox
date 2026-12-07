// The Packs section: a default pack shows with its badge and no Remove button; a player's pack keeps
// its Remove button. Rendered to markup, as the other page tests do.

import { describe, expect, test } from "bun:test";
import { MantineProvider } from "@mantine/core";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { PackInfo } from "./api";
import { Packs } from "./Packs";
import { theme } from "./theme";

const base: PackInfo = { hash: "a".repeat(64), id: "vox", version: "3", name: "Vox (default)", protocol_min: 0, protocol_max: 4294967295, builtin: true };
const own: PackInfo = { hash: "b".repeat(64), id: "cosy-tiles", version: "1.0.0", name: "Cosy tiles", protocol_min: 14, protocol_max: 15, builtin: false };

function wrap(node: ReactNode) {
  return <MantineProvider theme={theme} forceColorScheme="dark">{node}</MantineProvider>;
}

const noop = () => {};

function page(packs: PackInfo[]) {
  return renderToStaticMarkup(
    wrap(<Packs packs={packs} protocol={18} running={false} onPacks={noop} onBook={noop} onError={noop} />),
  );
}

describe("the Packs section", () => {
  test("a default pack shows with its badge and no Remove button", () => {
    const html = page([base]);
    expect(html).toContain("Vox (default)");
    expect(html).toContain("Default");
    expect(html).toContain("Comes with the game; always on.");
    expect(html).not.toContain("Remove");
  });

  test("a player's pack keeps its Remove button, and the default pack beside it does not", () => {
    const html = page([base, own]);
    expect(html).toContain("Cosy tiles");
    expect(html.match(/Remove/g)?.length).toBe(1);
    expect(html).not.toContain("You have not added any packs.");
  });

  test("with no default packs it says they come with the game", () => {
    const html = page([]);
    expect(html).toContain("The default packs come with the game");
    expect(html).toContain("You have not added any packs.");
  });
});
