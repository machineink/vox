// Updates & storage (mock 3's launcher page): the launcher's version, its updates and the folder the
// launcher keeps its data in. Updates are checked and installed by the App (api.ts); this only shows them.

import { Button, Flex, Stack, Text } from "@mantine/core";
import { describeUpdate, type LauncherInfo, type UpdateInfo } from "../api";
import { Card, Head, Row } from "./parts";

export interface LauncherPanel {
  info: LauncherInfo | null;
  update: UpdateInfo | null;
  /** A check has been made, so its answer is shown. */
  checked: boolean;
  busy: boolean;
  onCheck: () => void;
  /** On success the launcher restarts, so this only returns on failure. */
  onInstall: () => void;
}

export function LauncherSection({ launcher }: { launcher: LauncherPanel }) {
  const { info, update, checked, busy, onCheck, onInstall } = launcher;
  return (
    <Stack gap="md">
      <Head title="Updates & storage" sub={info ? `Launcher ${info.version} · ${info.platform}` : "Reading the launcher."} />
      <Card title="Launcher updates">
        <Stack gap="sm" pt="xs">
          <Flex gap="sm" wrap="wrap">
            <Button onClick={onCheck} disabled={!info?.updates || busy} loading={busy}>
              Check for launcher updates
            </Button>
            {update && (
              <Button onClick={onInstall} disabled={busy}>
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
      </Card>
      <Card title="Storage">
        <Row first label="Data folder" hint={info ? info.data_dir : "Reading the folder."} />
      </Card>
    </Stack>
  );
}
