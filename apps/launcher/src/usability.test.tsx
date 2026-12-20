// The launcher usability review's quick wins (2026-12-10): what the page says while it installs,
// the detail picker's names, Stream before its first release, the sign-in buttons on the pages
// that need an account, and the placeholders that are gone until there is something to show.

import { describe, expect, test } from "bun:test";
import { MantineProvider } from "@mantine/core";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import {
  DETAILS,
  DETAIL_OPTIONS,
  streamStatus,
  detailLabel,
  installStatus,
  isNotReleased,
  playButton,
  type Profiles as Book,
  type VersionsState,
} from "./api";
import { Friends } from "./Friends";
import { playStatus } from "./PlayBar";
import { Rail } from "./Rail";
import { theme } from "./theme";
import { VoxPage } from "./VoxPage";

function wrap(node: ReactNode) {
  return <MantineProvider theme={theme} forceColorScheme="dark">{node}</MantineProvider>;
}
const noop = () => {};
const reload = () => Promise.resolve();

const fresh: VersionsState = {
  channel: "stable",
  version: { id: "v0.6.0", protocol: 18 },
  installed: [],
  current_installed: false,
  server_protocol: 18,
  compatible: true,
  error: null,
  offline: false,
};
/** What Rust answers when the index could not be fetched and no offline start is allowed. */
const unreachable: VersionsState = {
  ...fresh,
  version: null,
  server_protocol: null,
  compatible: null,
  error: "could not fetch /dl/index.json: error sending request (no offline start: no version is installed)",
};
/** What stream_state answers before the stream's first release: dl.rs's words for a 404. */
const noIndex: VersionsState = {
  ...unreachable,
  error: "/dl/stream/index.json: the server answered 404 Not Found",
};

describe("the install line", () => {
  test("has the version, the percentage and the sizes", () => {
    const p = { version: "v0.6.0", done_bytes: 250_000_000, total_bytes: 596_000_000 };
    expect(installStatus(p)).toBe("Installing v0.6.0… 41% · 250 MB of 596 MB");
    expect(installStatus(p, false)).toBe("Installing v0.6.0… 41%");
  });

  test("has no numbers before the first progress event", () => {
    expect(installStatus({ version: "v0.6.0", done_bytes: 0, total_bytes: 0 })).toBe("Installing v0.6.0…");
    expect(installStatus({ version: "", done_bytes: 0, total_bytes: 0 })).toBe("Installing…");
  });

  test("is the line under the button while installing", () => {
    const p = { version: "v0.6.0", done_bytes: 298_000_000, total_bytes: 596_000_000 };
    expect(playStatus(fresh, false, playButton(fresh, false), p)).toBe("Installing v0.6.0… 50%");
    expect(playStatus(fresh, false, playButton(fresh, false))).toBe("Install v0.6.0");
  });
});

describe("the line under PLAY", () => {
  test("stays short when the button does nothing: the reason is above the bar", () => {
    expect(playStatus(unreachable, false, playButton(unreachable, false))).toBe("Could not check for the game");
    const behind: VersionsState = { ...fresh, server_protocol: 19, compatible: false };
    expect(playStatus(behind, false, playButton(behind, false))).toBe("Waiting for the worlds");
  });
});

describe("the detail picker", () => {
  test("names the client's profiles for players, least detail first", () => {
    expect(DETAIL_OPTIONS.map((d) => d.label)).toEqual(["Low", "Medium", "High", "Ultra", "Steam Deck"]);
    expect(DETAIL_OPTIONS.map((d) => d.value)).toEqual(["mobile", "browser", "desktop", "high", "deck"]);
    // the values are the five the client's --detail takes
    expect([...DETAILS].sort()).toEqual(["browser", "deck", "desktop", "high", "mobile"]);
    expect(detailLabel("desktop")).toBe("High");
    expect(detailLabel("something-new")).toBe("something-new");
  });
});

describe("Stream before its first release", () => {
  test("is told apart from other failures by the index's 404", () => {
    expect(isNotReleased(noIndex)).toBe(true);
    expect(isNotReleased(unreachable)).toBe(false);
    expect(isNotReleased(fresh)).toBe(false);
    expect(isNotReleased(null)).toBe(false);
    // a manifest's 404 is a broken release, not a missing one
    expect(isNotReleased({ ...noIndex, error: "/dl/stream/manifests/x.json: the server answered 404 Not Found" })).toBe(false);
  });

  test("says so in place of the server's answer", () => {
    const line = streamStatus(noIndex, false, playButton(noIndex, false), false);
    expect(line).toBe("Stream has not been released yet.");
    expect(line).not.toContain("404");
  });
});

describe("signed out", () => {
  test("the Friends page offers Sign in, in a neutral note", () => {
    const html = renderToStaticMarkup(
      wrap(<Friends people={null} signedIn={false} signingIn={false} onSignIn={noop} book={null} onBook={noop} onView={noop} onReload={reload} onError={noop} />),
    );
    expect(html).toContain("Sign in to see your friends");
    expect(html).toMatch(/<button[^>]*>(?:<span[^>]*>)*Sign in</);
    expect(html).not.toContain("bottom of the rail");
  });

  test("the Play page offers Sign in", () => {
    const book: Book = { schema: 1, selected: "default", profiles: [{ id: "default", name: "Default", channel: "stable", world: null, game_dir: null, packs: [] }] };
    const page = (signedIn: boolean) =>
      renderToStaticMarkup(
        wrap(
          <VoxPage
            signedIn={signedIn}
            locked={false}
            onSignIn={noop}
            book={book}
            packs={[]}
            protocol={null}
            running={false}
            onSelect={noop}
            onProtocol={noop}
            onRunning={noop}
            onPacks={noop}
            onBook={noop}
            onError={noop}
            onGraphics={noop}
          />,
        ),
      );
    expect(page(false)).toContain("You are not signed in.");
    expect(page(false)).toMatch(/<button[^>]*>(?:<span[^>]*>)*Sign in</);
    expect(page(true)).not.toContain("You are not signed in.");
    // Patch notes is a tab and What's new a button on Play; the notes are not read until the tab
    // is opened, so the hidden panel is empty. vox.log is not a button on the Play bar.
    expect(page(false)).toMatch(/role="tab"[^>]*>(?:<span[^>]*>)*Patch notes</);
    expect(page(false)).toMatch(/<button[^>]*>(?:<span[^>]*>)*What&#x27;s new</);
    expect(page(false)).not.toContain("Reading the release notes");
    expect(page(false)).not.toContain("Show vox.log");
  });
});

describe("the rail", () => {
  test("lists no page that is not built", () => {
    const html = renderToStaticMarkup(wrap(<Rail view="vox" onView={noop} inWorld={null} account={null} />));
    expect(html).toContain("Settings");
    expect(html).not.toContain("What&#x27;s new");
    // Editor is the one item not built: disabled and marked Soon; the others are links.
    expect(html.match(/data-disabled/g)?.length ?? 0).toBeGreaterThan(0);
    for (const label of ["Vox", "Stream", "Character", "Crews", "Diagnostics"]) expect(html).toContain(label);
    // Collections are a section of Installations, not a rail item.
    expect(html).not.toContain("Collections");
    expect(html).toContain("Build it, script it, share it.");
  });
});
