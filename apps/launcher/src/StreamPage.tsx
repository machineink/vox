// The Stream page: the control page for Stream (the stream app). The hero, then Stream's settings
// as cards (StreamControls.tsx), and the bottom bar with LAUNCH or STOP. Install, start and stop go
// through Rust (stream_state, install_stream, start_stream, stop_stream); the settings file is read
// and saved here (get_stream_settings, save_stream_settings) and drawn by StreamControls. The file
// is Stream's own while it runs, so the controls are off then and a button opens Stream's own
// control page. The page reads again each time it is shown. Before the first release the index is
// not on the server: the page then says "Not released yet", not the server's answer. Stop only
// works on a Stream this launcher started.

import { Alert, Box, Button, Group, Progress, Stack, Text, Title } from "@mantine/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { StreamControls } from "./StreamControls";
import {
  STREAM_CONTROL_ADDRESS,
  streamState,
  streamStatus,
  getStreamSettings,
  installStream,
  openStreamControl,
  saveStreamSettings,
  stopStream,
  installStatus,
  isNoStreamBuild,
  isNotReleased,
  modelLabel,
  offlineNote,
  onStreamInstallProgress,
  percent,
  playButton,
  versionLabel,
  startStream,
  streamCamera,
  type StreamCamera,
  type StreamSettings,
  type InstallProgress,
  type PlayButton,
  type VersionsState,
} from "./api";

interface Props {
  /** Whether the page is the one shown: the file and the install are read again then. */
  active: boolean;
  onError: (message: string | null) => void;
}

export function StreamPage({ active, onError }: Props) {
  const [state, setState] = useState<VersionsState | null>(null);
  const [settings, setSettings] = useState<StreamSettings | null>(null);
  const [camera, setCamera] = useState<StreamCamera | null>(null);
  const [installing, setInstalling] = useState<InstallProgress | null>(null);
  const [busy, setBusy] = useState(false);
  const [offline, setOffline] = useState<string | null>(null);
  // No Vox Stream build for this system (macOS): shown as not available, not as an error.
  const [unavailable, setUnavailable] = useState(false);
  const running = settings?.running ?? false;

  const refresh = useCallback(() => {
    streamState()
      .then((s) => {
        setState(s);
        setUnavailable(false);
      })
      .catch((e: unknown) => {
        if (isNoStreamBuild(e)) {
          setState(null);
          setUnavailable(true);
        } else {
          onError(String(e));
        }
      });
    getStreamSettings()
      .then(setSettings)
      .catch((e: unknown) => onError(String(e)));
    streamCamera()
      .then(setCamera)
      .catch(() => setCamera(null));
  }, [onError]);

  useEffect(() => {
    if (active) refresh();
  }, [active, refresh]);

  // Each save takes a number; only the newest may set the page, so a slow older answer cannot
  // overwrite a newer one. A refused save shows its reason and the file is read again.
  const latest = useRef(0);
  const save = useCallback(
    (changes: Record<string, string>): Promise<boolean> => {
      onError(null);
      const id = ++latest.current;
      return saveStreamSettings(changes).then(
        (next) => {
          if (id === latest.current) setSettings(next);
          return true;
        },
        (e: unknown) => {
          onError(String(e));
          getStreamSettings()
            .then((next) => {
              if (id === latest.current) setSettings(next);
            })
            .catch(() => undefined);
          return false;
        },
      );
    },
    [onError],
  );

  async function stop() {
    onError(null);
    setBusy(true);
    try {
      await stopStream();
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
    refresh();
  }

  // Rust does not announce the stream's exit (the game has game-exit), so while the page shows it
  // running, read the file again every few seconds: LAUNCH comes back when the player closes it.
  // Only the file is read here: stream_state fetches the index, which is too much for a poll. A
  // failed read is tried again on the next tick and is not shown (the page shows the last state).
  useEffect(() => {
    if (!active || !running) return;
    const id = window.setInterval(() => {
      getStreamSettings()
        .then(setSettings)
        .catch(() => undefined);
    }, 2500);
    return () => window.clearInterval(id);
  }, [active, running]);

  useEffect(() => {
    const unlisten = onStreamInstallProgress(setInstalling);
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  const unreleased = !running && isNotReleased(state);
  const button: PlayButton = unavailable
    ? { label: "Not available", action: "none", note: "Stream has no build for this system." }
    : unreleased
      ? { label: "Not released yet", action: "none", note: "Stream has not been released yet." }
      : playButton(state, running);

  async function press() {
    onError(null);
    setOffline(null);
    if (button.action === "install") {
      setInstalling({ version: state?.version?.id ?? "", done_bytes: 0, total_bytes: 0 });
      setBusy(true);
      try {
        await installStream();
      } catch (e) {
        onError(String(e));
      } finally {
        setInstalling(null);
        setBusy(false);
      }
    } else if (button.action === "play") {
      setBusy(true);
      try {
        setOffline(offlineNote(await startStream()));
      } catch (e) {
        onError(String(e));
      } finally {
        setBusy(false);
      }
    }
    // Once more after the press: the install's version and whether the stream now runs.
    refresh();
  }

  const character = modelLabel(settings?.values.model);
  const lip = settings?.values.lip_mode ?? "Visemes";

  return (
    <Stack gap={0} h="100vh" mih={520} style={{ overflow: "hidden" }}>
      <Box
        style={{
          position: "relative",
          flex: "none",
          height: 170,
          backgroundImage: "linear-gradient(180deg, #0c1632 0%, #1b2450 100%)",
        }}
      >
        <Box style={{ position: "absolute", left: 34, bottom: 22 }}>
          <Title order={1} ff="heading" fz={44} fw={700} lh={1} style={{ letterSpacing: -0.5, textShadow: "0 3px 18px rgba(0,0,0,0.5)" }}>
            Stream
          </Title>
          <Text c="#a8b5c7">Your block character, live. Talk and it talks. Set it up here, then go live.</Text>
        </Box>
      </Box>

      <Stack gap="xs" px="xl" pt="sm" style={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
        {settings ? (
          <StreamControls s={settings} save={save} camera={camera} />
        ) : (
          <Text size="sm" c="dimmed">
            Reading the settings.
          </Text>
        )}

        {settings?.running && (
          <Alert color="amber" title="Stream is running">
            <Group gap="sm">
              <Text size="sm">Stop it to change these settings here, or use its own control page.</Text>
              <Button size="xs" variant="default" onClick={() => openStreamControl().catch((e: unknown) => onError(String(e)))}>
                Open control page
              </Button>
            </Group>
          </Alert>
        )}
        {offline && <Alert color="ember" title={offline} />}
        {installing && (
          <>
            <Text size="sm" fw={600} aria-live="polite">
              {installStatus(installing)}
            </Text>
            <Progress value={percent(installing.done_bytes, installing.total_bytes)} size="lg" aria-label="Install progress" />
          </>
        )}
      </Stack>

      <Group gap="xl" px="xl" py="md" wrap="nowrap" style={{ borderTop: "1px solid var(--mantine-color-dark-4)" }}>
        <div>
          <Text size="xs" c="dimmed" tt="uppercase">
            Version
          </Text>
          <Text size="sm" fw={600}>
            {unavailable ? "Not available" : unreleased ? "Not released yet" : state?.version ? versionLabel(state) : "Checking"}
          </Text>
        </div>
        <div>
          <Text size="xs" c="dimmed" tt="uppercase">
            Character
          </Text>
          <Text size="sm" fw={600}>
            {character} · lip style {lip}
          </Text>
        </div>
        {running ? (
          <Button color="ember" onClick={() => void stop()} disabled={busy} loading={busy} miw={160}>
            STOP
          </Button>
        ) : (
          <Button onClick={() => void press()} disabled={busy || button.action === "none"} loading={busy} miw={160}>
            {button.action === "play" ? "LAUNCH" : button.label}
          </Button>
        )}
        <Text size="sm" c="dimmed" style={{ flex: 1, minWidth: 0 }}>
          {streamStatus(state, running, button, unavailable)}
          {/* The control page is the running stream's: an address to nothing helps no one before it is installed. */}
          {(running || button.action === "play") && ` · control page at ${STREAM_CONTROL_ADDRESS}`}
        </Text>
      </Group>
    </Stack>
  );
}

