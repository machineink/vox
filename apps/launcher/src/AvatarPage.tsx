// The Vox Avatar page (mock 2): the hero, the Before-you-launch checklist read from the avatar's
// settings file, and the bottom bar with LAUNCH. Install and start go through Rust (avatar_state,
// install_avatar, start_avatar); the file is read here (get_avatar_settings) and shown, never
// edited on this page (the Settings page's Stream & OBS section edits it). The page reads the
// file again each time it is shown, so a change made on the Settings page shows here. Before the
// avatar's first release its index is not on the server: the page then says "Not released yet", not
// the server's answer. There is no Patch notes tab until the launcher can read the notes.

import { Alert, Badge, Box, Button, Group, Paper, Progress, Stack, Text, Title } from "@mantine/core";
import { useCallback, useEffect, useState } from "react";
import {
  AVATAR_CONTROL_ADDRESS,
  avatarChecklist,
  avatarState,
  avatarStatus,
  getAvatarSettings,
  installAvatar,
  installStatus,
  isNoAvatarBuild,
  isNotReleased,
  modelLabel,
  offlineNote,
  onAvatarInstallProgress,
  percent,
  playButton,
  versionLabel,
  startAvatar,
  type AvatarSettings,
  type InstallProgress,
  type PlayButton,
  type VersionsState,
} from "./api";

interface Props {
  /** Whether the page is the one shown: the file and the install are read again then. */
  active: boolean;
  onError: (message: string | null) => void;
}

export function AvatarPage({ active, onError }: Props) {
  const [state, setState] = useState<VersionsState | null>(null);
  const [settings, setSettings] = useState<AvatarSettings | null>(null);
  const [installing, setInstalling] = useState<InstallProgress | null>(null);
  const [busy, setBusy] = useState(false);
  const [offline, setOffline] = useState<string | null>(null);
  // No Vox Avatar build for this system (macOS): shown as not available, not as an error.
  const [unavailable, setUnavailable] = useState(false);
  const running = settings?.running ?? false;

  const refresh = useCallback(() => {
    avatarState()
      .then((s) => {
        setState(s);
        setUnavailable(false);
      })
      .catch((e: unknown) => {
        if (isNoAvatarBuild(e)) {
          setState(null);
          setUnavailable(true);
        } else {
          onError(String(e));
        }
      });
    getAvatarSettings()
      .then(setSettings)
      .catch((e: unknown) => onError(String(e)));
  }, [onError]);

  useEffect(() => {
    if (active) refresh();
  }, [active, refresh]);

  // Rust does not announce the avatar's exit (the game has game-exit), so while the page shows it
  // running, read the file again every few seconds: LAUNCH comes back when the player closes it.
  // Only the file is read here: avatar_state fetches the index, which is too much for a poll. A
  // failed read is tried again on the next tick and is not shown (the page shows the last state).
  useEffect(() => {
    if (!active || !running) return;
    const id = window.setInterval(() => {
      getAvatarSettings()
        .then(setSettings)
        .catch(() => undefined);
    }, 2500);
    return () => window.clearInterval(id);
  }, [active, running]);

  useEffect(() => {
    const unlisten = onAvatarInstallProgress(setInstalling);
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  const unreleased = !running && isNotReleased(state);
  const button: PlayButton = unavailable
    ? { label: "Not available", action: "none", note: "Vox Avatar has no build for this system." }
    : unreleased
      ? { label: "Not released yet", action: "none", note: "Vox Avatar has not been released yet." }
      : playButton(state, running);

  async function press() {
    onError(null);
    setOffline(null);
    if (button.action === "install") {
      setInstalling({ version: state?.version?.id ?? "", done_bytes: 0, total_bytes: 0 });
      setBusy(true);
      try {
        await installAvatar();
      } catch (e) {
        onError(String(e));
      } finally {
        setInstalling(null);
        setBusy(false);
      }
    } else if (button.action === "play") {
      setBusy(true);
      try {
        setOffline(offlineNote(await startAvatar()));
      } catch (e) {
        onError(String(e));
      } finally {
        setBusy(false);
      }
    }
    // Once more after the press: the install's version and whether the avatar now runs.
    refresh();
  }

  const checks = settings ? avatarChecklist(settings) : [];
  const character = modelLabel(settings?.values.model);
  const lip = settings?.values.lip_mode ?? "Visemes";

  return (
    <Stack gap={0} h="100vh" mih={520} style={{ overflow: "hidden" }}>
      <Box
        style={{
          position: "relative",
          flex: "none",
          height: 230,
          backgroundImage: "linear-gradient(180deg, rgba(20,23,34,0.05) 40%, rgba(20,23,34,0.92) 100%)",
          backgroundColor: "#1d2233",
        }}
      >
        <Box style={{ position: "absolute", left: 34, bottom: 22 }}>
          <Title order={1} ff="heading" fz={48} lh={0.95} style={{ letterSpacing: 2, textShadow: "0 3px 18px rgba(0,0,0,0.5)" }}>
            VOX AVATAR
          </Title>
          <Text c="#c9d0de">Block characters that talk when you talk · separate app, its own updates</Text>
        </Box>
      </Box>

      <Stack gap="xs" px="xl" pt="sm" style={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
        <Paper p="md">
          <Text size="xs" fw={700} c="dimmed" tt="uppercase" mb={8} style={{ letterSpacing: 1.5 }}>
            Before you launch (from its settings)
          </Text>
          {checks.length === 0 && (
            <Text size="sm" c="dimmed">
              Reading the settings.
            </Text>
          )}
          {checks.map((c) => (
            <Group key={c.label} gap="sm" py={4} wrap="nowrap">
              <Badge color={c.state === "set" || c.state === "on" ? "gate" : c.state === "off" ? "gray" : "ember"} variant="light" miw={74}>
                {c.state}
              </Badge>
              <Text size="sm" fw={600}>
                {c.label}
              </Text>
              <Text size="sm" c="dimmed">
                {c.detail}
              </Text>
            </Group>
          ))}
        </Paper>

        {settings?.running && (
          <Alert color="gate" title="Vox Avatar is running">
            Close it to change its settings here, or use its control page at {AVATAR_CONTROL_ADDRESS}.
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
        <Button onClick={() => void press()} disabled={busy || button.action === "none"} loading={busy} miw={160}>
          {button.action === "play" ? "LAUNCH" : button.label}
        </Button>
        <Text size="sm" c="dimmed" style={{ flex: 1, minWidth: 0 }}>
          {avatarStatus(state, running, button, unavailable)}
          {/* The control page is the running avatar's: an address to nothing helps no one before it is installed. */}
          {(running || button.action === "play") && ` · control page at ${AVATAR_CONTROL_ADDRESS}`}
        </Text>
      </Group>
    </Stack>
  );
}

