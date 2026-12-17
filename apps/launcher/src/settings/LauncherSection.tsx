// Updates & storage (mock 3's launcher page): the launcher's version, its updates, the folder the
// launcher keeps its data in, and (on Linux, as an AppImage) installing it into the home. Updates are
// checked and installed by the App (api.ts); this only shows them. The install is this section's own.

import { useEffect, useState } from "react";
import { Button, Flex, Stack, Switch, Text } from "@mantine/core";
import {
  describeUpdate,
  describeUpdateProgress,
  getLauncherPrefs,
  describeSentReport,
  installSelf,
  listSentReports,
  onReportsChanged,
  reportTime,
  removeSelfInstall,
  saveLauncherPrefs,
  selfInstallState,
  type LauncherInfo,
  type LauncherPrefs,
  type SentReport,
  type SelfInstall,
  type UpdateInfo,
  type UpdateProgress,
} from "../api";
import { Card, Head, Row } from "./parts";

export interface LauncherPanel {
  info: LauncherInfo | null;
  update: UpdateInfo | null;
  /** A check has been made, so its answer is shown. */
  checked: boolean;
  busy: boolean;
  /** The update's download, while it is being installed. */
  progress: UpdateProgress | null;
  onCheck: () => void;
  /** On success the launcher restarts, so this only returns on failure. */
  onInstall: () => void;
}

export function LauncherSection({ launcher }: { launcher: LauncherPanel }) {
  const { info, update, checked, busy, progress, onCheck, onInstall } = launcher;
  const [self, setSelf] = useState<SelfInstall | null>(null);
  // A different launcher is at the install path: the player is asked before it is replaced.
  const [askReplace, setAskReplace] = useState(false);
  const [selfBusy, setSelfBusy] = useState(false);
  const [selfNote, setSelfNote] = useState<string | null>(null);
  const [prefs, setPrefs] = useState<LauncherPrefs | null>(null);
  const [prefsNote, setPrefsNote] = useState<string | null>(null);
  const [sent, setSent] = useState<SentReport[] | null>(null);

  useEffect(() => {
    getLauncherPrefs()
      .then(setPrefs)
      .catch((e: unknown) => setPrefsNote(String(e)));
  }, []);

  // the list of sent reports, read again whenever the launcher sends one
  useEffect(() => {
    const read = () =>
      listSentReports()
        .then(setSent)
        .catch((e: unknown) => setPrefsNote(String(e)));
    read();
    const off = onReportsChanged(read);
    return () => {
      void off.then((f) => f());
    };
  }, []);

  async function setPref(change: Partial<LauncherPrefs>) {
    setPrefsNote(null);
    try {
      setPrefs(await saveLauncherPrefs({ ...(prefs ?? { auto_reports: false, capture_next: false }), ...change }));
    } catch (e) {
      setPrefsNote(String(e));
    }
  }

  useEffect(() => {
    selfInstallState()
      .then(setSelf)
      .catch((e: unknown) => setSelfNote(String(e)));
  }, []);

  async function runSelf(replace: boolean) {
    setSelfBusy(true);
    setSelfNote(null);
    try {
      const outcome = await installSelf(replace);
      if (outcome === "exists") {
        setAskReplace(true);
      } else {
        setAskReplace(false);
        setSelfNote("Installed. Vox links (vox://) open this launcher.");
      }
      setSelf(await selfInstallState());
    } catch (e) {
      setSelfNote(String(e));
    } finally {
      setSelfBusy(false);
    }
  }

  async function remove() {
    setSelfBusy(true);
    setSelfNote(null);
    try {
      await removeSelfInstall();
      setAskReplace(false);
      setSelf(await selfInstallState());
      setSelfNote("Removed from this computer. Your Vox folder is kept.");
    } catch (e) {
      setSelfNote(String(e));
    } finally {
      setSelfBusy(false);
    }
  }

  return (
    <Stack gap="md">
      <Head title="Updates & storage" sub={info ? `Launcher ${info.version} · ${info.platform}` : "Reading the launcher."} />
      <Card title="Launcher updates">
        {info?.steam_mode ? (
          <Text size="sm" pt="xs">
            Steam updates the launcher.
          </Text>
        ) : (
        <Stack gap="sm" pt="xs">
          <Flex gap="sm" wrap="wrap">
            <Button onClick={onCheck} disabled={!info?.updates || busy} loading={busy}>
              Check for launcher updates
            </Button>
            {update && (
              <Button onClick={onInstall} disabled={busy}>
                {progress ? describeUpdateProgress(progress) : `Install ${update.version}`}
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
        )}
      </Card>
      {self?.available && (
        <Card title="On this computer">
          <Stack gap="sm" pt="xs">
            <Text size="sm">
              {self.installed
                ? `Installed at ${self.image}.`
                : `Copies this launcher to ${self.image}, with a menu entry and the vox:// links.`}
            </Text>
            <Flex gap="sm" wrap="wrap">
              {/* Also when installed: this copy may be newer than the one there. A different file at the
                  install path is asked about first (askReplace), never replaced silently. */}
              <Button onClick={() => runSelf(false)} disabled={selfBusy || askReplace} loading={selfBusy}>
                {self.installed ? "Update the copy there" : "Install on this computer"}
              </Button>
              {askReplace && (
                <Button color="red" variant="light" onClick={() => runSelf(true)} disabled={selfBusy}>
                  Replace the launcher there
                </Button>
              )}
              {self.installed && (
                <Button variant="light" onClick={remove} disabled={selfBusy} loading={selfBusy}>
                  Remove from this computer
                </Button>
              )}
            </Flex>
            {askReplace && (
              <Text size="sm">A different launcher is already at that place. Replace it?</Text>
            )}
            {selfNote && <Text size="sm">{selfNote}</Text>}
            <Text size="sm" c="dimmed">
              To start it in Game Mode, add it in Steam: Add a Non-Steam Game, and choose the installed file
              above.
            </Text>
          </Stack>
        </Card>
      )}
      <Card title="Reports">
        <Row
          first
          label="Send reports automatically"
          hint="When the game stops, send its error and performance report to vox.fail without asking. Kept privately for 30 days."
        >
          <Switch
            aria-label="Send reports automatically"
            checked={prefs?.auto_reports ?? false}
            disabled={prefs === null}
            onChange={(e) => void setPref({ auto_reports: e.currentTarget.checked })}
          />
        </Row>
        <Row
          label="Capture performance on next launch"
          hint="The next time you start the game, it records about 30 seconds of how it runs once the world has settled, and the launcher sends that when the game stops. Nothing opens. It switches itself off after that one run."
        >
          <Switch
            aria-label="Capture performance on next launch"
            checked={prefs?.capture_next ?? false}
            disabled={prefs === null}
            onChange={(e) => void setPref({ capture_next: e.currentTarget.checked })}
          />
        </Row>
        {prefsNote && <Text size="sm">{prefsNote}</Text>}
      </Card>
      <Card title="Sent reports">
        {sent === null ? (
          <Text size="sm" c="dimmed">
            Reading the list.
          </Text>
        ) : sent.length === 0 ? (
          <Text size="sm" c="dimmed">
            Nothing sent from this launcher yet.
          </Text>
        ) : (
          <Stack gap={6} pt="xs">
            {sent.map((r, i) => (
              <Flex key={`${r.at}-${i}`} gap="sm" wrap="wrap" justify="space-between">
                <Text size="sm" ff={r.status === "sent" ? "monospace" : undefined}>
                  {describeSentReport(r)}
                </Text>
                <Text size="sm" c="dimmed">
                  {reportTime(r.at)}
                </Text>
              </Flex>
            ))}
            <Text size="xs" c="dimmed">
              Quote an id to add a note to its report. Reports are kept privately for 30 days.
            </Text>
          </Stack>
        )}
      </Card>
      <Card title="Storage">
        <Row first label="Data folder" hint={info ? info.data_dir : "Reading the folder."} />
      </Card>
    </Stack>
  );
}
