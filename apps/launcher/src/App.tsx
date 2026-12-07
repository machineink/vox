// The launcher's one window: a left rail (Rail.tsx) with the games and the launcher's pages, and
// the page on the right. The Vox page (VoxPage.tsx) has Play (Play.tsx), Installations
// (Profiles.tsx) and Packs (Packs.tsx). The Settings page holds the launcher's own updates and the
// game's files (Settings.tsx). Both pages stay mounted, so a game that runs keeps its output.

import { Alert, Button, Flex, Box, Paper, Stack, Text, Title } from "@mantine/core";
import { useCallback, useEffect, useState } from "react";
import {
  checkUpdate,
  describeUpdate,
  installUpdate,
  launcherInfo,
  listPacks,
  listProfiles,
  selectProfile,
  type LauncherInfo,
  type PackInfo,
  type Profiles as Book,
  type UpdateInfo,
} from "./api";
import { Account, type AccountStatus } from "./Account";
import { Rail, type View } from "./Rail";
import { Settings } from "./Settings";
import { VoxPage } from "./VoxPage";

export function App() {
  const [info, setInfo] = useState<LauncherInfo | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [checked, setChecked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [account, setAccount] = useState<AccountStatus>({ signedIn: false, signingIn: false });
  const accountError = useCallback((message: string | null) => setError(message), []);
  const [book, setBook] = useState<Book | null>(null);
  const [packs, setPacks] = useState<PackInfo[]>([]);
  const [protocol, setProtocol] = useState<number | null>(null);
  const [running, setRunning] = useState(false);
  const [view, setView] = useState<View>("vox");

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
      <Rail
        view={view}
        onView={setView}
        account={<Account onStatus={setAccount} onError={accountError} />}
      />

      <Box style={{ flex: 1, minWidth: 0, overflowY: "auto" }}>
        <Stack gap="lg" p="xl">
          {error && (
            <Alert color="ember" title="Something went wrong">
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
            />
          </Box>

          <Box style={{ display: view === "settings" ? undefined : "none" }}>
            <Stack gap="lg">
              <Title order={1} ff="heading" fw={400}>
                Settings
              </Title>
              {info && (
                <Text c="dimmed" size="sm">
                  Launcher {info.version} · {info.platform}
                </Text>
              )}

              <Paper>
                <Stack>
                  <Title order={2} size="h4">
                    Launcher updates
                  </Title>
                  <Flex gap="sm" wrap="wrap">
                    <Button onClick={check} disabled={!info?.updates || busy} loading={busy}>
                      Check for launcher updates
                    </Button>
                    {update && (
                      <Button onClick={install} disabled={busy}>
                        Install {update.version}
                      </Button>
                    )}
                  </Flex>
                  {info && !info.updates && (
                    <Text size="sm" c="dimmed">
                      updates are not set up in this build
                    </Text>
                  )}
                  {checked && <Text size="sm">{describeUpdate(update)}</Text>}
                </Stack>
              </Paper>

              {book && <Settings book={book} active={view === "settings"} running={running} onError={setError} />}
            </Stack>
          </Box>
        </Stack>
      </Box>
    </Flex>
  );
}
