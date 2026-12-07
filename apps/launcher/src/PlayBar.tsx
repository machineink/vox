// The bar under the Play hero (mock 1): the installation picker, the detail picker, PLAY with its
// status line, and the vox.log button. Detail is graphics.detail in the profile's settings file. It
// is read and saved the way the Settings page does it (get_game_settings, then save_game_settings
// with the whole graphics section), and Rust checks the save again. What PLAY does comes from
// playButton (api.ts); this only shows it.

import { Box, Button, Group, Select, Text } from "@mantine/core";
import { useEffect, useState } from "react";
import {
  DETAILS,
  GAME_SETTINGS_SAVED,
  getGameSettings,
  saveGameSettings,
  selectedProfile,
  type PlayButton,
  type Profiles as Book,
  type VersionsState,
  upToDateNote,
} from "./api";

/** The line under PLAY: what pressing it does, in a few words. Pure: it makes no calls. */
export function playStatus(state: VersionsState | null, running: boolean, button: PlayButton): string {
  if (running) return "The game is running.";
  if (!state) return "Checking for the latest version…";
  if (state.offline) return "Offline";
  if (button.action === "install" && state.version) {
    return `${button.label === "Update" ? "Update to" : "Install"} ${state.version.id}`;
  }
  if (button.action === "play") return upToDateNote(state);
  return button.note ?? button.label;
}

/** The big button's look: the mock's gate gradient, Bebas, raised over the bar's top edge. */
const PLAY_STYLE = {
  height: "auto",
  lineHeight: 1,
  padding: "12px 78px 8px",
  background: "linear-gradient(#5d63d8, #3a3fb0)",
  border: "2px solid #8e93ea",
  borderRadius: 12,
  boxShadow: "0 10px 30px rgba(58,63,176,0.55)",
  color: "white",
  fontFamily: "Bebas, sans-serif",
  fontSize: 34,
  fontWeight: 400,
  letterSpacing: 3,
  textTransform: "uppercase",
} as const;

interface Props {
  /** The profiles; null until they are read. */
  book: Book | null;
  /** The channel's state, null until it is read. */
  state: VersionsState | null;
  /** What PLAY does now (playButton). */
  button: PlayButton;
  running: boolean;
  /** An install is on its way. */
  installing: boolean;
  /** A sign-in is waiting in the browser: Play waits too. */
  locked: boolean;
  onSelect: (id: string) => void;
  onPress: () => void;
  onShowLog: () => void;
  onError: (message: string | null) => void;
}

export function PlayBar({ book, state, button, running, installing, locked, onSelect, onPress, onShowLog, onError }: Props) {
  const profile = selectedProfile(book);
  const profileId = profile?.id ?? null;
  const [detail, setDetail] = useState<string | null>(null);
  // Counts the Settings page's saves: the page is mounted beside this bar, so its save is the signal.
  const [saves, setSaves] = useState(0);
  useEffect(() => {
    const onSaved = () => setSaves((n) => n + 1);
    window.addEventListener(GAME_SETTINGS_SAVED, onSaved);
    return () => window.removeEventListener(GAME_SETTINGS_SAVED, onSaved);
  }, []);

  // Read the detail when the profile changes, when the game stops (it may have saved the file), and
  // when the Settings page saves the files.
  useEffect(() => {
    if (profileId === null) return;
    let live = true;
    getGameSettings(profileId)
      .then((next) => {
        if (live) setDetail(next.settings.graphics.detail);
      })
      .catch((e: unknown) => {
        if (live) onError(String(e));
      });
    return () => {
      live = false;
    };
  }, [profileId, running, saves, onError]);

  async function chooseDetail(value: string | null) {
    if (profileId === null) return;
    const before = detail;
    setDetail(value);
    onError(null);
    try {
      // Read first: the game may have saved the file since, and the save writes the whole section.
      const now = await getGameSettings(profileId);
      const saved = await saveGameSettings(profileId, { graphics: { ...now.settings.graphics, detail: value } });
      setDetail(saved.settings.graphics.detail);
    } catch (e) {
      setDetail(before);
      onError(String(e));
    }
  }

  return (
    <Box style={{ position: "relative", flex: "none", height: 96, background: "var(--mantine-color-dark-8)", borderTop: "1px solid #0c0e15" }}>
      <Group h="100%" px="xl" justify="space-between" wrap="nowrap">
        {book ? (
          <Select
            label="Installation"
            aria-label="Installation"
            value={book.selected}
            data={book.profiles.map((p) => ({ value: p.id, label: p.name }))}
            allowDeselect={false}
            disabled={running || installing}
            onChange={(id) => id && onSelect(id)}
            size="sm"
            w={260}
          />
        ) : (
          <Box w={260} />
        )}

        <Group wrap="nowrap">
          <Select
            label="Detail"
            aria-label="Detail"
            placeholder="Automatic"
            clearable
            value={detail}
            data={DETAILS.map((d) => ({ value: d, label: d[0]?.toUpperCase() + d.slice(1) }))}
            disabled={running || profileId === null}
            onChange={(value) => void chooseDetail(value)}
            size="sm"
            w={170}
          />
          <Button variant="default" size="sm" onClick={onShowLog}>
            Show vox.log
          </Button>
        </Group>
      </Group>

      <Box style={{ position: "absolute", left: "50%", top: -26, transform: "translateX(-50%)", textAlign: "center", zIndex: 2 }}>
        <Button
          onClick={onPress}
          disabled={button.action === "none" || installing || locked}
          loading={installing}
          style={{ ...PLAY_STYLE, opacity: button.action === "none" || locked ? 0.6 : 1 }}
        >
          {button.label}
        </Button>
        <Text size="xs" c="dimmed" mt={4}>
          {playStatus(state, running, button)}
        </Text>
      </Box>
    </Box>
  );
}
