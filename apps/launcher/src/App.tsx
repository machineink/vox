// The launcher's one window: a left rail (Rail.tsx) with Vox, Stream, Character, Crews, Collections,
// Editor (a placeholder), Diagnostics and Settings, and the page on the right. The Vox page
// (VoxPage.tsx) has Play (Play.tsx) and Installations (Profiles.tsx); Character (Character.tsx),
// Crews (Friends.tsx) and Collections (Collections.tsx) are pages of their own. The Settings page (Settings.tsx) has a column of sections:
// the game's graphics, controls and voice, the packs, the account and the launcher's updates and
// storage (settings/). The Stream page (StreamPage.tsx, Vox Stream) is the stream's own. The pages stay
// mounted, so a game that runs keeps its output.

import { Alert, Button, Flex, Box, Group, Paper, Stack, Text } from "@mantine/core";
import { useCallback, useEffect, useState } from "react";
import {
  OPEN_DIAGNOSTICS,
  checkUpdate,
  diagnosticsAttention,
  describeUpdate,
  describeUpdateProgress,
  friendsInWorld,
  installUpdate,
  asksSteamKeyboard,
  launcherInfo,
  listPacks,
  listProfiles,
  onLauncherUpdateProgress,
  openSteamKeyboard,
  people,
  selectProfile,
  type DiagnosticsData,
  type LauncherInfo,
  type PackInfo,
  type People,
  type Profiles as Book,
  type UpdateInfo,
  type UpdateProgress,
} from "./api";
import { AccountControl, useAccount } from "./Account";
import { StreamPage } from "./StreamPage";
import { Character } from "./Character";
import { Editor } from "./Editor";
import { Friends } from "./Friends";
import { Collections } from "./Collections";
import {
  GAMEPAD_CSS,
  dialogOpen,
  domTargets,
  focusScope,
  isTextField,
  openChooser,
  pressKey,
  setFieldValue,
  stepTab,
  useGamepadNav,
  type FieldEl,
} from "./gamepad";
import { Diagnostics } from "./Diagnostics";
import { Rail, type View } from "./Rail";
import { Settings } from "./Settings";
import type { Section } from "./settings/SettingsNav";
import { VoxPage } from "./VoxPage";

export function App() {
  const [info, setInfo] = useState<LauncherInfo | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [checked, setChecked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  // The account is read and changed here only; the rail and the Settings page get this handle.
  const account = useAccount(setError);
  const [book, setBook] = useState<Book | null>(null);
  const [packs, setPacks] = useState<PackInfo[]>([]);
  const [protocol, setProtocol] = useState<number | null>(null);
  const [running, setRunning] = useState(false);
  const [view, setView] = useState<View>("vox");
  // the Play page's "Open Diagnostics"
  useEffect(() => {
    const open = () => setView("diagnostics");
    window.addEventListener(OPEN_DIAGNOSTICS, open);
    return () => window.removeEventListener(OPEN_DIAGNOSTICS, open);
  }, []);
  // crash records not seen and failed sends: the rail's Diagnostics badge, set by the page
  const [attention, setAttention] = useState(0);
  const onDiagnostics = useCallback((d: DiagnosticsData) => setAttention(diagnosticsAttention(d)), []);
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
  // The on-screen keyboard, for the text field it was opened on. `seq` remounts it on each open, so
  // its text starts from that field's value.
  const [osk, setOsk] = useState<{ el: FieldEl; seq: number } | null>(null);
  const openKeyboard = (el: FieldEl) => setOsk((prev) => ({ el, seq: (prev?.seq ?? 0) + 1 }));
  // Closing puts the focus back on the field, so the pad's next move starts from it.
  const closeKeyboard = () => {
    const el = osk?.el;
    setOsk(null);
    el?.focus({ preventScroll: true });
  };
  const steamMode = info?.steam_mode ?? false;
  const steamKeyboard = asksSteamKeyboard(info);
  const signedIn = account.signedIn;
  useEffect(() => {
    if (signedIn) void reloadFriends();
    else setFriends(null);
  }, [signedIn, reloadFriends]);
  // The Friends page is read again each time it is shown, so a friend who came online shows.
  useEffect(() => {
    if (view === "crews" && signedIn) void reloadFriends();
  }, [view, signedIn, reloadFriends]);

  useEffect(() => {
    launcherInfo()
      .then((i) => {
        setInfo(i);
        // A quiet check on opening, so a new launcher is offered without a visit to Settings. A
        // failure (offline, say) is in the launcher's log and is not shown: the player did not ask.
        if (i.updates && !i.steam_mode) {
          checkUpdate()
            .then((u) => {
              if (u) {
                setUpdate(u);
                setChecked(true);
              }
            })
            .catch(() => {});
        }
      })
      .catch((e: unknown) => setError(String(e)));
    const unlisten = onLauncherUpdateProgress(setProgress);
    // Packs first: the profiles are checked against what is installed.
    listPacks()
      .then(setPacks)
      .then(() => listProfiles())
      .then(setBook)
      .catch((e: unknown) => setError(String(e)));
    return () => void unlisten.then((off) => off());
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
  const install = () =>
    run(async () => {
      setProgress(null);
      try {
        await installUpdate();
      } finally {
        setProgress(null);
      }
    });

  // A keyboard is for the page it was opened on; leaving the page closes it.
  useEffect(() => setOsk(null), [view]);

  // The controller drives the page (gamepad.ts). Focus stays in the keyboard or the open dialog.
  useGamepadNav({
    targets: () => domTargets(focusScope()),
    focused: () => {
      const el = document.activeElement;
      return el instanceof HTMLElement && el !== document.body ? el : null;
    },
    focus: (el) => {
      el.focus({ preventScroll: true });
      el.scrollIntoView({ block: "nearest" });
    },
    activate: (el) => el.click(),
    choosing: openChooser,
    key: pressKey,
    isTextField,
    // A on a text field: under Steam (Steam mode, or Game Mode) Steam's keyboard opens; if the link
    // cannot be opened, or outside Steam, the launcher's own keyboard does. Y opens the launcher's
    // keyboard any time.
    textField: (el) => {
      if (!isTextField(el)) return;
      if (!steamKeyboard) openKeyboard(el);
      else void openSteamKeyboard().catch(() => openKeyboard(el));
    },
    keyboard: (el) => {
      if (isTextField(el)) openKeyboard(el);
    },
    back: () => {
      if (osk) {
        closeKeyboard();
        return;
      }
      // Escape closes a Mantine modal, which listens for it on the window.
      if (dialogOpen()) {
        (document.activeElement ?? document.body).dispatchEvent(
          new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
        );
        return;
      }
      // The rail's active item (the first active button: the rail comes first in the page).
      document.querySelector<HTMLElement>("button[data-active]")?.focus();
    },
    tabs: stepTab,
    settings: () => setView("settings"),
  });

  return (
    <Flex h="100vh" wrap="nowrap" align="stretch" style={{ overflow: "hidden" }}>
      <style>{GAMEPAD_CSS}</style>
      {/*
        The rail's account control stays mounted on every page: a sign-in in progress would be lost
        if it unmounted. The Settings page's Account section reads the same handle.
      */}
      <Rail
        view={view}
        onView={setView}
        inWorld={friends ? friendsInWorld(friends.friends) : null}
        attention={attention}
        account={<AccountControl account={account} />}
      />

      <Box style={{ flex: 1, minWidth: 0, overflowY: "auto" }}>
        {/* No page padding here: the Vox page's hero runs edge to edge; the Settings page pads itself. */}
        <Stack gap="lg">
          {error && (
            <Alert
              color="ember"
              title="Something went wrong"
              withCloseButton
              closeButtonLabel="Dismiss"
              onClose={() => setError(null)}
              mx="xl"
              mt="xl"
            >
              {error}
            </Alert>
          )}

          {update && view !== "settings" && (
            <Alert color="amber" title={describeUpdate(update)} mx="xl" mt="xl">
              <Group gap="sm">
                <Button size="xs" onClick={install} disabled={busy} loading={busy && !progress}>
                  {progress ? describeUpdateProgress(progress) : `Install ${update.version}`}
                </Button>
                <Text size="sm" c="dimmed">
                  The launcher restarts once it is installed.
                </Text>
              </Group>
            </Alert>
          )}

          <Box style={{ display: view === "vox" ? undefined : "none" }}>
            <VoxPage
              signedIn={account.signedIn}
              locked={account.signingIn}
              onSignIn={() => void account.start()}
              book={book}
              packs={packs}
              protocol={protocol}
              running={running}
              onSelect={select}
              onProtocol={setProtocol}
              onRunning={setRunning}
              onPacks={setPacks}
              onBook={setBook}
              onError={setError}
              onGraphics={openGraphics}
              steamMode={steamMode}
            />
          </Box>

          <Box style={{ display: view === "stream" ? undefined : "none" }}>
            <StreamPage active={view === "stream"} onError={setError} />
          </Box>

          <Box style={{ display: view === "character" ? undefined : "none" }}>
            <Character
              signedIn={account.signedIn}
              locked={account.signingIn}
              onSignIn={() => void account.start()}
              active={view === "character"}
              onError={setError}
            />
          </Box>

          <Box p="xl" style={{ display: view === "packs" ? undefined : "none" }}>
            <Collections packs={packs} protocol={protocol} running={running} onPacks={setPacks} onBook={setBook} onError={setError} active={view === "packs"} />
          </Box>

          {view === "editor" && <Editor />}

          <Box style={{ display: view === "crews" ? undefined : "none" }}>
            <Friends
              people={friends}
              signedIn={signedIn}
              signingIn={account.signingIn}
              onSignIn={() => void account.start()}
              book={book}
              onBook={setBook}
              onView={setView}
              startTab="crews"
              onReload={reloadFriends}
              onError={setError}
            />
          </Box>

          {/* Mounted always, as the other pages are: it reads when the game stops or a send ends, so the rail's badge is right before it is opened */}
          <Box style={{ display: view === "diagnostics" ? undefined : "none" }}>
            <Diagnostics onData={onDiagnostics} onError={setError} />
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
              launcher={{ info, update, checked, busy, progress, onCheck: check, onInstall: install }}
              section={settingsSection}
              onSection={setSettingsSection}
            />
          </Box>
        </Stack>
      </Box>
      {osk && <OnScreenKeyboard key={osk.seq} field={osk.el} onClose={closeKeyboard} />}
    </Flex>
  );
}

const KEY_ROWS = ["qwertyuiop", "asdfghjkl", "zxcvbnm", "1234567890", "@._-/:", "!?#$%&*()+=;,"];

/**
 * The launcher's own keyboard, for a text field the controller reached (or Y on one). Its keys are
 * buttons, so the pad moves between them like the rest of the page. Each key types into the field
 * through setFieldValue, so the field's React state follows. A password field shows dots, and Shift
 * capitalises the next letter only.
 */
function OnScreenKeyboard({ field, onClose }: { field: FieldEl; onClose: () => void }) {
  const [text, setText] = useState(field.value);
  const [shift, setShift] = useState(false);
  // The keyboard covers the bottom of the page, so bring the field up above it.
  useEffect(() => {
    field.scrollIntoView({ block: "center" });
  }, [field]);
  const setAll = (next: string) => {
    setFieldValue(field, next);
    setText(next);
  };
  const type = (ch: string) => {
    setAll(text + ch);
    setShift(false);
  };
  const shown = field.type === "password" ? "\u2022".repeat(text.length) : text;
  return (
    <Paper
      id="launcher-osk"
      role="group"
      aria-label="Keyboard"
      pos="fixed"
      left={0}
      right={0}
      bottom={0}
      p="md"
      bg="dark.7"
      style={{ zIndex: 1000, borderTop: "1px solid var(--mantine-color-dark-4)" }}
    >
      <Text size="sm" ff="monospace" mb="xs" truncate>
        {shown || " "}
      </Text>
      <Stack gap={6}>
        {KEY_ROWS.map((row) => (
          <Group key={row} gap={6} justify="center" wrap="nowrap">
            {Array.from(row).map((key) => {
              const ch = shift ? key.toUpperCase() : key;
              return (
                <Button key={key} size="sm" miw={38} variant="default" onClick={() => type(ch)}>
                  {ch}
                </Button>
              );
            })}
          </Group>
        ))}
        <Group gap={6} justify="center" wrap="nowrap">
          <Button
            size="sm"
            variant={shift ? "filled" : "default"}
            aria-pressed={shift}
            onClick={() => setShift(!shift)}
          >
            Shift
          </Button>
          <Button size="sm" variant="default" onClick={() => type(" ")}>
            Space
          </Button>
          <Button size="sm" variant="default" onClick={() => setAll(text.slice(0, -1))}>
            Delete
          </Button>
          <Button size="sm" onClick={onClose}>
            Done
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
}
