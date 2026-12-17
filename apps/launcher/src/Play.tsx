// The Play panel: pick an installation, install or update its channel's version, start the game with
// the profile's options, and read what it prints. All network work and the game process are in
// Rust; this only calls the commands in api.ts and listens to their events.

import { Alert, Box, Button, Code, Group, Paper, Progress, ScrollArea, Stack, Text, Title } from "@mantine/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { Hero } from "./Hero";
import { OPEN_DIAGNOSTICS } from "./api";
import { PlayBar } from "./PlayBar";
import {
  crashHelpVisible,
  describeExit,
  gameLogTail,
  installChannel,
  installStatus,
  onGameExit,
  onGameLine,
  offlineNote,
  onInstallProgress,
  percent,
  packNote,
  isSteamState,
  notesVersion,
  whatsNewLabel,
  playButton,
  selectedProfile,
  startGame,
  startRefusal,
  UPDATE_NOTE,
  versionsState,
  type GameExit,
  type InstallProgress,
  type PackInfo,
  type Profiles,
  type VersionsState,
} from "./api";

/** The lines of game output the page keeps; the launcher keeps the same number. */
const KEEP_LINES = 500;
/** The least time between two re-checks made because the window came back to the front. */
const RECHECK_MS = 15_000;

interface Props {
  /** Whether a player is signed in; if not, the game starts as a guest. */
  signedIn: boolean;
  /** A sign-in is waiting in the browser: Play waits too. */
  locked: boolean;
  /** Starts the sign-in (the same one as the rail's button). */
  onSignIn: () => void;
  /** The profiles; null until they are read. */
  book: Profiles | null;
  /** Installed packs, for the notes about the selected profile's. */
  packs: PackInfo[];
  /** Picks the profile Play uses. */
  onSelect: (id: string) => void;
  /** Tells the app the game's protocol on the selected profile's channel (null if unknown). */
  onProtocol: (protocol: number | null) => void;
  /** Tells the app whether the game is running (packs cannot be removed meanwhile). */
  onRunning: (running: boolean) => void;
  /** Tells the page which version's notes the Patch notes tab shows (null: the newest). */
  onVersion?: (version: string | null) => void;
  /** Opens the Patch notes tab ("What's new"). */
  onNotes?: () => void;
}

export function Play({ signedIn, locked, onSignIn, book, packs, onSelect, onProtocol, onRunning, onVersion, onNotes }: Props) {
  const profile = selectedProfile(book);
  // The channel is the profile's; a profile that is not read yet shows the stable one.
  const channel = profile?.channel ?? "stable";
  const [state, setState] = useState<VersionsState | null>(null);
  const [installing, setInstalling] = useState<InstallProgress | null>(null);
  const [running, setRunning] = useState(false);
  const [lines, setLines] = useState<string[]>([]);
  const [stopped, setStopped] = useState<string | null>(null);
  const [exit, setExit] = useState<GameExit | null>(null);
  const [offline, setOffline] = useState<string | null>(null);
  // Said after a start was refused because the channel has a newer version: the button says Update.
  const [updateNote, setUpdateNote] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);
  const logBox = useRef<HTMLPreElement>(null);
  const [logTail, setLogTail] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // The crash record the banner shows, if the player has not dismissed it.
  // A late answer for another channel must not replace the one on screen.
  const latest = useRef(channel);

  // When the channel was last asked about, for the re-check on focus.
  const checkedAt = useRef(0);

  // `quiet` keeps what is on screen until the answer is here (the re-check on focus); otherwise the
  // page says "Checking" meanwhile.
  const refresh = useCallback(async (name: string, quiet = false) => {
    latest.current = name;
    checkedAt.current = Date.now();
    if (!quiet) setState(null);
    try {
      const next = await versionsState(name);
      if (latest.current === name) {
        setState(next);
        onProtocol(next.version?.protocol ?? null);
        onVersion?.(notesVersion(next));
      }
    } catch (e) {
      if (latest.current === name && !quiet) setError(String(e));
    }
  }, [onProtocol, onVersion]);

  useEffect(() => {
    void refresh(channel);
  }, [channel, refresh]);

  // The check above runs once. A launcher left open would never see a new version, and one opened
  // without a network would say "Not available" until it is restarted. So the channel is asked
  // about again when the window comes back to the front: quietly, not while the game runs or
  // installs (the answer would change the button under them), and not more often than RECHECK_MS.
  const idle = useRef(true);
  idle.current = !running && installing === null;
  useEffect(() => {
    const recheck = () => {
      if (document.visibilityState === "hidden" || !idle.current) return;
      if (Date.now() - checkedAt.current < RECHECK_MS) return;
      void refresh(latest.current, true);
    };
    window.addEventListener("focus", recheck);
    document.addEventListener("visibilitychange", recheck);
    return () => {
      window.removeEventListener("focus", recheck);
      document.removeEventListener("visibilitychange", recheck);
    };
  }, [refresh]);

  const showLog = useCallback(async () => {
    try {
      setLogTail(await gameLogTail());
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    const unlisten = [
      onInstallProgress(setInstalling),
      onGameLine(({ stream, line }) =>
        setLines((old) => [...old, stream === "stderr" ? `! ${line}` : line].slice(-KEEP_LINES)),
      ),
      onGameExit((x) => {
        setRunning(false);
        setExit(x);
        const message = describeExit(x);
        setStopped(message);
        if (message) void showLog();
      }),
    ];
    return () => {
      for (const u of unlisten) void u.then((off) => off());
    };
  }, [showLog]);

  useEffect(() => {
    onRunning(running);
  }, [running, onRunning]);

  const button = playButton(state, running);

  async function press() {
    setError(null);
    setUpdateNote(null);
    if (button.action === "install") {
      setInstalling({ version: state?.version?.id ?? "", done_bytes: 0, total_bytes: 0 });
      try {
        await installChannel(channel);
      } catch (e) {
        setError(String(e));
      } finally {
        setInstalling(null);
      }
      await refresh(channel);
    } else if (button.action === "play") {
      setLines([]);
      setStopped(null);
      setExit(null);
      setOffline(null);
      setCopied(null);
      setLogTail(null);
      // Set before the call: the game can exit (and send game-exit) before the call returns.
      setRunning(true);
      try {
        setOffline(offlineNote(await startGame()));
      } catch (e) {
        setRunning(false);
        // The page was behind (a launcher left open over a release): the channel is asked about
        // again, so the button says Update or Not ready, and that is not shown as an error.
        const refusal = startRefusal(e);
        if (refusal === null) setError(String(e));
        else {
          if (refusal === "update") setUpdateNote(UPDATE_NOTE);
          await refresh(channel);
        }
      }
    }
  }

  // The log text is copied with the page's clipboard; if that is refused, the text is selected
  // so the player can copy it by hand.
  async function copyLog() {
    const text = logTail ?? "";
    try {
      await navigator.clipboard.writeText(text);
      setCopied("Copied the log.");
    } catch {
      const box = logBox.current;
      if (box) {
        const range = document.createRange();
        range.selectNodeContents(box);
        const selection = window.getSelection();
        selection?.removeAllRanges();
        selection?.addRange(range);
      }
      setCopied("Could not copy. The log is selected: press Ctrl+C.");
    }
  }

  // Diagnostics (the rail's page) lists the crash and sends the report from the launcher: nothing
  // opens in a browser
  function openDiagnostics() {
    window.dispatchEvent(new Event(OPEN_DIAGNOSTICS));
  }

  // Nothing could be read about the channel (no network, say): Retry asks again.
  const checkFailed = state !== null && !isSteamState(state) && (state.version === null || state.error !== null);

  return (
    <Stack gap={0} h="calc(100vh - 46px)" mih={520} style={{ overflow: "hidden" }}>
      <Box
        style={{
          position: "relative",
          flex: 1,
          minHeight: 0,
        }}
      >
        <Hero />
        <div className="vox-hero-shade" />
        <Box style={{ position: "absolute", left: 34, bottom: 22, zIndex: 1 }}>
          <Title order={1} ff="heading" fz={64} fw={700} lh={0.95} style={{ letterSpacing: -1, textShadow: "0 3px 18px rgba(0,0,0,0.5)" }}>
            Vox
          </Title>
          <Text fz="lg" fw={600} c="#edf2f7">
            Build it, script it, share it.
          </Text>
        </Box>
      </Box>

      {/* The game's messages and output sit between the hero and the bar; they scroll past 45% of the page. */}
      {/* The bottom padding keeps the last line clear of PLAY, which is raised over the bar's edge. */}
      <Stack gap="xs" px="xl" pt="sm" pb={36} style={{ overflowY: "auto", maxHeight: "45%" }}>
        {installing ? (
          <Paper p="md">
            <Text size="sm" fw={600} mb={8} aria-live="polite">
              {installStatus(installing)}
            </Text>
            <Progress value={percent(installing.done_bytes, installing.total_bytes)} size="lg" aria-label="Install progress" />
          </Paper>
        ) : (
          <Group gap="sm" justify="space-between" wrap="nowrap">
            <Text size="sm" c="dimmed">
              {summary(state)}
            </Text>
            {onNotes && (
              <Button size="xs" variant="subtle" style={{ flex: "none" }} onClick={onNotes}>
                {whatsNewLabel(state)}
              </Button>
            )}
          </Group>
        )}
        {button.note && <Text size="sm">{button.note}</Text>}
        {checkFailed && !installing && (
          <Group>
            <Button size="xs" variant="default" onClick={() => void refresh(channel)}>
              Retry
            </Button>
          </Group>
        )}
        {packWarnings(profile?.packs ?? [], packs, state?.version?.protocol ?? null).map((w) => (
          <Text size="sm" c="ember" key={w}>
            {w}
          </Text>
        ))}
        {!signedIn && (
          <Group gap="sm" wrap="nowrap">
            <Text size="sm" style={{ flex: 1, minWidth: 0 }}>
              You are not signed in. Sign in to play as your character; without it you can join guest worlds only.
            </Text>
            <Button size="xs" style={{ flex: "none" }} onClick={onSignIn} disabled={locked}>
              {locked ? "Signing in…" : "Sign in"}
            </Button>
          </Group>
        )}
        {state?.error && state.version && <Text size="sm" c="ember">{state.error}</Text>}
        {error && (
          <Alert color="ember" title="Something went wrong" withCloseButton closeButtonLabel="Dismiss" onClose={() => setError(null)}>
            {error}
          </Alert>
        )}
        {offline && <Alert color="ember" title={offline} />}
        {stopped && <Alert color="ember" title={stopped} />}
        {updateNote && button.action === "install" && <Alert color="amber" title={updateNote} />}

        {crashHelpVisible(exit, running) && (
          <Group>
            <Button variant="default" onClick={copyLog} disabled={logTail === null}>
              Copy log
            </Button>
            <Button variant="default" onClick={openDiagnostics}>
              Open Diagnostics
            </Button>
            <Button variant="default" onClick={() => void showLog()}>
              Show vox.log
            </Button>
          </Group>
        )}
        {copied && <Text size="sm">{copied}</Text>}

        {lines.length > 0 && (
          <ScrollArea h={160} type="auto">
            <Code block>{lines.join("\n")}</Code>
          </ScrollArea>
        )}
        {logTail !== null && (
          <ScrollArea h={200} type="auto">
            <Code block ref={logBox}>
              {logTail || "vox.log is empty or not there yet."}
            </Code>
          </ScrollArea>
        )}
      </Stack>

      <PlayBar
        book={book}
        state={state}
        button={button}
        running={running}
        installing={installing}
        locked={locked}
        onSelect={onSelect}
        onPress={() => void press()}
        onError={setError}
      />
    </Stack>
  );
}

/** The state in a sentence: the version, whether it is here, and whether it matches the worlds. */
function summary(state: VersionsState | null): string {
  if (!state) return "Checking for the latest version…";
  if (isSteamState(state)) return state.version ? "Steam keeps the game up to date." : "The game is not in this install.";
  if (!state.version) return "No version to show.";
  if (state.offline) return `Offline. ${state.version.id} is installed and ready to play.`;
  if (state.compatible === false) return `${state.version.id} does not match the worlds yet.`;
  // The worlds' version could not be read: Play is not held back, but say so.
  const unsure = state.compatible === null ? " The worlds' version could not be checked." : "";
  return state.current_installed
    ? `${state.version.id} is installed and ready to play.${unsure}`
    : `${state.version.id} is ready to install.${unsure}`;
}

/** One line for each enabled pack that may not work with the game's protocol. */
function packWarnings(enabled: string[], packs: PackInfo[], protocol: number | null): string[] {
  const out: string[] = [];
  for (const hash of enabled) {
    const pack = packs.find((p) => p.hash === hash);
    const note = pack && packNote(pack, protocol);
    if (pack && note) out.push(`${pack.name}: ${note}.`);
  }
  return out;
}

