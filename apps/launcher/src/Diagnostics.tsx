// The Diagnostics page, above Settings in the rail: what went wrong and what was sent. The game's
// crash records, with actions (send a report now, dismiss, save a copy to read first), the reports
// this launcher sent or failed to send with their `S-` ids, and the two switches that decide when it
// sends (every run's report, or one capture on the next launch). A report goes with the signed-in
// account when there is one. Nothing here opens a browser.

import { Alert, Box, Button, Flex, Stack, Switch, Text } from "@mantine/core";
import { useCallback, useEffect, useState } from "react";
import {
  SUPPORT_CONSENT,
  SUPPORT_PRIVACY_URL,
  describeCrash,
  describeSentReport,
  diagnostics,
  diagnosticsDismiss,
  diagnosticsSend,
  getLauncherPrefs,
  onGameExit,
  onReportsChanged,
  reportTime,
  saveLauncherPrefs,
  supportOpenFolder,
  supportSave,
  type DiagnosticsData,
  type LauncherPrefs,
} from "./api";
import { Card, Head, Row } from "./settings/parts";

interface Props {
  /** Tells the rail how many things want a look (App's), after each read. */
  onData: (data: DiagnosticsData) => void;
  onError: (message: string) => void;
}

export function Diagnostics({ onData, onError }: Props) {
  const [data, setData] = useState<DiagnosticsData | null>(null);
  const [prefs, setPrefs] = useState<LauncherPrefs | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);

  const read = useCallback(async () => {
    try {
      const d = await diagnostics();
      setData(d);
      onData(d);
    } catch (e) {
      onError(String(e));
    }
  }, [onData, onError]);

  useEffect(() => {
    void read();
    getLauncherPrefs()
      .then(setPrefs)
      .catch((e: unknown) => onError(String(e)));
    // a send ends, or the game stops (and may have left a crash record): read again
    const off = [onReportsChanged(() => void read()), onGameExit(() => void read())];
    return () => {
      for (const u of off) void u.then((f) => f());
    };
  }, [read, onError]);

  async function setPref(change: Partial<LauncherPrefs>) {
    try {
      setPrefs(await saveLauncherPrefs({ ...(prefs ?? { auto_reports: false, capture_next: false }), ...change }));
    } catch (e) {
      onError(String(e));
    }
  }

  async function sendNow() {
    setBusy(true);
    setNote(null);
    try {
      const id = await diagnosticsSend();
      setNote(`Sent as ${id}.`);
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy(false);
      void read();
    }
  }

  async function dismiss(time: number) {
    try {
      await diagnosticsDismiss(time);
      void read();
    } catch (e) {
      onError(String(e));
    }
  }

  async function save() {
    try {
      setNote(`Saved to ${await supportSave()}.`);
    } catch (e) {
      onError(String(e));
    }
  }

  async function copy(id: string) {
    try {
      await navigator.clipboard.writeText(id);
      setNote(`Copied ${id}.`);
    } catch {
      setNote(`Could not copy. The id is ${id}.`);
    }
  }

  const unseen = data?.crashes.filter((c) => !c.seen) ?? [];
  const newest = data?.crashes[0]?.time ?? 0;
  return (
    <Stack gap="md" p="xl">
      <Head
        title="Diagnostics"
        sub={data ? (data.signedIn ? "Reports go with your account." : "You are not signed in: reports go without an account.") : "Reading."}
      />
      <Card title="Errors">
        {data === null ? (
          <Text size="sm" c="dimmed">
            Reading the list.
          </Text>
        ) : data.crashes.length === 0 ? (
          <Text size="sm" c="dimmed">
            The game has not stopped unexpectedly.
          </Text>
        ) : (
          <Stack gap="sm" pt="xs">
            {data.crashes.map((c) => (
              <Box key={c.time} style={{ opacity: c.seen ? 0.6 : 1 }}>
                <Flex gap="sm" wrap="wrap" justify="space-between">
                  <Text size="sm" fw={600}>
                    {describeCrash(c)}
                    {c.seen ? " (seen)" : ""}
                  </Text>
                  <Text size="sm" c="dimmed">
                    {reportTime(c.time)} · build {c.commit || "unknown"}
                  </Text>
                </Flex>
                {c.message && (
                  <Text size="sm" ff="monospace" style={{ wordBreak: "break-word" }}>
                    {c.message}
                  </Text>
                )}
                {c.location && (
                  <Text size="xs" c="dimmed" ff="monospace">
                    {c.location}
                  </Text>
                )}
              </Box>
            ))}
          </Stack>
        )}
        <Flex gap="sm" wrap="wrap" pt="sm">
          <Button onClick={() => void sendNow()} loading={busy} disabled={busy}>
            Send a report now
          </Button>
          {unseen.length > 0 && (
            <Button variant="default" onClick={() => void dismiss(newest)} disabled={busy}>
              Dismiss
            </Button>
          )}
          <Button variant="default" onClick={() => void save()} disabled={busy}>
            Save a copy to read
          </Button>
          <Button variant="default" onClick={() => void supportOpenFolder().catch((e: unknown) => onError(String(e)))}>
            Open the folder
          </Button>
        </Flex>
        {note && (
          <Alert color="gray" mt="sm" withCloseButton closeButtonLabel="Dismiss" onClose={() => setNote(null)}>
            {note}
          </Alert>
        )}
        <Text size="xs" c="dimmed" pt="xs">
          {SUPPORT_CONSENT} Privacy: {SUPPORT_PRIVACY_URL}
        </Text>
      </Card>
      <Card title="Reports">
        <Row first label="Send reports automatically" hint="When the game stops, send its error and performance report without asking.">
          <Switch
            aria-label="Send reports automatically"
            checked={prefs?.auto_reports ?? false}
            disabled={prefs === null}
            onChange={(e) => void setPref({ auto_reports: e.currentTarget.checked })}
          />
        </Row>
        <Row
          label="Capture performance on next launch"
          hint="The next time you start the game, it records about 30 seconds of how it runs once the world has settled, and the launcher sends that when the game stops. It switches itself off after that one run."
        >
          <Switch
            aria-label="Capture performance on next launch"
            checked={prefs?.capture_next ?? false}
            disabled={prefs === null}
            onChange={(e) => void setPref({ capture_next: e.currentTarget.checked })}
          />
        </Row>
      </Card>
      <Card title="Sent reports">
        {data === null ? (
          <Text size="sm" c="dimmed">
            Reading the list.
          </Text>
        ) : data.sends.length === 0 ? (
          <Text size="sm" c="dimmed">
            Nothing sent from this launcher yet.
          </Text>
        ) : (
          <Stack gap={6} pt="xs">
            {data.sends.map((r, i) => (
              <Flex key={`${r.at}-${i}`} gap="sm" wrap="wrap" justify="space-between" align="center">
                <Text size="sm" ff={r.status === "sent" ? "monospace" : undefined} c={r.status === "sent" ? undefined : "ember"}>
                  {describeSentReport(r)}
                </Text>
                <Flex gap="sm" align="center">
                  <Text size="sm" c="dimmed">
                    {reportTime(r.at)}
                  </Text>
                  {r.status === "sent" && r.id && (
                    <Button size="compact-xs" variant="default" onClick={() => void copy(r.id)}>
                      Copy id
                    </Button>
                  )}
                </Flex>
              </Flex>
            ))}
            <Text size="xs" c="dimmed">
              Quote an id to add a note to its report. Reports are kept privately for 30 days.
            </Text>
          </Stack>
        )}
      </Card>
    </Stack>
  );
}
