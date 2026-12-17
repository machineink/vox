// The Settings page (mocks 3, 4 and 6): a second column of sections, and one section at a time.
// The section is the app's (App.tsx), so Installations can open Graphics & detail directly. The
// game's sections (settings/Graphics.tsx, Controls.tsx, Voice.tsx) edit the files the game keeps
// in an installation's game folder: graphics (settings.toml), controls (controls.json) and voice
// (voice.json). Rust checks every field again, refuses a save while the game runs, and the page
// shows its reason. The game saves these files too, so the page reads them again when the page is
// shown and when the game stops, and a save sends only the sections that were edited.

import { Alert, Box, Button, Flex, Group, Paper, Select, Stack, Text } from "@mantine/core";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import {
  changedSections,
  GAME_SETTINGS_SAVED,
  getGameSettings,
  inputForKeyCode,
  saveGameSettings,
  settingsFarValueOk,
  withInput,
  type LoadedSettings,
  type PackInfo,
  type People,
  type Profiles as Book,
} from "./api";
import type { AccountHandle } from "./Account";
import { Collections } from "./Collections";
import { draftOf, refreshed, settingsOf, withKeyboard, type Draft } from "./settings/draft";
import { Graphics } from "./settings/Graphics";
import { Controls } from "./settings/Controls";
import { Voice } from "./settings/Voice";
import { AccountSection } from "./settings/AccountSection";
import { AvatarSection } from "./settings/AvatarSection";
import { LauncherSection, type LauncherPanel } from "./settings/LauncherSection";
import { GAME_SECTIONS, SettingsNav, type Section } from "./settings/SettingsNav";
import { Head } from "./settings/parts";

interface Props {
  /** null until the profiles are read. */
  book: Book | null;
  /** Whether the Settings page is the one shown. */
  active: boolean;
  running: boolean;
  onError: (message: string | null) => void;
  packs: PackInfo[];
  /** The game's protocol on the selected profile's channel; null when it is not known. */
  protocol: number | null;
  onPacks: (packs: PackInfo[]) => void;
  onBook: (book: Book) => void;
  account: AccountHandle;
  /** The friends read (App's), for the Account section's presence switch. */
  friends: People | null;
  onReloadFriends: () => Promise<void>;
  launcher: LauncherPanel;
  section: Section;
  onSection: (section: Section) => void;
}

export function Settings({ book, active, running, onError, packs, protocol, onPacks, onBook, account, friends, onReloadFriends, launcher, section, onSection }: Props) {
  // The profile the player picked here; until one is picked, the selected profile's.
  const [picked, setPicked] = useState<string | null>(null);
  const [loaded, setLoaded] = useState<LoadedSettings | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);
  // The action whose next key press is bound, if any.
  const [capturing, setCapturing] = useState<string | null>(null);

  // A deleted profile falls back to the selected one.
  const id = book !== null && picked !== null && book.profiles.some((p) => p.id === picked) ? picked : (book?.selected ?? "");
  const own = book?.profiles.find((p) => p.id === id) ?? null;

  // What the page shows came from this profile and folder; a newer read makes older answers stale.
  const shownKey = useRef("");
  const shown = useRef<LoadedSettings | null>(null);
  const latest = useRef(0);

  const read = useCallback(
    (profileId: string, key: string) => {
      const mine = ++latest.current;
      onError(null);
      getGameSettings(profileId)
        .then((next) => {
          if (mine !== latest.current) return;
          const before = shown.current;
          const sameFiles = shownKey.current === key && before !== null;
          shownKey.current = key;
          shown.current = next;
          setLoaded(next);
          // The same files again keep the player's edits; other files replace the draft.
          setDraft((d) => (d && sameFiles && before ? refreshed(d, before.settings, next.settings) : draftOf(next.settings)));
        })
        .catch((e: unknown) => {
          if (mine === latest.current) onError(String(e));
        });
    },
    [onError],
  );

  // Read when the page is shown, and again when the game stops (it may have saved the files) or the
  // profile or its game folder changes (the files are somewhere else then). Not while the game
  // runs, unless there is nothing to show yet.
  const folder = own?.game_dir ?? null;
  const ready = book !== null;
  useEffect(() => {
    if (!ready) return;
    const key = `${id}\n${folder ?? ""}`;
    if (active && (!running || shownKey.current !== key)) read(id, key);
  }, [id, folder, ready, active, running, read]);

  // A binding ends when the player leaves the page; its next key press is not an answer to it.
  useEffect(() => {
    if (!active) setCapturing(null);
  }, [active]);

  // While a binding waits, the next key press is the answer. The page does not act on it.
  useEffect(() => {
    if (capturing === null) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      // Enter on the Add key button repeats while held; that is not the player's answer.
      if (e.repeat) return;
      const input = inputForKeyCode(e.code);
      if (input === null) {
        onError(`The game has no name for the key ${e.code}. Pick another.`);
        return;
      }
      onError(null);
      setDraft((d) => d && withKeyboard(d, capturing, (list) => withInput(list, input)));
      setCapturing(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [capturing, onError]);

  const edit = useCallback((change: (d: Draft) => Draft) => setDraft((d) => d && change(d)), []);

  // Switching section ends a binding too, so its next key press is not bound invisibly.
  const pickSection = useCallback(
    (next: Section) => {
      setCapturing(null);
      onSection(next);
    },
    [onSection],
  );

  const changes = draft && loaded ? changedSections(settingsOf(draft), loaded.settings) : {};
  const changed = Object.keys(changes).length > 0;
  const farBad = draft ? draft.far.some(([, value]) => !settingsFarValueOk(value)) : false;

  async function save() {
    if (!draft) return;
    setBusy(true);
    onError(null);
    try {
      const key = `${id}\n${folder ?? ""}`;
      const next = await saveGameSettings(id, changes);
      // Another profile may have been picked meanwhile; its read is the one to show.
      if (shownKey.current !== key) return;
      // A read that began before the save would show the files as they were.
      latest.current++;
      shown.current = next;
      setLoaded(next);
      setDraft(draftOf(next.settings));
      window.dispatchEvent(new Event(GAME_SETTINGS_SAVED));
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Flex align="stretch" style={{ minHeight: "100%" }}>
      <SettingsNav section={section} onSection={pickSection} />
      <Box flex={1} miw={0} p="xl">
        <Stack gap="md">{content()}</Stack>
      </Box>
    </Flex>
  );

  function content(): ReactNode {
    if (section === "packs") {
      return (
        <>
          <Head title="Collections" sub="Everything you have installed, and what the directory offers. Which collections an installation turns on, and in what order, is set in Installations." />
          <Collections packs={packs} protocol={protocol} running={running} onPacks={onPacks} onBook={onBook} onError={onError} />
        </>
      );
    }
    if (section === "account") {
      return (
        <AccountSection
          active={active}
          account={account}
          friends={friends}
          onReloadFriends={onReloadFriends}
          onError={onError}
        />
      );
    }
    if (section === "avatar") return <AvatarSection active={active} onError={onError} />;
    if (section === "launcher") return <LauncherSection launcher={launcher} />;

    // The game's sections: one profile's files, with one Save and Revert for all three.
    if (!GAME_SECTIONS.includes(section) || !draft || !loaded || !book) {
      return (
        <Paper>
          <Text c="dimmed">Reading the settings.</Text>
        </Paper>
      );
    }
    return (
      <>
        <Group justify="flex-end">
          <Select
            aria-label="Installation whose settings to edit"
            value={id}
            data={book.profiles.map((k) => ({ value: k.id, label: k.name }))}
            allowDeselect={false}
            onChange={(value) => value && setPicked(value)}
            w={200}
          />
        </Group>
        {loaded.problems.length > 0 && (
          <Alert color="ember" title="Some of the files were not read as they are">
            {loaded.problems.map((p) => (
              <Text key={p} size="sm">
                {p}
              </Text>
            ))}
          </Alert>
        )}
        {running && <Text size="sm">The game is running. Close it to save changes: it saves these files itself.</Text>}

        {section === "graphics" && (
          <Graphics draft={draft} loaded={loaded.settings} folder={loaded.folder} edit={edit} />
        )}
        {section === "controls" && (
          <Controls draft={draft} folder={loaded.folder} edit={edit} capturing={capturing} onCapturing={setCapturing} />
        )}
        {section === "voice" && <Voice draft={draft} folder={loaded.folder} edit={edit} />}

        <Group>
          <Button onClick={save} loading={busy} disabled={busy || running || !changed || farBad}>
            Save
          </Button>
          <Button
            variant="default"
            disabled={busy || !changed}
            onClick={() => {
              setCapturing(null);
              setDraft(draftOf(loaded.settings));
            }}
          >
            Revert
          </Button>
        </Group>
      </>
    );
  }
}
