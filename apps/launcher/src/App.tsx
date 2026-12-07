// The launcher's one window: a left rail (Rail.tsx) with the games and the launcher's pages, and
// the page on the right. The Vox page (VoxPage.tsx) has Play (Play.tsx), Installations
// (Profiles.tsx) and Packs (Packs.tsx). The Settings page (Settings.tsx) has a column of sections:
// the game's graphics, controls and voice, the packs, the account and the launcher's updates and
// storage (settings/). The Vox Avatar page (AvatarPage.tsx) is the avatar's own. The pages stay
// mounted, so a game that runs keeps its output.

import { Alert, Flex, Box, Stack } from "@mantine/core";
import { useCallback, useEffect, useState } from "react";
import {
  checkUpdate,
  friendsInWorld,
  installUpdate,
  launcherInfo,
  listPacks,
  listProfiles,
  people,
  selectProfile,
  type LauncherInfo,
  type PackInfo,
  type People,
  type Profiles as Book,
  type UpdateInfo,
} from "./api";
import { AccountControl, useAccount } from "./Account";
import { AvatarPage } from "./AvatarPage";
import { Friends } from "./Friends";
import { Rail, type View } from "./Rail";
import { Settings } from "./Settings";
import type { Section } from "./settings/SettingsNav";
import { VoxPage } from "./VoxPage";

export function App() {
  const [info, setInfo] = useState<LauncherInfo | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [checked, setChecked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The account is read and changed here only; the rail and the Settings page get this handle.
  const account = useAccount(setError);
  const [book, setBook] = useState<Book | null>(null);
  const [packs, setPacks] = useState<PackInfo[]>([]);
  const [protocol, setProtocol] = useState<number | null>(null);
  const [running, setRunning] = useState(false);
  const [view, setView] = useState<View>("vox");
  // The Settings page's section lives here so the Installations tab can open Graphics & detail.
  const [settingsSection, setSettingsSection] = useState<Section>("graphics");
  // The friends, requests, crews and presence switch: read here, for the Friends page, the rail's
  // count and Settings · Account. Only read while signed in (the device credential is the account's).
  const [friends, setFriends] = useState<People | null>(null);
  const reloadFriends = useCallback(
    () =>
      people()
        .then(setFriends)
        .catch((e: unknown) => setError(String(e))),
    [],
  );
  const signedIn = account.signedIn;
  useEffect(() => {
    if (signedIn) void reloadFriends();
    else setFriends(null);
  }, [signedIn, reloadFriends]);
  // The Friends page is read again each time it is shown, so a friend who came online shows.
  useEffect(() => {
    if (view === "friends" && signedIn) void reloadFriends();
  }, [view, signedIn, reloadFriends]);

  useEffect(() => {
    launcherInfo().then(setInfo).catch((e: unknown) => setError(String(e)));
    // Packs first: the profiles are checked against what is installed.
    listPacks()
      .then(setPacks)
      .then(() => listProfiles())
      .then(setBook)
      .catch((e: unknown) => setError(String(e)));
  }, []);

  const select = useCallback((id: string) => {
    selectProfile(id)
      .then(setBook)
      .catch((e: unknown) => setError(String(e)));
  }, []);

  const openGraphics = useCallback(() => {
    setSettingsSection("graphics");
    setView("settings");
  }, []);

  async function run(task: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await task();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const check = () =>
    run(async () => {
      setUpdate(await checkUpdate());
      setChecked(true);
    });

  // On success the launcher restarts, so this only returns on failure.
  const install = () => run(() => installUpdate());

  return (
    <Flex h="100vh" wrap="nowrap" align="stretch" style={{ overflow: "hidden" }}>
      {/*
        The rail's account control stays mounted on every page: a sign-in in progress would be lost
        if it unmounted. The Settings page's Account section reads the same handle.
      */}
      <Rail
        view={view}
        onView={setView}
        inWorld={friends ? friendsInWorld(friends.friends) : null}
        account={<AccountControl account={account} />}
      />

      <Box style={{ flex: 1, minWidth: 0, overflowY: "auto" }}>
        {/* No page padding here: the Vox page's hero runs edge to edge; the Settings page pads itself. */}
        <Stack gap="lg">
          {error && (
            <Alert color="ember" title="Something went wrong" mx="xl" mt="xl">
              {error}
            </Alert>
          )}

          <Box style={{ display: view === "vox" ? undefined : "none" }}>
            <VoxPage
              signedIn={account.signedIn}
              locked={account.signingIn}
              book={book}
              packs={packs}
              protocol={protocol}
              running={running}
              onSelect={select}
              onProtocol={setProtocol}
              onRunning={setRunning}
              onBook={setBook}
              onPacks={setPacks}
              onError={setError}
              onGraphics={openGraphics}
            />
          </Box>

          <Box style={{ display: view === "avatar" ? undefined : "none" }}>
            <AvatarPage active={view === "avatar"} onError={setError} />
          </Box>

          <Box style={{ display: view === "friends" ? undefined : "none" }}>
            <Friends
              people={friends}
              signedIn={signedIn}
              book={book}
              onBook={setBook}
              onView={setView}
              onReload={reloadFriends}
              onError={setError}
            />
          </Box>

          <Box style={{ display: view === "settings" ? undefined : "none" }}>
            <Settings
              book={book}
              active={view === "settings"}
              running={running}
              onError={setError}
              packs={packs}
              protocol={protocol}
              onPacks={setPacks}
              onBook={setBook}
              account={account}
              friends={friends}
              onReloadFriends={reloadFriends}
              launcher={{ info, update, checked, busy, onCheck: check, onInstall: install }}
              section={settingsSection}
              onSection={setSettingsSection}
            />
          </Box>
        </Stack>
      </Box>
    </Flex>
  );
}
