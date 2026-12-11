// The page in Steam mode: versions_state and avatar_state answer from the depot (steam_mode.rs), so
// the main button is Play with no install, no channel is offered, and the launcher's own update
// check is not shown. These tests use the answers Rust gives (the channel "steam", version "Steam").

import { describe, expect, test } from "bun:test";
import { MantineProvider } from "@mantine/core";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import {
  asksSteamKeyboard,
  avatarStatus,
  isSteamState,
  playButton,
  upToDateNote,
  versionLabel,
  type LauncherInfo,
  type Profile,
  type Profiles as Book,
  type VersionsState,
} from "./api";
import { playStatus } from "./PlayBar";
import { Profiles } from "./Profiles";
import { LauncherSection } from "./settings/LauncherSection";
import { theme } from "./theme";

/** What steam_mode::game_state answers when the depot's program is there. */
const depot: VersionsState = {
  channel: "steam",
  version: { id: "Steam", protocol: null },
  installed: [],
  current_installed: true,
  server_protocol: null,
  compatible: null,
  error: null,
  offline: false,
};

/** And when it is not. */
const brokenDepot: VersionsState = {
  ...depot,
  version: null,
  current_installed: false,
  error: "the game program is not in this install: game/vox-client",
};

const info = (over: Partial<LauncherInfo> = {}): LauncherInfo => ({
  version: "0.2.0",
  platform: "linux-x64",
  data_dir: "/home/p/.local/share/vox-launcher",
  updates: true,
  steam_mode: false,
  steam_launched: false,
  ...over,
});

function wrap(node: ReactNode) {
  return <MantineProvider theme={theme} forceColorScheme="dark">{node}</MantineProvider>;
}

const noop = () => {};

describe("Play in Steam mode", () => {
  test("a fresh install offers Play, not Install", () => {
    expect(isSteamState(depot)).toBe(true);
    const button = playButton(depot, false);
    expect(button).toEqual({ label: "Play", action: "play", note: null });
  });

  test("says Steam keeps it up to date", () => {
    expect(playStatus(depot, false, playButton(depot, false))).toBe("Steam keeps it up to date");
    expect(avatarStatus(depot, false, playButton(depot, false), false)).toBe("Steam keeps it up to date");
    expect(upToDateNote({ ...depot, channel: "stable" })).toBe("Up to date");
  });

  test("shows no channel", () => {
    expect(versionLabel(depot)).toBe("Steam");
    expect(versionLabel({ ...depot, channel: "stable", version: { id: "v0.5.0", protocol: 18 } })).toBe("stable · v0.5.0");
  });

  test("a depot with no program says why and offers nothing to press", () => {
    const button = playButton(brokenDepot, false);
    expect(button.action).toBe("none");
    expect(button.note).toContain("not in this install");
  });
});

describe("the Installations tab in Steam mode", () => {
  const lean: Profile = { id: "default", name: "Default", channel: "stable", world: null, game_dir: null, packs: [] };
  const book: Book = { schema: 1, selected: "default", profiles: [lean] };
  const tab = (steamMode: boolean) =>
    renderToStaticMarkup(
      wrap(<Profiles book={book} packs={[]} protocol={null} running={false} onBook={noop} onError={noop} onGraphics={noop} steamMode={steamMode} />),
    );

  test("offers a channel outside Steam mode and none in it", () => {
    expect(tab(false)).toContain("Channel");
    expect(tab(true)).not.toContain("Channel");
    expect(tab(true)).toContain("World");
  });
});

describe("the launcher's update card in Steam mode", () => {
  const section = (i: LauncherInfo) =>
    renderToStaticMarkup(
      wrap(<LauncherSection launcher={{ info: i, update: null, checked: false, busy: false, progress: null, onCheck: noop, onInstall: noop }} />),
    );

  test("has the check outside Steam mode and says Steam updates it in Steam mode", () => {
    expect(section(info())).toContain("Check for launcher updates");
    const steam = section(info({ steam_mode: true }));
    expect(steam).not.toContain("Check for launcher updates");
    expect(steam).toContain("Steam updates the launcher.");
  });
});

describe("Steam's keyboard", () => {
  test("is asked for in Steam mode and when Steam started the launcher, not otherwise", () => {
    expect(asksSteamKeyboard(null)).toBe(false);
    expect(asksSteamKeyboard(info())).toBe(false);
    expect(asksSteamKeyboard(info({ steam_mode: true }))).toBe(true);
    // the AppImage added to Game Mode as a non-Steam game is not Steam mode
    expect(asksSteamKeyboard(info({ steam_launched: true }))).toBe(true);
  });
});
