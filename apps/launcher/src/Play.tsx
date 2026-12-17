// The Play panel: pick an installation, install or update its channel's version, start the game with
// the profile's options, and read what it prints. All network work and the game process are in
// Rust; this only calls the commands in api.ts and listens to their events.

import { Alert, Box, Button, Code, Group, Paper, Progress, ScrollArea, Stack, Text, Title } from "@mantine/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { Hero } from "./Hero";
import { PlayBar } from "./PlayBar";
import { SentNote } from "./SentNote";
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
  SUPPORT_CONSENT,
  SUPPORT_PRIVACY_URL,
  canSendSupport,
  openReport,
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
  supportBannerText,
  supportDismiss,
  supportOpenFolder,
  supportPending,
  supportPreview,
  supportReportUrl,
  supportSave,
  supportSend,
  versionsState,
  type GameExit,
  type InstallProgress,
  type PackInfo,
  type Profiles,
  type SupportPending,
  type SupportPreview,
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
  const [support, setSupport] = useState<SupportPending | null>(null);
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

  const refreshSupport = useCallback(async () => {
    try {
      setSupport(await supportPending());
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void refreshSupport();
  }, [refreshSupport]);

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
        // a run that stopped may have left a crash record for the banner
        void refreshSupport();
      }),
    ];
    return () => {
      for (const u of unlisten) void u.then((off) => off());
    };
  }, [showLog, refreshSupport]);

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

  async function report() {
    try {
      await openReport();
    } catch (e) {
      setError(String(e));
    }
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
        {support && <SupportBanner pending={support} onDone={() => setSupport(null)} onError={setError} />}
        <SentNote />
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
            <Button variant="default" onClick={report}>
              Report this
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

/**
 * The banner for a crash record the player has not dismissed. The player sees what the bundle
 * holds before anything is saved or sent. Save writes the zip to the player's folder. Send is
 * enabled only after the contents show; it uploads those same bytes (step S3 of
 * docs/design/support-bundles.md) and shows the id; it does not open a browser.
 */
function SupportBanner({
  pending,
  onDone,
  onError,
}: {
  pending: SupportPending;
  onDone: () => void;
  onError: (message: string) => void;
}) {
  const [preview, setPreview] = useState<SupportPreview | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [sent, setSent] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const [everything, setEverything] = useState(false);

  async function showContents() {
    try {
      setPreview(await supportPreview());
    } catch (e) {
      onError(String(e));
    }
  }

  async function save() {
    try {
      setSaved(await supportSave());
    } catch (e) {
      onError(String(e));
    }
  }

  async function send() {
    setSending(true);
    try {
      const id = await supportSend(pending.time);
      // the bundle is uploaded and has its id: the player is signed in and stays here, the
      // report form in the browser is theirs to open (the link below)
      setSent(id);
    } catch (e) {
      onError(String(e));
    } finally {
      setSending(false);
    }
  }

  async function openFolder() {
    try {
      await supportOpenFolder();
    } catch (e) {
      onError(String(e));
    }
  }

  async function dismiss() {
    try {
      await supportDismiss(pending.time);
      onDone();
    } catch (e) {
      onError(String(e));
    }
  }

  return (
    <Alert color="ember" title={supportBannerText(pending)}>
      <Stack gap="xs">
        <Text size="sm">
          This is what we would send. It has your operating system, your processor's design and how many
          processors you have, the game's log and the crash. You can read every file before you send it. We remove what we can (passwords, tokens, addresses, your home folder name); read it and do not send if you see something private.
        </Text>
        {preview === null ? (
          <Button variant="default" size="xs" onClick={showContents} w="fit-content">
            Show what is in it
          </Button>
        ) : (
          <>
            <Code block>{preview.summary}</Code>
            {preview.files.map((f) => (
              <Text size="sm" key={f.name}>
                {f.name} ({f.bytes} bytes)
              </Text>
            ))}
            <Button variant="default" size="xs" w="fit-content" onClick={() => setEverything((on) => !on)}>
              {everything ? "Hide everything" : "Show everything"}
            </Button>
            {everything &&
              preview.texts.map((f) => (
                <Stack gap="xs" key={f.name}>
                  <Text size="sm" fw={600}>
                    {f.name}
                    {f.cut ? " (cut short here; Save and Send keep all of it)" : ""}
                  </Text>
                  <ScrollArea h={260} type="auto">
                    <pre style={{ margin: 0, whiteSpace: "pre-wrap", overflowWrap: "anywhere", fontSize: 12 }}>{f.text}</pre>
                  </ScrollArea>
                </Stack>
              ))}
          </>
        )}
        {saved && <Text size="sm">Saved to {saved}</Text>}
        {preview !== null && (
          <Text size="sm">
            {SUPPORT_CONSENT} Privacy: {SUPPORT_PRIVACY_URL}
          </Text>
        )}
        {sent !== null && (
          <Text size="sm">
            Sent: {sent}. That is all that is needed. To add a note to it, open {supportReportUrl(sent)}
          </Text>
        )}
        <Group>
          <Button
            onClick={send}
            disabled={!canSendSupport(preview !== null, sending, sent)}
            title={preview === null ? "Show what is in it first" : undefined}
          >
            {sent !== null ? "Sent" : sending ? "Sending..." : "Send to vox.fail"}
          </Button>
          <Button variant="default" onClick={save}>
            Save
          </Button>
          <Button variant="default" onClick={openFolder}>
            Open folder
          </Button>
          <Button variant="default" onClick={dismiss}>
            Dismiss
          </Button>
        </Group>
      </Stack>
    </Alert>
  );
}
