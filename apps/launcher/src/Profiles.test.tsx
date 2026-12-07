// Renders the Vox page and its Installations tab with the profiles Rust now sends: no detail, far or
// intro (they are in settings.toml). Before, the tab read profile.far and the whole window went blank.

import { describe, expect, test } from "bun:test";
import { MantineProvider } from "@mantine/core";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Profile, Profiles as Book } from "./api";
import { Profiles } from "./Profiles";
import { theme } from "./theme";
import { VoxPage } from "./VoxPage";

const lean: Profile = { id: "default", name: "Default", channel: "stable", world: null, game_dir: null, packs: [] };
const book: Book = { schema: 1, selected: "default", profiles: [lean] };

function wrap(node: ReactNode) {
  return <MantineProvider theme={theme} forceColorScheme="dark">{node}</MantineProvider>;
}

const noop = () => {};

describe("the Installations tab", () => {
  test("renders a profile with no graphics fields", () => {
    const html = renderToStaticMarkup(
      wrap(<Profiles book={book} packs={[]} protocol={null} running={false} onBook={noop} onError={noop} onGraphics={noop} />),
    );
    expect(html).toContain("Installations");
    expect(html).toContain("Graphics are in");
    expect(html).toContain("Settings · Graphics &amp; detail");
    // the graphics controls are gone from this tab
    expect(html).not.toContain("Play the intro");
    expect(html).not.toContain("Far settings");
  });

  test("renders a profile that still carries a pending move's graphics", () => {
    const pending: Book = {
      ...book,
      profiles: [{ ...lean, detail: "mobile", far: { march: "0" }, intro: false }],
    };
    const html = renderToStaticMarkup(
      wrap(<Profiles book={pending} packs={[]} protocol={null} running={false} onBook={noop} onError={noop} onGraphics={noop} />),
    );
    expect(html).toContain("Default");
  });
});

describe("the Vox page", () => {
  const page = (b: Book | null) =>
    renderToStaticMarkup(
      wrap(
        <VoxPage
          signedIn={false}
          locked={false}
          book={b}
          packs={[]}
          protocol={null}
          running={false}
          onSelect={noop}
          onProtocol={noop}
          onRunning={noop}
          onBook={noop}
          onPacks={noop}
          onError={noop}
          onGraphics={noop}
        />,
      ),
    );

  test("renders without a note when nothing was left unmoved", () => {
    const html = page(book);
    expect(html).toContain("Installations");
    expect(html).not.toContain("Graphics not moved");
  });

  test("lists the installations whose graphics were not moved", () => {
    const html = page({ ...book, not_moved: ["Main", "Big Screen"] });
    expect(html).toContain("Graphics not moved");
    expect(html).toContain("Main, Big Screen");
  });

  test("renders with no book yet", () => {
    expect(page(null)).toContain("Installations");
  });
});
