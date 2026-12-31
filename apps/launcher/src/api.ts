// The page's calls into Rust. Each name is one of the commands in
// bins/vox-launcher/src/lib.rs; the page calls nothing else, and listens to the events it emits.
// Field names match the Rust structs (serde serializes them as written there).

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** What launcher_info returns. */
export interface LauncherInfo {
  version: string;
  platform: string;
  data_dir: string;
  /** false until the build has a real updater key (the placeholder turns updates off). */
  updates: boolean;
  /** Started beside a steam.json: the depot's game and stream, no downloads or updates. */
  steam_mode: boolean;
  /** Started by Steam (SteamGameId is in the environment): Game Mode, where Steam's keyboard may open. */
  steam_launched: boolean;
}

/** An update the update server offers. */
export interface UpdateInfo {
  version: string;
  notes: string | null;
}

export function launcherInfo(): Promise<LauncherInfo> {
  return invoke<LauncherInfo>("launcher_info");
}

/**
 * Whether a text field the pad pressed A on asks Steam for its keyboard: in Steam mode, or when Steam
 * started the launcher (the AppImage added to Game Mode as a non-Steam game). Else the launcher's own
 * keyboard opens. Pure: it makes no calls.
 */
export function asksSteamKeyboard(info: LauncherInfo | null): boolean {
  return info !== null && (info.steam_mode || info.steam_launched);
}

/** Asks Steam for its on-screen keyboard (steam://open/keyboard). Rust opens the link. */
export function openSteamKeyboard(): Promise<void> {
  return invoke<void>("open_steam_keyboard");
}

/** The offered update, or null when the launcher is current (or updates are off). */
export function checkUpdate(): Promise<UpdateInfo | null> {
  return invoke<UpdateInfo | null>("check_update");
}

/**
 * Downloads and installs the update, then the launcher restarts. Rejects if that fails, and while
 * the game or Stream runs. Progress arrives as `launcher-update-progress`.
 */
export function installUpdate(): Promise<void> {
  return invoke<void>("install_update");
}

/** The `launcher-update-progress` event: bytes downloaded, and the size if the server said it. */
export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

export function onLauncherUpdateProgress(handler: (p: UpdateProgress) => void): Promise<UnlistenFn> {
  return listen<UpdateProgress>("launcher-update-progress", (e) => handler(e.payload));
}

/** The update button's label while it downloads: a percent, or megabytes with no size. Pure. */
export function describeUpdateProgress(p: UpdateProgress): string {
  if (p.total !== null && p.total > 0) {
    const percent = Math.min(100, Math.floor((p.downloaded * 100) / p.total));
    return `Downloading ${percent}%`;
  }
  return `Downloading ${(p.downloaded / (1024 * 1024)).toFixed(1)} MB`;
}

/** Whether this copy is an AppImage that can install itself, and whether it is installed (Linux). */
export interface SelfInstall {
  available: boolean;
  installed: boolean;
  /** Where the copy is installed: a file in the home's Applications folder. */
  image: string;
}

/** "exists": a different file is at the install path and nothing was written; ask, then replace. */
export type SelfInstallOutcome = "installed" | "exists";

export function selfInstallState(): Promise<SelfInstall> {
  return invoke<SelfInstall>("self_install_state");
}

/** Copies this AppImage into the home. `replace` is set only after the player agreed to replace. */
export function installSelf(replace: boolean): Promise<SelfInstallOutcome> {
  return invoke<SelfInstallOutcome>("install_self", { replace });
}

/** Deletes what the install wrote, and nothing else. */
export function removeSelfInstall(): Promise<void> {
  return invoke<void>("remove_self_install");
}

/** The line shown after a check. Pure: it makes no calls. */
export function describeUpdate(update: UpdateInfo | null): string {
  if (!update) return "The launcher is up to date.";
  return `Launcher ${update.version} is available.`;
}

/** What versions_state returns: what a channel offers and what is on disk. */
export interface VersionsState {
  channel: string;
  /** protocol is null for an offline start's version: the index that says it could not be read. */
  version: { id: string; protocol: number | null } | null;
  installed: string[];
  current_installed: boolean;
  /** The protocol vox.fail's worlds speak; null when it could not be read (play is not blocked). */
  server_protocol: number | null;
  /** null when either protocol is unknown. */
  compatible: boolean | null;
  error: string | null;
  /**
   * vox.fail could not be reached, and `version` is one this channel can start without it: the one
   * it started last, or one that is installed and was never started.
   */
  offline: boolean;
}

/** The channel name versions_state and stream_state carry in Steam mode (steam_mode.rs, CHANNEL). */
export const STEAM_CHANNEL = "steam";

/** True when the state came from the Steam depot: no channel, nothing to install, Steam updates it. */
export function isSteamState(state: VersionsState | null): boolean {
  return state?.channel === STEAM_CHANNEL;
}

/** The version as the page shows it: "stable · v0.5.0" on a channel, "Steam" for the depot's build. */
export function versionLabel(state: VersionsState): string {
  if (isSteamState(state)) return "Steam";
  return state.version ? `${state.channel} · ${state.version.id}` : state.channel;
}

/** The line under PLAY or LAUNCH when the version is up to date. */
export function upToDateNote(state: VersionsState): string {
  return isSteamState(state) ? "Steam keeps it up to date" : "Up to date";
}

/** A game release's notes, as release_notes returns them (bins/vox-launcher/src/notes.rs). */
export interface ReleaseNotes {
  /** The release's tag, such as `v0.7.1`. */
  tag: string;
  name: string;
  /** RFC 3339, when GitHub says. */
  published: string | null;
  /** Markdown: the release's notes file, or the GitHub release's text. notes.ts reads it. */
  text: string;
  /** Unix seconds of the read the notes came from. */
  fetched: number;
  /** GitHub could not be reached: these are the notes kept from the last read. */
  offline: boolean;
}

/**
 * The notes for a game version (the one the channel offers), or for the newest game release when
 * `version` is null. Rust reads them from GitHub and keeps the last ones for an offline start.
 */
export function releaseNotes(version: string | null): Promise<ReleaseNotes> {
  return invoke<ReleaseNotes>("release_notes", { version });
}

/** Opens a game release's page on GitHub in the system browser. The address is built in Rust. */
export function openReleasePage(tag: string): Promise<void> {
  return invoke<void>("open_release_page", { tag });
}

/** The version whose notes the Patch notes tab shows: the channel's, or null (the newest) under Steam or without one. */
export function notesVersion(state: VersionsState | null): string | null {
  if (!state || isSteamState(state)) return null;
  return state.version?.id ?? null;
}

/** The Play panel's button to the Patch notes tab. */
export function whatsNewLabel(state: VersionsState | null): string {
  const version = notesVersion(state);
  return version ? `What's new in ${version}` : "What's new";
}

/** The `install-progress` event: bytes of the files checked or fetched so far. */
export interface InstallProgress {
  version: string;
  done_bytes: number;
  total_bytes: number;
}

/** The `game-line` event: one line the game printed. */
export interface GameLine {
  stream: "stdout" | "stderr";
  line: string;
}

/** The `game-exit` event. code is null when a signal ended the game. */
export interface GameExit {
  code: number | null;
}

/** Fetches the signed index and the worlds' protocol. Network trouble comes back in `error`. */
export function versionsState(channel: string): Promise<VersionsState> {
  return invoke<VersionsState>("versions_state", { channel });
}

/** Installs the channel's version for this system. Progress arrives as `install-progress`. */
export function installChannel(channel: string): Promise<void> {
  return invoke<void>("install_channel", { channel });
}

/**
 * Starts the installed version of the selected profile's channel, with that profile's options.
 * Output arrives as `game-line` and `game-exit`. Resolves to the version's id when the download
 * index could not be reached and an installed version was started without it, else null.
 */
export function startGame(): Promise<string | null> {
  return invoke<string | null>("start_game");
}

/**
 * Opens the site's report form in the system browser. The address is built in Rust. With a support
 * id (from supportSend), the form opens with that bundle on it.
 */
export function openReport(support?: string): Promise<void> {
  return invoke<void>("open_report", { support: support ?? null });
}

/** The line shown when a start went ahead without the download index, or null for a normal start. */
export function offlineNote(id: string | null): string | null {
  return id ? `Offline: starting ${id}, the version installed here.` : null;
}

/** Rust's words when a start is refused because the channel's version is not installed (dl.rs). */
const UPDATE_FIRST = "install the update first";
/** Rust's words when a start is refused because the worlds speak another protocol (dl.rs). */
const NOT_READY = "does not match the worlds yet";

/**
 * Why Rust refused a start, when the reason is that the page was behind: the channel has a newer
 * version to install ("update"), or the worlds were updated before the channel ("not-ready"). In
 * both the page checks the channel again, so the button says Update or Not ready, in place of an
 * error. null for any other failure, which is shown as it is.
 */
export function startRefusal(error: unknown): "update" | "not-ready" | null {
  const text = String(error);
  if (text.includes(UPDATE_FIRST)) return "update";
  if (text.includes(NOT_READY)) return "not-ready";
  return null;
}

/** What the page says after a start was refused for an update: the button now says Update. */
export const UPDATE_NOTE = "The game has an update. Install it, then press Play.";

/** Whether to offer "Copy log" and "Report this": after the game stopped with anything but code 0. */
export function crashHelpVisible(exit: GameExit | null, running: boolean): boolean {
  return exit !== null && !running && exit.code !== 0;
}

/** Saves a copy of the bundle a report would send to the player's folder; answers with the zip's path. */
export function supportSave(): Promise<string> {
  return invoke<string>("support_save");
}

/** Opens the folder the bundles are saved in. */
export function supportOpenFolder(): Promise<void> {
  return invoke<void>("support_open_folder");
}

/** One crash record of the game, as the Diagnostics page lists it (Rust `CrashView`). */
export interface CrashItem {
  /** Unix seconds (for a run with no panic record, the run's start). */
  time: number;
  /** How the run ended: `panic`, `device-lost` or `unknown` (no clean exit and no panic record). */
  ended: string;
  commit: string;
  message: string;
  location: string;
  /** Dismissed, or a report was sent after it. */
  seen: boolean;
}

/** What the Diagnostics page shows (Rust `Diagnostics`). */
export interface DiagnosticsData {
  crashes: CrashItem[];
  sends: SentReport[];
  signedIn: boolean;
}

/** The crash records and the sent reports. Reads files only. */
export function diagnostics(): Promise<DiagnosticsData> {
  return invoke<DiagnosticsData>("diagnostics");
}

/** Sends a report now, with the signed-in credential when there is one; answers with its id. No browser opens. */
export function diagnosticsSend(): Promise<string> {
  return invoke<string>("diagnostics_send");
}

/** Dismisses the crash records up to `time` (the newest the page drew). */
export function diagnosticsDismiss(time: number): Promise<void> {
  return invoke<void>("diagnostics_dismiss", { time });
}

/** The window event the Play page raises to open Diagnostics (App listens). */
export const OPEN_DIAGNOSTICS = "vox-open-diagnostics";

/** How a crash ended, in a few words. A run with no panic record may not have crashed, so it says so. */
export function describeCrash(c: CrashItem): string {
  return c.ended === "unknown" ? "Stopped without a clean exit" : c.ended === "device-lost" ? "The graphics device was lost" : "The game panicked";
}

/** Crash records not yet seen, and whether the latest send failed: what makes the rail ask for a look. */
export function diagnosticsAttention(d: DiagnosticsData): number {
  const unseen = d.crashes.filter((c) => !c.seen).length;
  return unseen + (d.sends[0]?.status === "failed" ? 1 : 0);
}

/** The launcher's own preferences (`launcher.json`, Rust `prefs`). */
export interface LauncherPrefs {
  /** Send the game's error and performance reports when it stops, without asking. */
  auto_reports: boolean;
  /** Capture performance on the next launch only, and send it when the game stops. */
  capture_next: boolean;
}

/** One report this launcher sent (Rust `reports::Entry`), newest first in the list. */
export interface SentReport {
  /** `S-` and eight letters; empty when the send failed. */
  id: string;
  /** Unix seconds. */
  at: number;
  version: string;
  how: "manual" | "automatic" | "capture";
  status: "sent" | "failed";
  note: string;
}

/** The reports sent from this launcher, newest first. */
export function listSentReports(): Promise<SentReport[]> {
  return invoke<SentReport[]>("list_sent_reports");
}

/** Called when a report was sent or failed (the launcher's `reports-changed` event). */
export function onReportsChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("reports-changed", () => handler());
}

const HOW_WORDS: Record<SentReport["how"], string> = {
  manual: "sent by you",
  automatic: "sent automatically",
  capture: "performance capture",
};

/** A sent report in a line: its id, how it was sent and the version, or why it failed. */
export function describeSentReport(r: SentReport): string {
  const version = r.version && r.version !== "unknown" ? ` · ${r.version}` : "";
  if (r.status !== "sent") return `Not sent (${HOW_WORDS[r.how]}${version})${r.note ? `: ${r.note}` : ""}`;
  return `${r.id} (${HOW_WORDS[r.how]}${version})`;
}

/** The time of a report, as the player's own clock shows it. */
export function reportTime(at: number): string {
  return new Date(at * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/** The launcher's own preferences. */
export function getLauncherPrefs(): Promise<LauncherPrefs> {
  return invoke<LauncherPrefs>("get_launcher_prefs");
}

/** Saves the launcher's own preferences; answers with them as read back. */
export function saveLauncherPrefs(prefs: LauncherPrefs): Promise<LauncherPrefs> {
  return invoke<LauncherPrefs>("save_launcher_prefs", { prefs });
}

/** The consent line shown beside Send: what the send does, in plain words. */
export const SUPPORT_CONSENT = "A report holds the game's log and crash records (with names, folders, tokens and addresses taken out), what runs it, and the last performance capture. Kept privately for 30 days, tied to your account when you are signed in.";
/** The privacy page: apps/site serves docs/help/privacy.md under /help#privacy. */
export const SUPPORT_PRIVACY_URL = "https://vox.fail/help#privacy";

/** The report form for a sent bundle: the page the player finishes the report on. */
export function supportReportUrl(id: string): string {
  return `https://vox.fail/?report=bug&support=${id}`;
}

/** The last 200 lines of vox.log, in the folder the selected profile uses. */
export function gameLogTail(): Promise<string> {
  return invoke<string>("game_log_tail");
}

export function onInstallProgress(handler: (p: InstallProgress) => void): Promise<UnlistenFn> {
  return listen<InstallProgress>("install-progress", (e) => handler(e.payload));
}

export function onGameLine(handler: (l: GameLine) => void): Promise<UnlistenFn> {
  return listen<GameLine>("game-line", (e) => handler(e.payload));
}

export function onGameExit(handler: (x: GameExit) => void): Promise<UnlistenFn> {
  return listen<GameExit>("game-exit", (e) => handler(e.payload));
}

/** What account_state and sign_in return: whether a credential is kept, and the account's name. */
export interface AccountState {
  signed_in: boolean;
  name: string | null;
}

/** Whether a credential is kept in the system keychain. */
export function accountState(): Promise<AccountState> {
  return invoke<AccountState>("account_state");
}

/**
 * Signs in through the system browser. Resolves when the sign-in is done and rejects when it is
 * cancelled, runs out (five minutes) or fails.
 */
export function signIn(): Promise<AccountState> {
  return invoke<AccountState>("sign_in");
}

/**
 * Signs in with a code shown here and allowed on a phone (for Game Mode, where no browser opens on
 * this screen). The code arrives as the `pair-code` event; resolves or rejects as signIn() does
 * (ten minutes).
 */
export function signInWithCode(): Promise<AccountState> {
  return invoke<AccountState>("sign_in_with_code");
}

/** The `pair-code` event: what to show while a code sign-in waits (account/pair.rs `Shown`). */
export interface PairCode {
  /** As the player types it: ABCD-EFGH. */
  code: string;
  /** The page that takes the code, with the code in it. */
  url: string;
  /** The QR code of `url`, an SVG document. */
  qr_svg: string;
}

export function onPairCode(handler: (p: PairCode) => void): Promise<UnlistenFn> {
  return listen<PairCode>("pair-code", (e) => handler(e.payload));
}

/** The QR code's SVG as an image address (the page's CSP allows data: images, not inline SVG markup). */
export function qrImage(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/** Ends the sign-in that is waiting; the pending signIn() then rejects. */
export function cancelSignIn(): Promise<void> {
  return invoke<void>("cancel_sign_in");
}

export function signOut(): Promise<void> {
  return invoke<void>("sign_out");
}

/** The `signed-out` event: the credential was refused or removed. */
export function onSignedOut(handler: () => void): Promise<UnlistenFn> {
  return listen<null>("signed-out", () => handler());
}

export type AccountView = "signed-out" | "signing-in" | "signed-in";

/** Which of the three account controls to show. Pure: it makes no calls. */
export function accountView(state: AccountState | null, signingIn: boolean): AccountView {
  if (signingIn) return "signing-in";
  return state?.signed_in ? "signed-in" : "signed-out";
}

/** The name to show for a signed-in account; the name may be missing from the saved file. */
export function accountName(state: AccountState): string {
  return state.name?.trim() || "your account";
}

export type PlayAction = "install" | "play" | "none";

export interface PlayButton {
  label: string;
  action: PlayAction;
  /** Why the button does nothing, when it does not. */
  note: string | null;
}

/** The one main button: Install, Update or Play, or nothing to press. Pure: it makes no calls. */
export function playButton(state: VersionsState | null, running: boolean): PlayButton {
  if (running) return { label: "Playing", action: "none", note: null };
  if (!state) return { label: "Checking", action: "none", note: null };
  if (!state.version) {
    return { label: "Not available", action: "none", note: state.error ?? "No version on this channel." };
  }
  if (state.offline) {
    return {
      label: "Play",
      action: "play",
      note: `vox.fail can't be reached. Play starts ${state.version.id}, the version installed here.`,
    };
  }
  if (state.compatible === false) {
    return {
      label: "Not ready",
      action: "none",
      note: `${state.version.id} does not match the worlds yet (it speaks protocol ${state.version.protocol}, they speak protocol ${state.server_protocol}).`,
    };
  }
  if (!state.current_installed) {
    return { label: state.installed.length > 0 ? "Update" : "Install", action: "install", note: null };
  }
  return { label: "Play", action: "play", note: null };
}

/**
 * True when the product's index is not on the server: nothing has been released yet (Stream
 * before its first release). Rust's words for it are "<path>: the server answered 404 Not Found"
 * (dl.rs), kept in `error` with no version.
 */
export function isNotReleased(state: VersionsState | null): boolean {
  return state !== null && state.version === null && /index\.json: the server answered 404\b/.test(state.error ?? "");
}

/** Rust's refusal when this system has no Stream build (stream_platform in lib.rs). */
const NO_STREAM_BUILD = "there is no Stream build for this system";

/** True when streamState's rejection says this system has no Stream build (macOS). */
export function isNoStreamBuild(error: unknown): boolean {
  return String(error).includes(NO_STREAM_BUILD);
}

/**
 * The line under LAUNCH on the Stream page. Its own words: the game's playStatus says "game".
 * Pure: it makes no calls.
 */
export function streamStatus(
  state: VersionsState | null,
  running: boolean,
  button: PlayButton,
  unavailable: boolean,
): string {
  if (unavailable) return "Not available on this system";
  if (running) return "Stream is running.";
  if (isNotReleased(state)) return "Stream has not been released yet.";
  if (!state) return "Checking for the latest version…";
  if (state.offline) return "Offline";
  if (button.action === "install" && state.version) {
    return `${button.label === "Update" ? "Update to" : "Install"} ${state.version.id}`;
  }
  if (button.action === "play") return upToDateNote(state);
  return button.note ?? button.label;
}

/** What to say after the game stops, or null for a clean exit (code 0). */
export function describeExit(exit: GameExit): string | null {
  if (exit.code === 0) return null;
  if (exit.code === null) return "The game stopped (no exit code).";
  return `The game stopped (code ${exit.code}).`;
}

/** Bytes as whole megabytes, for the install line ("596 MB"). */
function megabytes(bytes: number): string {
  return `${Math.round(bytes / 1_000_000)} MB`;
}

/**
 * The line shown while a version installs: "Installing v0.6.0… 42% · 250 MB of 596 MB". Before the
 * first progress event the total is 0 and only "Installing v0.6.0…" shows. Pure: it makes no calls.
 */
export function installStatus(p: InstallProgress, sizes = true): string {
  const what = p.version ? `Installing ${p.version}…` : "Installing…";
  if (p.total_bytes <= 0) return what;
  const share = `${what} ${percent(p.done_bytes, p.total_bytes)}%`;
  return sizes ? `${share} · ${megabytes(p.done_bytes)} of ${megabytes(p.total_bytes)}` : share;
}

/** Bytes done as a whole percent from 0 to 100; 0 when the total is not known. */
export function percent(done: number, total: number): number {
  if (total <= 0) return 0;
  return Math.max(0, Math.min(100, Math.floor((done / total) * 100)));
}

/** The channels the index offers. */
export const CHANNELS = ["stable", "beta"];
/**
 * The detail names the client's --detail takes: the four steps from the least detail to the most,
 * then the Steam Deck's own profile (96 m of full detail, picked by itself on a Deck).
 */
export const DETAILS = ["mobile", "browser", "desktop", "high", "deck"];
/**
 * The names the page shows for them. The values are the client's device profiles (vox-world's
 * detail.rs: 32 m, 64 m, 128 m and 192 m of full detail, and the Deck's 96 m); a player picks by how
 * much is drawn.
 */
const DETAIL_LABELS: Record<string, string> = { mobile: "Low", browser: "Medium", desktop: "High", high: "Ultra", deck: "Steam Deck" };

/** A detail value as the page shows it; a value the page does not know is shown as it is. */
export function detailLabel(value: string): string {
  return DETAIL_LABELS[value] ?? value;
}

/** The detail picker's options, least detail first. */
export const DETAIL_OPTIONS = DETAILS.map((value) => ({ value, label: detailLabel(value) }));
/** The far-field settings the client's --far-<key> takes (vox-world's OVERRIDE_KEYS). */
export const FAR_KEYS = [
  "far",
  "view_m",
  "march",
  "march_m",
  "march_steps",
  "footprint_px",
  "tree_mb",
  "far_depth",
  "far_kbps",
  "far_mb",
  "far_ambient",
  "tex",
  "water",
  "haze",
  "clouds",
  "cloud_shadows",
  "foliage",
];

/**
 * One installation (a profile), as Rust sends it (bins/vox-launcher/src/profiles.rs). The graphics
 * are not here: they are in the game folder's settings.toml (Settings · Graphics & detail). An older
 * file's graphics fields are sent only while their move is pending, so they are optional here.
 */
export interface Profile {
  /** Empty for a profile that is not saved yet: Rust makes the id. */
  id: string;
  name: string;
  channel: string;
  world: string | null;
  game_dir: string | null;
  /** Installed pack hashes, in order. */
  packs: string[];
  /** Legacy, present only while a graphics move is pending; the page never edits these. */
  detail?: string | null;
  far?: Record<string, string>;
  intro?: boolean;
}

export interface Profiles {
  schema: number;
  selected: string;
  profiles: Profile[];
  /** Names of installations whose graphics the move did not take; left out when there are none. */
  not_moved?: string[];
}

/** An installed resource pack. */
export interface PackInfo {
  hash: string;
  id: string;
  version: string;
  name: string;
  protocol_min: number;
  protocol_max: number;
  /** A default pack the game ships with: always on, listed first, and not removable. */
  builtin: boolean;
  /** A season it belongs to (`christmas`), shown only. */
  season?: string | null;
  /** What a collection carries (schema 2 look parts). */
  looks?: { items: number; characters: number; emotes: number };
  /** The pack also has world parts (blocks, props, scripts). */
  world_parts?: boolean;
}

/** A collection the directory offers (`GET /api/collections`). */
export interface Collection {
  blake3: string;
  id: string;
  version: string;
  name: string;
  /** `christmas`, or an empty string. */
  season: string;
  size: number;
  items: number;
  characters: number;
  emotes: number;
}

/** The worn items, characters and emotes of one installed collection. */
export interface LookParts {
  hash: string;
  id: string;
  name: string;
  items: { id: string; label: string; slot: string }[];
  characters: { id: string; label: string }[];
  emotes: { id: string; label: string }[];
}

/** The collections the directory offers. */
export function listCollections(): Promise<{ collections: Collection[] }> {
  return invoke<{ collections: Collection[] }>("list_collections");
}

/** Installs a collection by its hash and turns it on in the selected installation. */
export function installCollection(hash: string): Promise<PackInfo[]> {
  return invoke<PackInfo[]>("install_collection", { hash });
}

/** What the installed collections carry, for the Wardrobe page. */
export function listLookParts(): Promise<LookParts[]> {
  return invoke<LookParts[]>("list_look_parts");
}

export function listProfiles(): Promise<Profiles> {
  return invoke<Profiles>("list_profiles");
}

/** Clears the note that lists installations whose graphics were not moved. */
export function dismissNotMoved(): Promise<Profiles> {
  return invoke<Profiles>("dismiss_not_moved");
}

/** Adds a profile (empty id) or replaces one. Rejects with the reason if a check fails. */
export function saveProfile(profile: Profile): Promise<Profiles> {
  return invoke<Profiles>("save_profile", { profile });
}

export function deleteProfile(id: string): Promise<Profiles> {
  return invoke<Profiles>("delete_profile", { id });
}

export function selectProfile(id: string): Promise<Profiles> {
  return invoke<Profiles>("select_profile", { id });
}

export function listPacks(): Promise<PackInfo[]> {
  return invoke<PackInfo[]>("list_packs");
}

/** Opens the system file dialog for a zip and installs it; null when the dialog is cancelled. */
export function addPack(): Promise<PackInfo | null> {
  return invoke<PackInfo | null>("add_pack");
}

/** Deletes a pack and drops it from every profile. */
export function removePack(hash: string): Promise<Profiles> {
  return invoke<Profiles>("remove_pack", { hash });
}

/** A profile the editor starts a new one from. */
export function newProfile(): Profile {
  return {
    id: "",
    name: "New installation",
    channel: "stable",
    world: null,
    game_dir: null,
    packs: [],
  };
}

/** The selected profile, if the list has it. */
export function selectedProfile(book: Profiles | null): Profile | null {
  return book?.profiles.find((p) => p.id === book.selected) ?? null;
}

/** Whether a far setting's value is acceptable: 1 to 16 digits or dots (Rust checks again). */
export function farValueOk(value: string): boolean {
  return /^[0-9.]{1,16}$/.test(value);
}

/** The far rows the editor shows as the object the profile keeps; a repeated key keeps its last row. */
export function farFromRows(rows: [string, string][]): Record<string, string> {
  const far: Record<string, string> = {};
  for (const [key, value] of rows) far[key] = value;
  return far;
}

/** `list` with the item at `index` moved by `by` places (1 down, -1 up), never out of range. */
export function moveItem<T>(list: T[], index: number, by: number): T[] {
  const to = index + by;
  if (index < 0 || index >= list.length || to < 0 || to >= list.length) return list;
  const next = [...list];
  const [item] = next.splice(index, 1);
  next.splice(to, 0, item as T);
  return next;
}

/** A note for a pack whose protocol range leaves out the game's; null when it fits or is unknown. */
export function packNote(pack: PackInfo, protocol: number | null): string | null {
  if (protocol === null) return null;
  if (protocol >= pack.protocol_min && protocol <= pack.protocol_max) return null;
  return "may not work with this version";
}

// ---- the game's settings files (bins/vox-launcher/src/settings.rs)

/** The graphics part of settings.toml. null is "the game decides". */
export interface GraphicsSettings {
  detail: string | null;
  intro: boolean | null;
  far: Record<string, string>;
  /** off, fsr1, fsr2 or dlss; null is the preset's own (off, FSR 1 on the Steam Deck). */
  upscaler: string | null;
  /** native, quality, balanced, performance or ultra; null is quality. */
  upscale_quality: string | null;
  /** off, msaa, fxaa or smaa; null is the preset's own. */
  anti_aliasing: string | null;
  /** 0 to 1; null is the game's own. */
  sharpness: number | null;
  /** off or on; null is off. */
  frame_generation: string | null;
}

/** The anti-aliasing choices (the file's `anti_aliasing` values). */
export const AA_OPTIONS = [
  { value: "off", label: "Off" },
  { value: "msaa", label: "MSAA" },
  { value: "fxaa", label: "FXAA" },
  { value: "smaa", label: "SMAA" },
];

/** The upscalers the page offers, with the words it shows (the file's `upscaler` values). */
export const UPSCALER_OPTIONS = [
  { value: "off", label: "Off" },
  { value: "fsr1", label: "FSR 1" },
  { value: "fsr2", label: "FSR 2" },
  { value: "dlss", label: "DLSS" },
];
/** The quality modes, sharpest first (the file's `upscale_quality` values). */
export const UPSCALE_QUALITY_OPTIONS = [
  { value: "native", label: "Native" },
  { value: "quality", label: "Quality" },
  { value: "balanced", label: "Balanced" },
  { value: "performance", label: "Performance" },
  { value: "ultra", label: "Ultra Performance" },
];

/** controls.json: inputs by action name, as `key:Space`, `mouse:Left click` or `pad:South`. */
export interface ControlsFile {
  version: number;
  keyboard: Record<string, string[]>;
  gamepad: Record<string, string[]>;
  /** How the controls feel; the page keeps it as it was read. */
  settings: {
    mouse_look: number;
    stick_look: number;
    invert_y: boolean;
    dead_zone: number;
    nintendo_confirm: boolean;
  };
}

/** voice.json. Channel 0 is people nearby, 1 is your raid party. */
export interface VoiceSettings {
  enabled: boolean;
  device_in: string | null;
  device_out: string | null;
  in_gain: number;
  out_gain: number;
  ptt: boolean;
  channel: number;
}

/** settings.toml's [display] table. null is "the game decides": the key is left out of the file. */
export interface DisplaySettings {
  /** One of DISPLAY_WINDOWS. */
  window: string | null;
  /** One of DISPLAY_FPS; 0 is no limit. */
  fps: number | null;
  /** In stops, from -DISPLAY_BRIGHTNESS to DISPLAY_BRIGHTNESS. */
  brightness: number | null;
}

/** The window modes `[display] window` takes (vox-settings' WINDOW_MODES). */
export const DISPLAY_WINDOWS = ["windowed", "borderless", "fullscreen"];
/** The frame limits `[display] fps` takes (vox-settings' FPS_LIMITS); 0 is no limit. */
export const DISPLAY_FPS = [30, 60, 120, 144, 0];
/** The brightness range in stops, either way (vox-settings' BRIGHTNESS_STOPS). */
export const DISPLAY_BRIGHTNESS = 2;

export interface GameSettings {
  graphics: GraphicsSettings;
  controls: ControlsFile;
  voice: VoiceSettings;
  display: DisplaySettings;
}

/** What get_game_settings and save_game_settings return. */
export interface LoadedSettings {
  /** The game folder that was read. */
  folder: string;
  settings: GameSettings;
  /** What was wrong with the files; the wrong parts were left out. */
  problems: string[];
}

/** Reads the settings the game keeps in a profile's game folder. */
export function getGameSettings(profileId: string): Promise<LoadedSettings> {
  return invoke<LoadedSettings>("get_game_settings", { profileId });
}

/** The sections of the settings that were edited; the others are left as the files have them. */
export type SettingsChanges = Partial<GameSettings>;

/** The sections of `now` that differ from `before`. Sending only these keeps an older copy of a section (the game may have saved it since) from being written back. */
export function changedSections(now: GameSettings, before: GameSettings): SettingsChanges {
  const changes: SettingsChanges = {};
  if (JSON.stringify(now.graphics) !== JSON.stringify(before.graphics)) changes.graphics = now.graphics;
  if (JSON.stringify(now.controls) !== JSON.stringify(before.controls)) changes.controls = now.controls;
  if (JSON.stringify(now.voice) !== JSON.stringify(before.voice)) changes.voice = now.voice;
  if (JSON.stringify(now.display) !== JSON.stringify(before.display)) changes.display = now.display;
  return changes;
}

/** Checks and saves the edited sections. Rejects with the reason, also while the game runs. */
export function saveGameSettings(profileId: string, changes: SettingsChanges): Promise<LoadedSettings> {
  return invoke<LoadedSettings>("save_game_settings", { profileId, changes });
}

/**
 * Sent on the window after the Settings page saves the game's files. The Play bar keeps its own
 * copy of the detail, so it listens for this and reads the file again.
 */
export const GAME_SETTINGS_SAVED = "vox-game-settings-saved";

/** The actions controls.json names (vox-world's Action::ALL), in the order the game lists them. */
export const ACTIONS = [
  "Forward",
  "Backward",
  "Left",
  "Right",
  "Jump",
  "Down",
  "Sprint",
  "Break",
  "Place",
  "Pick",
  "HotbarNext",
  "HotbarPrev",
  "Inventory",
  "Menu",
  "Chat",
  "View",
  "Fly",
  "Confirm",
  "Back",
  "TabNext",
  "TabPrev",
  "Alternate",
  "QuickWheel",
  "EmoteWheel",
  "LockOn",
  "PushToTalk",
  "VoiceChannel",
  "BuildMode",
  "CombatMode",
  "QuickUse",
  "Journal",
];

/** The mouse buttons the game can bind, by name. */
export const MOUSE_NAMES = ["Left click", "Right click", "Middle click", "Mouse back", "Mouse forward"];

/** The gamepad buttons the game can bind, by name. */
export const PAD_NAMES = [
  "South",
  "East",
  "West",
  "North",
  "LeftBumper",
  "RightBumper",
  "LeftTrigger",
  "RightTrigger",
  "LeftStick",
  "RightStick",
  "Select",
  "Start",
  "DPadUp",
  "DPadDown",
  "DPadLeft",
  "DPadRight",
];

/** The keys the game can bind that are not a letter or F1 to F10, by DOM KeyboardEvent.code. */
const KEY_NAMES: Record<string, string> = {
  Digit0: "0",
  Space: "Space",
  Enter: "Enter",
  Escape: "Esc",
  Backspace: "Backspace",
  Tab: "Tab",
  ShiftLeft: "Shift",
  ShiftRight: "Right Shift",
  ControlLeft: "Ctrl",
  ControlRight: "Right Ctrl",
  AltLeft: "Alt",
  CapsLock: "Caps Lock",
  PageUp: "Page Up",
  PageDown: "Page Down",
  Home: "Home",
  End: "End",
  Insert: "Insert",
  Delete: "Delete",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backslash: "\\",
};

/**
 * The controls.json input for a DOM KeyboardEvent.code (`KeyW` is `key:W`), or null for a key the
 * game has no name for (the number row but 0, the numpad, the right Alt and so on).
 */
export function inputForKeyCode(code: string): string | null {
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return `key:${letter[1]}`;
  const fn = /^F(10|[1-9])$/.exec(code);
  if (fn) return `key:F${fn[1]}`;
  const name = Object.hasOwn(KEY_NAMES, code) ? KEY_NAMES[code] : undefined;
  return name === undefined ? null : `key:${name}`;
}

/** An input as a player reads it: `key:Space` is `Space`. */
export function inputLabel(input: string): string {
  const colon = input.indexOf(":");
  return colon < 0 ? input : input.slice(colon + 1);
}

/** The most inputs one action may have on one device (Rust checks again). */
export const INPUTS_MAX = 8;

/** `inputs` with `input` added once, unless the list is full. */
export function withInput(inputs: string[] | undefined, input: string): string[] {
  const list = inputs ?? [];
  if (list.includes(input) || list.length >= INPUTS_MAX) return list;
  return [...list, input];
}

/** `inputs` without `input`. */
export function withoutInput(inputs: string[] | undefined, input: string): string[] {
  return (inputs ?? []).filter((i) => i !== input);
}

/** Whether a far setting's value in settings.toml is acceptable: 1 to 16 letters, digits or dots. */
export function settingsFarValueOk(value: string): boolean {
  return /^[0-9A-Za-z.]{1,16}$/.test(value);
}

// ---- Stream (bins/vox-launcher/src/lib.rs, stream_settings.rs, products.rs)

/** Where the stream's control page listens (stream_settings::CONTROL_PORT, 7777 by default). */
export const STREAM_CONTROL_ADDRESS = "127.0.0.1:7777";
/** The control page's address for the OBS dock and the page. */
export const STREAM_CONTROL_URL = `http://${STREAM_CONTROL_ADDRESS}/`;

/** Stream's version the launcher offers and has on disk: the same answer as versionsState. */
export function streamState(): Promise<VersionsState> {
  return invoke<VersionsState>("stream_state");
}

/** Installs the version Stream's channel points at. Progress arrives as `stream-install-progress`. */
export function installStream(): Promise<void> {
  return invoke<void>("install_stream");
}

/** What stream_camera answers: the virtual camera on this system. */
export interface StreamCamera {
  /** The name apps list; null where Stream has no camera. */
  name: string | null;
  /** The camera is there now. */
  ready: boolean;
  /** One plain sentence for the page. */
  note: string;
  /** A command to run once (Linux), when there is one. */
  command: string | null;
}

export function streamCamera(): Promise<StreamCamera> {
  return invoke<StreamCamera>("stream_camera");
}

/** Asks the Stream this launcher started to close. Rejects when it was not started here. */
export function stopStream(): Promise<void> {
  return invoke<void>("stop_stream");
}

/** Opens Stream's control page (the fixed address above) in the system browser. */
export function openStreamControl(): Promise<void> {
  return invoke<void>("open_stream_control");
}

/** Starts the installed Stream. Resolves to the version's id when it was started without the index, else null. */
export function startStream(): Promise<string | null> {
  return invoke<string | null>("start_stream");
}

export function onStreamInstallProgress(handler: (p: InstallProgress) => void): Promise<UnlistenFn> {
  return listen<InstallProgress>("stream-install-progress", (e) => handler(e.payload));
}

/** What get_stream_settings and save_stream_settings return. */
export interface StreamSettings {
  /** The settings file exists in the stream's folder. */
  found: boolean;
  /** The allow-listed keys the file sets, as the file spells them. An absent key is not here. */
  values: Record<string, string>;
  /** `vowels=` has a value: the microphone's vowels are calibrated. */
  vowels: boolean;
  /** The stream is running, so the page must not save. */
  running: boolean;
}

export function getStreamSettings(): Promise<StreamSettings> {
  return invoke<StreamSettings>("get_stream_settings");
}

/** Saves the keys given (Rust checks each value and refuses the whole save on one bad value). */
export function saveStreamSettings(changes: Record<string, string>): Promise<StreamSettings> {
  return invoke<StreamSettings>("save_stream_settings", { changes });
}

/**
 * A switch's value from the file, read as the stream reads it: `!= "false"` for a flag that is on
 * by default, `== "true"` for one that is off by default. `dflt` is used when the key is absent.
 */
export function flagOn(values: Record<string, string>, key: string, dflt: boolean): boolean {
  const v = values[key];
  if (v === undefined) return dflt;
  return dflt ? v !== "false" : v === "true";
}

/** The background names the stream takes, with the labels the page shows ("transparent" is Clear). */
export const STREAM_BACKGROUNDS = [
  { value: "green", label: "Green" },
  { value: "magenta", label: "Magenta" },
  { value: "studio", label: "Studio" },
  { value: "transparent", label: "Clear" },
];

/** The framings by index (the stream's `framing`): head and shoulders, waist up, full body. */
export const STREAM_FRAMINGS = [
  { value: "0", label: "Head" },
  { value: "1", label: "Waist" },
  { value: "2", label: "Full" },
];

/** The camera speeds Stream takes (frames a second). */
export const STREAM_WEBCAM_FPS = [
  { value: "30", label: "30" },
  { value: "60", label: "60" },
];

/** The camera sizes the page offers; a size the file holds that is not one of them is added. */
export function webcamSizeOptions(current: string | undefined): { value: string; label: string }[] {
  const sizes = ["854x480", "1280x720", "1920x1080"];
  if (current && !sizes.includes(current)) sizes.push(current);
  return sizes.map((value) => ({ value, label: value.replace("x", " × ") }));
}

/** The lip-sync styles the stream takes, spelt as the file spells them. */
export const STREAM_LIP_MODES = ["Visemes", "Detailed", "Flap", "Volume", "Chatter"];

/**
 * The noise gate range the page offers (the stream's own start-up clamp, cli.rs). Rust accepts a
 * wider range on save (stream_settings.rs, gate_db -80 to -10); a file value outside this one is
 * shown clamped to it.
 */
export const STREAM_GATE = { min: -70, max: -20 };

/**
 * A number read from the settings file: null when the key is absent, empty or not a finite number
 * (a hand edit can leave text there, and Number("abc") is NaN).
 */
export function fileNumber(value: string | undefined): number | null {
  if (value === undefined || value.trim() === "") return null;
  const n = Number(value);
  return Number.isFinite(n) ? n : null;
}

/** The label for a background name in the file; an absent or unknown one is shown as it is. */
export function backgroundLabel(value: string | undefined): string {
  if (value === undefined) return "not set";
  return STREAM_BACKGROUNDS.find((b) => b.value === value)?.label ?? value;
}

/** The label for a framing index in the file. */
export function framingLabel(value: string | undefined): string {
  if (value === undefined) return "not set";
  return STREAM_FRAMINGS.find((f) => f.value === value)?.label ?? value;
}

/** A model's name as the page shows it: `models/brain.glb` is `brain`. Absent is the stream's first model. */
export function modelLabel(value: string | undefined): string {
  if (value === undefined) return "the first model";
  return value.replace(/^models\//, "").replace(/\.glb$/, "");
}

/** One line of the Before-you-launch checklist (mock 2). `state` is the chip's word. */
export interface StreamCheck {
  label: string;
  state: "set" | "not set" | "on" | "off";
  detail: string;
}

/** The checklist, read from the settings file before the stream starts. Pure: it makes no calls. */
export function streamChecklist(s: StreamSettings): StreamCheck[] {
  const v = s.values;
  const mic = v.mic ?? "";
  const gate = v.gate_db !== undefined ? `gate ${v.gate_db} dB` : "no gate saved";
  const vowels = s.vowels ? "vowels calibrated" : "vowels not calibrated";
  // An empty background is not a background: Rust passes an empty value through, and the label
  // would be empty.
  const picture = Boolean(v.background) && v.framing !== undefined;
  const webcam = flagOn(v, "webcam", false);
  return [
    {
      label: "Microphone",
      state: mic ? "set" : "not set",
      detail: `${mic || "the default device"} · ${gate}, ${vowels}`,
    },
    {
      label: "Picture",
      state: picture ? "set" : "not set",
      detail: picture
        ? `${backgroundLabel(v.background)} background, ${framingLabel(v.framing)} framing`
        : "background or framing not in the file",
    },
    {
      label: "Twitch channel",
      state: v.twitch_channel ? "set" : "not set",
      detail: v.twitch_channel ? v.twitch_channel : "throws and dress-up need it",
    },
    {
      label: "Webcam output",
      state: webcam ? "on" : "off",
      detail: "Windows only: a virtual camera",
    },
  ];
}

// ---- Account and Friends (launcher-v2.md, "Signing in from the launcher"; mocks 5 and 6) ----
// These routes take the launcher's device credential, which only Rust holds. The directory answers
// them only on its allow-list; name, password and device sign-out stay on the site (openSite).

/** The account as the directory's /api/me shows it: the name and the character. */
export interface AccountProfile {
  name: string | null;
  character: { model: string; wear: string[] } | null;
}

export function accountProfile(): Promise<AccountProfile> {
  return invoke<AccountProfile>("account_profile");
}

// ---- The character editor (Character.tsx) ----

/** One character of the catalogue (`GET /api/catalogue`). `model` is what the account stores. */
export interface CastMember {
  model: string;
  name: string;
  group: string;
  /** `portraits/<name>.png`; show it with `cataloguePortrait`. */
  portrait: string;
  about?: string;
  /** One character in several outfits: its id, its name, and this outfit's name. */
  family?: string;
  family_name?: string;
  outfit?: string;
  /** a cat's coat: the cats are one family told apart by coat (their outfits are wearables) */
  coat?: string;
}

export type Slot = "hat" | "face" | "hand" | "body" | "back" | "neck";

export interface WardrobeItem {
  id: string;
  slot: Slot;
  label: string;
  file: string;
  /** A body item fitted per shape (data/wardrobe.json): its file for each body shape. */
  files?: Partial<Record<"standard" | "wide" | "peanut", string>>;
  /** A body item's display-only set: the other items "Wear the set" fills. */
  set?: string[];
}

export interface Catalogue {
  characters: CastMember[];
  wardrobe: WardrobeItem[];
}

export function accountCatalogue(): Promise<Catalogue> {
  return invoke<Catalogue>("account_catalogue");
}

/** One kind of thing in the bag: data/items.json's fields and how many are held. */
export interface BagItem {
  id: string;
  name: string;
  group: string;
  stack: number;
  value: number;
  count: number;
}

/** The bag the worlds keep (vox-server's bag.rs): 24 slots, the hand (a tool), 4 belt slots, coins. */
export interface Bag {
  coins: number;
  slots: (BagItem | null)[];
  hand: BagItem | null;
  belt: (BagItem | null)[];
  /** held but with no place (the bag is full) */
  loose: BagItem[];
}

/** One thing the account holds (vox-directory's /api/inventory). */
export interface Holding {
  id: string;
  kind: "coin" | "deed" | "key" | "banner" | "trophy" | "wear";
  name: string;
  world?: string | null;
  world_name?: string | null;
  amount?: number;
  code?: string;
  slot?: string;
  worn?: boolean;
}

export interface Inventory {
  items: Holding[];
  /** null when the worlds' host could not be asked */
  bag: Bag | null;
}

/** What the account holds, with the bag. */
export function accountInventory(): Promise<Inventory> {
  return invoke<Inventory>("account_inventory");
}

/** Arranges the bag: item ids by place. Refused while you are in a world, or for anything you do not hold. */
export function accountSetBag(layout: { slots: (string | null)[]; hand: string | null; belt: (string | null)[] }): Promise<Bag> {
  return invoke<Bag>("account_set_bag", { layout });
}

/** Saves the account's character; the directory refuses an unknown model or two items in a slot. */
export function accountSetCharacter(character: { model: string; wear: string[] }): Promise<unknown> {
  return invoke("account_set_character", { character });
}

/**
 * A file for the 3D preview, as bytes: `models/<name>.glb`, `props/wardrobe/<name>.glb`,
 * `data/head_fit.json` or `data/bare_heads.json`. Rust fetches it, checks it and keeps it for the session.
 */
export function catalogueFile(path: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("catalogue_file", { path });
}

/** A catalogue portrait as a `data:` URI (Rust fetches it; the page may not). */
export function cataloguePortrait(path: string): Promise<string> {
  return invoke<string>("catalogue_portrait", { path });
}

/** One launcher signed in to the account, newest first (`used` is the unix time it last ran). */
export interface AccountDevice {
  id: number;
  name: string;
  created: number;
  used: number;
}

export function accountDevices(): Promise<AccountDevice[]> {
  return invoke<AccountDevice[]>("account_devices");
}

/** Where a friend is. `url` is null for a dungeon: that is private to its party, so no Join. */
export interface FriendWhere {
  name: string;
  url: string | null;
}

export interface Friend {
  name: string;
  model: string | null;
  where: FriendWhere | null;
}

export interface CrewMember {
  name: string;
  leads: boolean;
}

export interface CrewRaid {
  world_name: string | null;
  url: string | null;
  state: string;
  together: number;
  needed: number;
}

export interface Crew {
  id: number;
  kind: string;
  name: string;
  you_lead: boolean;
  members: CrewMember[];
  invited: string[];
  raid: CrewRaid | null;
  max: number;
}

export interface CrewInvite {
  crew: number;
  kind: string;
  name: string;
  by: string;
}

/** What GET /api/people answers: the friends, the requests, the crews and the presence switch. */
export interface People {
  friends: Friend[];
  asking: string[];
  asked: string[];
  crews: Crew[];
  invites: CrewInvite[];
  presence: boolean;
}

export function people(): Promise<People> {
  return invoke<People>("people");
}

/** The actions the launcher may post (Rust's social_path). The body is the directory's own JSON. */
export type SocialAction =
  | "befriend"
  | "answer_friend"
  | "unfriend"
  | "new_crew"
  | "invite"
  | "answer_invite"
  | "leave_crew"
  | "presence";

export function socialAction(action: SocialAction, body: Record<string, unknown>): Promise<unknown> {
  return invoke("social_action", { action, body });
}

/** The site's pages the launcher opens: the account page (names, passwords, devices) and Friends. */
export type SitePage = "account" | "friends";

export function openSite(page: SitePage): Promise<void> {
  return invoke<void>("open_site", { page });
}

/** A friend's place in words: "In Home", or "Not in a world". */
export function friendWhere(friend: Friend): string {
  return friend.where ? `In ${friend.where.name}` : "Not in a world";
}

/** Join is offered only for a listed world (a dungeon has no address). */
export function canJoin(friend: Friend): boolean {
  return friend.where !== null && friend.where.url !== null;
}

/** How many friends are in a world, for the Friends tab and the rail's chip. */
export function friendsInWorld(list: Friend[]): number {
  return list.filter((f) => f.where !== null).length;
}

/** The profile Join saves: the friend's world (an address Rust has made ws:// or wss://) becomes its
 * start world. Null when there is no profile or the friend's world is not listed. */
export function joinProfile<P extends { world: string | null }>(profile: P | null, friend: Friend): P | null {
  const url = friend.where?.url;
  if (!profile || !url) return null;
  return { ...profile, world: url };
}

/** A crew's raid in words, or null when it has none. `state` is the directory's: on, over or won. */
export function raidLine(raid: CrewRaid | null): string | null {
  if (!raid) return null;
  const world = raid.world_name ?? "a world";
  if (raid.state === "won") return `Raid won in ${world}`;
  if (raid.state === "over") return `Raid over in ${world}`;
  return `Raid in ${world}: ${raid.together} of ${raid.needed} together`;
}

/** The crew invites still waiting, in words; null when there are none. */
export function invitedLine(invited: string[]): string | null {
  return invited.length === 0 ? null : `Invited: ${invited.join(", ")}`;
}

/** The rail's chip: "3 in a world". */
export function inWorldChip(count: number): string {
  return `${count} in a world`;
}

/** The wardrobe's count, whatever shape the directory sent it in. */
export function wearCount(wear: unknown): number {
  if (Array.isArray(wear)) return wear.length;
  if (wear && typeof wear === "object") return Object.keys(wear).length;
  return 0;
}

/** A device's last use in words, for a time in unix seconds: "Now", "3 days ago". */
export function usedAgo(used: number, nowSeconds: number): string {
  const s = Math.max(0, nowSeconds - used);
  if (s < 60) return "Now";
  const units: [number, string][] = [
    [86400, "day"],
    [3600, "hour"],
    [60, "minute"],
  ];
  for (const [size, word] of units) {
    if (s >= size) {
      const n = Math.floor(s / size);
      return `${n} ${word}${n === 1 ? "" : "s"} ago`;
    }
  }
  return "Now";
}
